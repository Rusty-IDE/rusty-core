//! Reading, listing and searching.

use tokio_util::sync::CancellationToken;

use super::project::{everywhere, names, owned, places, text_of};
use crate::{
    test_support::{path, project, put, run_scope},
    tools::{FileError, Files, ListQuery, SearchFor, SearchQuery},
};

#[tokio::test]
async fn only_text_of_a_reasonable_size_is_read() {
    let (folder, files) = project(&[("notes.txt", "hello"), ("src/lib.rs", "")]);
    put(folder.path(), "picture.png", "a\0b");
    put(folder.path(), "latin.txt", [b'c', 0xE9]);
    put(folder.path(), "huge.txt", vec![b'x'; 10 * 1024 * 1024 + 1]);
    let folder_problem = FileError::Unavailable("it is a folder".into());
    let table = [
        ("notes.txt", Ok("hello".to_owned())),
        ("missing.txt", Err(FileError::NotFound)),
        ("missing/file.txt", Err(FileError::NotFound)),
        ("src", Err(folder_problem)),
        ("picture.png", Err(FileError::NotText)),
        ("latin.txt", Err(FileError::NotText)),
        ("huge.txt", Err(FileError::TooLarge)),
    ];
    for (name, expected) in table {
        assert_eq!(text_of(&files, name).await, expected, "{name}");
    }
}

#[tokio::test]
async fn equal_text_has_an_equal_version() {
    let (_folder, files) = project(&[("a", "same"), ("b", "same"), ("c", "other")]);
    let mut versions = Vec::new();
    for name in ["a", "b", "c"] {
        versions.push(files.read(&path(name)).await.expect("it exists").version);
    }
    assert_eq!(versions[0], versions[1]);
    assert_ne!(versions[0], versions[2]);
}

#[tokio::test]
#[cfg(unix)]
async fn a_link_never_leads_outside() {
    let (outside, _) = project(&[("secret.txt", "needle")]);
    let (folder, files) = project(&[("inside.txt", "needle")]);
    std::os::unix::fs::symlink(outside.path(), folder.path().join("link")).expect("it is new");
    assert_eq!(
        text_of(&files, "link/secret.txt").await,
        Err(FileError::Outside)
    );
    assert_eq!(
        text_of(&files, "link/new.txt").await,
        Err(FileError::Outside)
    );
    assert_eq!(places(&files, "needle").await, ["inside.txt:1"]);
    assert_eq!(names(&files, ".", 2, &[]).await, ["inside.txt"]);
}

#[tokio::test]
async fn a_folder_is_listed_to_the_level_and_pattern_asked_for() {
    let files = [
        "readme.md",
        "src/lib.rs",
        "src/run/mod.rs",
        "src/run/mod.test.ts",
    ];
    let (_folder, files) = project(&files.map(|name| (name, "")));
    let table: [(&str, usize, &[&str], &[&str]); 7] = [
        (".", 1, &[], &["readme.md", "src/"]),
        (
            ".",
            2,
            &[],
            &["readme.md", "src/", "src/lib.rs", "src/run/"],
        ),
        ("src", 1, &[], &["src/lib.rs", "src/run/"]),
        (".", 9, &["*.rs"], &["src/lib.rs", "src/run/mod.rs"]),
        ("src", 9, &["run/**/*.{ts,tsx}"], &["src/run/mod.test.ts"]),
        (".", 9, &["*.md", "lib.rs"], &["readme.md", "src/lib.rs"]),
        ("src/lib.rs", 1, &[], &["src/lib.rs"]),
    ];
    for (folder, levels, only, expected) in table {
        let names = names(&files, folder, levels, only).await;
        assert_eq!(names, expected, "{folder} {levels} {only:?}");
    }
}

#[tokio::test]
async fn ignored_generated_and_hidden_folders_are_skipped() {
    let (_folder, files) = project(&[
        (".git/config", "needle"),
        (".gitignore", "/out/\n*.log\n"),
        (".github/ci.yml", "needle"),
        (".cache/data", "needle"),
        ("out/result", "needle"),
        ("run.log", "needle"),
        ("web/node_modules/library.js", "needle"),
        ("web/app.js", "needle"),
    ]);
    assert_eq!(
        places(&files, "needle").await,
        [".github/ci.yml:1", "web/app.js:1"]
    );
    let shown = [".github/", ".gitignore", "web/"];
    assert_eq!(names(&files, ".", 1, &[]).await, shown);
}

