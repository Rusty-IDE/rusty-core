//! What the model reads, and what its steps do.

use std::sync::Arc;

use serde_json::json;

use super::support::Bench;
use crate::{
    protocol::{AppTriedBy, Fact, ToolOutcome, ToolProblem},
    test_support::fake_browser::{picture, FakeBrowser},
    tools::{Act, ElementId, ElementState, LogKind, PageNode, PageTree, ServedBy},
};

fn node(element: u64, role: &str, name: &str) -> PageNode {
    PageNode {
        element: Some(ElementId(element)),
        role: role.into(),
        name: name.into(),
        usable: !["heading", "text", "form"].contains(&role),
        ..PageNode::default()
    }
}

fn page(document: &str, nodes: Vec<PageNode>) -> PageTree {
    PageTree {
        address: format!("http://localhost:3000/{document}"),
        title: "Shop".into(),
        document: document.into(),
        nodes,
    }
}

fn sign_in() -> PageTree {
    let email = PageNode {
        value: Some("a@b.c".into()),
        states: vec![ElementState::Required],
        ..node(10, "textbox", "Email")
    };
    let form = PageNode {
        children: vec![
            email,
            node(11, "button", "Continue"),
            node(12, "button", "Continue as guest"),
        ],
        ..node(9, "form", "")
    };
    page("login", vec![node(8, "heading", "Sign in"), form])
}

pub fn orders() -> PageTree {
    page(
        "orders",
        vec![
            node(10, "button", "New"),
            node(11, "link", "Open"),
            node(12, "link", "Open"),
        ],
    )
}

#[tokio::test(start_paused = true)]
async fn a_page_is_an_outline_with_names_for_what_can_be_used() {
    let browser = Arc::new(FakeBrowser::with(vec![sign_in()]));
    browser.happens(LogKind::Message, "ready");
    browser.happens(LogKind::Error, "TypeError: x");
    let bench = Bench::new(browser.clone());
    let text = bench
        .open(json!({ "page": "http://localhost:3000/login", "width": 1 }))
        .await;
    let expected = "http://localhost:3000/login (\"Shop\")\n\
                    heading \"Sign in\"\n\
                    form\n  \
                    [e1] textbox \"Email\" = \"a@b.c\" (required)\n  \
                    [e2] button \"Continue\"\n  \
                    [e3] button \"Continue as guest\"\n\n\
                    Meanwhile:\n\
                    - error: TypeError: x";
    assert_eq!(text, expected);
    let opened = &browser.opened()[0];
    assert_eq!(opened.served_by, ServedBy::SomebodyElse);
    assert_eq!(opened.showing.width, 200);
}

#[tokio::test(start_paused = true)]
async fn a_page_needs_an_app_or_a_full_address_on_this_computer() {
    let browser = Arc::new(FakeBrowser::default());
    let bench = Bench::new(browser.clone());
    let text = bench.open(json!({ "page": "/login" })).await;
    assert!(text.starts_with("No such app runs."), "{text}");
    let text = bench.open(json!({ "page": "https://example.com" })).await;
    assert!(text.contains("is not on this computer"), "{text}");
    assert!(browser.opened().is_empty());
    let (problem, text) = bench
        .steps(json!({ "steps": [{ "do": "click", "on": "e1" }] }))
        .await;
    assert_eq!(problem, Some(ToolProblem::BadArguments));
    assert!(text.ends_with("Open one with open_page."), "{text}");
}

#[tokio::test]
async fn an_app_of_this_run_needs_only_a_path_and_no_yes() {
    let browser = Arc::new(FakeBrowser::with(vec![orders()]));
    let bench = Bench::new(browser.clone());
    let port = bench.start_app().await;
    bench.open(json!({ "page": "/orders?a=1" })).await;
    bench
        .open(json!({ "page": format!("http://localhost:{port}/") }))
        .await;
    bench.open(json!({ "page": "http://localhost:1/" })).await;
    let opened = browser.opened();
    let address = opened[0].address.to_string();
    assert_eq!(address, format!("http://localhost:{port}/orders?a=1"));
    let whose: Vec<_> = opened.iter().map(|page| page.served_by).collect();
    let expected = [ServedBy::ThisRun, ServedBy::ThisRun, ServedBy::SomebodyElse];
    assert_eq!(whose, expected);
}

#[tokio::test(start_paused = true)]
async fn steps_are_done_in_order_and_names_are_never_used_again() {
    let browser = Arc::new(FakeBrowser::with(vec![sign_in(), sign_in(), orders()]));
    let bench = Bench::new(browser.clone());
    bench
        .open(json!({ "page": "http://localhost:3000/login" }))
        .await;
    let steps = json!([
        { "do": "type", "on": "e1", "text": "me@b.c" },
        { "do": "click", "on": "button \"Continue\"" },
        { "do": "expect", "on": "button new", "is": "enabled" },
        { "do": "expect", "text": "Welcome back" },
    ]);
    let (problem, text) = bench.steps(json!({ "steps": steps })).await;
    assert_eq!(problem, None, "{text}");
    assert!(
        text.starts_with("1. type e1 \"me@b.c\": done\n2. click button \"Continue\": done\n"),
        "{text}"
    );
    // The browser gives the same ids to other things in another document.
    assert!(text.contains("[e4] button \"New\""), "{text}");
    let (into, text) = (ElementId(10), "me@b.c".into());
    assert_eq!(
        browser.acts(),
        [Act::Type { into, text }, Act::Click(ElementId(11))]
    );

    let (problem, text) = bench
        .steps(json!({ "steps": [{ "do": "click", "on": "e1" }] }))
        .await;
    assert_eq!(problem, Some(ToolProblem::WorkFailed));
    assert!(text.contains("e1 is not there any more."), "{text}");
    assert!(text.ends_with("Everything looks as before."), "{text}");
}

