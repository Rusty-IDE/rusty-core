//! `decide`, with prepared decisions.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde_json::{json, Value};

use super::decide_tool::Decide;
use crate::{
    protocol::{
        Answer, AnsweredBy, AskUser, CallId, Cost, CredentialName, Decider, Decision,
        IntegrationName, ModelName, ModelRef, NotDecided, Question, RunScope, ToDecide, Tool,
        ToolCall, ToolName, ToolOutcome, Usage, UsageMeter,
    },
    test_support::run_scope,
    tools::Typed,
};

/// Always says the same, and keeps what it was asked.
struct Says(Result<Decision, NotDecided>, Mutex<Vec<ToDecide>>);

#[async_trait]
impl Decider for Says {
    async fn decide(&self, what: &ToDecide, _: &ModelRef) -> Result<Decision, NotDecided> {
        let mut asked = self.1.lock().expect("no test panics here");
        asked.push(what.clone());
        self.0.clone()
    }
}

struct Picks(&'static str, AnsweredBy);

#[async_trait]
impl AskUser for Picks {
    fn can_answer(&self) -> bool {
        true
    }

    async fn ask(&self, question: Question, _: &RunScope) -> Option<Answer> {
        assert_eq!(question.recommended.label, "code", "the likely one first");
        Some(Answer {
            text: self.0.into(),
            by: self.1,
        })
    }
}

fn decision(certainty: u8) -> Decision {
    Decision {
        likely: vec![20, 70],
        needs_facts: false,
        certainty,
        usage: Usage {
            cost: Some(Cost(7)),
            ..Usage::default()
        },
    }
}

fn tool(says: &Arc<Says>, user: Option<Picks>) -> Typed<Decide> {
    Typed::new(Decide {
        decider: says.clone(),
        model: ModelRef {
            integration: IntegrationName("openrouter".into()),
            model: ModelName("jev".into()),
            credential: CredentialName("key".into()),
            effort: None,
        },
        sure: 60,
        user: user.map(|user| -> Arc<dyn AskUser> { Arc::new(user) }),
        used: Arc::new(UsageMeter::default()),
        asked: Mutex::default(),
    })
}

fn arguments() -> Value {
    json!({
        "goal": "The login works again.",
        "question": "What is wrong?",
        "ways": [
            { "name": "test", "right_when": "The test expects the old form." },
            { "name": "code", "right_when": "The code broke." },
        ],
        "facts": ["login.rs:3 returns None"],
        "tried": ["Running it again"],
    })
}

async fn call(tool: &Typed<Decide>, arguments: Value) -> (bool, String) {
    let call = ToolCall {
        call: CallId("call-1".into()),
        tool: ToolName("decide".into()),
        arguments,
    };
    match tool.run(call, &run_scope()).await {
        ToolOutcome::Done { text, .. } => (true, text),
        ToolOutcome::Failed { text, .. } => (false, text),
        ToolOutcome::Stopped { .. } => panic!("nobody stopped it"),
    }
}

#[tokio::test]
async fn a_sure_decision_is_taken() {
    let says = Arc::new(Says(Ok(decision(60)), Mutex::default()));
    let (worked, text) = call(&tool(&says, None), arguments()).await;
    assert!(
        worked && text.starts_with("Take this way: code (60% sure)."),
        "{text}"
    );
    let asked = says.1.lock().expect("no test panics here");
    let known = "What the user wants: The login works again.\n\nFacts:\n- login.rs:3 returns None\n\nAlready tried:\n- \
                 Running it again";
    assert_eq!(asked[0].known, known);
}

#[tokio::test]
async fn an_unsure_one_asks_for_facts_twice_and_then_the_user() {
    let needs_facts = Decision {
        needs_facts: true,
        ..decision(90)
    };
    for unsure in [decision(59), needs_facts] {
        let says = Arc::new(Says(Ok(unsure), Mutex::default()));
        let tool = tool(&says, Some(Picks("test", AnsweredBy::User)));
        for _ in 0..2 {
            let (_, text) = call(&tool, arguments()).await;
            assert!(text.starts_with("Not decided yet"), "{text}");
            assert!(text.contains("code (70%) and test (20%)"), "{text}");
        }
        let (_, text) = call(&tool, arguments()).await;
        assert!(text.contains("so the user did: test"), "{text}");
    }
}

#[tokio::test]
async fn without_a_user_the_likely_way_is_taken_in_the_end() {
    let says = Arc::new(Says(Ok(decision(10)), Mutex::default()));
    let tool = tool(&says, None);
    let mut last = String::new();
    for _ in 0..3 {
        last = call(&tool, arguments()).await.1;
    }
    assert!(last.contains("Take the most likely way: code."), "{last}");
}

#[tokio::test]
async fn when_nobody_can_decide_the_agent_does() {
    let says = Arc::new(Says(Err(NotDecided("it is down".into())), Mutex::default()));
    let (worked, text) = call(&tool(&says, None), arguments()).await;
    assert!(!worked && text.contains("it is down"), "{text}");
}

#[tokio::test]
async fn a_question_that_cannot_be_decided_is_not_sent() {
    let says = Arc::new(Says(Ok(decision(99)), Mutex::default()));
    let wrong = [
        ("ways", json!([])),
        (
            "ways",
            json!([{ "name": "a", "right_when": "x" }, { "name": "A", "right_when": "y" }]),
        ),
        ("facts", json!([" "])),
        ("question", json!("")),
    ];
    for (field, value) in wrong {
        let mut arguments = arguments();
        arguments[field] = value;
        assert!(!call(&tool(&says, None), arguments).await.0, "{field}");
    }
    assert!(says.1.lock().expect("no test panics here").is_empty());
}
