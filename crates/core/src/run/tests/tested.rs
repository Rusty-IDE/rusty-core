//! Whether the work was tried out.

use crate::{
    protocol::{AppTriedBy, CheckCovers, CheckRanResult, CheckResult, Fact, FileVersion},
    run::{FinishCheck, PagesCanOpen, WorkDone, WorkTested},
    test_support::{path, run_scope},
};

const TESTS: &str = "Run the tests";
const PAGE: &str = "open the page";

fn changed(file: &str) -> Fact {
    Fact::FileChanged {
        path: path(file),
        version: FileVersion("1".into()),
    }
}

fn checked(name: &str) -> Fact {
    Fact::CheckRan {
        name: name.into(),
        project: path("app"),
        result: CheckRanResult::Passed,
        covers: CheckCovers::Part,
    }
}

fn ran(command: &str, exit: i32) -> Fact {
    Fact::CommandRan {
        command: command.into(),
        exit: Some(exit),
    }
}

fn tried(by: AppTriedBy) -> Fact {
    Fact::AppTried { by }
}

/// What is missing: nothing, the tests, the page, or both. `None` when the check does not apply.
async fn missing(pages: PagesCanOpen, facts: &[Fact]) -> Option<Vec<&'static str>> {
    let check = WorkTested::new(pages);
    let work = WorkDone {
        requests: &[],
        facts,
        workflow: None,
        answer: "I tested everything.",
    };
    if !check.applies(&work) {
        return None;
    }
    let text = match check.check(&work, &run_scope()).await {
        CheckResult::Passed => String::new(),
        CheckResult::NotFinished { text } => text,
        CheckResult::CouldNotRun(why) => panic!("{why:?}"),
    };
    let parts = [TESTS, PAGE].into_iter();
    Some(parts.filter(|part| text.contains(part)).collect())
}

#[tokio::test]
async fn what_is_no_code_needs_no_test() {
    for file in [
        "README.md",
        "docs/a.PNG",
        ".gitignore",
        "LICENSE",
        ".rusty/skills/a.toml",
    ] {
        assert_eq!(
            missing(PagesCanOpen::Yes, &[changed(file)]).await,
            None,
            "{file}"
        );
    }
    assert_eq!(missing(PagesCanOpen::Yes, &[]).await, None);
}

#[tokio::test]
async fn code_is_tested_after_its_last_change() {
    let code = || changed("src/a.rs");
    let stories = [
        (vec![code()], vec![TESTS]),
        (vec![code(), checked("compile")], vec![TESTS]),
        (vec![code(), checked("test")], vec![]),
        (vec![code(), checked("test"), changed("README.md")], vec![]),
        (vec![code(), checked("test"), code()], vec![TESTS]),
        (vec![code(), ran("npm run test:unit", 0)], vec![]),
        (vec![code(), ran("npm run test:unit", 1)], vec![TESTS]),
        (vec![code(), ran("git add src/test/a.rs", 0)], vec![TESTS]),
        (vec![code(), tried(AppTriedBy::Requests)], vec![]),
    ];
    for (facts, expected) in stories {
        let found = missing(PagesCanOpen::Yes, &facts).await;
        assert_eq!(found, Some(expected), "{facts:?}");
    }
}

#[tokio::test]
async fn what_a_user_sees_is_tried_on_the_page() {
    let page = || changed("src/Login.tsx");
    let stories = [
        (vec![page()], vec![TESTS, PAGE]),
        (vec![page(), checked("test")], vec![PAGE]),
        (vec![page(), tried(AppTriedBy::Requests)], vec![PAGE]),
        (vec![page(), tried(AppTriedBy::Page)], vec![]),
        (
            vec![page(), tried(AppTriedBy::Page), changed("a.css")],
            vec![TESTS, PAGE],
        ),
        (vec![changed("src/Login.test.tsx"), checked("test")], vec![]),
    ];
    for (facts, expected) in stories {
        let found = missing(PagesCanOpen::Yes, &facts).await;
        assert_eq!(found, Some(expected), "{facts:?}");
    }
    let without_browser = missing(PagesCanOpen::No, &[page(), checked("test")]).await;
    assert_eq!(without_browser, Some(vec![]));
}
