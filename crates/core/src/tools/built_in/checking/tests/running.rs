//! What `run_check` answers.

use serde_json::json;

use super::support::{bench, ended, exit};
use crate::{
    protocol::{CheckCovers, CheckRanResult, Fact, ToolOutcome, ToolProblem},
    test_support::path,
    tools::{CommandEnd, CommandError, CommandResult},
};

const APP: &[(&str, &str)] = &[
    (
        "app/package.json",
        r#"{ "scripts": { "test": "vitest run" } }"#,
    ),
    ("app/src/a.test.ts", ""),
    ("app/src/b.test.ts", ""),
    ("app/src-tauri/Cargo.toml", ""),
    ("app/src-tauri/tauri.conf.json", "{}"),
];

fn check_facts(facts: &[Fact]) -> Vec<(CheckRanResult, CheckCovers)> {
    let mut found = Vec::new();
    for fact in facts {
        if let Fact::CheckRan {
            result,
            covers,
            name,
            project,
        } = fact
        {
            assert_eq!((name.as_str(), project), ("test", &path("app")));
            found.push((*result, *covers));
        }
    }
    found
}

#[tokio::test]
async fn every_command_runs_and_one_failure_decides() {
    let bench = bench(
        APP,
        vec![
            ("npm", exit(1, "      Tests  1 failed | 2 passed (3)\n")),
            (
                "cargo",
                exit(0, "test result: ok. 387 passed; 0 failed; 0 ignored"),
            ),
        ],
    );
    let (text, facts) = bench.read("run_check", json!({ "check": "test" })).await;
    assert_eq!(
        text,
        "FAILED: test in app\nnpm run test: exit code 1, 1 of 3 tests failed\n      Tests  1 failed | 2 passed \
         (3)\ncargo test in app/src-tauri: passed, 387 tests"
    );
    assert_eq!(
        check_facts(&facts),
        [(CheckRanResult::Failed, CheckCovers::Everything)]
    );
    assert_eq!(facts.len(), 3);
}

#[tokio::test]
async fn a_long_output_becomes_a_list_of_errors_in_the_project() {
    let failure = |file: &str, name: &str| {
        format!(
            " FAIL  {file} > {name}\nError: wrong\n{}\n ❯ {file}:7:1\n",
            "detail\n".repeat(20)
        )
    };
    let mut output = "note\n".repeat(20);
    for number in 0..25 {
        output += &failure("src/a.test.ts", &format!("case {number}"));
    }
    output += &failure("../../other/x.test.ts", "elsewhere");
    output += &(0..300)
        .map(|number| format!("log {number}\n"))
        .collect::<String>();
    // The file outside has the name of one inside.
    let mut files = APP.to_vec();
    files.push(("other/x.test.ts", ""));
    let bench = bench(&files, vec![("npm", exit(1, &output))]);
    let (text, _) = bench.read("run_check", json!({ "check": "test" })).await;
    assert!(
        text.contains("- app/src/a.test.ts:7: case 0: Error: wrong\n"),
        "{text}"
    );
    assert!(
        text.contains("\n- and 5 more\n[read_output 1 has all of it]"),
        "{text}"
    );
    assert!(
        !text.contains("elsewhere") && !text.contains("log 1"),
        "{text}"
    );
}

#[tokio::test]
async fn full_paths_in_the_output_are_shown_from_the_workspace() {
    let first = bench(APP, vec![]);
    let folder = first.folder.path().canonicalize().expect("it exists");
    let lines = |folder: &str| {
        let line =
            |number| format!("{folder}/app/src/a.test.ts({number},1): error TS1: wrong here\n");
        (0..60).map(line).collect::<String>()
    };
    let same = lines(&folder.to_string_lossy());
    assert!(same.len() > 2_000);
    // The commands of a run are fixed, so a second run looks at files of its own.
    let second = bench(APP, vec![("npm", exit(1, &lines("/somewhere/else")))]);
    let (text, _) = second.read("run_check", json!({ "check": "test" })).await;
    assert!(
        text.contains("/somewhere/else"),
        "it shows the output: {text}"
    );
    assert!(!text.contains("- app/src"), "{text}");
}

