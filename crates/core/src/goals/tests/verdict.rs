//! How an answer is understood.

use crate::{
    goals::understood,
    protocol::{AgentAnswer, GoalVerdict, Reason, RunOutcome},
};

fn answer(text: &str, outcome: RunOutcome) -> AgentAnswer {
    let text = text.into();
    AgentAnswer { outcome, text }
}

fn completed() -> RunOutcome {
    let not_passed = Vec::new();
    RunOutcome::Completed { not_passed }
}

#[test]
fn the_last_verdict_counts_in_every_form_models_write_it() {
    use GoalVerdict::{Blocked, Done, Nearer, NotNearer};
    for (text, verdict, kept) in [
        ("Good.\nVERDICT: done", Done, "Good."),
        ("Good.\n\n**Verdict: Done.**\n", Done, "Good."),
        (
            "VERDICT: nearer\nThe port is missing.",
            Nearer,
            "The port is missing.",
        ),
        (
            "No.\n## VERDICT: **not nearer** - as before",
            NotNearer,
            "No.",
        ),
        ("A key.\nVERDICT: `blocked`", Blocked, "A key."),
        (
            "VERDICT: done\nNo, wait.\nVERDICT: nearer",
            Nearer,
            "VERDICT: done\nNo, wait.",
        ),
        // What cannot be read never ends a goal.
        ("It is done.", NotNearer, "It is done."),
        ("VERDICT: maybe", NotNearer, "VERDICT: maybe"),
    ] {
        let review = understood(Ok(answer(text, completed()))).expect("it is a review");
        assert_eq!(
            (review.verdict, &review.text[..]),
            (verdict, kept),
            "{text}"
        );
    }
}

#[test]
fn a_reviewer_that_did_not_finish_decides_nothing() {
    let why = |answer| understood(Ok(answer)).expect_err("there is no review").0;
    assert_eq!(why(answer(" ", completed())), "the reviewer gave no answer");
    let text = "VERDICT: done";
    let limit = RunOutcome::LimitReached(Reason::new("too long"));
    assert_eq!(why(answer(text, limit)), "too long");
    assert_eq!(
        why(answer(text, RunOutcome::Cancelled)),
        "the review was stopped"
    );
}
