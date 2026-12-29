//! Finds a function, method or class of a file by its name.

use rusty_code_analysis::metrics::{
    language_of, measure_file, FileMetrics, FunctionKind, FunctionMetrics,
};

use super::line_range::LineRange;

/// The most names a model is told when the one it asked for is not there.
const MOST_NAMES: usize = 60;

/// Where the code with this name is. More than one place when several things have the name, such as a method of two
/// classes. `Err` says why there is none, in words for the model.
pub(super) fn lines_of(name: &str, path: &str, text: &str) -> Result<Vec<LineRange>, String> {
    let code = language_of(path).and_then(|language| {
        let measured = measure_file(&language, path, text.as_bytes());
        measured.ok()
    });
    let Some(code) = code else {
        return Err("Names are not known in this kind of file.".into());
    };
    let wanted = name.trim().trim_end_matches("()").replace("::", ".");
    let found = places(&code).filter(|(full_name, _)| {
        // `parse` also means `Parser.parse`.
        *full_name == wanted || full_name.ends_with(&format!(".{wanted}"))
    });
    let found: Vec<_> = found.map(|(_, lines)| lines).collect();
    if found.is_empty() {
        return Err(format!("Nothing here is called {name}. {}", names(&code)));
    }
    Ok(found)
}

/// Everything that has a name, and where it is.
fn places(code: &FileMetrics) -> impl Iterator<Item = (&str, LineRange)> {
    let classes = code.classes.iter();
    let classes = classes.map(|class| (class.name.as_str(), class.start_line, class.end_line));
    let functions = code.functions.iter();
    let functions = functions.map(|function| {
        let name = function.qualified_name.as_str();
        (name, function.start_line, function.end_line)
    });
    let line = |number: u32| usize::try_from(number).unwrap_or(usize::MAX);
    classes.chain(functions).map(move |(name, from, to)| {
        let (from, to) = (line(from), line(to));
        (name, LineRange { from, to })
    })
}

fn names(code: &FileMetrics) -> String {
    let classes = code.classes.iter().map(|class| class.name.as_str());
    // `const Button = () => …` counts, a callback inside of something does not.
    let is_inside = |one: &FunctionMetrics, other: &FunctionMetrics| {
        other.start_line < one.start_line && one.end_line <= other.end_line
    };
    let functions = code.functions.iter().filter(|one| {
        let holds = |other| is_inside(one, other);
        one.kind != FunctionKind::Closure || !code.functions.iter().any(holds)
    });
    let names: Vec<_> = classes
        .chain(functions.map(|function| function.qualified_name.as_str()))
        .collect();
    let more = match names.len().saturating_sub(MOST_NAMES) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    let first = &names[..names.len().min(MOST_NAMES)];
    format!("The file has: {}{more}.", first.join(", "))
}
