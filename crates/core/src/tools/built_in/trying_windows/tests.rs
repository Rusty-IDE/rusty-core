//! Using made-up windows of an app that was started.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use tokio::sync::mpsc;

use super::{LookAtWindow, UseMouse, UseWindow, Windows};
use crate::{
    protocol::{
        Action, AppTriedBy, Approval, ApprovalRequest, Approver, CallId, Command, Fact, Jobs,
        LiveEvent, PageNews, Reason, RunScope, ToolOutcome, ToolProblem,
    },
    test_support::{fake_desktop::FakeDesktop, watched_run_scope},
    tools::{
        built_in::trying_apps::RunApp, Act, AppProcess, AskingDesktop, BackgroundJobs,
        CommandError, CommandResult, Commands, ElementId, HandStep, MouseClick, PageNode, PageTree,
        Spot, Talk, TypedTool,
    },
};

/// Starts apps whose first process has the number 42.
struct Starts;

#[async_trait]
impl Commands for Starts {
    async fn run(&self, _: Command, _: &RunScope) -> Result<CommandResult, CommandError> {
        panic!("an app stays open")
    }

    async fn talk(
        &self,
        _: Command,
        talk: Talk,
        scope: &RunScope,
    ) -> Result<CommandResult, CommandError> {
        talk.printed.send_modify(|printed| {
            printed.started = true;
            printed.process = Some(42);
            printed.add(b"ready");
        });
        scope.cancel.cancelled().await;
        Err(CommandError::Cancelled)
    }
}

/// Answers the same each time, and writes down what it was asked.
struct User {
    answer: Approval,
    asked: Mutex<Vec<ApprovalRequest>>,
}

#[async_trait]
impl Approver for User {
    async fn approve(&self, request: ApprovalRequest, _: &RunScope) -> Approval {
        self.asked.lock().expect("no test broke").push(request);
        self.answer.clone()
    }
}

struct Bench {
    run_app: RunApp,
    used: UseWindow,
    look: LookAtWindow,
    mouse: UseMouse,
    real: Arc<FakeDesktop>,
    user: Arc<User>,
    scope: RunScope,
    live: mpsc::Receiver<LiveEvent>,
}

fn bench(trees: Vec<PageTree>, answer: Approval) -> Bench {
    let (scope, live) = watched_run_scope();
    let scope = RunScope {
        call: Some(CallId("call-1".into())),
        ..scope
    };
    let (sender, _) = mpsc::channel(1);
    let jobs = BackgroundJobs::new(scope.clone(), sender, Default::default());
    let run_app = RunApp::new(
        Arc::new(Starts),
        Arc::default(),
        Arc::new(jobs) as Arc<dyn Jobs>,
    );
    let real = Arc::new(FakeDesktop {
        trees: Mutex::new(trees),
        ..FakeDesktop::default()
    });
    let user = Arc::new(User {
        answer,
        asked: Mutex::default(),
    });
    let desktop = Arc::new(AskingDesktop::new(real.clone(), user.clone()));
    let windows = Arc::new(Windows::new(desktop, run_app.apps(), Arc::default()));
    Bench {
        run_app,
        used: UseWindow(windows.clone()),
        look: LookAtWindow(windows.clone()),
        mouse: UseMouse(windows),
        real,
        user,
        scope,
        live,
    }
}

impl Bench {
    async fn started(self) -> Self {
        let start = json!({ "program": "target/debug/shop", "ready_text": "ready" });
        self.run(&self.run_app, json!({ "start": start })).await;
        self
    }

    async fn run<T: TypedTool>(&self, tool: &T, arguments: Value) -> ToolOutcome
    where
        T::Arguments: DeserializeOwned,
    {
        let arguments = serde_json::from_value(arguments).expect("they are correct");
        tool.run(arguments, &self.scope).await
    }
}

fn node(id: u64, role: &str, name: &str) -> PageNode {
    PageNode {
        element: Some(ElementId(id)),
        role: role.into(),
        name: name.into(),
        usable: role == "button",
        ..PageNode::default()
    }
}

fn shop(text: &str) -> PageTree {
    PageTree {
        address: "shop".into(),
        title: "Orders".into(),
        document: "42".into(),
        nodes: vec![
            node(1, "button", "New"),
            node(2, "image", "Chart"),
            node(3, "text", text),
        ],
    }
}

fn text(outcome: &ToolOutcome) -> &str {
    match outcome {
        ToolOutcome::Done { text, .. } | ToolOutcome::Failed { text, .. } => text,
        ToolOutcome::Stopped { .. } => panic!("nobody stopped it"),
    }
}