#[tokio::test]
async fn a_filter_that_fits_nothing_is_not_a_pass() {
    let nothing = "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out";
    let some = "      Tests  1 passed | 2 skipped (3)\n";
    let wanted = json!({ "check": "test", "test_name": "adds" });

    let only_one = bench(
        APP,
        vec![("npm", exit(0, some)), ("cargo", exit(0, nothing))],
    );
    let (text, facts) = only_one.read("run_check", wanted.clone()).await;
    assert!(
        text.starts_with("PASSED: test in app\nnpm run test -- -t adds: passed, 1 tests\n"),
        "{text}"
    );
    assert!(text.ends_with("no test has this name or file"), "{text}");
    assert_eq!(
        check_facts(&facts),
        [(CheckRanResult::Passed, CheckCovers::Part)]
    );

    let none = bench(
        APP,
        vec![
            ("npm", exit(1, "No test files found")),
            ("cargo", exit(0, nothing)),
        ],
    );
    let ToolOutcome::Failed {
        problem,
        text,
        facts,
    } = none.call("run_check", wanted).await
    else {
        panic!("nothing was checked");
    };
    assert_eq!(problem, ToolProblem::BadArguments);
    assert!(text.starts_with("DID NOT RUN: test in app\n"), "{text}");
    assert_eq!(check_facts(&facts), []);
}

/// The check does not run when `npm` ends like this, and the answer explains it.
async fn does_not_run(
    ending: Result<CommandResult, CommandError>,
    expected: ToolProblem,
    explanation: &str,
) {
    let bench = bench(APP, vec![("npm", ending)]);
    let outcome = bench.call("run_check", json!({ "check": "test" })).await;
    let ToolOutcome::Failed {
        problem,
        text,
        facts,
    } = outcome
    else {
        panic!("{explanation}");
    };
    assert_eq!(problem, expected);
    assert!(text.starts_with("DID NOT RUN: test in app\n"), "{text}");
    assert!(text.contains(explanation), "{text}");
    assert_eq!(check_facts(&facts), []);
}

#[tokio::test]
async fn what_says_nothing_about_the_code_is_not_a_failure() {
    use ToolProblem::{Refused, TimedOut, WorkFailed};
    let missing = "a program it needs is missing";
    let shell = exit(127, "sh: vitest: command not found");
    does_not_run(shell, WorkFailed, missing).await;
    let python = exit(1, "/usr/bin/python3: No module named pytest\n");
    does_not_run(python, WorkFailed, missing).await;
    does_not_run(
        ended(CommandEnd::TookTooLong, "half"),
        TimedOut,
        "time limit",
    )
    .await;
    does_not_run(ended(CommandEnd::WentQuiet, "half"), TimedOut, "hung").await;
    does_not_run(ended(CommandEnd::Killed, "half"), WorkFailed, "outside").await;
    does_not_run(Err(CommandError::Refused(None)), Refused, "refused").await;
    let no_npm = Err(CommandError::DidNotStart("no npm".into()));
    does_not_run(no_npm, WorkFailed, "no npm").await;
}

#[tokio::test]
async fn a_missing_module_deep_in_the_output_is_a_failure() {
    let in_the_code = "Traceback\n1\n2\n3\npython: No module named x\n";
    let bench = bench(APP, vec![("npm", exit(1, in_the_code))]);
    let (text, _) = bench.read("run_check", json!({ "check": "test" })).await;
    assert!(text.starts_with("FAILED"), "{text}");
}

#[tokio::test]
async fn a_stopped_check_reports_what_ran() {
    let bench = bench(APP, vec![("cargo", Err(CommandError::Cancelled))]);
    let ToolOutcome::Stopped { facts } = bench.call("run_check", json!({ "check": "test" })).await
    else {
        panic!("it was stopped");
    };
    assert_eq!(facts.len(), 1);
}

