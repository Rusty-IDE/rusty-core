//! Turns a file into a [`Program`].

use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

use object::{
    macho,
    read::macho::{FatArch, MachOFatFile32, MachOFatFile64},
    Architecture, BinaryFormat, ExportTarget, File, FileKind, Object, ObjectKind, ObjectSection,
    ObjectSegment, ObjectSymbol, SectionKind, SymbolKind,
};

use super::{
    import_slots::{function_starts, import_slots},
    instructions::{instructions, Instruction},
    program::{Name, NameKind, Program, Section},
};

/// Reads a program. `wanted` is the architecture to take when the file holds several; it is the one of this computer when
/// the model does not say.
pub(super) fn open_program(mut data: Vec<u8>, wanted: Option<&str>) -> Result<Program, String> {
    let (part, architectures) = choose(&data, wanted)?;
    data.truncate(part.end);
    data.drain(..part.start);
    let file = File::parse(&*data).map_err(unreadable)?;
    if file.kind() == ObjectKind::Relocatable {
        return Err("It is a part that was not linked yet, so nothing in it has its address. Read the finished program or \
                    library instead."
            .into());
    }
    // What is never loaded, such as notes for a debugger, has no address.
    let loaded = file.sections().filter(|section| section.address() != 0);
    let sections: Vec<_> = loaded.map(|section| part_of(&section)).collect();
    let known = function_starts(&file, base(&file));
    let libraries = file.import_libraries().into_iter().flatten().flatten();
    let libraries = libraries.map(|library| String::from_utf8_lossy(library.name()).into_owned());
    let mut program = Program {
        kind: kind(&file),
        architecture: file.architecture(),
        architectures,
        entry: entry(&file).filter(|address| in_code(&sections, *address)),
        base: base(&file),
        libraries: libraries.collect(),
        names: names(&file, &sections),
        imports: imports(&file),
        sections,
        functions: Vec::new(),
        data: Vec::new(),
    };
    program.data = data;
    program.functions = functions(&program, known);
    Ok(program)
}

/// Where functions begin. Linux and Windows programs do not say it, so there every place that is called counts.
fn functions(program: &Program, known: Vec<u64>) -> Vec<u64> {
    let mut called = Vec::new();
    if known.is_empty() {
        for section in program.own_code() {
            let code = instructions(program, section.addresses.start)
                .into_iter()
                .flatten();
            called.extend(
                code.filter(Instruction::is_call)
                    .filter_map(|call| call.reaches),
            );
        }
    }
    let named = program
        .names
        .iter()
        .filter(|(_, name)| name.kind == NameKind::Function);
    let named = named.map(|(address, _)| *address);
    let all = known
        .into_iter()
        .chain(called)
        .chain(named)
        .chain(program.entry);
    let is_own = |address: &u64| {
        program
            .section_at(*address)
            .is_some_and(Section::is_own_code)
    };
    let all: BTreeSet<_> = all.filter(is_own).collect();
    all.into_iter().collect()
}

/// Where the program is in the file, and all architectures there are.
fn choose(data: &[u8], wanted: Option<&str>) -> Result<(Range<usize>, Vec<String>), String> {
    let kind = FileKind::parse(data).map_err(|_| no_program())?;
    if kind == FileKind::MachOFat32 {
        let file = MachOFatFile32::parse(data).map_err(unreadable)?;
        return choose_from(file.arches(), wanted);
    }
    if kind == FileKind::MachOFat64 {
        let file = MachOFatFile64::parse(data).map_err(unreadable)?;
        return choose_from(file.arches(), wanted);
    }
    let file = File::parse(data).map_err(|_| no_program())?;
    if system(&file).is_none() {
        return Err(no_program());
    }
    Ok((0..data.len(), vec![name_of(file.architecture())]))
}

fn choose_from(
    programs: &[impl FatArch],
    wanted: Option<&str>,
) -> Result<(Range<usize>, Vec<String>), String> {
    let names: Vec<_> = programs.iter().map(name_in_mac_file).collect();
    let usual = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    let wanted_name = wanted.unwrap_or(usual);
    let exact = names.iter().position(|name| name == wanted_name);
    // Programs of Apple often hold arm64e instead of arm64.
    let found = exact.or_else(|| names.iter().position(|name| name.starts_with(wanted_name)));
    let found = match (found, wanted) {
        (Some(found), _) => found,
        (None, None) => 0,
        (None, Some(wanted)) => {
            return Err(format!(
                "There is no {wanted} in it, only {}.",
                names.join(" and ")
            ))
        }
    };
    let (start, size) = programs.get(found).ok_or_else(no_program)?.file_range();
    let place = |number: u64| usize::try_from(number).map_err(|_| no_program());
    Ok((place(start)?..place(start.saturating_add(size))?, names))
}

