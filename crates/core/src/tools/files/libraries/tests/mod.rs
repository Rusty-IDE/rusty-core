//! Reading the sources of libraries, in folders that look like those of the package managers.

use std::{fs, path::Path, sync::Arc};

use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

use super::{Libraries, WithLibraries};
use crate::{
    protocol::Fact,
    test_support::{new_folder, path, project, run_scope},
    tools::{DiskFiles, Expected, FileChange, FileError, Files, ListQuery, SearchFor, SearchQuery},
};

mod archives;

const CARGO: &str = r#"[[package]]
name = "rand"
version = "0.9.1"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "rand"
version = "0.8.5"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "serde"
version = "1.0.2"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "harness"
version = "0.1.0"
source = "git+https://github.com/me/tools.git?branch=main#0123456789abcdef"
"#;

struct Bench {
    _folder: TempDir,
    home: TempDir,
    disk: DiskFiles,
}

fn write(folder: &Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        let file = folder.join(name);
        fs::create_dir_all(file.parent().expect("it has one")).expect("it is writable");
        fs::write(file, text).expect("it is writable");
    }
}

fn bench(files: &[(&str, &str)], in_home: &[(&str, &str)]) -> Bench {
    let (folder, disk) = project(files);
    let home = new_folder();
    write(home.path(), in_home);
    Bench {
        _folder: folder,
        home,
        disk,
    }
}

impl Bench {
    fn files(&self) -> WithLibraries {
        let libraries = Libraries::new(self.disk.clone(), self.home.path().into(), |_| None);
        WithLibraries::new(Arc::new(self.disk.clone()), Arc::new(libraries))
    }

    async fn read(&self, name: &str) -> Result<String, String> {
        let content = self.files().read(&path(name)).await;
        content
            .map(|content| content.text)
            .map_err(|error| error.to_string())
    }
}

/// A project in Rust, with more versions on the computer than it uses.
fn cargo() -> Bench {
    let registry = ".cargo/registry/src/index";
    let in_home = |name: &str| format!("{registry}/{name}");
    let (old, new) = (in_home("serde-1.0.1/a.rs"), in_home("serde-1.0.2/a.rs"));
    let (eight, nine) = (in_home("rand-0.8.5/a.rs"), in_home("rand-0.9.1/a.rs"));
    bench(
        &[("app/Cargo.lock", CARGO)],
        &[
            (&old, "old"),
            (&new, "new"),
            (&eight, "eight"),
            (&nine, "nine"),
            (
                ".cargo/git/checkouts/tools-1a2b/0123456/crates/harness/a.rs",
                "git",
            ),
        ],
    )
}

#[tokio::test]
async fn cargo_reads_the_version_of_the_lock_file() {
    let bench = cargo();
    assert_eq!(bench.read("library:serde/a.rs").await.as_deref(), Ok("new"));
    assert_eq!(
        bench.read("library:serde@1.0.1/a.rs").await.as_deref(),
        Ok("old")
    );
    assert_eq!(
        bench.read("library:harness/a.rs").await.as_deref(),
        Ok("git")
    );
    assert_eq!(
        bench.read("library:rand@0.9.1/a.rs").await.as_deref(),
        Ok("nine")
    );
    let several = bench.read("library:rand/a.rs").await;
    let why = "There are several versions. Use one of library:rand@0.8.5, library:rand@0.9.1.";
    assert_eq!(several, Err(why.into()));
    let none = bench
        .read("library:tokio/a.rs")
        .await
        .expect_err("it is missing");
    assert!(
        none.contains("- Cargo: run_check with the check install"),
        "{none}"
    );
}

/// The files of a project and of the home folder, and a path that leads to one that holds `found`.
type Case = (
    &'static [(&'static str, &'static str)],
    &'static [(&'static str, &'static str)],
    &'static str,
);

