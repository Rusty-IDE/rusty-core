//! Running one file or one test.

use super::support::found;
use crate::{
    test_support::path,
    tools::built_in::checking::projects::{checks_for, only_test, CheckKind, WantedTest},
};

/// The commands for one test in the project of these files, each with its folder.
async fn only(
    files: &[(&str, &str)],
    file: Option<&str>,
    name: Option<&str>,
) -> Result<Vec<String>, String> {
    let projects = found(files).await;
    let chosen = checks_for(&projects, CheckKind::Test, &path("."))?;
    let wanted = WantedTest {
        file: file.map(path),
        name: name.map(str::to_owned),
    };
    let checks = only_test(&chosen.checks, &wanted)?;
    let line = |check: &crate::tools::built_in::checking::projects::Check| {
        format!("{} ({})", check.line(), check.folder.as_str())
    };
    Ok(checks.iter().map(line).collect())
}

/// The files of a project, the wanted file and name, and the command.
type Case = (
    &'static [(&'static str, &'static str)],
    Option<&'static str>,
    Option<&'static str>,
    &'static str,
);

const VITEST: (&str, &str) = (
    "package.json",
    r#"{ "scripts": { "test": "tsc && vitest run" } }"#,
);
const PYTHON: (&str, &str) = ("pyproject.toml", "pytest");

const COMMANDS: &[Case] = &[
    (
        &[VITEST],
        Some("src/a.test.ts"),
        Some("adds (two)"),
        r"npm run test -- src/a.test.ts -t adds \(two\) (.)",
    ),
    (
        &[VITEST, ("yarn.lock", "")],
        Some("a.test.ts"),
        None,
        "yarn run test a.test.ts (.)",
    ),
    (
        &[("Cargo.toml", "")],
        None,
        Some("parser::empty"),
        "cargo test parser::empty (.)",
    ),
    (
        &[("Cargo.toml", "")],
        Some("tests/api.rs"),
        Some("empty"),
        "cargo test --test api empty (.)",
    ),
    (
        &[PYTHON],
        Some("tests/test_a.py"),
        Some("adds"),
        "python3 -m pytest tests/test_a.py -k adds (.)",
    ),
    (
        &[("go.mod", "")],
        Some("b/a_test.go"),
        Some("TestA"),
        "go test ./... -run TestA (b)",
    ),
    (
        &[("pom.xml", "")],
        Some("src/test/java/x/ATest.java"),
        Some("adds"),
        "mvn test -Dtest=ATest#*adds* -Dsurefire.failIfNoSpecifiedTests=false (.)",
    ),
    (
        &[("build.gradle", "")],
        Some("src/test/java/x/ATest.java"),
        None,
        "gradle test --tests *ATest (.)",
    ),
    (
        &[("a.sln", "")],
        Some("ATests.cs"),
        Some("Adds"),
        "dotnet test --filter FullyQualifiedName~ATests&FullyQualifiedName~Adds (.)",
    ),
    (
        &[("Gemfile", "rspec")],
        Some("spec/a_spec.rb"),
        None,
        "bundle exec rspec spec/a_spec.rb (.)",
    ),
    (
        &[("composer.json", "phpunit")],
        None,
        Some("adds"),
        "vendor/bin/phpunit --filter adds (.)",
    ),
    (
        &[("Package.swift", "")],
        None,
        Some("testAdds"),
        "swift test --filter testAdds (.)",
    ),
    (
        &[("mix.exs", "")],
        Some("test/a_test.exs"),
        None,
        "mix test test/a_test.exs (.)",
    ),
    (
        &[("pubspec.yaml", "")],
        Some("test/a_test.dart"),
        Some("adds"),
        "dart test test/a_test.dart --name adds (.)",
    ),
    (
        &[("CMakeLists.txt", "")],
        None,
        Some("adds"),
        "ctest --test-dir build --output-on-failure -R adds (.)",
    ),
];

#[tokio::test]
async fn each_test_program_gets_its_own_arguments() {
    for (files, file, name, expected) in COMMANDS {
        assert_eq!(
            only(files, *file, *name).await,
            Ok(vec![(*expected).into()])
        );
    }
}

#[tokio::test]
async fn a_file_picks_the_half_of_the_app_that_can_run_it() {
    let app = [
        (
            "app/package.json",
            r#"{ "scripts": { "test": "vitest run" } }"#,
        ),
        ("app/src-tauri/Cargo.toml", ""),
        ("app/src-tauri/tauri.conf.json", "{}"),
    ];
    let web = only(&app, Some("app/src/a.test.ts"), None).await;
    assert_eq!(web, Ok(vec!["npm run test -- src/a.test.ts (app)".into()]));
    let rust = only(&app, Some("app/src-tauri/tests/b.rs"), None).await;
    assert_eq!(rust, Ok(vec!["cargo test --test b (app/src-tauri)".into()]));
    let named = only(&app, None, Some("adds")).await;
    assert_eq!(named.map(|commands| commands.len()), Ok(2));
}

#[tokio::test]
async fn what_cannot_be_chosen_is_explained() {
    let problem = |answer: Result<Vec<String>, String>| answer.expect_err("it is not possible");
    let cargo = [("Cargo.toml", "")];
    for file in ["src/a.rs", "src/tests/a.rs"] {
        let text = problem(only(&cargo, Some(file), None).await);
        assert!(text.contains("Give test_name for others"), "{text}");
    }
    let make = [("Makefile", "test:\n")];
    let text = problem(only(&make, None, Some("adds")).await);
    assert!(
        text.contains("make test: it is not known how it runs one test"),
        "{text}"
    );
    let text = problem(only(&[("mix.exs", "")], None, Some("adds")).await);
    assert!(text.contains("Give test_file"), "{text}");
    let text = problem(only(&[("CMakeLists.txt", "")], Some("a.cpp"), None).await);
    assert!(text.contains("Give test_name"), "{text}");
    for name in ["--help", " "] {
        let text = problem(only(&cargo, None, Some(name)).await);
        assert!(
            text.contains("cannot be empty or start with a dash"),
            "{text}"
        );
    }
    // Only the last command of a script is given more arguments.
    let piped = [(
        "package.json",
        r#"{ "scripts": { "test": "vitest run | tee log" } }"#,
    )];
    let text = problem(only(&piped, None, Some("adds")).await);
    assert!(text.contains("it is not known"), "{text}");
}
