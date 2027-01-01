//! Checks that put something in order: installing, formatting, and correcting what a lint program can.

use serde_json::json;

use super::support::{bench, exit, found, orderly_lines};
use crate::protocol::Fact;

/// The files of a project, and what puts it in order.
type Case = (
    &'static [(&'static str, &'static str)],
    &'static [&'static str],
);

const COMMANDS: &[Case] = &[
    (
        &[("Cargo.toml", "[workspace]")],
        &[
            "fix_lint: cargo clippy --fix --workspace --all-targets --allow-dirty --allow-staged (.)",
            "fix_format: cargo fmt (.)",
            "install: cargo fetch (.)",
        ],
    ),
    (
        &[
            (
                "package.json",
                r#"{ "scripts": { "format": "x", "install": "node-gyp" }, "devDependencies": { "eslint": "9" } }"#,
            ),
            ("pnpm-lock.yaml", ""),
        ],
        &[
            "fix_lint: pnpm exec eslint . --fix (.)",
            "fix_format: pnpm run format (.)",
            "install: pnpm install (.)",
        ],
    ),
    (
        &[("package.json", r#"{ "devDependencies": { "eslint-config-prettier": "9" } }"#)],
        &["install: npm install (.)"],
    ),
    (
        &[("pyproject.toml", "ruff"), ("uv.lock", "")],
        &[
            "fix_lint: uv run python -m ruff check --fix . (.)",
            "fix_format: uv run python -m ruff format . (.)",
            "install: uv sync (.)",
        ],
    ),
    (
        &[("requirements.txt", "flask"), (".venv/bin/activate", "")],
        &["install: .venv/bin/python -m pip --require-virtualenv install -r requirements.txt (.)"],
    ),
    (
        &[("pom.xml", "spotless-maven-plugin"), ("mvnw", "")],
        &[
            "fix_format: ./mvnw spotless:apply (.)",
            "install: ./mvnw -q test-compile (.)",
        ],
    ),
    (
        &[("Makefile", "install:\n\tcp a /usr/bin\ndeps:\n\tcurl x\nfmt:\n\tx\n")],
        &["fix_format: make fmt (.)", "install: make deps (.)"],
    ),
];

#[tokio::test]
async fn a_project_is_put_in_order_with_its_own_programs() {
    for (files, expected) in COMMANDS {
        assert_eq!(orderly_lines(&found(files).await[0]), *expected);
    }
}

#[tokio::test]
async fn it_is_no_check_that_passed() {
    let files = [("Cargo.toml", "[package]")];
    let bench = bench(&files, vec![("fetch", exit(101, "no network"))]);
    let (text, facts) = bench
        .read("run_check", json!({ "check": "fix_lint" }))
        .await;
    assert!(text.starts_with("DONE: fix_lint in the workspace folder\ncargo clippy --fix"));
    assert!(text.contains("Run lint to see what is left"), "{text}");
    assert!(matches!(&facts[..], [Fact::CommandRan { .. }]), "{facts:?}");
    let (text, _) = bench.read("run_check", json!({ "check": "install" })).await;
    assert!(text.starts_with("FAILED: install"), "{text}");
    assert!(text.contains("no network"), "{text}");
}
