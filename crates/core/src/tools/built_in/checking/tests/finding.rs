//! Which folders are projects, and which one a path means.

use super::support::{bench, found, lines, projects_in};
use crate::{
    protocol::CheckCovers,
    test_support::{path, project},
    tools::built_in::checking::projects::{checks_for, checks_of_file, CheckKind, Project},
};

const NPM: &str = r#"{ "scripts": { "test": "vitest run", "typecheck": "tsc" } }"#;

fn folders(projects: &[Project]) -> Vec<(&str, Option<&str>)> {
    let folder = |project: &Project| {
        project
            .part_of
            .as_ref()
            .map(|whole| whole.as_str().to_owned())
    };
    let mut all = Vec::new();
    for project in projects {
        all.push((
            project.folder.as_str(),
            folder(project).map(|text| &*text.leak()),
        ));
    }
    all
}

#[tokio::test]
async fn a_crate_is_a_part_unless_the_workspace_leaves_it_out() {
    let projects = found(&[
        (
            "core/Cargo.toml",
            "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"xtask\", 'tools']\n",
        ),
        ("core/crates/a/Cargo.toml", "[package]"),
        ("core/xtask/Cargo.toml", "[package]"),
        ("core/tools/b/Cargo.toml", "[package]"),
        ("core/xtask2/Cargo.toml", "[package]"),
        ("core/sdk/package.json", NPM),
    ])
    .await;
    assert_eq!(
        folders(&projects),
        [
            ("core", None),
            ("core/sdk", None),
            ("core/xtask", None),
            ("core/xtask2", Some("core")),
            ("core/crates/a", Some("core")),
            ("core/tools/b", None),
        ]
    );
    let part = checks_for(&projects, CheckKind::Test, &path("core/crates/a")).expect("it has one");
    assert_eq!(part.checks[0].line(), "cargo test");
    assert_eq!(part.checks[0].folder, path("core/crates/a"));
    assert_eq!(part.covers, CheckCovers::Part);
}

#[tokio::test]
async fn a_module_runs_from_the_whole_when_the_build_needs_that() {
    let projects = found(&[
        ("pom.xml", "<modules><module>a</module></modules>"),
        ("mvnw", ""),
        ("a/pom.xml", ""),
        ("app/settings.gradle", ""),
        ("app/gradlew", ""),
        ("app/lib/build.gradle", ""),
    ])
    .await;
    let of = |folder: &str| {
        let project = projects
            .iter()
            .find(|project| project.folder == path(folder));
        lines(project.expect("it is found"))
    };
    assert_eq!(of("a")[1], "test: ./mvnw test -pl a -am (.)");
    assert_eq!(of("app/lib")[1], "test: ./gradlew test -p lib (app)");
}

#[tokio::test]
async fn both_halves_of_a_desktop_app_are_one_project() {
    let projects = found(&[
        ("app/package.json", NPM),
        ("app/src-tauri/Cargo.toml", "[package]"),
        ("app/src-tauri/tauri.conf.json", "{}"),
    ])
    .await;
    assert_eq!(folders(&projects), [("app", None)]);
    let tests = checks_for(&projects, CheckKind::Test, &path(".")).expect("it has some");
    let tests: Vec<_> = tests
        .checks
        .iter()
        .map(|check| (check.line(), check.folder.as_str()))
        .collect();
    assert_eq!(
        tests,
        [
            ("npm run test".into(), "app"),
            ("cargo test".into(), "app/src-tauri")
        ]
    );
}

#[tokio::test]
async fn samples_and_dependencies_are_no_projects() {
    let projects = found(&[
        ("a/package.json", NPM),
        ("a/node_modules/b/package.json", NPM),
        ("a/examples/b/package.json", NPM),
        ("a/vendor/b/package.json", NPM),
        ("1/2/3/4/package.json", NPM),
        ("1/2/3/4/5/package.json", NPM),
    ])
    .await;
    assert_eq!(folders(&projects), [("a", None), ("1/2/3/4", None)]);
}

#[tokio::test]
async fn a_path_means_the_closest_project() {
    let projects = found(&[
        ("web/package.json", NPM),
        ("core/Cargo.toml", ""),
        ("core/sdk/package.json", NPM),
    ])
    .await;
    let chosen = |at: &str| {
        checks_for(&projects, CheckKind::Test, &path(at))
            .map(|chosen| chosen.project.as_str().to_owned())
    };
    assert_eq!(chosen("web"), Ok("web".into()));
    assert_eq!(chosen("web/src/a.ts"), Ok("web".into()));
    assert_eq!(chosen("core"), Ok("core".into()));
    assert_eq!(chosen("core/sdk/src"), Ok("core/sdk".into()));
    let several = chosen(".").expect_err("there are three");
    assert_eq!(
        several,
        "Several projects have the check test: core, web, core/sdk. Give the path of one."
    );
    let none = checks_for(&projects, CheckKind::Build, &path("web")).expect_err("it has none");
    assert!(none.contains("web has compile, test"), "{none}");
    assert!(none.contains("save_checks"), "{none}");
}

