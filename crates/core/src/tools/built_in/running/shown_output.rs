//! What the model reads of the output of a command.

use super::{
    shortening::{as_on_screen, shorten},
    KeptOutputs,
};
use crate::{
    protocol::{Command, RunScope},
    tools::CommandResult,
};

/// The output, shortened when it is long. Then the full one is kept.
pub(in super::super) fn shown_output(
    command: &Command,
    result: &CommandResult,
    outputs: &KeptOutputs,
    scope: &RunScope,
) -> String {
    let mut shown = shown_text(command, &result.output, outputs, scope);
    if shown.is_empty() {
        return "It printed nothing.".into();
    }
    if result.cut > 0 {
        shown += &format!(
            "\n[the first {} bytes it printed were not kept]",
            result.cut
        );
    }
    shown
}

/// The same for a part of what a command printed. Empty when there is nothing to see.
pub(in super::super) fn shown_text(
    command: &Command,
    printed: &str,
    outputs: &KeptOutputs,
    scope: &RunScope,
) -> String {
    let full = as_on_screen(printed);
    let short = shorten(command, &full);
    let mut shown = short.trim_end().to_owned();
    if short.len() < full.len() {
        let number = outputs.keep(scope.conversation, command.in_one_line(), &full);
        shown += &format!(
            "\n[shortened from {} to {} characters; read_output {number} has all of it]",
            full.chars().count(),
            short.chars().count()
        );
    }
    shown
}
