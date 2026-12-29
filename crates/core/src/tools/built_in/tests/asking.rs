//! Asking the user a question.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde_json::{json, Value};

use super::support::{done, failed};
use crate::{
    protocol::{
        Answer, AnsweredBy, AskUser, CallId, Fact, Question, RunScope, Tool, ToolCall, ToolName,
        ToolOutcome, ToolProblem,
    },
    test_support::run_scope,
    tools::{built_in::ask_user::AskUserTool, Typed},
};

/// Always says the same, and keeps the last question.
struct Says(Option<Answer>, Mutex<Option<Question>>);

#[async_trait]
impl AskUser for Says {
    fn can_answer(&self) -> bool {
        true
    }

    async fn ask(&self, question: Question, _: &RunScope) -> Option<Answer> {
        *self.1.lock().expect("no test panics here") = Some(question);
        self.0.clone()
    }
}

fn says(text: &str, by: AnsweredBy) -> Option<Answer> {
    let text = text.into();
    Some(Answer { text, by })
}

fn colours(others: &[&str]) -> Value {
    let others: Vec<_> = others
        .iter()
        .map(|answer| json!({ "answer": answer, "why": "" }))
        .collect();
    let recommended = json!({ "answer": " Red ", "why": "It is used already." });
    json!({ "question": "Which colour?", "recommended": recommended, "others": others })
}

async fn ask(
    arguments: Value,
    answer: Option<Answer>,
    scope: &RunScope,
) -> (ToolOutcome, Option<Question>) {
    let user = Arc::new(Says(answer, Mutex::default()));
    let call = ToolCall {
        call: CallId("call-1".into()),
        tool: ToolName("ask_user".into()),
        arguments,
    };
    let outcome = Typed::new(AskUserTool(user.clone())).run(call, scope).await;
    let asked = user.1.lock().expect("no test panics here").take();
    (outcome, asked)
}

#[tokio::test]
async fn the_answer_of_the_user_is_passed_on_and_noted() {
    let answer = says("Blue, but a dark one", AnsweredBy::User);
    let (outcome, asked) = ask(colours(&["Blue"]), answer, &run_scope()).await;
    let fact = Fact::UserAnswered {
        question: "Which colour?".into(),
        answer: "Blue, but a dark one".into(),
    };
    let expected = "The user answered: Blue, but a dark one";
    assert_eq!(done(outcome), (expected.into(), vec![fact]));

    let asked = asked.expect("it was asked");
    assert_eq!(asked.recommended.label, "Red");
    let why = asked.recommended.explanation.as_deref();
    assert_eq!(why, Some("It is used already."));
    assert_eq!(asked.others.len(), 1);
    assert_eq!(asked.others[0].explanation, None);
}

#[tokio::test]
async fn an_answer_of_auto_mode_is_not_taken_for_the_users_wish() {
    let answer = says("Red", AnsweredBy::AutoMode);
    let (outcome, _) = ask(colours(&["Blue"]), answer, &run_scope()).await;
    let (text, facts) = done(outcome);
    assert!(facts.is_empty());
    for part in ["has not seen", "was taken: Red\n", "Name this choice"] {
        assert!(text.contains(part), "{part}: {text}");
    }
}

#[tokio::test]
async fn a_question_without_a_real_choice_is_not_asked() {
    let blank = json!({ "question": " ", "recommended": { "answer": "a", "why": "" }, "others": [{ "answer": "b", "why": "" }] });
    let wrong = [
        (blank, "need a text"),
        (colours(&[" "]), "need a text"),
        (colours(&[]), "one to three others"),
        (colours(&["1", "2", "3", "4"]), "one to three others"),
        (colours(&["Red"]), "are the same"),
    ];
    for (arguments, why) in wrong {
        let answer = says("Red", AnsweredBy::User);
        let (outcome, asked) = ask(arguments, answer, &run_scope()).await;
        assert_eq!(asked, None, "{why}");
        let (problem, text) = failed(outcome);
        assert_eq!(problem, ToolProblem::BadArguments);
        assert!(text.contains(why), "{text}");
    }
    let most = colours(&["1", "2", "3"]);
    let (_, asked) = ask(most, None, &run_scope()).await;
    assert_eq!(asked.expect("this is fine").others.len(), 3);
}

#[tokio::test]
async fn without_an_answer_it_says_how_to_go_on_unless_the_run_was_stopped() {
    let scope = run_scope();
    let (outcome, _) = ask(colours(&["Blue"]), None, &scope).await;
    let (problem, text) = failed(outcome);
    assert_eq!(problem, ToolProblem::WorkFailed);
    assert!(text.contains("Nobody answered."), "{text}");

    scope.cancel.cancel();
    let (outcome, _) = ask(colours(&["Blue"]), None, &scope).await;
    assert!(
        matches!(outcome, ToolOutcome::Stopped { .. }),
        "{outcome:?}"
    );
}