#[tokio::test]
async fn a_repository_the_workspace_ignores_follows_its_own_rules() {
    let (_folder, files) = project(&[
        (".git/config", ""),
        (".gitignore", "/*\n"),
        ("service/.git/config", ""),
        ("service/.gitignore", "*.log\n"),
        ("service/app.rs", "needle"),
        ("service/app.log", "needle"),
        ("group/client/.git/config", ""),
        ("group/client/app.ts", "needle"),
    ]);
    let expected = ["group/client/app.ts:1", "service/app.rs:1"];
    assert_eq!(places(&files, "needle").await, expected);
}

#[tokio::test]
async fn a_search_finds_a_text_or_a_pattern_and_counts_what_it_leaves_out() {
    let (_folder, files) = project(&[("a.rs", "f(x)\nf[x]\nF(x)"), ("b.md", "f(x)")]);
    let table = [
        (SearchFor::Text("f(x)".into()), 9, &[][..], (3, 0)),
        (SearchFor::Pattern("f.x".into()), 9, &[], (4, 0)),
        (SearchFor::Pattern("f.x".into()), 1, &[], (1, 3)),
        (SearchFor::Text("f(x)".into()), 9, &["*.md"], (1, 0)),
    ];
    for (find, limit, only, expected) in table {
        let query = SearchQuery {
            limit,
            only: owned(only),
            ..everywhere(find.clone())
        };
        let found = files
            .search(&query, &run_scope())
            .await
            .expect("the search works");
        assert_eq!(
            (found.hits.len(), found.left_out),
            expected,
            "{find:?} {only:?}"
        );
    }
}

#[tokio::test]
async fn a_very_long_line_is_shown_only_around_the_find() {
    let line = format!("{}needle{}", "é".repeat(3000), "x".repeat(3000));
    let (_folder, files) = project(&[("bundle.js", &line)]);
    let query = everywhere(SearchFor::Text("needle".into()));
    let found = files
        .search(&query, &run_scope())
        .await
        .expect("the search works");
    let text = &found.hits[0].text;
    assert!(text.contains("éneedlex") && text.starts_with('…') && text.ends_with('…'));
    assert_eq!(text.chars().count(), 502);
}

#[tokio::test]
async fn what_cannot_be_searched_is_an_error_and_not_an_empty_answer() {
    let (_folder, files) = project(&[("a.rs", "x")]);
    let good = everywhere(SearchFor::Text("x".into()));
    let bad_pattern = everywhere(SearchFor::Pattern("(".into()));
    let bad_names = SearchQuery {
        only: owned(&["{a"]),
        ..good.clone()
    };
    for query in [bad_pattern, bad_names] {
        let result = files.search(&query, &run_scope()).await;
        assert!(
            matches!(result, Err(FileError::BadPattern(_))),
            "{result:?}"
        );
    }
    let missing = SearchQuery {
        folder: path("missing"),
        ..good.clone()
    };
    assert_eq!(
        files.search(&missing, &run_scope()).await,
        Err(FileError::NotFound)
    );

    let stopped = run_scope();
    stopped.cancel.cancel();
    assert_eq!(
        files.search(&good, &stopped).await,
        Err(FileError::Cancelled)
    );
}

#[tokio::test]
async fn a_listing_says_how_much_it_leaves_out() {
    let (_folder, files) = project(&[("a", ""), ("b", ""), ("c", "")]);
    let query = ListQuery {
        folder: path("."),
        levels: 1,
        only: Vec::new(),
        limit: 2,
    };
    let listing = files
        .list(&query, &run_scope())
        .await
        .expect("the folder can be listed");
    assert_eq!((listing.entries.len(), listing.left_out), (2, 1));
}

/// The app uses the search of the tools, without a run.
#[tokio::test]
async fn the_app_finds_what_the_tools_find() {
    let (_folder, files) = project(&[("src/a.rs", "One one"), ("target/b.rs", "one")]);
    let cancel = CancellationToken::new();
    let all = files.all(&cancel).expect("the folder is ours");
    let all: Vec<_> = all.iter().map(|entry| entry.path.as_str()).collect();
    assert_eq!(all, ["src", "src/a.rs"]);
    let text = everywhere(SearchFor::Text("ONE".into()));
    let exact = everywhere(SearchFor::Pattern("(?-i)ONE".into()));
    let count = |query: SearchQuery| files.find(&query, &cancel).map(|found| found.hits.len());
    assert_eq!((count(text), count(exact)), (Ok(1), Ok(0)));
    cancel.cancel();
    assert_eq!(files.all(&cancel), Err(FileError::Cancelled));
}
