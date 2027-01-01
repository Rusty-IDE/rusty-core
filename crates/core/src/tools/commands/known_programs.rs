//! What we know about programs. A program that is not here is treated as unknown, and needs no entry.

/// Programs that only look, whatever their arguments.
pub(super) const LOOKS: &[&str] = &[
    "ack", "ag", "basename", "cat", "cmp", "cut", "date", "df", "diff", "dirname", "du", "file",
    "grep", "head", "ls", "ps", "pwd", "readlink", "realpath", "rg", "stat", "tail", "tr", "tree",
    "wc", "where", "whereis", "which",
];

/// What `git` is told to do when it only looks.
pub(super) const GIT_LOOKS: &[&str] = &[
    "blame",
    "cat-file",
    "describe",
    "diff",
    "grep",
    "log",
    "ls-files",
    "ls-remote",
    "ls-tree",
    "merge-base",
    "rev-list",
    "rev-parse",
    "shortlog",
    "show",
    "status",
    "version",
];

/// Git commands that can also change something, in the forms that only look.
pub(super) const GIT_LOOKS_WITH: &[[&str; 2]] = &[
    ["branch", "--list"],
    ["branch", "--show-current"],
    ["remote", "-v"],
    ["remote", "get-url"],
    ["tag", "--list"],
];

/// What `git` is told to do when work can be lost or leaves the computer.
pub(super) const GIT_HARMS: &[&str] = &["clean", "push", "rebase", "reset"];

/// What removes a branch, a tag or stashed work, given to `git`.
pub(super) const GIT_REMOVES: &[&str] = &["--delete", "-D", "-d", "clear", "drop"];

/// What makes `find` do more than look.
pub(super) const FIND_ACTS: &[&str] = &[
    "-delete", "-exec", "-execdir", "-fls", "-fprint", "-fprint0", "-fprintf", "-ok", "-okdir",
];

/// Programs that only test or report problems.
pub(super) const TESTS: &[&str] = &[
    "flake8", "jest", "mypy", "pylint", "pytest", "tflint", "tsc", "unittest", "vitest",
];

/// Build programs, and what they are told when they only build or test.
pub(super) const BUILDS: &[(&str, &[&str])] = &[
    ("cargo", &["build", "check", "clippy", "nextest", "test"]),
    ("go", &["build", "test", "vet"]),
    ("helm", &["lint", "template"]),
    ("terraform", &["validate"]),
    ("tofu", &["validate"]),
    ("gradle", &["build", "check", "test"]),
    ("gradlew", &["build", "check", "test"]),
    (
        "mvn",
        &["compile", "package", "test", "test-compile", "verify"],
    ),
    (
        "mvnw",
        &["compile", "package", "test", "test-compile", "verify"],
    ),
];

/// Commands that correct code, although one of their words sounds like harm.
pub(super) const CORRECTS: &[(&str, &str)] = &[
    ("dart", "fix"),
    ("mvn", "spotless:apply"),
    ("mvnw", "spotless:apply"),
];

/// Words that mean harm, whichever program they are given to.
pub(super) const HARMS: &[&str] = &[
    "apply",
    "delete",
    "deploy",
    "destroy",
    "publish",
    "push",
    "remove",
    "rm",
    "terminate",
    "uninstall",
];

/// Programs that write into the build folder of a project, so only one may run in it at a time.
pub(super) const SHARE_BUILD_FOLDER: &[&str] = &[
    "bun",
    "cargo",
    "dotnet",
    "go",
    "gradle",
    "gradlew",
    "jest",
    "make",
    "mvn",
    "mvnw",
    "npm",
    "npx",
    "pnpm",
    "pytest",
    "swift",
    "tsc",
    "vitest",
    "xcodebuild",
    "yarn",
];