#[tokio::test]
async fn a_file_belongs_to_the_closest_checks() {
    let projects = found(&[
        ("app/package.json", NPM),
        ("app/shared/package.json", "{}"),
        ("app/src-tauri/Cargo.toml", ""),
        ("app/src-tauri/tauri.conf.json", "{}"),
        (
            "site/package.json",
            r#"{ "scripts": { "build": "vite", "lint": "x" } }"#,
        ),
    ])
    .await;
    let quick = [CheckKind::Compile, CheckKind::Build, CheckKind::Lint];
    let checks = |file: &str| -> Vec<String> {
        let checks = checks_of_file(&projects, &quick, &path(file));
        checks.iter().map(|(_, check)| check.line()).collect()
    };
    assert_eq!(checks("app/src/a.ts"), ["npm run typecheck"]);
    assert_eq!(checks("app/shared/a.ts"), ["npm run typecheck"]);
    assert_eq!(
        checks("app/src-tauri/src/a.rs"),
        ["cargo check --all-targets"]
    );
    assert_eq!(checks("site/a.js"), ["npm run build"]);
    assert_eq!(checks("other/a.js"), [""; 0]);
}

#[tokio::test]
async fn a_large_folder_with_no_known_project_is_not_an_error() {
    let (_folder, disk) = project(&[("notes.txt", "")]);
    assert_eq!(projects_in(&disk).await, []);
    let bench = bench(&[("build.zig", "")], vec![]);
    let (text, _) = bench
        .read("run_check", serde_json::json!({ "check": "test" }))
        .await;
    assert!(
        text.starts_with("DID NOT RUN: Nobody knows yet how to test this."),
        "{text}"
    );
    assert!(
        text.contains("README") && text.contains("save_checks"),
        "{text}"
    );
    let (text, _) = bench.read("project_info", serde_json::json!({})).await;
    assert!(text.contains("save_checks"), "{text}");
}

#[tokio::test]
async fn the_projects_are_shown_with_their_commands() {
    let bench = bench(
        &[
            ("app/package.json", NPM),
            ("app/src-tauri/Cargo.toml", "[workspace]"),
            ("app/src-tauri/tauri.conf.json", "{}"),
            ("core/Cargo.toml", "[workspace]"),
            ("core/a/Cargo.toml", ""),
        ],
        vec![],
    );
    let (text, _) = bench
        .read("project_info", serde_json::json!({ "path": "core" }))
        .await;
    assert_eq!(
        text,
        "core (Cargo)\n- compile: cargo check --workspace --all-targets\n- lint: cargo clippy --workspace \
         --all-targets\n- test: cargo test --workspace\n- build: cargo build --workspace\n- format: cargo fmt \
         --check\n- fix_lint: cargo clippy --fix --workspace --all-targets --allow-dirty --allow-staged\n- \
         fix_format: cargo fmt\n- install: cargo fetch\n- parts that can be checked alone: core/a"
    );
    let (text, _) = bench.read("project_info", serde_json::json!({})).await;
    assert!(
        text.starts_with("app (npm, Cargo)\n- compile: npm run typecheck\n- compile: cargo check"),
        "{text}"
    );
    assert!(text.contains("--all-targets (in app/src-tauri)"), "{text}");
}

#[tokio::test]
async fn a_named_path_is_looked_at_even_when_git_ignores_it() {
    let bench = bench(
        &[
            (".git/HEAD", ""),
            (".gitignore", "/game/\n"),
            ("game/settings.gradle", ""),
            ("game/gradlew", ""),
            ("game/core/build.gradle", ""),
            ("examples/a/go.mod", ""),
        ],
        vec![],
    );
    let (text, _) = bench.read("project_info", serde_json::json!({})).await;
    assert!(text.starts_with("No project was recognised"), "{text}");
    for path in ["game", "game/core", "examples/a"] {
        let test = serde_json::json!({ "check": "test", "path": path });
        bench.read("run_check", test).await;
    }
    assert_eq!(
        bench.ran(),
        [
            "./gradlew test (game)",
            "./gradlew test -p core (game)",
            "go test ./... (examples/a)"
        ]
    );
    let change = serde_json::json!({ "changes": [{ "kind": "create", "path": "game/core/src/A.java", "text": "" }] });
    bench.read("apply_changes", change).await;
    assert_eq!(bench.ran(), ["./gradlew testClasses (game)"]);
}

#[tokio::test]
async fn a_folder_above_a_workspace_means_the_workspace() {
    let files = [
        ("x/core/Cargo.toml", "[workspace]"),
        ("x/core/a/Cargo.toml", ""),
    ];
    let projects = found(&files).await;
    let chosen = checks_for(&projects, CheckKind::Test, &path("x")).expect("the crate is a part");
    assert_eq!(chosen.project, path("x/core"));
}

#[tokio::test]
async fn a_saved_description_can_have_the_name_of_ours() {
    let saved = "[[technology]]\nname = \"Cargo\"\nfound_by = [\"Cargo.toml\"]\ntest = [\"cargo\", \"nextest\", \
                 \"run\", \"{all}\"]\nwhole = { when = [\"[workspace]\"], all = [\"--workspace\"] }\n";
    let files = [(".rusty/checks.toml", saved), ("Cargo.toml", "[workspace]")];
    let projects = found(&files).await;
    assert_eq!(folders(&projects), [(".", None)]);
    let checks = lines(&projects[0]);
    assert!(
        checks.contains(&"test: cargo nextest run --workspace (.)".into()),
        "{checks:?}"
    );
    assert_eq!(checks.len(), 5);
}
