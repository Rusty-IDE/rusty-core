//! Chooses what is left out of the output of a command.

use super::{
    any_output::{long_lines_cut, repeats_counted, start_and_end, the_end},
    cargo, git_diff, maven, test_runs,
};
use crate::protocol::Command;

/// Output up to this many bytes is shown as it is. Shortening it would save little.
const SHORT: usize = 1_500;

/// The output with only what matters. Never longer than before.
pub(in crate::tools::built_in) fn shorten(command: &Command, output: &str) -> String {
    if output.len() <= SHORT {
        return output.into();
    }
    let by_rule = by_rule(command, output);
    // A rule that leaves nothing over has misread the output.
    let kept = if by_rule.trim().is_empty() {
        output
    } else {
        &by_rule
    };
    let short = the_end(&start_and_end(&long_lines_cut(&repeats_counted(kept))));
    if short.len() < output.len() {
        short
    } else {
        output.into()
    }
}

/// What the rule for this program leaves over.
fn by_rule(command: &Command, output: &str) -> String {
    let words = words(command);
    let told = words.get(1).copied().unwrap_or_default();
    match words.first().copied().unwrap_or_default() {
        "cargo" if ["nextest", "t", "test"].contains(&told) => {
            test_runs::shorten(&cargo::shorten(output))
        }
        "cargo" => cargo::shorten(output),
        "mvn" | "mvnw" => maven::shorten(output),
        "git" => git_diff::shorten(output),
        "jest" | "pytest" | "vitest" => test_runs::shorten(output),
        "bun" | "npm" | "pnpm" | "yarn" if runs_tests(&words) => test_runs::shorten(output),
        _ => output.into(),
    }
}

/// The program that prints, and its arguments. `env A=1 npx vitest run` is `vitest run`.
fn words(command: &Command) -> Vec<&str> {
    let mut words: Vec<_> = std::iter::once(&command.program)
        .chain(&command.arguments)
        .map(String::as_str)
        .collect();
    loop {
        let program = words.first().copied().unwrap_or_default();
        let program = program.rsplit(['/', '\\']).next().unwrap_or_default();
        let in_front = match program {
            "env" => count_while(&words[1..], |word| {
                word.starts_with('-') || word.contains('=')
            }),
            "bunx" | "npx" => count_while(&words[1..], |word| word.starts_with('-')),
            "python" | "python3" if words.get(1) == Some(&"-m") => 1,
            _ => {
                if let Some(first) = words.first_mut() {
                    *first = program;
                }
                return words;
            }
        };
        words.drain(..=in_front);
    }
}

fn count_while(words: &[&str], fits: impl Fn(&str) -> bool) -> usize {
    words.iter().take_while(|word| fits(word)).count()
}

/// Whether a package manager was told to run the tests: `npm test` or `npm run test:unit`.
fn runs_tests(words: &[&str]) -> bool {
    let script = words.iter().skip(1).find(|word| **word != "run");
    script.is_some_and(|script| *script == "test" || script.starts_with("test:"))
}
