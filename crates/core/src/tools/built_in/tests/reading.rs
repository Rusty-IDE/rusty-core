//! `read_file`.

use serde_json::json;

use super::support::{call, done, failed, tools};
use crate::{
    protocol::{Fact, FilePart, ToolProblem},
    test_support::{
        fake_model::{fails, says},
        project,
    },
};

/// A file of so many lines. Line 400 is `fn needle`.
fn lines(count: usize) -> String {
    let line = |number| match number {
        400 => "fn needle() {}\n".to_owned(),
        number => format!("line {number}\n"),
    };
    (1..=count).map(line).collect()
}

/// The parts that were read.
fn parts(facts: &[Fact]) -> Vec<FilePart> {
    let part = |fact: &Fact| {
        let Fact::FileRead { part, .. } = fact else {
            panic!("it only reads: {fact:?}");
        };
        *part
    };
    facts.iter().map(part).collect()
}

fn part(from: u32, to: u32) -> FilePart {
    FilePart::Lines { from, to }
}

#[tokio::test]
async fn a_short_file_comes_back_whole_and_no_model_is_asked() {
    let (_folder, files) = project(&[("a.rs", "one\r\ntwo\n"), ("empty.rs", "")]);
    let model = says("");
    let tools = tools(&files, Some(model.clone()));
    let arguments = json!({ "path": "a.rs", "request": "everything" });
    let (text, facts) = done(call(&tools, "read_file", arguments).await);
    assert!(text.starts_with("File: a.rs (2 lines, version "), "{text}");
    assert!(text.ends_with(")\n[lines 1-2]\none\ntwo"), "{text}");
    assert_eq!(parts(&facts), [FilePart::Whole]);
    let (text, facts) = done(call(&tools, "read_file", json!({ "path": "empty.rs" })).await);
    assert!(
        text.starts_with("File: empty.rs (0 lines, version "),
        "{text}"
    );
    assert_eq!(parts(&facts), [FilePart::Whole]);
    assert!(model.questions().is_empty());
}

#[tokio::test]
async fn exact_lines_are_shown_without_asking_a_model() {
    let (_folder, files) = project(&[("long.rs", &lines(2500))]);
    let model = says("");
    let tools = tools(&files, Some(model.clone()));
    let table = [
        (
            json!({ "path": "long.rs", "start_line": 5, "end_line": 6 }),
            part(5, 6),
        ),
        (
            json!({ "path": "long.rs", "start_line": 2499 }),
            part(2499, 2500),
        ),
        (
            json!({ "path": "long.rs", "end_line": 2, "request": "x" }),
            part(1, 2),
        ),
        (json!({ "path": "long.rs", "start_line": 1 }), part(1, 2000)),
    ];
    for (arguments, expected) in table {
        let (_, facts) = done(call(&tools, "read_file", arguments.clone()).await);
        assert_eq!(parts(&facts), [expected], "{arguments}");
    }
    assert!(model.questions().is_empty());
    for (start, end) in [(6, 5), (2501, 2600)] {
        let arguments = json!({ "path": "long.rs", "start_line": start, "end_line": end });
        let (problem, text) = failed(call(&tools, "read_file", arguments).await);
        assert_eq!(problem, ToolProblem::BadArguments);
        assert!(text.contains("the file has 2500 lines"), "{text}");
    }
}

#[tokio::test]
async fn a_small_model_chooses_the_lines_of_a_long_file() {
    let (_folder, files) = project(&[("long.rs", &lines(500))]);
    let ranges =
        r#"Here: {"ranges":[{"from":499,"to":900},{"from":10,"to":12},{"from":12,"to":14}]}"#;
    let model = says(ranges);
    let arguments = json!({ "path": "long.rs", "request": "the needle" });
    let (text, facts) =
        done(call(&tools(&files, Some(model.clone())), "read_file", arguments).await);
    assert_eq!(parts(&facts), [part(10, 14), part(499, 500)]);
    assert!(text.contains("[lines 10-14]\nline 10\n"), "{text}");
    let question = &model.questions()[0];
    assert!(
        question.contains("Request: the needle") && question.contains("\n400: fn needle() {}\n")
    );
    assert!(model.was_asked_for_json());
}