const PLACES: &[Case] = &[
    (
        &[("web/package.json", "{}"), ("web/node_modules/@types/node/a.d.ts", "found")],
        &[],
        "library:@types/node/a.d.ts",
    ),
    (
        &[("go.mod", "require (\n\tgithub.com/Az/go v1.2.0 // indirect\n)")],
        &[("go/pkg/mod/github.com/!az/go@v1.2.0/in/a.go", "found")],
        "library:github.com/Az/go/in/a.go",
    ),
    (
        &[
            ("requirements.txt", ""),
            (".venv/lib/python3.13/site-packages/my_lib/in/a.py", "found"),
        ],
        &[],
        "library:my-lib/in/a.py",
    ),
    (
        &[("a.csproj", r#"<PackageReference Include="My.Lib" Version="2.0.0" />"#)],
        &[(".nuget/packages/my.lib/2.0.0/a.xml", "found"), (".nuget/packages/my.lib/1.0.0/a.xml", "")],
        "library:My.Lib/a.xml",
    ),
    (
        &[("composer.json", ""), ("vendor/a/b/c.php", "found")],
        &[],
        "library:a/b/c.php",
    ),
    (
        &[("Gemfile.lock", "GEM\n  specs:\n    rack (3.1.0)\n")],
        &[(".rbenv/versions/3.4.1/lib/ruby/gems/3.4.0/gems/rack-3.1.0/a.rb", "found")],
        "library:rack/a.rb",
    ),
    (
        &[("pubspec.lock", "packages:\n  http:\n    dependency: direct\n    source: hosted\n    version: \"1.2.3\"\n")],
        &[(".pub-cache/hosted/pub.dev/http-1.2.3/a.dart", "found")],
        "library:http/a.dart",
    ),
    (
        &[("mix.exs", ""), ("deps/plug/a.ex", "found")],
        &[],
        "library:plug/a.ex",
    ),
    (
        &[("Package.swift", ""), (".build/checkouts/nio/a.swift", "found")],
        &[],
        "library:nio/a.swift",
    ),
    (
        &[("CMakeLists.txt", ""), ("build/_deps/fmt-src/a.h", "found")],
        &[],
        "library:fmt/a.h",
    ),
    (
        &[("main.tf", ""), (".terraform/modules/vpc/main.tf", "found")],
        &[],
        "library:vpc/main.tf",
    ),
];

#[tokio::test]
async fn every_kind_of_project_has_its_own_places() {
    for (files, in_home, name) in PLACES {
        let bench = bench(files, in_home);
        assert_eq!(bench.read(name).await.as_deref(), Ok("found"), "{name}");
    }
}

/// Git ignores everything here that belongs to the library.
fn npm() -> Bench {
    bench(
        &[
            (".gitignore", "node_modules\ndist\n"),
            ("package.json", "{}"),
            ("node_modules/react/dist/a.js", "let hook = 1;"),
            ("node_modules/react/node_modules/b/a.js", "let hook = 2;"),
        ],
        &[],
    )
}

#[tokio::test]
async fn a_library_is_listed_and_searched() {
    let bench = npm();
    let (files, scope) = (bench.files(), run_scope());
    let query = ListQuery {
        folder: path("library:react"),
        levels: 9,
        only: vec!["*.js".into()],
        limit: 9,
    };
    let listing = files.list(&query, &scope).await.expect("it is there");
    let names: Vec<_> = listing
        .entries
        .iter()
        .map(|entry| entry.path.as_str())
        .collect();
    assert_eq!(names, ["library:react/dist/a.js"]);
    let query = SearchQuery {
        find: SearchFor::Text("hook".into()),
        folder: path("library:react/dist"),
        only: Vec::new(),
        limit: 9,
    };
    let result = files.search(&query, &scope).await.expect("it is there");
    assert_eq!(result.hits.len(), 1);
    assert_eq!(result.hits[0].path, path("library:react/dist/a.js"));
}

#[tokio::test]
async fn a_library_is_never_changed() {
    let bench = npm();
    let (files, scope) = (bench.files(), run_scope());
    let change = |name: &str| FileChange::Write {
        path: path(name),
        text: "x".into(),
        expected: Expected::Missing,
    };
    let both = [change("new.js"), change("library:react/new.js")];
    let refused = files
        .change(&both, &scope)
        .await
        .expect_err("it is refused");
    assert!(
        matches!(&refused.problems[..], [(_, FileError::Library(_))]),
        "{refused:?}"
    );
    let made = files.change(&both[..1], &scope).await;
    assert!(
        matches!(made.as_deref(), Ok([Fact::FileChanged { .. }])),
        "{made:?}"
    );
}

#[tokio::test]
async fn a_name_cannot_lead_anywhere_else() {
    let bench = bench(
        &[("package.json", "{}"), ("node_modules/a/b.js", "")],
        &[("secret/key", "secret")],
    );
    for name in [
        "library:*/b.js",
        "library:",
        "library:a",
        "library:{name}/b.js",
        "library:/b.js",
    ] {
        assert!(bench.read(name).await.is_err(), "{name}");
    }
    #[cfg(unix)]
    {
        let link = bench.disk.folder().join("node_modules/a/out");
        std::os::unix::fs::symlink(bench.home.path(), link).expect("it is writable");
        let out = bench.read("library:a/out/secret/key").await;
        assert!(out.is_err(), "{out:?}");
    }
    let libraries = Libraries::new(bench.disk.clone(), bench.home.path().into(), |_| None);
    let found = libraries.find("a/b.js", &CancellationToken::new());
    assert!(found
        .expect("it is there")
        .files
        .folder()
        .ends_with("node_modules/a"));
}
