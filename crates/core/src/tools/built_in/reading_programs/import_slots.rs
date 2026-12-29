//! Where a program looks up what it uses of other libraries. Calls lead there, so this gives them their names.

use object::{
    macho,
    read::{
        macho::{LoadCommandVariant, MachOFile64, Section as _},
        pe::{ImageNtHeaders, Import, PeFile},
    },
    Endianness, File, LittleEndian, Object, ObjectSection, ObjectSymbol, ObjectSymbolTable,
    RelocationTarget, SymbolIndex,
};

type Slots = Vec<(u64, String)>;

/// The address of each, with its name. What cannot be read is left out, and those calls then have no name.
pub(super) fn import_slots(file: &File) -> Slots {
    let slots = if let File::MachO64(mac) = file {
        in_mac_program(mac)
    } else if let File::Pe32(windows) = file {
        in_windows_program(windows)
    } else if let File::Pe64(windows) = file {
        in_windows_program(windows)
    } else {
        in_linux_program(file)
    };
    slots.unwrap_or_default()
}

/// Where functions begin, which a Mac program knows also when its names were removed.
/// `base` is where the program is loaded.
pub(super) fn function_starts(file: &File, base: u64) -> Vec<u64> {
    let File::MachO64(mac) = file else {
        return Vec::new();
    };
    let starts = mac.macho_load_commands().ok().and_then(|commands| {
        let mut variants = commands.flatten().flat_map(|command| command.variant());
        variants.find_map(|variant| {
            let LoadCommandVariant::LinkeditData(list) = variant else {
                return None;
            };
            list.function_starts(mac.endian(), mac.data(), base).ok()
        })
    });
    starts.into_iter().flatten().flatten().collect()
}

/// A table names the lookup places of some sections one by one, and also the small jumps in front of them.
fn in_mac_program(mac: &MachOFile64<Endianness>) -> Option<Slots> {
    let endian = mac.endian();
    let commands = mac.macho_load_commands().ok()?.flatten();
    let mut variants = commands.flat_map(|command| command.variant());
    let table = variants.find_map(|variant| {
        let LoadCommandVariant::Dysymtab(table) = variant else {
            return None;
        };
        table.indirect_symbols(endian, mac.data()).ok()
    })?;
    let mut slots = Slots::new();
    for section in mac.sections() {
        let about = section.macho_section();
        let size = match about.section_type(endian) {
            macho::S_SYMBOL_STUBS => u64::from(about.reserved2(endian)),
            macho::S_LAZY_SYMBOL_POINTERS | macho::S_NON_LAZY_SYMBOL_POINTERS => 8,
            _ => 0,
        };
        let first = usize::try_from(about.reserved1(endian)).ok()?;
        let count = usize::try_from(section.size().checked_div(size).unwrap_or(0)).ok()?;
        let addresses = (section.address()..).step_by(usize::try_from(size.max(1)).ok()?);
        let symbols = table.iter().skip(first).take(count);
        slots.extend(symbols.zip(addresses).filter_map(|(symbol, address)| {
            let index = usize::try_from(symbol.get(endian).index()?).ok()?;
            let symbol = mac.symbol_by_index(SymbolIndex(index)).ok()?;
            Some((address, symbol.name().ok()?.into()))
        }));
    }
    Some(slots)
}

fn in_windows_program<Pe: ImageNtHeaders>(windows: &PeFile<Pe>) -> Option<Slots> {
    let table = windows.import_table().ok()??;
    let size = u64::try_from(size_of::<Pe::ImageThunkData>()).ok()?;
    let mut slots = Slots::new();
    for library in table.descriptors().ok()?.flatten() {
        let first = library.first_thunk.get(LittleEndian);
        // The first list is left as it was, the second is filled in when the program is loaded.
        let names = match library.original_first_thunk.get(LittleEndian) {
            0 => first,
            names => names,
        };
        let mut names = table.thunks(names).ok()?;
        let mut address = windows.relative_address_base() + u64::from(first);
        while let Ok(Some(name)) = names.next::<Pe>() {
            if let Ok(Import::Name(_, name)) = table.import::<Pe>(name) {
                slots.push((address, String::from_utf8_lossy(name).into_owned()));
            }
            address += size;
        }
    }
    Some(slots)
}

fn in_linux_program(file: &File) -> Option<Slots> {
    let (symbols, uses) = (file.dynamic_symbol_table()?, file.dynamic_relocations()?);
    let slots = uses.filter_map(|(address, target)| {
        let RelocationTarget::Symbol(index) = target.target() else {
            return None;
        };
        let symbol = symbols.symbol_by_index(index).ok()?;
        let name = symbol.name().ok().filter(|name| !name.is_empty())?;
        symbol.is_undefined().then(|| (address, name.into()))
    });
    Some(slots.collect())
}
