//! Every description finds its project and gives the right commands.

use super::support::{found, lines};

/// The checks of the only project among these files, without the folder.
async fn checks(files: &[(&str, &str)]) -> Vec<String> {
    let projects = found(files).await;
    assert_eq!(projects.len(), 1, "{projects:?}");
    let checks = lines(&projects[0]);
    checks.iter().map(|line| line.replace(" (.)", "")).collect()
}

#[tokio::test]
async fn npm_uses_the_scripts_and_the_right_package_manager() {
    let scripts = r#"{ "scripts": { "test": "vitest run", "type-check": "tsc", "build": "vite build",
        "lint": "eslint .", "format": "prettier --write .", "check": "biome check --write" } }"#;
    assert_eq!(
        checks(&[("package.json", scripts)]).await,
        [
            "compile: npm run type-check",
            "lint: npm run lint",
            "test: npm run test",
            "build: npm run build"
        ]
    );
    let bare = r#"{ "scripts": { "test": "echo \"Error: no test specified\" && exit 1" } }"#;
    let types = ("tsconfig.json", "{}");
    for (lock, command) in [
        ("package-lock.json", "npx tsc --noEmit"),
        ("pnpm-lock.yaml", "pnpm exec tsc --noEmit"),
        ("yarn.lock", "yarn tsc --noEmit"),
        ("bun.lock", "bunx tsc --noEmit"),
    ] {
        let found = checks(&[("package.json", bare), types, (lock, "")]).await;
        assert_eq!(found, [format!("compile: {command}")]);
    }
    let declared = r#"{ "packageManager": "pnpm@9.1.0", "scripts": { "test": "jest" } }"#;
    assert_eq!(
        checks(&[("package.json", declared)]).await,
        ["test: pnpm run test"]
    );
}

#[tokio::test]
async fn the_lock_file_of_a_workspace_counts_for_its_packages() {
    let package = r#"{ "scripts": { "test": "jest" } }"#;
    let projects = found(&[("pnpm-lock.yaml", ""), ("packages/a/package.json", package)]).await;
    assert_eq!(lines(&projects[0]), ["test: pnpm run test (packages/a)"]);
}

#[tokio::test]
async fn test_programs_that_watch_are_told_to_end() {
    for (script, command) in [
        ("react-scripts test", "test: yarn run test --watchAll=false"),
        ("ng test", "test: yarn run test --watch=false"),
    ] {
        let package = format!(r#"{{ "scripts": {{ "test": "{script}" }} }}"#);
        let found = checks(&[("package.json", &package), ("yarn.lock", "")]).await;
        assert_eq!(found, [command]);
    }
}

#[tokio::test]
async fn cargo_covers_a_workspace_only_when_there_is_one() {
    let alone = checks(&[("Cargo.toml", "[package]\nname = \"a\"")]).await;
    assert_eq!(
        alone,
        [
            "compile: cargo check --all-targets",
            "lint: cargo clippy --all-targets",
            "test: cargo test",
            "build: cargo build",
            "format: cargo fmt --check"
        ]
    );
    let workspace = checks(&[("Cargo.toml", "[workspace]\nmembers = []")]).await;
    assert_eq!(
        workspace[0],
        "compile: cargo check --workspace --all-targets"
    );
    assert_eq!(workspace[2], "test: cargo test --workspace");
}

#[tokio::test]
async fn java_uses_the_wrapper_of_the_project() {
    let maven = checks(&[("pom.xml", "<project/>"), ("mvnw", "")]).await;
    let expected = [
        "compile: ./mvnw -q test-compile",
        "test: ./mvnw test",
        "build: ./mvnw package",
    ];
    assert_eq!(maven, expected);
    let gradle = checks(&[("build.gradle", "")]).await;
    let expected = [
        "compile: gradle testClasses",
        "test: gradle test",
        "build: gradle build",
    ];
    assert_eq!(gradle, expected);
    let android = checks(&[
        (
            "build.gradle.kts",
            "plugins { alias(libs.plugins.android.application) }",
        ),
        ("gradlew", ""),
    ])
    .await;
    assert_eq!(android[0], "compile: ./gradlew assembleDebug");
    assert_eq!(android[1], "test: ./gradlew testDebugUnitTest");
}

#[tokio::test]
async fn python_uses_the_tools_and_the_environment_of_the_project() {
    let tools = "[project.optional-dependencies]\ndev = [\"pytest>=8\", \"mypy\", \"ruff\"]";
    let plain = checks(&[("pyproject.toml", tools)]).await;
    assert_eq!(
        plain,
        [
            "compile: python3 -m mypy .",
            "lint: python3 -m ruff check .",
            "test: python3 -m pytest",
            "format: python3 -m ruff format --check ."
        ]
    );
    for (file, program) in [
        ("uv.lock", "uv run python"),
        ("poetry.lock", "poetry run python"),
        ("pdm.lock", "pdm run python"),
        ("Pipfile", "pipenv run python"),
        (".venv/bin/activate", ".venv/bin/python"),
        ("venv/bin/activate", "venv/bin/python"),
        (".venv/Scripts/activate", ".venv/Scripts/python"),
    ] {
        let found = checks(&[("pyproject.toml", tools), (file, "")]).await;
        assert_eq!(found[2], format!("test: {program} -m pytest"));
    }
    let django = checks(&[("requirements.txt", "django\nflake8"), ("manage.py", "")]).await;
    assert_eq!(
        django,
        ["lint: python3 -m flake8", "test: python3 manage.py test"]
    );
    // `truffle` is not `ruff`.
    assert_eq!(checks(&[("requirements.txt", "truffle")]).await, [""; 0]);
}

/// The files of a project and its checks.
type Case = (
    &'static [(&'static str, &'static str)],
    &'static [&'static str],
);

