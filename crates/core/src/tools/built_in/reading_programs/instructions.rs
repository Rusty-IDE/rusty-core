//! Decodes the instructions of a program, one after another.

use std::collections::HashMap;

use iced_x86::{
    Decoder, DecoderOptions, Formatter, Instruction as X86, IntelFormatter, Mnemonic, OpKind,
    Register,
};
use object::Architecture;
use yaxpeax_arch::{Decoder as _, U8Reader};
use yaxpeax_arm::armv8::a64::{InstDecoder, Instruction as Arm, Opcode, Operand};

use super::program::Program;

/// An instruction. Its text is written only when someone wants to see it, because that takes most of the time.
pub(super) struct Instruction {
    pub address: u64,
    /// The address it calls, jumps to, reads or computes, when that can be seen.
    pub reaches: Option<u64>,
    decoded: Decoded,
}

enum Decoded {
    X86(X86),
    Arm(Arm),
    Unknown,
}

/// Walks through the code from here to the end of the section.
pub(super) fn instructions(
    program: &Program,
    from: u64,
) -> Result<Box<dyn Iterator<Item = Instruction> + Send + '_>, String> {
    let code = program.bytes_at(from);
    let architecture = program.architecture;
    if architecture == Architecture::Aarch64 {
        return Ok(Box::new(arm(program, code, from)));
    }
    let bits = [(Architecture::X86_64, 64), (Architecture::I386, 32)];
    let mut bits = bits.iter().filter(|(known, _)| *known == architecture);
    let (_, bits) = bits.next().ok_or_else(|| {
        format!("The instructions of {architecture:?} cannot be read, only those of arm64 and x86.")
    })?;
    Ok(Box::new(x86(program, code, from, *bits)))
}

impl Instruction {
    pub fn is_call(&self) -> bool {
        match &self.decoded {
            Decoded::X86(instruction) => instruction.mnemonic() == Mnemonic::Call,
            Decoded::Arm(instruction) => instruction.opcode == Opcode::BL,
            Decoded::Unknown => false,
        }
    }

    /// As it is usually written, with complete addresses.
    pub fn text(&self) -> String {
        match &self.decoded {
            Decoded::X86(instruction) => {
                let mut format = IntelFormatter::new();
                let options = format.options_mut();
                options.set_hex_prefix("0x");
                options.set_hex_suffix("");
                options.set_uppercase_hex(false);
                options.set_show_branch_size(false);
                options.set_branch_leading_zeros(false);
                options.set_space_after_operand_separator(true);
                let mut text = String::new();
                format.format(instruction, &mut text);
                text
            }
            // The decoder writes where it leads as a distance, `$+0x40`, always at the end.
            Decoded::Arm(instruction) => match (
                instruction.to_string().split_once('$'),
                distance(instruction),
            ) {
                (Some((start, _)), Some(distance)) => {
                    format!("{start}{:#x}", self.address.wrapping_add_signed(distance))
                }
                _ => instruction.to_string(),
            },
            Decoded::Unknown => "(unknown)".into(),
        }
    }
}

fn x86<'a>(
    program: &'a Program,
    code: &'a [u8],
    from: u64,
    bits: u32,
) -> impl Iterator<Item = Instruction> + Send + 'a {
    let decoder = Decoder::with_ip(bits, code, from, DecoderOptions::NONE);
    decoder.into_iter().map(|instruction| Instruction {
        address: instruction.ip(),
        reaches: reached_by_x86(program, &instruction),
        decoded: Decoded::X86(instruction),
    })
}