fn name_in_mac_file(program: &impl FatArch) -> String {
    let name = name_of(program.architecture());
    let is_plain = matches!(
        program.cpusubtype().id(),
        macho::CPU_SUBTYPE_ARM64_ALL | macho::CPU_SUBTYPE_ARM64_V8
    );
    let is_arm64e = name == "arm64" && !is_plain;
    if is_arm64e {
        "arm64e".into()
    } else {
        name
    }
}

/// The usual name.
pub(super) fn name_of(architecture: Architecture) -> String {
    if architecture == Architecture::Aarch64 {
        return "arm64".into();
    }
    format!("{architecture:?}").to_lowercase()
}

fn system(file: &File) -> Option<&'static str> {
    let systems = [
        (BinaryFormat::MachO, "Mac"),
        (BinaryFormat::Elf, "Linux"),
        (BinaryFormat::Pe, "Windows"),
    ];
    let mut systems = systems.iter();
    systems
        .find(|(format, _)| *format == file.format())
        .map(|(_, name)| *name)
}

fn kind(file: &File) -> String {
    let is_library = file.kind() == ObjectKind::Dynamic;
    let what = if is_library { "library" } else { "executable" };
    format!("{} {what}", system(file).unwrap_or_default())
}

fn part_of<'data>(section: &impl ObjectSection<'data>) -> Section {
    let (start, size) = section.file_range().unwrap_or_default();
    let place = |number: u64| usize::try_from(number).unwrap_or(usize::MAX);
    Section {
        name: section.name().unwrap_or("?").into(),
        addresses: section.address()..section.address().saturating_add(section.size()),
        bytes: place(start)..place(start.saturating_add(size)),
        is_code: section.kind() == SectionKind::Text,
    }
}

fn in_code(sections: &[Section], address: u64) -> bool {
    let mut code = sections.iter().filter(|section| section.is_code);
    code.any(|section| section.addresses.contains(&address))
}

/// Where a Mac program is loaded, or a Windows one. On Linux addresses are complete already.
fn base(file: &File) -> u64 {
    let mut segments = file.segments();
    let code = segments.find(|segment| segment.name().ok().flatten() == Some("__TEXT"));
    code.map_or_else(|| file.relative_address_base(), |code| code.address())
}

fn entry(file: &File) -> Option<u64> {
    let entry = Some(file.entry()).filter(|entry| *entry != 0)?;
    // A Mac counts it from the start of the program.
    let is_mac = file.format() == BinaryFormat::MachO;
    Some(if is_mac { base(file) + entry } else { entry })
}

/// Names by address: those the program kept, what it offers to others, and where it looks up what it uses.
fn names(file: &File, sections: &[Section]) -> BTreeMap<u64, Name> {
    let mut names = BTreeMap::new();
    for symbol in file.symbols().chain(file.dynamic_symbols()) {
        // Marks of the compiler begin with a dollar sign or a dot.
        let text = symbol.name().unwrap_or_default();
        let is_mark =
            text.is_empty() || text.starts_with(['$', '.']) || text == "__mh_execute_header";
        let is_name = matches!(
            symbol.kind(),
            SymbolKind::Text | SymbolKind::Data | SymbolKind::Unknown
        );
        if symbol.is_definition() && is_name && !is_mark {
            names.insert(symbol.address(), named(text, symbol.address(), sections));
        }
    }
    for export in file.exports().into_iter().flatten().flatten() {
        if let (ExportTarget::Address { address }, Some(text)) =
            (export.target(), export.name().into_name())
        {
            let text = String::from_utf8_lossy(text);
            names
                .entry(address)
                .or_insert_with(|| named(&text, address, sections));
        }
    }
    for (address, text) in import_slots(file) {
        let kind = NameKind::Imported;
        names.insert(address, Name { text, kind });
    }
    names
}

fn named(text: &str, address: u64, sections: &[Section]) -> Name {
    let is_code = in_code(sections, address);
    Name {
        text: text.into(),
        kind: if is_code {
            NameKind::Function
        } else {
            NameKind::Data
        },
    }
}

fn imports(file: &File) -> BTreeMap<String, String> {
    let text = |bytes| String::from_utf8_lossy(bytes).into_owned();
    let imports = file.imports().into_iter().flatten().flatten();
    let named = imports
        .filter_map(|import| Some((text(import.name().into_name()?), text(import.library()))));
    named.collect()
}

fn no_program() -> String {
    "It is no program or library of a Mac, Linux or Windows. For Java classes, run javap -c -p with run_command.".into()
}

fn unreadable(error: object::Error) -> String {
    format!("It is damaged or of an unknown form: {error}.")
}