#[tokio::test]
async fn warnings_are_shown_only_for_lint() {
    let output = "warning: unused\n --> src/a.rs:1:4\n";
    let files = [("Cargo.toml", "")];
    let bench = bench(&files, vec![("cargo", exit(0, output))]);
    let (text, _) = bench.read("run_check", json!({ "check": "lint" })).await;
    assert!(
        text.contains("clippy --all-targets: passed\nwarning: unused"),
        "{text}"
    );
    let (text, _) = bench.read("run_check", json!({ "check": "compile" })).await;
    assert_eq!(
        text,
        "PASSED: compile in the workspace folder\ncargo check --all-targets: passed"
    );
}

#[tokio::test]
async fn a_test_file_says_which_project_is_meant() {
    let mut files = APP.to_vec();
    files.push(("site/package.json", r#"{ "scripts": { "test": "jest" } }"#));
    let bench = bench(&files, vec![]);
    let wanted = json!({ "check": "test", "test_file": "app/src/a.test.ts" });
    bench.read("run_check", wanted).await;
    assert_eq!(bench.ran(), ["npm run test -- src/a.test.ts (app)"]);
    let (text, _) = bench
        .read("run_check", json!({ "check": "build", "test_name": "x" }))
        .await;
    assert!(text.contains("only work with the check test"), "{text}");
    assert_eq!(bench.ran(), [""; 0]);
}

#[tokio::test]
async fn a_check_can_run_in_the_background() {
    let mut bench = bench(APP, vec![]);
    let wanted = json!({ "check": "test", "background": true });
    let (text, _) = bench.read("run_check", wanted).await;
    assert!(
        text.starts_with("Job 1 runs in the background: test in app"),
        "{text}"
    );
    let result = bench.ended.recv().await.expect("it ends");
    let ToolOutcome::Done { text, .. } = result.outcome else {
        panic!("it passed");
    };
    assert!(text.starts_with("PASSED: test in app"), "{text}");
}

#[tokio::test]
async fn a_short_output_is_shown_as_it_is() {
    let output = "src/a.test.ts(1,1): error TS1: wrong\nand more";
    let bench = bench(APP, vec![("npm", exit(1, output))]);
    let (text, _) = bench.read("run_check", json!({ "check": "test" })).await;
    assert!(text.contains(output), "{text}");
}

#[tokio::test]
async fn a_project_without_tests_passes_and_says_so() {
    let bench = bench(
        APP,
        vec![(
            "cargo",
            exit(0, "test result: ok. 0 passed; 0 failed; 0 ignored"),
        )],
    );
    let (text, _) = bench.read("run_check", json!({ "check": "test" })).await;
    assert!(text.starts_with("PASSED"), "{text}");
    assert!(text.ends_with("passed, 0 tests"), "{text}");
}

#[tokio::test]
async fn a_failure_counts_more_than_a_command_that_did_not_run() {
    let bench = bench(
        APP,
        vec![("npm", exit(127, "")), ("cargo", exit(101, "wrong"))],
    );
    let (text, _) = bench.read("run_check", json!({ "check": "test" })).await;
    assert!(text.starts_with("FAILED: test in app"), "{text}");
}

#[tokio::test]
async fn cargo_counts_paths_from_its_workspace() {
    let files = [
        ("core/Cargo.toml", "[workspace]"),
        ("core/crates/a/Cargo.toml", ""),
        ("core/crates/a/src/lib.rs", ""),
    ];
    let error = |line| format!("error[E1]: wrong here\n  --> crates/a/src/lib.rs:{line}:1\n   |\n");
    let output: String = (1..60).map(error).collect();
    let bench = bench(&files, vec![("cargo", exit(101, &output))]);
    let wanted = json!({ "check": "compile", "path": "core/crates/a" });
    let (text, _) = bench.read("run_check", wanted).await;
    assert!(
        text.contains("- core/crates/a/src/lib.rs:1: wrong here\n"),
        "{text}"
    );
}

#[tokio::test]
async fn a_test_file_of_another_project_is_refused() {
    let mut files = APP.to_vec();
    files.push(("site/a.test.ts", ""));
    let bench = bench(&files, vec![]);
    let wanted = json!({ "check": "test", "path": "app", "test_file": "site/a.test.ts" });
    let (text, _) = bench.read("run_check", wanted).await;
    assert!(text.contains("site/a.test.ts is not in app"), "{text}");
    assert_eq!(bench.ran(), [""; 0]);
}
