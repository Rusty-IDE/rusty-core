//! The tool that decides.

use std::{
    collections::{BTreeSet, HashMap},
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::{
    models::hide_secrets,
    protocol::{
        Access, Answer, AnswerOption, AnsweredBy, AskUser, Decider, Decision, Fact, ModelRef,
        PossibleWay, Question, RunScope, Timeout, ToDecide, ToolName, ToolOutcome, ToolProblem,
        UsageMeter,
    },
    tools::{ToolAbout, TypedTool},
};

/// More ways than this nobody compares well.
const MOST_WAYS: usize = 6;

/// How often a run may ask the same before the user decides.
const MOST_TIMES: usize = 3;

/// The longest text that is sent, in letters. JEV reads 32,000 tokens at most.
const LONGEST: usize = 24_000;

/// How many ways the user can choose from.
const MOST_FOR_USER: usize = 4;

/// Asks a decider, and the user when it stays unsure.
pub struct Decide {
    pub decider: Arc<dyn Decider>,
    pub model: ModelRef,
    /// From how many percent on a decision counts as sure.
    pub sure: u8,
    /// `None` when nobody can answer.
    pub user: Option<Arc<dyn AskUser>>,
    pub used: Arc<UsageMeter>,
    /// How often each question was asked.
    pub asked: Mutex<HashMap<String, usize>>,
}

/// What has to be decided.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DecideArguments {
    /// What the user wants in the end, in a sentence.
    goal: String,
    /// The decision, as one question.
    question: String,
    /// Two to six ways to go on. Only one of them can be right.
    ways: Vec<Way>,
    /// What you found out about it, each with its source, such as a file and line or the output of a command.
    facts: Vec<String>,
    /// What every way has to respect.
    #[serde(default)]
    constraints: Vec<String>,
    /// What was tried already, and what came of it.
    #[serde(default)]
    tried: Vec<String>,
}

/// One way to go on.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Way {
    /// A short name.
    name: String,
    /// When it is the right one, as something that can be checked.
    right_when: String,
}

#[async_trait]
impl TypedTool for Decide {
    type Arguments = DecideArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("decide".into()),
            description: "Decides between several reasonable ways to go on, such as which approach to take, which cause to \
                          follow, or how to recover from a failure. Gather the facts first. Name the ways, when each is \
                          the right one, and the facts. It says which way to take, or that you need more facts. Not for \
                          reading, searching or anything that is decided already, and not for what only the user can know."
                .into(),
            access: vec![Access::Network],
            extra_access: vec![Access::AskUser],
            timeout: Timeout::None,
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: DecideArguments, scope: &RunScope) -> ToolOutcome {
        let what = match to_decide(arguments) {
            Ok(what) => what,
            Err(problem) => return failed(ToolProblem::BadArguments, problem.into()),
        };
        let decided = tokio::select! {
            decided = tokio::time::timeout(LONGEST_WAIT, self.decider.decide(&what, &self.model)) => decided,
            () = scope.cancel.cancelled() => return ToolOutcome::Stopped { facts: Vec::new() },
        };
        let decision = match decided {
            Ok(Ok(decision)) => decision,
            Ok(Err(problem)) => return undecided(&problem.0),
            Err(_) => return undecided("it took too long"),
        };
        self.used.add(&decision.usage);
        let ranked = ranked(&what, &decision);
        if !decision.needs_facts && decision.certainty >= self.sure {
            return done(taken(ranked[0], decision.certainty));
        }
        if self.times_asked(&what) < MOST_TIMES {
            return done(needs_facts(&ranked, &decision));
        }
        self.ask_user(&what.question, &ranked, scope).await
    }
}

/// How long the decider may take. It usually takes half a second.
const LONGEST_WAIT: Duration = Duration::from_secs(60);

impl Decide {
    /// Counts this time.
    fn times_asked(&self, what: &ToDecide) -> usize {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        let times = asked.entry(what.question.to_lowercase()).or_default();
        *times += 1;
        *times
    }