#[tokio::test(start_paused = true)]
async fn only_an_app_of_the_run_is_used() {
    let bench = bench(vec![shop("None")], Approval::Once);
    let outcome = bench.run(&bench.used, json!({})).await;
    assert_eq!(text(&outcome), "No such app runs. Start it with run_app.");

    let bench = bench.started().await;
    let outcome = bench.run(&bench.used, json!({})).await;
    let expected = "shop (\"Orders\")\n[e1] button \"New\"\nimage \"Chart\"\ntext \"None\"";
    assert_eq!(text(&outcome), expected);
    assert!(outcome.facts().is_empty());

    bench.real.trees.lock().expect("no test broke").clear();
    let outcome = bench.run(&bench.used, json!({})).await;
    assert!(
        text(&outcome).starts_with("The app has no window."),
        "{outcome:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn controls_are_pressed_without_asking_and_what_is_checked_counts() {
    let mut bench = bench(
        vec![shop("None"), shop("One order")],
        Approval::Refused(None),
    )
    .started()
    .await;
    let steps = json!([
        { "do": "click", "on": "button New" },
        { "do": "expect", "text": "One order" },
    ]);
    let outcome = bench.run(&bench.used, json!({ "steps": steps })).await;
    assert!(
        text(&outcome).contains("2. expect \"One order\": done"),
        "{outcome:?}"
    );
    let by = AppTriedBy::Window;
    assert_eq!(outcome.facts(), [Fact::AppTried { by }]);
    let acts = bench.real.acts.lock().expect("no test broke").clone();
    assert_eq!(acts, [(AppProcess(42), Act::Click(ElementId(1)))]);
    assert!(bench.user.asked.lock().expect("no test broke").is_empty());

    let mut shown = None;
    while let Ok(event) = bench.live.try_recv() {
        if let LiveEvent::Page {
            news: PageNews::Shown { mut view, .. },
            ..
        } = event
        {
            shown = view.now();
        }
    }
    assert_eq!(
        shown.map(|frame| (frame.width, frame.height)),
        Some((640, 480))
    );
}

#[tokio::test(start_paused = true)]
async fn a_picture_counts_as_looked_at() {
    let bench = bench(vec![shop("None")], Approval::Once).started().await;
    let outcome = bench.run(&bench.look, json!({ "on": "image Chart" })).await;
    assert_eq!(text(&outcome), "A picture of image Chart, 100 x 50 pixels.");
    let by = AppTriedBy::Window;
    assert!(outcome.facts().contains(&Fact::AppTried { by }));
}

#[tokio::test(start_paused = true)]
async fn the_mouse_is_asked_about_and_the_user_reads_every_step() {
    let bench = bench(vec![shop("None")], Approval::Once).started().await;
    let steps = json!([
        { "do": "double_click", "on": "image Chart" },
        { "do": "click", "at": [10, 20] },
        { "do": "press", "text": "Enter" },
    ]);
    let why = "The chart draws itself.";
    let outcome = bench
        .run(&bench.mouse, json!({ "why": why, "steps": steps }))
        .await;
    assert!(text(&outcome).starts_with("Done."), "{outcome:?}");
    // Nothing was checked yet.
    assert!(outcome.facts().is_empty());

    let asked = bench.user.asked.lock().expect("no test broke").clone();
    let steps = [
        "double-click on image \"Chart\"",
        "click at 10, 20",
        "press Enter",
    ];
    let expected = Action::UseMouse {
        app: "shop".into(),
        why: why.into(),
        steps: steps.map(Into::into).into(),
    };
    assert_eq!(asked[0].action, expected);
    assert!(asked[0].action.is_for_the_user_alone());
    assert_eq!(asked[0].grant, None);
    let done = bench.real.by_hand.lock().expect("no test broke").clone();
    let click = HandStep::Click {
        at: Spot::OnPicture { x: 10.0, y: 20.0 },
        how: MouseClick::Once,
    };
    assert_eq!(done[0].steps[1], click);
}

#[tokio::test(start_paused = true)]
async fn the_mouse_stays_with_the_user_when_it_is_refused_or_not_needed() {
    let no = Approval::Refused(Some(Reason::new("I am typing")));
    let bench = bench(vec![shop("None")], no).started().await;
    let click =
        |on: &str| json!({ "why": "It does not work.", "steps": [{ "do": "click", "on": on }] });
    let outcome = bench.run(&bench.mouse, click("button New")).await;
    assert!(
        text(&outcome).contains("can be used directly"),
        "{outcome:?}"
    );
    assert!(bench.user.asked.lock().expect("no test broke").is_empty());

    let outcome = bench.run(&bench.mouse, click("image Chart")).await;
    let ToolOutcome::Failed { problem, text, .. } = outcome else {
        panic!("it was refused");
    };
    assert_eq!(problem, ToolProblem::Refused);
    assert!(text.contains("mouse used: I am typing."), "{text}");
    assert!(bench.real.by_hand.lock().expect("no test broke").is_empty());
}
