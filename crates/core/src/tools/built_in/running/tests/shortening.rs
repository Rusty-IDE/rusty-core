//! What is left out of long output, and what never is.

use crate::{
    test_support::command,
    tools::built_in::running::shortening::{as_on_screen, shorten},
};

/// Lines of no interest to any rule, so that an output is long enough to be shortened.
pub(super) fn filler() -> String {
    (0..150).map(|line| format!("filler {line}\n")).collect()
}

/// What is left of these lines after the filler, for a command written with spaces.
pub(super) fn left(line: &str, output: &str) -> String {
    let words: Vec<_> = line.split(' ').collect();
    let output = format!("{}{output}", filler());
    let short = shorten(&command(words[0], &words[1..]), &output);
    let left = short.strip_prefix(&filler());
    left.expect("the filler stays").trim_end().into()
}

#[test]
fn colours_and_redrawn_progress_are_not_shown() {
    let table = [
        ("\u{1b}[1;31merror\u{1b}[0m\n", "error\n"),
        ("\u{1b}]0;title\u{7}text", "text"),
        ("10%\r50%\r100%\ndone", "100%\ndone"),
        ("half\r", "half"),
        ("one\r\ntwo\r\n", "one\ntwo\n"),
    ];
    for (output, expected) in table {
        assert_eq!(as_on_screen(output), expected, "{output:?}");
    }
}

#[test]
fn short_output_stays_as_it_is() {
    let output = "test a ... ok\n".repeat(100);
    assert_eq!(shorten(&command("cargo", &["test"]), &output), output);
}

#[test]
fn any_long_output_loses_repeats_and_its_middle() {
    let ls = command("ls", &[]);
    assert_eq!(
        left(
            "ls",
            "again and again\nagain and again\nagain and again\nx\nx\n"
        ),
        "again and again\n[3 times]\nx\nx"
    );
    let gap = format!("{}end", "\n".repeat(20));
    assert_eq!(left("ls", &gap), gap);
    // Counting them would be longer.
    assert_eq!(left("ls", "a\na\na\n"), "a\na\na");

    let wide = format!("{}{}", "é".repeat(2_000), "x".repeat(300));
    let expected = format!("{}… [300 more characters]", "é".repeat(2_000));
    assert_eq!(shorten(&ls, &wide), expected);

    let lines = |count| {
        (1..=count)
            .map(|line| format!("line {line}"))
            .collect::<Vec<_>>()
    };
    let at_limit = lines(300).join("\n");
    assert_eq!(shorten(&ls, &at_limit), at_limit);
    let short = shorten(&ls, &lines(1_000).join("\n"));
    assert_eq!(short.lines().count(), 251);
    assert!(short.contains("line 50\n[750 lines left out]\nline 801\n"));

    let heavy = format!("{}\n", "ü".repeat(500)).repeat(2)
        + &lines(299).join(&format!("{}\n", "-".repeat(150)));
    let short = shorten(&ls, &heavy);
    assert!(short.starts_with("[the start is left out]\n"));
    assert!(
        short.len() <= 32_050 && short.ends_with("line 299"),
        "{}",
        short.len()
    );
}

#[test]
fn passing_tests_are_left_out_and_failures_stay() {
    let table = [
        (
            "cargo test",
            "   Compiling a v1.0.0\ntest a::works ... ok\ntest b ... ignored, slow\ntest c ... FAILED\n",
            "   Compiling [1 times]\ntest c ... FAILED",
        ),
        (
            "cargo nextest run",
            "        PASS [ 0.1s] a b\n        FAIL [ 0.1s] a c\n",
            "        FAIL [ 0.1s] a c",
        ),
        (
            "npx vitest run",
            " ✓ src/a.test.ts (3)\n ❯ src/b.test.ts\n",
            " ❯ src/b.test.ts",
        ),
        ("npm run test:unit", " ✓ a\n × b\n", " × b"),
        (
            "npm test",
            "PASS src/a.js\nFAIL src/b.js\n",
            "FAIL src/b.js",
        ),
        (
            "env CI=1 python3 -m pytest -v",
            "t.py::a PASSED [ 50%]\nt.py::b FAILED [100%]\nt.py ..s [100%]\nt.py .F [100%]\n",
            "t.py::b FAILED [100%]\nt.py .F [100%]",
        ),
        ("npm run build", " ✓ 12 modules\n", " ✓ 12 modules"),
        ("ls", " ✓ a\n", " ✓ a"),
    ];
    for (line, output, expected) in table {
        assert_eq!(left(line, output), expected, "{line}");
    }
}

#[test]
fn test_programs_without_tests_are_left_out() {
    let program = |name: &str, tests: usize| {
        format!("     Running {name} (target/{name})\n\nrunning {tests} tests\n\ntest result: ok. {tests} passed\n\n")
    };
    let output = program("empty", 0) + &program("full", 2) + &program("also_empty", 0) + "end";
    let expected =
        "\n     Running full (target/full)\n\nrunning 2 tests\n\ntest result: ok. 2 passed\n\nend";
    assert_eq!(
        left("cargo test", &output).replace("\n\n\n", "\n\n"),
        expected
    );
}

