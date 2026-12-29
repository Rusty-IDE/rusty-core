//! A compiled program, the same for every system.

use std::{collections::BTreeMap, ops::Range};

use object::Architecture;

/// A program that was read. Addresses are those it was built for.
pub(super) struct Program {
    /// Such as `Mac executable`.
    pub kind: String,
    pub architecture: Architecture,
    /// All architectures in the file. A Mac file can hold several programs.
    pub architectures: Vec<String>,
    /// Where it begins to run.
    pub entry: Option<u64>,
    /// The address its parts are counted from.
    pub base: u64,
    pub libraries: Vec<String>,
    pub sections: Vec<Section>,
    pub names: BTreeMap<u64, Name>,
    /// What it uses of other libraries, with the library when that is known.
    pub imports: BTreeMap<String, String>,
    /// Where each function begins, in order. Also those without a name.
    pub functions: Vec<u64>,
    pub data: Vec<u8>,
}

/// A part of a program.
pub(super) struct Section {
    pub name: String,
    pub addresses: Range<u64>,
    /// Its bytes in the file. Empty when it has none, such as memory that begins as zeros.
    pub bytes: Range<usize>,
    pub is_code: bool,
}

/// What is at an address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Name {
    pub text: String,
    pub kind: NameKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NameKind {
    Function,
    Data,
    /// Something of another library. Its address is where the program looks it up.
    Imported,
}

impl Section {
    /// Whether it holds the program's own code. Beside that there are sections with small jumps to other libraries.
    pub fn is_own_code(&self) -> bool {
        self.is_code && !self.name.contains("stubs") && !self.name.starts_with(".plt")
    }
}

impl Program {
    pub fn section_at(&self, address: u64) -> Option<&Section> {
        let mut sections = self.sections.iter();
        sections.find(|section| section.addresses.contains(&address))
    }

    pub fn is_code(&self, address: u64) -> bool {
        self.section_at(address)
            .is_some_and(|section| section.is_code)
    }

    /// The bytes from here to the end of the section.
    pub fn bytes_at(&self, address: u64) -> &[u8] {
        let bytes = self.section_at(address).and_then(|section| {
            let skip = usize::try_from(address - section.addresses.start).ok()?;
            self.bytes_of(section).get(skip..)
        });
        bytes.unwrap_or_default()
    }

    /// Where its own code is.
    pub fn own_code(&self) -> impl Iterator<Item = &Section> {
        self.sections.iter().filter(|section| section.is_own_code())
    }

    pub fn bytes_of(&self, section: &Section) -> &[u8] {
        self.data.get(section.bytes.clone()).unwrap_or_default()
    }

    /// The function this address is in, and where that ends.
    pub fn function_around(&self, address: u64) -> Option<Range<u64>> {
        let section = self.section_at(address).filter(|section| section.is_code)?;
        let next = self.functions.partition_point(|start| *start <= address);
        let start = *self.functions.get(next.checked_sub(1)?)?;
        let end = self.functions.get(next).copied().unwrap_or(u64::MAX);
        let end = end.min(section.addresses.end);
        section.addresses.contains(&start).then_some(start..end)
    }

    /// Whether this is in the middle of a function.
    pub fn is_inside_function(&self, address: u64) -> bool {
        let function = self.function_around(address);
        function.is_some_and(|function| function.start != address)
    }

    /// Such as `_main+0x10`, or `function_1000f0+0x10` when it has no name.
    pub fn place(&self, address: u64) -> String {
        let Some(function) = self.function_around(address) else {
            return format!("{address:#x}");
        };
        let name = self.names.get(&function.start).map_or_else(
            || format!("function_{:x}", function.start),
            |name| name.text.clone(),
        );
        match address - function.start {
            0 => name,
            further => format!("{name}+{further:#x}"),
        }
    }

    /// The address that is stored here, if it leads into the program.
    ///
    /// A Mac keeps other things in the upper bits, and counts from the base in newer programs.
    pub fn pointer_at(&self, address: u64) -> Option<u64> {
        let bytes = self.bytes_at(address);
        let is_64_bit = self.architecture.address_size()? == object::AddressSize::U64;
        let stored = if is_64_bit {
            u64::from_le_bytes(*bytes.first_chunk()?)
        } else {
            u32::from_le_bytes(*bytes.first_chunk()?).into()
        };
        let low = stored & 0xF_FFFF_FFFF;
        let mut readings = [stored, low, self.base.wrapping_add(low)].into_iter();
        readings.find(|address| self.section_at(*address).is_some())
    }
}
