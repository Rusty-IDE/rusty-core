//! What is in the file of a workflow.
//!
//! ```markdown
//! # Release a new version
//! What counts for all steps.
//!
//! ## Publish
//! What to do.
//! - done when: `gh release view {tag}` in rusty-ide
//! - ask me
//! ```

use super::values::names_in;
use crate::protocol::{Proof, Workflow, WorkflowName, WorkflowStep, WorkspacePath};

/// The longest file, in characters. The model reads all of it in the end.
const LONGEST: usize = 40_000;

const DONE_WHEN: &str = "done when";
const ASK_ME: &str = "ask me";

/// Words that mean something only to a shell.
const FOR_A_SHELL: [&str; 7] = ["&&", "||", "|", ";", ">", ">>", "<"];

/// Reads a workflow, or says everything that is wrong with it. One mistake is enough, because the user must be able to rely
/// on every line that is a rule.
pub(crate) fn read_workflow(name: WorkflowName, text: &str) -> Result<Workflow, Vec<String>> {
    if text.chars().count() > LONGEST {
        return Err(vec![format!("it is longer than {LONGEST} characters")]);
    }
    let mut draft = Draft::new(name);
    let mut in_code = false;
    for (line, number) in text.trim_start_matches('\u{feff}').lines().zip(1..) {
        let is_fence = line.trim_start().starts_with("```");
        in_code ^= is_fence;
        if in_code || is_fence {
            draft.add_text(line);
        } else if let Err(problem) = draft.add(line) {
            draft.problems.push(format!("line {number}: {problem}"));
        }
    }
    draft.finish()
}

struct Draft {
    workflow: Workflow,
    problems: Vec<String>,
}

impl Draft {
    fn new(name: WorkflowName) -> Self {
        let workflow = Workflow {
            name,
            title: String::new(),
            about: String::new(),
            steps: Vec::new(),
        };
        Self {
            workflow,
            problems: Vec::new(),
        }
    }

    fn add(&mut self, line: &str) -> Result<(), String> {
        if let Some(title) = line.strip_prefix("# ") {
            return self.set_title(title.trim());
        }
        if let Some(title) = line.strip_prefix("## ") {
            self.workflow.steps.push(WorkflowStep {
                title: title.trim().into(),
                text: String::new(),
                proofs: Vec::new(),
                asks_user: false,
            });
            return Ok(());
        }
        let Some(rule) = rule_in(line) else {
            self.add_text(line);
            return Ok(());
        };
        let step = self.workflow.steps.last_mut();
        let step = step.ok_or("it stands before the first step, which begins with \"## \"")?;
        match rule {
            Rule::DoneWhen(proof) => step.proofs.push(read_proof(proof)?),
            Rule::AskMe => step.asks_user = true,
        }
        Ok(())
    }

    fn set_title(&mut self, title: &str) -> Result<(), String> {
        if !self.workflow.title.is_empty() {
            return Err("this is a second title. A step begins with \"## \"".into());
        }
        self.workflow.title = title.into();
        Ok(())
    }

    fn add_text(&mut self, line: &str) {
        let Workflow { about, steps, .. } = &mut self.workflow;
        let text = steps.last_mut().map_or(about, |step| &mut step.text);
        text.push_str(line);
        text.push('\n');
    }

    fn finish(mut self) -> Result<Workflow, Vec<String>> {
        let Workflow {
            title,
            about,
            steps,
            ..
        } = &mut self.workflow;
        if title.is_empty() {
            self.problems
                .push("it has no title, such as \"# Release\"".into());
        }
        if steps.is_empty() {
            self.problems
                .push("it has no steps, such as \"## Build\"".into());
        }
        for text in steps.iter_mut().map(|step| &mut step.text).chain([about]) {
            *text = text.trim().into();
        }
        if self.problems.is_empty() {
            Ok(self.workflow)
        } else {
            Err(self.problems)
        }
    }
}

/// A line the core enforces.
enum Rule<'a> {
    DoneWhen(&'a str),
    AskMe,
}

/// Every line of a list that begins with `done when` is meant as a rule. `ask me` is one only when nothing follows, because
/// "ask me if a file looks unfinished" is for the agent.
fn rule_in(line: &str) -> Option<Rule<'_>> {
    let item = line.trim().strip_prefix(['-', '*'])?.trim_start();
    let begins = item.get(..DONE_WHEN.len());
    if begins.is_some_and(|begins| begins.eq_ignore_ascii_case(DONE_WHEN)) {
        return Some(Rule::DoneWhen(&item[DONE_WHEN.len()..]));
    }
    let alone = item.trim_end_matches(['.', ' ']);
    alone.eq_ignore_ascii_case(ASK_ME).then_some(Rule::AskMe)
}

/// Reads what follows `done when`, such as ``: `npm test` in rusty-ide``.
fn read_proof(text: &str) -> Result<Proof, String> {
    const FORM: &str = "write it like this: - done when: `npm test` in some/folder";
    let text = text.trim_start_matches(':').trim();
    let parts = text.strip_prefix('`').and_then(|text| text.split_once('`'));
    let (command, folder) = parts.ok_or(FORM)?;
    let folder = match folder.trim() {
        "" => WorkspacePath::default(),
        place => {
            let folder = place.strip_prefix("in ").ok_or(FORM)?;
            let folder = folder.trim().trim_matches('`');
            WorkspacePath::new(folder).map_err(|problem| problem.to_string())?
        }
    };
    let words = shlex::split(command).ok_or("a quote in the command is not closed")?;
    if let Some(word) = words
        .iter()
        .find(|word| FOR_A_SHELL.contains(&word.as_str()))
    {
        return Err(format!(
            "\"{word}\" does not work, because no shell runs the command. Write one line for each command, or put them \
             into a script"
        ));
    }
    let mut words = words.into_iter();
    let program = words.next().ok_or("the command is empty")?;
    if names_in(&program).next().is_some() {
        return Err("the program itself cannot be a value".into());
    }
    Ok(Proof {
        program,
        arguments: words.collect(),
        folder,
    })
}
