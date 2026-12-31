//! The tool that reads the full output of a command, or a full web page, whose answer was shortened.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use regex::RegexBuilder;
use schemars::JsonSchema;
use serde::Deserialize;

use super::{kept_outputs::KeptOutput, shortening::line_cut, KeptOutputs};
use crate::{
    protocol::{Access, Model, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem},
    tools::{
        built_in::reading::{fit, LineRange},
        quote_parts, ToolAbout, TypedTool,
    },
};

/// The most lines of one answer.
const MOST_LINES: usize = 400;

/// The longest answer, in bytes.
const LONGEST_ANSWER: usize = 32_000;

/// Reads kept outputs.
pub struct ReadOutput {
    outputs: Arc<KeptOutputs>,
    /// Finds what an output says about a request.
    small_model: Option<Arc<dyn Model>>,
}

/// What to read.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OutputArguments {
    /// The number in the note under the shortened output.
    output: u32,
    /// What you want to know, as a precise question. You then get the parts about that. Leave out the other two with it.
    request: Option<String>,
    /// Only the lines that match this regular expression, in any case.
    find: Option<String>,
    /// Only these lines. Leave out all three to read from the start.
    lines: Option<LineRange>,
}

impl ReadOutput {
    /// Reads these outputs. The small model chooses the parts for a request.
    pub fn new(outputs: Arc<KeptOutputs>, small_model: Option<Arc<dyn Model>>) -> Self {
        Self {
            outputs,
            small_model,
        }
    }
}

#[async_trait]
impl TypedTool for ReadOutput {
    type Arguments = OutputArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("read_output".into()),
            description: "Reads the full output of a command or the full text of a web page whose answer was shortened, with line numbers. Use it when \
                          something you need was left out, instead of running the command again."
                .into(),
            access: vec![Access::ReadFiles],
            extra_access: Vec::new(),
            timeout: Timeout::After(Duration::from_secs(60)),
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: OutputArguments, scope: &RunScope) -> ToolOutcome {
        let number = arguments.output;
        let Some(output) = self.outputs.get(scope.conversation, number) else {
            return bad_arguments(format!(
                "There is no output {number}. Outputs are kept until the app closes. Run the command or read the page again if that does no harm."
            ));
        };
        if let Some(request) = &arguments.request {
            let (model, origin) = (self.small_model.as_ref(), &output.origin);
            let parts = quote_parts(model, origin, request, &output.text, scope).await;
            return ToolOutcome::Done {
                text: format!("From the output of {origin}, about \"{request}\":\n{parts}"),
                facts: Vec::new(),
            };
        }
        match wanted_lines(&output.text, &arguments) {
            Ok(lines) => ToolOutcome::Done {
                text: show(&output, &lines),
                facts: Vec::new(),
            },
            Err(problem) => bad_arguments(problem),
        }
    }
}

/// The lines that were asked for, with their numbers.
fn wanted_lines<'a>(
    text: &'a str,
    arguments: &OutputArguments,
) -> Result<Vec<(usize, &'a str)>, String> {
    let find = arguments.find.as_deref().unwrap_or_default();
    let find = RegexBuilder::new(find).case_insensitive(true).build();
    let find = find.map_err(|error| format!("find is not a regular expression: {error}"))?;
    let total = text.lines().count();
    let all = LineRange { from: 1, to: total };
    let between = fit(vec![arguments.lines.unwrap_or(all)], total, total).shown;
    let is_between = |number| between.iter().any(|range| range.contains(number));
    let lines = (1..).zip(text.lines());
    Ok(lines
        .filter(|(number, line)| is_between(*number) && find.is_match(line))
        .collect())
}

/// As many of the lines as fit, under a title that says which output this is.
fn show(output: &KeptOutput, lines: &[(usize, &str)]) -> String {
    let total = output.text.lines().count();
    let mut shown = vec![format!(
        "{} has {total} lines, and {} of them are asked for:",
        output.origin,
        lines.len()
    )];
    let mut room = LONGEST_ANSWER;
    for (place, (number, line)) in lines.iter().enumerate() {
        let line = format!("{number}: {}", line_cut(line));
        if place == MOST_LINES || line.len() > room {
            shown.push(format!(
                "[{} more. Go on from line {number}, or use find.]",
                lines.len() - place
            ));
            break;
        }
        room -= line.len();
        shown.push(line);
    }
    shown.join("\n")
}

fn bad_arguments(text: String) -> ToolOutcome {
    ToolOutcome::Failed {
        problem: ToolProblem::BadArguments,
        text,
        facts: Vec::new(),
    }
}
