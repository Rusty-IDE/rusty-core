//! Teaching a project's checks.

use serde_json::json;

use super::support::{bench, lines, projects_in};
use crate::{
    protocol::{Fact, ToolOutcome},
    test_support::{path, project},
    tools::{built_in::checking::projects::find_projects, Files},
};

#[tokio::test]
async fn a_new_language_works_after_it_was_saved() {
    let bench = bench(&[("tool/build.zig", ""), ("tool/src/a.zig", "")], vec![]);
    let zig = json!({
        "name": "Zig",
        "found_by": ["build.zig"],
        "compile": ["zig", "build", "--summary", "none"],
        "test": ["zig", "build", "test"],
        "one_test": [{ "name": ["--", "--test-filter", "{name}"] }]
    });
    let (text, facts) = bench.read("save_checks", zig.clone()).await;
    assert!(
        text.starts_with("Saved in .rusty/checks.toml. It is used in: tool."),
        "{text}"
    );
    assert!(
        matches!(&facts[..], [Fact::FileChanged { .. }]),
        "{facts:?}"
    );
    let wanted = json!({ "check": "test", "test_name": "adds" });
    let (text, _) = bench.read("run_check", wanted).await;
    assert!(text.starts_with("PASSED: test in tool"), "{text}");
    let change = json!({ "changes": [{ "kind": "create", "path": "tool/src/b.zig", "text": "" }] });
    bench.read("apply_changes", change).await;
    assert_eq!(
        bench.ran(),
        [
            "zig build test -- --test-filter adds (tool)",
            "zig build --summary none (tool)"
        ]
    );
}

#[tokio::test]
async fn saved_checks_win_over_ours_and_can_be_replaced() {
    let files = [
        (
            "a/package.json",
            r#"{ "scripts": { "test": "vitest", "lint": "x" } }"#,
        ),
        ("b/package.json", r#"{ "scripts": { "test": "vitest" } }"#),
        (
            ".rusty/checks.toml",
            "[[technology]]\nname = \"by hand\"\nfound_by = [\"b/package.json\"]\n\
             test = [{ when = [\"vitest\"], run = [\"npm\", \"run\", \"test:ci\"] }]\n",
        ),
    ];
    let bench = bench(&files, vec![]);
    for program in ["old", "new"] {
        let own = json!({ "name": "a", "found_by": ["a/package.json"], "test": [program] });
        bench.read("save_checks", own).await;
    }
    let disk = crate::tools::DiskFiles::new(bench.folder.path()).expect("it exists");
    let projects = projects_in(&disk).await;
    assert_eq!(
        lines(&projects[0]),
        ["test: new (a)", "lint: npm run lint (a)"]
    );
    assert_eq!(lines(&projects[1]), ["test: npm run test:ci (b)"]);
    let saved = disk
        .read(&path(".rusty/checks.toml"))
        .await
        .expect("it is there")
        .text;
    assert!(
        saved.starts_with("# How the projects here are checked."),
        "{saved}"
    );
    assert_eq!(saved.matches("name = ").count(), 2, "{saved}");
}

#[tokio::test]
async fn what_would_not_work_is_not_saved() {
    let bench = bench(&[("build.zig", "")], vec![]);
    for (checks, expected) in [
        (
            json!({ "name": "Zig", "found_by": ["build.zig"] }),
            "at least one command",
        ),
        (
            json!({ "name": "Zig", "found_by": ["build.zig"], "test": [] }),
            "only the program",
        ),
        (
            json!({ "name": "Zig", "found_by": ["build.zig"], "test": ["zig test"] }),
            "only the program",
        ),
        (
            json!({ "name": "Nim", "found_by": ["*.nimble"], "test": ["nimble"] }),
            "No file here fits found_by (*.nimble)",
        ),
    ] {
        let ToolOutcome::Failed { text, .. } = bench.call("save_checks", checks).await else {
            panic!("{expected}");
        };
        assert!(
            text.starts_with("Nothing was saved.") && text.contains(expected),
            "{text}"
        );
    }
    assert!(!bench.folder.path().join(".rusty").exists());
}

#[tokio::test]
async fn a_broken_file_stops_every_check() {
    let broken = "[[technology]]\nname = \"a\"\nfound_by = [\"x\"]\ntests = [\"typo\"]\n";
    let files = [(".rusty/checks.toml", broken), ("go.mod", "")];
    let (_folder, disk) = project(&files);
    let problem = find_projects(&disk, &[], &crate::test_support::run_scope()).await;
    let problem = problem.expect_err("a misspelled name is not ignored");
    assert!(
        problem.contains(".rusty/checks.toml is not correct") && problem.contains("tests"),
        "{problem}"
    );
    let bench = bench(&files, vec![]);
    let own = json!({ "name": "other", "found_by": ["go.mod"], "test": ["x"] });
    let (text, _) = bench.read("save_checks", own).await;
    assert!(text.contains("is not correct"), "{text}");
}