#[tokio::test]
async fn lines_that_are_too_many_are_named_and_not_shown() {
    let (_folder, files) = project(&[("long.rs", &lines(3000))]);
    let model =
        says(r#"{"ranges":[{"from":1,"to":900},{"from":1000,"to":1500},{"from":2000,"to":2001}]}"#);
    let arguments = json!({ "path": "long.rs", "request": "all" });
    let (text, facts) = done(call(&tools(&files, Some(model)), "read_file", arguments).await);
    assert_eq!(parts(&facts), [part(1, 900), part(1000, 1099)]);
    assert!(
        text.contains("too long: lines 1100-1500, 2000-2001."),
        "{text}"
    );
}

#[tokio::test]
async fn without_help_of_a_model_the_words_of_the_request_decide() {
    let (_folder, files) = project(&[("long.rs", &lines(500))]);
    let broken = [
        None,
        Some(fails()),
        Some(says("no idea")),
        Some(says(r#"{"ranges":[]}"#)),
    ];
    for model in broken {
        let has_model = model.is_some();
        let tools = tools(&files, model);
        let arguments = json!({ "path": "long.rs", "request": "where is NEEDLE used" });
        let (text, facts) = done(call(&tools, "read_file", arguments).await);
        assert_eq!(parts(&facts), [part(392, 408)]);
        assert_eq!(
            text.contains("The small model did not help: "),
            has_model,
            "{text}"
        );
        let arguments = json!({ "path": "long.rs", "request": "something else" });
        let (text, facts) = done(call(&tools, "read_file", arguments).await);
        assert_eq!(parts(&facts), [part(1, 300)]);
        assert!(
            text.contains("No word of the request is in the file"),
            "{text}"
        );
    }
}

#[tokio::test]
async fn a_long_file_without_a_request_shows_its_start() {
    let (_folder, files) = project(&[("long.rs", &lines(301))]);
    let (text, facts) = done(
        call(
            &tools(&files, None),
            "read_file",
            json!({ "path": "long.rs" }),
        )
        .await,
    );
    assert_eq!(parts(&facts), [part(1, 300)]);
    assert!(
        text.contains("lines 301-301.") && text.contains("say in request what you need"),
        "{text}"
    );
}

/// A long file with two classes, each with a method `run`, and a function at the end.
fn classes() -> String {
    let class =
        |name: &str| format!("class {name}:\n    def run(self):\n        return '{name}'\n\n");
    let filler = "value = 1\n".repeat(400);
    format!(
        "{}{}{filler}def last_one():\n    return 1\n",
        class("First"),
        class("Second")
    )
}

#[tokio::test]
async fn code_is_read_by_its_name() {
    let arrow = "const other = 1;\nexport const Button = ({ text }) => {\n  return text;\n};\n";
    let (_folder, files) = project(&[("a.py", &classes()), ("b.tsx", arrow)]);
    let model = says("");
    let tools = tools(&files, Some(model.clone()));
    let table = [
        ("a.py", "First", vec![part(1, 3)]),
        ("a.py", "Second.run", vec![part(6, 7)]),
        ("a.py", "Second::run()", vec![part(6, 7)]),
        ("a.py", "run", vec![part(2, 3), part(6, 7)]),
        ("a.py", "last_one", vec![part(409, 410)]),
        ("b.tsx", "Button", vec![part(2, 4)]),
    ];
    for (path, name, expected) in table {
        let arguments = json!({ "path": path, "name": name, "request": "all of it" });
        let (_, facts) = done(call(&tools, "read_file", arguments).await);
        assert_eq!(parts(&facts), expected, "{name}");
    }
    assert!(model.questions().is_empty());
}

#[tokio::test]
async fn functions_inside_of_others_are_not_listed_as_names() {
    let code = "export const Button = ({ items }) => {\n  return items.map((item) => {\n    return item;\n  });\n};\n";
    let (_folder, files) = project(&[("b.tsx", code)]);
    let arguments = json!({ "path": "b.tsx", "name": "Link" });
    let (text, _) = done(call(&tools(&files, None), "read_file", arguments).await);
    let names = "Nothing here is called Link. The file has: Button.";
    assert!(text.contains(names), "{text}");
}

#[tokio::test]
async fn a_name_that_is_not_there_gives_the_names_that_are() {
    let short = "fn one() {}\n";
    let text = lines(500);
    let files = [("a.py", classes()), ("b.rs", short.into()), ("c.txt", text)];
    let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
    let (_folder, files) = project(&files);
    let tools = tools(&files, None);
    let read = async |path: &str, name: &str| {
        let arguments = json!({ "path": path, "name": name });
        done(call(&tools, "read_file", arguments).await)
    };

    let (text, facts) = read("a.py", "last").await;
    let names = "Nothing here is called last. The file has: First, Second, First.run, Second.run, last_one.";
    assert!(text.contains(names), "{text}");
    assert_eq!(parts(&facts), [part(401, 410)]);

    let (text, facts) = read("b.rs", "two").await;
    assert!(
        text.contains("The file has: one. This is the whole file."),
        "{text}"
    );
    assert_eq!(parts(&facts), [FilePart::Whole]);

    let (text, facts) = read("c.txt", "needle").await;
    assert!(text.contains("not known in this kind of file"), "{text}");
    assert_eq!(parts(&facts), [part(392, 408)]);
    let (text, _) = read("c.txt", "nowhere").await;
    assert!(text.contains("these are the first lines"), "{text}");
}
