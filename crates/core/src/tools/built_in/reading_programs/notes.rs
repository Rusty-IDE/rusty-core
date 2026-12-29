//! Says in words what is at an address that an instruction reaches.

use super::{
    instructions::instructions,
    program::{NameKind, Program},
};

/// The most characters of a text that are shown.
const LONGEST: usize = 80;

/// How many instructions a small jump to another library has, at most.
const JUMP: usize = 4;

/// The name, the text or what a pointer there leads to.
pub(super) fn note(program: &Program, address: u64) -> Option<String> {
    if let Some(name) = program.names.get(&address) {
        return Some(name.text.clone());
    }
    let section = program.section_at(address)?;
    if section.is_code {
        if program.is_inside_function(address) {
            return Some(program.place(address));
        }
        let jump = jump_to(program, address);
        return Some(jump.unwrap_or_else(|| program.place(address)));
    }
    if section.name.contains("cfstring") {
        // A text object of a Mac. Its third part leads to the characters.
        return text_at(program, program.pointer_at(address + 16)?);
    }
    text_at(program, address).or_else(|| {
        let leads_to = program.pointer_at(address)?;
        let name = program.names.get(&leads_to).map(|name| name.text.clone());
        let what = name.or_else(|| text_at(program, leads_to))?;
        Some(format!("pointer to {what}"))
    })
}

/// Calls to other libraries go to a small jump first, which has no name of its own. This finds where it leads.
fn jump_to(program: &Program, address: u64) -> Option<String> {
    let mut jump = instructions(program, address).ok()?.take(JUMP);
    jump.find_map(|instruction| {
        let reaches = instruction.reaches?;
        if let Some(name) = program.names.get(&reaches) {
            return (name.kind == NameKind::Imported).then(|| name.text.clone());
        }
        // A method call of Objective-C: the jump loads the name of the method.
        let section = program.section_at(reaches)?;
        let method = section
            .name
            .contains("selrefs")
            .then(|| program.pointer_at(reaches))??;
        Some(format!("method {}", text_at(program, method)?))
    })
}

/// The text that begins here, in quotes. C ends a text with a zero. Rust and Go do not, so more texts may follow it.
fn text_at(program: &Program, address: u64) -> Option<String> {
    let bytes = program.bytes_at(address);
    let bytes = bytes.split(|byte| *byte == 0).next()?;
    // A cut can go through a character.
    let part = String::from_utf8_lossy(bytes.get(..4 * LONGEST).unwrap_or(bytes));
    let text: String = part.chars().take(LONGEST).collect();
    let is_readable =
        |c: char| c.is_whitespace() || !(c.is_control() || c == char::REPLACEMENT_CHARACTER);
    let is_text = text.chars().count() > 1 && text.chars().all(is_readable);
    is_text.then(|| format!("{text:?}"))
}