fn reached_by_x86(program: &Program, instruction: &X86) -> Option<u64> {
    if instruction.near_branch_target() != 0 {
        return Some(instruction.near_branch_target());
    }
    if instruction.is_ip_rel_memory_operand() {
        return Some(instruction.ip_rel_memory_address());
    }
    // Older programs hold complete addresses. A number that is none leads nowhere.
    let is_address = |number: &u64| program.section_at(*number).is_some();
    let has_register = [instruction.memory_base(), instruction.memory_index()]
        .iter()
        .any(|register| *register != Register::None);
    let memory = Some(instruction.memory_displacement64()).filter(|_| !has_register);
    let mut numbers = (0..instruction.op_count()).filter_map(|place| {
        let is_number = matches!(
            instruction.op_kind(place),
            OpKind::Immediate32 | OpKind::Immediate32to64 | OpKind::Immediate64
        );
        is_number.then(|| instruction.immediate(place))
    });
    memory
        .filter(is_address)
        .or_else(|| numbers.find(is_address))
}

/// ARM computes an address in two steps: first the page into a register, then the place in the page. So this remembers what
/// is in the registers.
fn arm<'a>(
    program: &'a Program,
    code: &'a [u8],
    from: u64,
) -> impl Iterator<Item = Instruction> + Send + 'a {
    let decoder = InstDecoder::default();
    let mut registers = HashMap::new();
    let words = code.chunks_exact(4).zip((from..).step_by(4));
    words.map(move |(bytes, address)| {
        if program.functions.binary_search(&address).is_ok() {
            registers.clear();
        }
        let Ok(instruction) = decoder.decode(&mut U8Reader::new(bytes)) else {
            return Instruction {
                address,
                reaches: None,
                decoded: Decoded::Unknown,
            };
        };
        let word = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        Instruction {
            address,
            reaches: reached_by_arm(word, &instruction, address, &mut registers),
            decoded: Decoded::Arm(instruction),
        }
    })
}

fn distance(instruction: &Arm) -> Option<i64> {
    let mut operands = instruction.operands.iter();
    operands.find_map(|operand| {
        if let Operand::PCOffset(distance) = operand {
            return Some(*distance);
        }
        None
    })
}

fn reached_by_arm(
    word: u32,
    instruction: &Arm,
    address: u64,
    registers: &mut HashMap<u32, u64>,
) -> Option<u64> {
    let (written, second) = (word & 31, word >> 10 & 31);
    let Some(distance) = distance(instruction) else {
        let reached = from_register(word, registers);
        // Whatever it does with its register, the address that was in there is gone. Some instructions fill two.
        registers.remove(&written);
        if word & 0x3A00_0000 == 0x2800_0000 {
            registers.remove(&second);
        }
        if let (Some(reached), true) = (reached, is_add(word)) {
            registers.insert(written, reached);
        }
        return reached;
    };
    let is_page = instruction.opcode == Opcode::ADRP;
    let start = if is_page { address & !0xFFF } else { address };
    let reached = start.wrapping_add_signed(distance);
    if is_page || instruction.opcode == Opcode::ADR {
        registers.insert(written, reached);
    } else if instruction.opcode == Opcode::LDR {
        registers.remove(&written);
    } else if instruction.opcode == Opcode::BL {
        // The called function may use these for itself.
        registers.retain(|register, _| *register > 18);
    }
    (!is_page).then_some(reached)
}

/// An address in a register, plus the number in the instruction.
fn from_register(word: u32, registers: &HashMap<u32, u64>) -> Option<u64> {
    let base = registers.get(&(word >> 5 & 31))?;
    let number = u64::from(word >> 10 & 0xFFF);
    if is_add(word) {
        let is_shifted = word & 1 << 22 != 0;
        return Some(base + if is_shifted { number << 12 } else { number });
    }
    // Reads or writes memory. The number counts in units of what is moved, up to 16 bytes.
    let is_memory = word & 0x3B00_0000 == 0x3900_0000;
    let is_16_bytes = word & 0xC480_0000 == 0x0480_0000;
    let unit = if is_16_bytes { 4 } else { word >> 30 };
    is_memory.then(|| base + (number << unit))
}

/// Adds a number to a register of 64 bits.
fn is_add(word: u32) -> bool {
    word & 0xFF80_0000 == 0x9100_0000
}