#[tokio::test(start_paused = true)]
async fn the_first_step_that_fails_ends_it() {
    let browser = Arc::new(FakeBrowser::with(vec![orders()]));
    let bench = Bench::new(browser.clone());
    let steps = json!([
        { "do": "click", "on": "link Open" },
        { "do": "click", "on": "button New" },
    ]);
    let (_, text) = bench.steps(json!({ "steps": steps })).await;
    assert!(text.contains("2 things fit link \"open\""), "{text}");
    assert!(
        text.contains("The 1 steps after it were not done."),
        "{text}"
    );
    assert!(browser.acts().is_empty());
    let wrong = [
        (
            json!({ "do": "expect", "on": "button New", "is": "disabled" }),
            "Not so after 5 seconds. It is nothing special.",
        ),
        (
            json!({ "do": "expect", "on": "button New", "is": "gone" }),
            "button New is still there.",
        ),
        (
            json!({ "do": "wait_for", "text": "Bye", "seconds": 1 }),
            "Not so after 1 seconds. There is no text \"Bye\".",
        ),
        (json!({ "do": "press" }), "This step needs text."),
        (json!({ "do": "scroll" }), "Say where to scroll"),
        (json!({ "do": "expect" }), "Say what should be there"),
    ];
    for (step, why) in wrong {
        let (problem, text) = bench.steps(json!({ "steps": [step] })).await;
        assert_eq!(problem, Some(ToolProblem::WorkFailed));
        assert!(text.contains(why), "{text}");
    }
}

#[tokio::test(start_paused = true)]
async fn the_log_is_told_by_kind() {
    let browser = Arc::new(FakeBrowser::with(vec![orders()]));
    browser.happens(LogKind::Message, "ready");
    browser.happens(LogKind::Request, "GET /a: 200 (1 ms)");
    let bench = Bench::new(browser);
    assert_eq!(
        bench.look(json!({ "at": "console" })).await,
        "- console: ready"
    );
    assert_eq!(
        bench.look(json!({ "at": "requests" })).await,
        "- request: GET /a: 200 (1 ms)"
    );
    assert_eq!(bench.look(json!({ "at": "text" })).await, "Welcome\nback");
    let text = bench.look(json!({ "at": "element", "on": "e99" })).await;
    assert_eq!(text, "e99 is not there any more.");
}

#[tokio::test(start_paused = true)]
async fn a_long_page_is_cut_and_kept() {
    let many = (0..400).map(|number| node(number, "button", &number.to_string()));
    let browser = FakeBrowser::with(vec![page("long", many.collect())]);
    let text = Bench::new(Arc::new(browser))
        .look(json!({ "at": "outline" }))
        .await;
    assert!(
        text.contains("[e249] button \"248\"\n[250 of 401 lines; read_output "),
        "{text}"
    );
}

#[tokio::test]
async fn a_picture_is_part_of_the_result_and_shown_at_once() {
    let bench = Bench::new(Arc::new(FakeBrowser::with(vec![sign_in()])));
    let (outcome, shown) = bench.picture(json!({ "at": "picture" })).await;
    let window = picture(1_280, 800);
    assert_eq!(outcome.pictures().collect::<Vec<_>>(), [&window]);
    assert_eq!(shown, Some(window));
    let one = json!({ "at": "picture", "on": "button \"Continue\"" });
    let (outcome, _) = bench.picture(one).await;
    let ToolOutcome::Done { text, .. } = &outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(text, "A picture of button \"Continue\", 200 x 100 pixels.");
    let missing = json!({ "at": "picture", "on": "button \"Gone\"" });
    let (outcome, shown) = bench.picture(missing).await;
    assert!(matches!(outcome, ToolOutcome::Failed { .. }) && shown.is_none());
}

#[tokio::test(start_paused = true)]
async fn only_steps_that_check_something_count_as_a_test() {
    let bench = Bench::new(Arc::new(FakeBrowser::with(vec![orders()])));
    let click = json!({ "do": "click", "on": "button New" });
    let sees = json!({ "do": "expect", "on": "button New" });
    let fails = json!({ "do": "expect", "on": "button New", "is": "gone" });
    for (steps, counts) in [
        (json!([click]), false),
        (json!([click, sees]), true),
        (json!([sees, fails]), false),
    ] {
        let facts = bench.facts(json!({ "steps": steps })).await;
        let tried = Fact::AppTried {
            by: AppTriedBy::Page,
        };
        assert_eq!(facts.contains(&tried), counts, "{steps}");
    }
}
