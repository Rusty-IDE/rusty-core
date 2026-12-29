//! The code of a program: one function, or all places that use something.

use std::collections::HashMap;

use tokio_util::sync::CancellationToken;

use super::{
    instructions::{instructions, Instruction},
    notes::note,
    program::{NameKind, Program},
};

/// The most instructions of one answer.
const MOST_LINES: usize = 100;

const NOT_USED: &str = "No instruction reaches it directly. It may be reached through a table, or its address is computed \
                        while the program runs. A debugger can show that.";

/// The code of a function, or from an address to the end of its function.
pub(super) fn code(program: &Program, wanted: &str) -> Result<String, String> {
    let start = address_of(program, wanted)?;
    if !program.is_code(start) {
        return Err(format!("There is no code at {start:#x}."));
    }
    let function = program.function_around(start);
    let end = function.map_or(u64::MAX, |function| function.end);
    let mut all = instructions(program, start)?.take_while(|instruction| instruction.address < end);
    let mut lines = vec![format!("{}:", program.place(start))];
    lines.extend(all.by_ref().take(MOST_LINES).map(|instruction| {
        let note = instruction
            .reaches
            .and_then(|address| note(program, address));
        line(&instruction, note.as_deref())
    }));
    if let Some(next) = all.next() {
        lines.push(format!(
            "[It goes on. Ask for {:#x} to see more.]",
            next.address
        ));
    }
    Ok(lines.join("\n"))
}

/// The address the model wrote, or that of the function it named.
fn address_of(program: &Program, wanted: &str) -> Result<u64, String> {
    if let Some(number) = wanted.strip_prefix("0x") {
        return u64::from_str_radix(number, 16).map_err(|_| format!("{wanted} is no address."));
    }
    let functions = program
        .names
        .iter()
        .filter(|(_, name)| name.kind == NameKind::Function);
    let fits: Vec<_> = functions
        .filter(|(_, name)| name.text.contains(wanted))
        .collect();
    let exact = fits
        .iter()
        .find(|(_, name)| name.text.trim_start_matches('_') == wanted.trim_start_matches('_'));
    match (exact, fits.as_slice()) {
        (Some((address, _)), _) | (None, [(address, _)]) => Ok(**address),
        (None, []) => Err(format!(
            "No function has a name with \"{wanted}\". Look at the names, or find the code with uses and ask for its address."
        )),
        (None, several) => {
            let names = several.iter().take(20).map(|(address, name)| format!("{address:#x} {}", name.text));
            let names: Vec<_> = names.collect();
            Err(format!("{} functions fit. Ask for one address:\n{}", several.len(), names.join("\n")))
        }
    }
}

/// The instructions that reach something with this text in its name or content, or this address.
pub(super) fn uses(
    program: &Program,
    wanted: &str,
    cancel: &CancellationToken,
) -> Result<String, String> {
    let address = wanted
        .strip_prefix("0x")
        .and_then(|number| u64::from_str_radix(number, 16).ok());
    let wanted = wanted.to_lowercase();
    // Many instructions reach the same place, and finding out what is there takes longer than decoding.
    let mut notes = HashMap::new();
    let mut lines = Vec::new();
    for section in program.own_code() {
        for instruction in instructions(program, section.addresses.start)? {
            if lines.len() == MOST_LINES || cancel.is_cancelled() {
                lines.push("[There may be more. Look for something more exact.]".into());
                return Ok(lines.join("\n"));
            }
            let Some(reaches) = instruction.reaches else {
                continue;
            };
            let note = notes
                .entry(reaches)
                .or_insert_with(|| note(program, reaches));
            let fits = address.map_or_else(
                || {
                    // A jump inside a function that is named like this is no use of it.
                    let note = note
                        .as_ref()
                        .filter(|_| !program.is_inside_function(reaches));
                    note.is_some_and(|note| note.to_lowercase().contains(&wanted))
                },
                |address| address == reaches,
            );
            if fits {
                let place = program.place(instruction.address);
                lines.push(format!(
                    "in {place}: {}",
                    line(&instruction, note.as_deref())
                ));
            }
        }
    }
    if lines.is_empty() {
        lines.push(NOT_USED.into());
    }
    Ok(lines.join("\n"))
}

fn line(instruction: &Instruction, note: Option<&str>) -> String {
    let note = note.map_or_else(String::new, |note| format!("  ; {note}"));
    format!("{:#x} {}{note}", instruction.address, instruction.text())
}
