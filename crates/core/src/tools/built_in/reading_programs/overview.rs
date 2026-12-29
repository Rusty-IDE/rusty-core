//! The first look at a program.

use std::{ops::Range, sync::LazyLock};

use regex::bytes::Regex;

use super::{
    open_program::name_of,
    program::{Program, Section},
};

/// What shows in which language a program was written, or that it was packed.
const SIGNS: &[(&str, &[&str])] = &[
    (
        "written in Go",
        &["gopclntab", "go.buildinfo", "go_buildinfo", "Go buildinf:"],
    ),
    (
        "written in Rust",
        &[
            "rust_panic",
            "rust_begin_unwind",
            "rust_eh_personality",
            "/rustc/",
        ],
    ),
    ("written in Swift", &["__swift5", "libswiftCore"]),
    ("written in Objective-C", &["__objc_classlist"]),
    ("written in C++", &["libc++", "libstdc++", "MSVCP"]),
    ("written for .NET", &["mscoree.dll"]),
    (
        "packed with UPX, so the real code appears only when it runs",
        &["UPX0", "UPX1", "UPX!"],
    ),
];

/// What Go and Rust write into their programs. It stays when the names are removed.
static MARK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("Go buildinf:|/rustc/").unwrap_or_else(|error| unreachable!("{error}"))
});

/// What kind of program it is, and how much there is to look at.
pub(super) fn overview(program: &Program) -> String {
    let mut lines = vec![format!(
        "{} for {}",
        program.kind,
        name_of(program.architecture)
    )];
    if program.architectures.len() > 1 {
        let all = program.architectures.join(", ");
        lines.push(format!("The file holds one for each of: {all}"));
    }
    lines.extend(signs(program));
    if let Some(entry) = program.entry {
        lines.push(format!("Begins at {entry:#x}, {}", program.place(entry)));
    }
    let starts = program.functions.iter();
    let named = starts
        .filter(|start| program.names.contains_key(start))
        .count();
    let (functions, used) = (program.functions.len(), program.imports.len());
    lines.push(format!(
        "{functions} functions found, {named} of them with a name"
    ));
    lines.push(format!(
        "Uses {used} functions and data of other libraries:"
    ));
    lines.extend(
        program
            .libraries
            .iter()
            .map(|library| format!("- {library}")),
    );
    lines.push("Sections:".into());
    lines.extend(program.sections.iter().map(section));
    lines.join("\n")
}

fn section(section: &Section) -> String {
    let Range { start, end } = section.addresses;
    let is = if section.is_code { ", code" } else { "" };
    format!(
        "- {} at {start:#x}, {} bytes{is}",
        section.name,
        end - start
    )
}

fn signs(program: &Program) -> impl Iterator<Item = String> + '_ {
    let sections = program.sections.iter().map(|section| section.name.as_str());
    let names = program.names.values().map(|name| name.text.as_str());
    let libraries = program.libraries.iter().map(String::as_str);
    let mark = MARK.find(&program.data);
    let mark = mark.and_then(|mark| std::str::from_utf8(mark.as_bytes()).ok());
    let parts: Vec<_> = sections.chain(names).chain(libraries).chain(mark).collect();
    SIGNS.iter().filter_map(move |(what, signs)| {
        let is_there = |sign: &&str| parts.iter().any(|part| part.contains(sign));
        signs
            .iter()
            .any(is_there)
            .then(|| format!("Probably {what}"))
    })
}