const COMMANDS: &[Case] = &[
    (
        &[("go.mod", "module a")],
        &[
            "compile: go vet ./...",
            "lint: go vet ./...",
            "test: go test ./...",
            "build: go build ./...",
        ],
    ),
    (
        &[("App.sln", ""), ("App.csproj", "")],
        &[
            "compile: dotnet build",
            "test: dotnet test",
            "build: dotnet build",
            "format: dotnet format --verify-no-changes",
        ],
    ),
    (
        &[(
            "composer.json",
            r#"{ "require-dev": { "phpunit/phpunit": "^11", "phpstan/phpstan": "*" } }"#,
        )],
        &[
            "lint: vendor/bin/phpstan analyse",
            "test: vendor/bin/phpunit",
        ],
    ),
    (
        &[("Gemfile", "gem \"rspec-rails\"\ngem \"rubocop\"")],
        &["lint: bundle exec rubocop", "test: bundle exec rspec"],
    ),
    (
        &[("Gemfile", "gem \"rails\""), ("bin/rails", "")],
        &["test: bin/rails test"],
    ),
    (
        &[("Package.swift", "")],
        &[
            "compile: swift build --build-tests",
            "test: swift test",
            "build: swift build",
        ],
    ),
    (
        &[(
            "pubspec.yaml",
            "dependencies:\n  flutter:\n    sdk: flutter",
        )],
        &[
            "compile: flutter analyze",
            "test: flutter test",
            "format: dart format --output=none --set-exit-if-changed .",
        ],
    ),
    (
        &[("pubspec.yaml", "name: a")],
        &[
            "compile: dart analyze",
            "test: dart test",
            "format: dart format --output=none --set-exit-if-changed .",
        ],
    ),
    (
        &[("mix.exs", "{:credo, \"~> 1.7\"}")],
        &[
            "compile: mix compile",
            "lint: mix credo",
            "test: mix test",
            "build: mix compile",
            "format: mix format --check-formatted",
        ],
    ),
    (
        &[("CMakeLists.txt", "")],
        &[
            "compile: cmake -S . -B build",
            "test: ctest --test-dir build --output-on-failure",
            "build: cmake -S . -B build",
        ],
    ),
    (
        &[("CMakeLists.txt", ""), ("build/CMakeCache.txt", "")],
        &[
            "compile: cmake --build build",
            "test: ctest --test-dir build --output-on-failure",
            "build: cmake --build build",
        ],
    ),
    (
        &[("deno.json", r#"{ "tasks": { "test": "deno test -A" } }"#)],
        &[
            "compile: deno check .",
            "lint: deno lint",
            "test: deno task test",
            "format: deno fmt --check",
        ],
    ),
];

#[tokio::test]
async fn other_languages_have_their_usual_commands() {
    for (files, expected) in COMMANDS {
        assert_eq!(checks(files).await, *expected);
    }
}

#[tokio::test]
async fn task_files_are_read_and_only_fill_gaps() {
    let make =
        "CC := gcc\n.PHONY: test\nall: main.o\n\tcc main.o\ntest: all\n\t./test\nlint :\n\tx\n";
    let expected = ["lint: make lint", "test: make test", "build: make all"];
    assert_eq!(checks(&[("Makefile", make)]).await, expected);
    let just = "version := \"1\"\n@check target='a': build\n  x\nbuild:\n  y\n";
    let expected = ["compile: just check", "build: just build"];
    assert_eq!(checks(&[("justfile", just)]).await, expected);
    let task = "version: '3'\ntasks:\n  # all\n  test:\n    cmds:\n      - go\n  'format-check':\n    cmd: x\nvars:\n  build:\n";
    let expected = ["test: task test", "format: task format-check"];
    assert_eq!(checks(&[("Taskfile.yml", task)]).await, expected);
    let both = checks(&[
        ("go.mod", ""),
        ("Makefile", "test:\n\tx\nformat-check:\n\ty\n"),
    ])
    .await;
    assert_eq!(
        both[2..],
        [
            "test: go test ./...",
            "build: go build ./...",
            "format: make format-check"
        ]
    );
}
