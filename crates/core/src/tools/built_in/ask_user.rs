//! The tool that asks the user.

use std::{collections::BTreeSet, sync::Arc};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::{
    protocol::{
        Access, Answer, AnswerOption, AnsweredBy, AskUser, Fact, Question, RunScope, Timeout,
        ToolName, ToolOutcome, ToolProblem,
    },
    tools::{ToolAbout, TypedTool},
};

/// More answers than this nobody compares.
const MOST_OTHERS: usize = 3;

/// Asks one question and waits as long as it takes. An answer never allows anything: approvals go another way.
pub struct AskUserTool(pub Arc<dyn AskUser>);

/// One question with worked out answers.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AskArguments {
    /// One question, with what the user has to know to answer it.
    question: String,
    /// The answer you would pick. In Auto mode it is taken.
    recommended: Offered,
    /// One to three others.
    others: Vec<Offered>,
}

/// An answer you can act on as it is written, with its values. Never "the user tells me the limits".
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Offered {
    /// The whole answer in a few words, such as "Only admins can see them".
    answer: String,
    /// What follows from it, or why you recommend it.
    why: String,
}

#[async_trait]
impl TypedTool for AskUserTool {
    type Arguments = AskArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("ask_user".into()),
            description: "Asks the user one question, waits, and returns the answer. Use it for a decision that changes what \
                          you build and that the project does not answer. Look first, and work the answers out yourself: \
                          read the code, find the values, and offer complete answers. The user can also write another one. \
                          Never use it to get permission for a command or a change, because you are asked for that anyway, \
                          and never for passwords or keys."
                .into(),
            access: vec![Access::AskUser],
            extra_access: Vec::new(),
            timeout: Timeout::None,
            old_names: vec![ToolName("ask_user_question".into())],
        }
    }

    async fn run(&self, arguments: AskArguments, scope: &RunScope) -> ToolOutcome {
        let question = match question(arguments) {
            Ok(question) => question,
            Err(problem) => return failed(ToolProblem::BadArguments, problem),
        };
        let asked = question.text.clone();
        match self.0.ask(question, scope).await {
            Some(answer) => answered(asked, answer),
            None if scope.cancel.is_cancelled() => ToolOutcome::Stopped { facts: Vec::new() },
            None => {
                let text = "Nobody answered. Decide yourself when a wrong choice is easy to undo, and say what you assumed. \
                            Otherwise do what does not depend on it, and end your turn with the question.";
                failed(ToolProblem::WorkFailed, text)
            }
        }
    }
}

/// The question, or what is wrong with it.
fn question(arguments: AskArguments) -> Result<Question, &'static str> {
    let AskArguments {
        question,
        recommended,
        others,
    } = arguments;
    let answers = || others.iter().chain([&recommended]);
    let different: BTreeSet<_> = answers().map(|option| option.answer.trim()).collect();
    if question.trim().is_empty() || different.contains("") {
        return Err("The question and every answer need a text.");
    }
    if others.is_empty() || others.len() > MOST_OTHERS {
        return Err("Offer one to three others. When there is only one sensible answer, do not ask, act on it.");
    }
    if different.len() <= others.len() {
        return Err("Two of the answers are the same.");
    }
    Ok(Question {
        text: question.trim().into(),
        recommended: recommended.into(),
        others: others.into_iter().map(AnswerOption::from).collect(),
    })
}

impl From<Offered> for AnswerOption {
    fn from(Offered { answer, why }: Offered) -> Self {
        let why = why.trim();
        Self {
            label: answer.trim().into(),
            explanation: (!why.is_empty()).then(|| why.into()),
        }
    }
}

fn answered(question: String, Answer { text, by }: Answer) -> ToolOutcome {
    match by {
        AnsweredBy::User => ToolOutcome::Done {
            text: format!("The user answered: {text}"),
            facts: vec![Fact::UserAnswered {
                question,
                answer: text,
            }],
        },
        AnsweredBy::AutoMode => ToolOutcome::Done {
            text: format!(
                "Auto mode is on, so the user has not seen the question. What you recommend was taken: {text}\n\
                 It allows nothing beyond the task. Name this choice in your last answer."
            ),
            facts: Vec::new(),
        },
    }
}

fn failed(problem: ToolProblem, text: &str) -> ToolOutcome {
    ToolOutcome::Failed {
        problem,
        text: text.into(),
        facts: Vec::new(),
    }
}