#[test]
fn cargo_progress_is_counted_and_errors_stay() {
    let progress =
        "    Updating crates.io index\n   Compiling a v1.0.0\n   Compiling b v0.1.0 (/b)\n    \
                    Checking c v1.0.0\n    Finished dev in 1s\n";
    let expected = "   Compiling [2 times]\n   Checking [1 times]\n    Finished dev in 1s";
    assert_eq!(left("/usr/bin/cargo build", progress), expected);
}

#[test]
fn only_the_first_warnings_of_cargo_are_shown_whole() {
    let warning = "warning: unused variable\n --> src/a.rs:1\n\n";
    let error = "error[E0308]: mismatched types\n --> src/b.rs:2\n";
    let output = format!(
        "{}{}{error}warning: `x` (lib) generated 18 warnings\n",
        warning.repeat(17),
        // Without an empty line after it, the error must not be taken for a part of it.
        "warning: unused import\n --> src/a.rs:9\n",
    );
    let short = left("cargo check", &output);
    assert_eq!(short.matches("--> src/a.rs:1\n").count(), 15);
    assert!(!short.contains("src/a.rs:9"), "{short}");
    assert!(short.contains(error), "{short}");
    assert!(
        short.contains("\nwarning: `x` (lib) generated 18"),
        "{short}"
    );
    assert!(
        short.contains("[2 more: warning: unused variable]"),
        "{short}"
    );
    assert!(
        short.contains("[1 more: warning: unused import]"),
        "{short}"
    );
}

#[test]
fn maven_downloads_and_passing_classes_are_left_out() {
    let output = "[INFO] Scanning for projects...\n[INFO] \n[INFO] ------------------------------\n\
                  Downloading from central: https://x\n[INFO] Downloaded from central: https://x\nProgress (1): 2 kB\n\
                  [INFO] Running com.x.ATest\n\
                  [INFO] Tests run: 3, Failures: 0, Errors: 0, Skipped: 0, Time elapsed: 1 s -- in com.x.ATest\n\
                  [ERROR] Tests run: 3, Failures: 1, Errors: 0, Skipped: 0, Time elapsed: 1 s - in com.x.BTest\n\
                  [INFO] Tests run: 6, Failures: 0, Errors: 0, Skipped: 0\n";
    let expected = "[ERROR] Tests run: 3, Failures: 1, Errors: 0, Skipped: 0, Time elapsed: 1 s - in com.x.BTest\n\
                    [INFO] Tests run: 6, Failures: 0, Errors: 0, Skipped: 0";
    for line in ["mvn test", "./mvnw test"] {
        assert_eq!(left(line, output), expected);
    }
}

#[test]
fn a_diff_keeps_every_place_and_counts_generated_files() {
    let output = "commit 1\n\n    message\n\ndiff --git a/Cargo.lock b/Cargo.lock\nindex 1..2 100644\n--- a/Cargo.lock\n\
                  +++ b/Cargo.lock\n@@ -1 +1 @@\n-old\n+new\ncommit 2\n\ndiff --git a/a.sql b/a.sql\nnew file mode 100644\n\
                  index 0..1\n--- /dev/null\n+++ b/a.sql\n@@ -1,2 +1,2 @@\n--- a comment\n+x\n same\n";
    let expected = "commit 1\n\n    message\n\ndiff --git a/Cargo.lock b/Cargo.lock\n[2 changed lines left out]\n\
                    commit 2\n\ndiff --git a/a.sql b/a.sql\nnew file mode 100644\n@@ -1,2 +1,2 @@\n--- a comment\n+x\n same";
    assert_eq!(left("git -C x show", output), expected);
    assert_eq!(left("git status", "index of files\n"), "index of files");
}

#[test]
fn a_very_long_change_is_cut() {
    let added = |count| "+x y\n".replace('x', "a").repeat(count);
    let numbered: String = (1..=400).map(|line| format!("+{line}\n")).collect();
    let output = format!(
        "diff --git a/a b/a\n@@ -0,0 +1 @@\n{numbered} hidden\n@@ -9 +9 @@\n{}",
        added(2)
    );
    let git = command("git", &["diff"]);
    let short = shorten(&git, &format!("{output}{}", " ".repeat(1_500)));
    assert!(
        short.contains("+150\n[250 changed lines left out]\n@@ -9 +9 @@\n+a y\n+a y"),
        "{short}"
    );
}

#[test]
fn a_rule_that_leaves_nothing_is_not_used() {
    let output: String = (0..200)
        .map(|test| format!("test t{test} ... ok\n"))
        .collect();
    assert_eq!(shorten(&command("cargo", &["test"]), &output), output);
}

#[test]
fn an_answer_can_be_cut_inside_any_text() {
    for end in ["", "a", "ab"] {
        let output = numbered_euros() + end;
        let short = shorten(&command("ls", &[]), &output);
        assert!(short.starts_with("[the start is left out]\n€"), "{end}");
    }
}

fn numbered_euros() -> String {
    (0..99)
        .map(|line| format!("{}{line}\n", "€".repeat(500)))
        .collect()
}
