//! What is left out of the output of many programs, and how lists are made shorter.

use super::shortening::{filler, left};
use crate::{test_support::command, tools::built_in::running::shortening::shorten};

/// A command, what it prints, and what of it matters.
const PROGRAMS: [(&str, &str, &str); 13] = [
    (
        "./gradlew build",
        "> Task :a:compile UP-TO-DATE\n> Task :b:test FAILED\n",
        "> Task :b:test FAILED",
    ),
    (
        "dotnet build",
        "  Restored /a.csproj (in 1 ms).\na.cs(1,2): error CS1\n",
        "a.cs(1,2): error CS1",
    ),
    (
        "go build ./...",
        "go: downloading a.b/c v1.0.0\na.go:1: undefined\n",
        "a.go:1: undefined",
    ),
    (
        "npm ci",
        "npm warn deprecated a@1: old\nadded 3 packages\nnpm error 404\n",
        "added 3 packages\nnpm error 404",
    ),
    ("npm run build", "[1/2] mine\n", "[1/2] mine"),
    (
        "pip install a",
        "Requirement already satisfied: b\nCollecting a\nERROR: none\n",
        "ERROR: none",
    ),
    ("poetry install", "  - Downloading a (1)\nError\n", "Error"),
    (
        "docker build .",
        "#5 CACHED\n#6 RUN make\n#6 ERROR: no\n",
        "#6 RUN make\n#6 ERROR: no",
    ),
    (
        "tofu plan",
        "a.b: Refreshing state... [id=1]\nPlan: 1 to add\n",
        "Plan: 1 to add",
    ),
    (
        "git -C x push",
        "Counting objects: 100% (3/3), done.\nTotal 3 (delta 1)\n ! [rejected] main\n",
        " ! [rejected] main",
    ),
    (
        "git status",
        "On branch main\n  (use \"git push\")\n\tnew: a\n",
        "On branch main\n\tnew: a",
    ),
    // Such a line can be code there.
    ("git show", "@@ -1 +1 @@\n  (a)\n", "@@ -1 +1 @@\n  (a)"),
    ("other", "go: downloading a v1\n", "go: downloading a v1"),
];

#[test]
fn programs_say_only_what_matters() {
    for (line, output, expected) in PROGRAMS {
        assert_eq!(left(line, output), expected, "{line}");
    }
}

#[test]
fn the_last_command_of_a_simple_script_counts() {
    let script = |script: &str| {
        let output = filler() + "go: downloading a v1\nend";
        let short = shorten(&command("bash", &["-lc", script]), &output);
        !short.contains("downloading")
    };
    assert!(script("cd app && go build ./... 2>&1"));
    assert!(!script("go build | tail"));
    assert!(!script("cat a"));
}

#[test]
fn found_lines_and_files_are_grouped() {
    let found = |file: &str| {
        (1..60)
            .map(|line| format!("{file}:{line}:let x = {line};\n"))
            .collect::<String>()
    };
    let output = found("src/one/a.rs") + &found("src/two/b.rs");
    for line in ["rg let", "git grep -n let"] {
        let words: Vec<_> = line.split(' ').collect();
        let short = shorten(&command(words[0], &words[1..]), &output);
        assert!(
            short.starts_with("src/one/a.rs\n  1: let x = 1;\n"),
            "{short}"
        );
        assert!(
            short.contains("\nsrc/two/b.rs\n  1: let x = 1;\n"),
            "{short}"
        );
        assert_eq!(short.lines().count(), 120);
    }
    let files: String = (0..80)
        .map(|file| format!("./src/features/f{file}.rs\n"))
        .collect();
    let short = shorten(&command("find", &["."]), &files);
    assert!(
        short.starts_with("./src/features/\n  f0.rs  f1.rs"),
        "{short}"
    );
    assert_eq!(short.lines().count(), 9);
    assert!((0..80).all(|file| short.contains(&format!("f{file}.rs"))));
}

#[test]
fn many_commits_are_one_line_each() {
    let commit = |number: usize| {
        format!(
            "commit {number:040}\nAuthor: Ada <a@b.c>\nDate:   Fri Oct 30 17:31:56 2026 +0200\n\n    Subject {number}\n\n    \
             Why it was needed.\n\n"
        )
    };
    let log = command("git", &["log"]);
    let many: String = (0..20).map(commit).collect();
    let short = shorten(&log, &many);
    assert_eq!(
        short.lines().next(),
        Some("0000000 Oct 30 2026 Ada: Subject 0 [1 more lines]")
    );
    assert_eq!(short.lines().count(), 20);
    let few: String = (0..9)
        .map(|number| commit(number) + &" ".repeat(200) + "\n")
        .collect();
    assert!(shorten(&log, &few).contains("Why it was needed."));
}