    /// The likely ways first. Without a user, the most likely one is taken.
    async fn ask_user(
        &self,
        question: &str,
        ranked: &[Likely<'_>],
        scope: &RunScope,
    ) -> ToolOutcome {
        let option = |(way, _): &Likely<'_>| AnswerOption {
            label: way.name.clone(),
            explanation: Some(way.right_when.clone()),
        };
        let others = ranked[1..].iter().take(MOST_FOR_USER - 1);
        let asked = Question {
            text: question.into(),
            recommended: option(&ranked[0]),
            others: others.map(option).collect(),
        };
        let answer = match &self.user {
            Some(user) => user.ask(asked, scope).await,
            None => None,
        };
        match answer {
            Some(Answer {
                text,
                by: AnsweredBy::User,
            }) => ToolOutcome::Done {
                text: format!("The facts did not decide it, so the user did: {text}\nGo on with that."),
                facts: vec![Fact::UserAnswered {
                    question: question.into(),
                    answer: text,
                }],
            },
            None if scope.cancel.is_cancelled() => ToolOutcome::Stopped { facts: Vec::new() },
            Some(_) | None => done(format!(
                "It stays unsure. Take the most likely way: {}. Say at the end that this choice was not sure.",
                ranked[0].0.name
            )),
        }
    }
}

/// A way, and how likely it is the right one, in percent.
type Likely<'a> = (&'a PossibleWay, u8);

/// The most likely one first. There is always one.
fn ranked<'a>(what: &'a ToDecide, decision: &Decision) -> Vec<Likely<'a>> {
    let likely = decision.likely.iter().copied().chain(std::iter::repeat(0));
    let mut ranked: Vec<_> = what.ways.iter().zip(likely).collect();
    ranked.sort_by_key(|(_, likely)| std::cmp::Reverse(*likely));
    ranked
}

fn taken((way, _): Likely<'_>, certainty: u8) -> String {
    format!(
        "Take this way: {} ({certainty}% sure). It is right when: {}\nGo on with it now. Look at the decision again only when \
         something new speaks against it.",
        way.name, way.right_when
    )
}

fn needs_facts(ranked: &[Likely<'_>], decision: &Decision) -> String {
    let mut text = format!("Not decided yet ({}% sure).", decision.certainty);
    if decision.needs_facts {
        text += " The facts are not enough for any of the ways.";
    }
    let [(first, a), (second, b), ..] = ranked else {
        return text;
    };
    text += &format!(
        " Most likely are {} ({a}%) and {} ({b}%).\nFind out what tells these two apart. Then ask again with the same \
         question and ways, and with the new facts.",
        first.name, second.name
    );
    text
}

/// What the decider reads, or what is wrong with the arguments.
fn to_decide(arguments: DecideArguments) -> Result<ToDecide, &'static str> {
    let ways = arguments.ways.into_iter().map(|way| PossibleWay {
        name: way.name.trim().into(),
        right_when: without_secrets(way.right_when.trim()),
    });
    let ways: Vec<_> = ways.collect();
    let names: BTreeSet<_> = ways.iter().map(|way| way.name.to_lowercase()).collect();
    if ways.len() < 2 || ways.len() > MOST_WAYS {
        return Err("Name two to six ways. When there is only one, take it without asking.");
    }
    if names.len() < ways.len() {
        return Err("Two of the ways have the same name.");
    }
    let is_empty = |way: &PossibleWay| way.name.is_empty() || way.right_when.is_empty();
    if arguments.question.trim().is_empty() || ways.iter().any(is_empty) {
        return Err("The question, and the name and right_when of every way, need a text.");
    }
    if arguments.facts.iter().all(|fact| fact.trim().is_empty()) {
        return Err("Name at least one fact. Look into the project first, and then decide.");
    }
    let lists = [
        ("Facts", arguments.facts),
        ("Every way has to respect", arguments.constraints),
        ("Already tried", arguments.tried),
    ];
    let mut known = format!("What the user wants: {}", arguments.goal.trim());
    for (title, list) in lists.iter().filter(|(_, list)| !list.is_empty()) {
        known += &format!("\n\n{title}:\n- {}", list.join("\n- "));
    }
    let known: String = without_secrets(&known).chars().take(LONGEST).collect();
    Ok(ToDecide {
        question: without_secrets(arguments.question.trim()),
        known,
        ways,
    })
}

fn without_secrets(text: &str) -> String {
    hide_secrets(text).unwrap_or_else(|| text.into())
}

fn done(text: String) -> ToolOutcome {
    ToolOutcome::Done {
        text,
        facts: Vec::new(),
    }
}

fn undecided(why: &str) -> ToolOutcome {
    failed(
        ToolProblem::WorkFailed,
        format!("Nobody could decide: {why}. Take the way that the facts support best, and say which one and why."),
    )
}

fn failed(problem: ToolProblem, text: String) -> ToolOutcome {
    ToolOutcome::Failed {
        problem,
        text,
        facts: Vec::new(),
    }
}
