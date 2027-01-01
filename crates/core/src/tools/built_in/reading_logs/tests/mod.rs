//! Reading logs of different programs.

use std::{io::Write, sync::Arc};

use flate2::{write::GzEncoder, Compression};
use serde_json::{json, Value};
use tempfile::TempDir;

use super::{times::time_in, ReadLog};
use crate::{
    protocol::{RunScope, ToolOutcome},
    test_support::{new_folder, put, run_scope},
    tools::{KeptOutputs, TypedTool},
};

const JAVA: &str = "2026-12-31 14:00:01,120 INFO  [main] shop.App - started in 1.2 s
2026-12-31 14:05:09,001 ERROR [http-1] shop.Orders - order 17 failed
java.lang.NullPointerException: no price
\tat shop.Cart.total(Cart.java:42)
Caused by: shop.NoPrice: item 9
\tat shop.Prices.of(Prices.java:7)
2026-12-31 14:06:00,500 WARN  [main] shop.Pool - 3 of 10 connections are used
2026-12-31 15:10:00,000 ERROR [http-2] shop.Orders - order 23 failed
java.lang.NullPointerException: no price
\tat shop.Cart.total(Cart.java:42)
Caused by: shop.NoPrice: item 11
\tat shop.Prices.of(Prices.java:7)
";

struct Bench {
    folder: TempDir,
    outputs: Arc<KeptOutputs>,
    scope: RunScope,
}

fn bench(log: &str) -> Bench {
    let folder = new_folder();
    put(folder.path(), "app.log", log);
    Bench {
        folder,
        outputs: Arc::default(),
        scope: run_scope(),
    }
}

impl Bench {
    async fn read(&self, arguments: Value) -> String {
        let arguments = serde_json::from_value(arguments).expect("they are correct");
        let tool = ReadLog::new(self.folder.path().into(), self.outputs.clone());
        match tool.run(arguments, &self.scope).await {
            ToolOutcome::Done { text, .. } | ToolOutcome::Failed { text, .. } => text,
            ToolOutcome::Stopped { .. } => panic!("nobody stopped it"),
        }
    }
}

#[tokio::test]
async fn the_same_errors_are_shown_once_with_their_stack() {
    let bench = bench(JAVA);
    let text = bench.read(json!({ "path": "app.log" })).await;
    let start = "app.log, 12 lines. From 2026-12-31 14:00:01 to 2026-12-31 15:10:00: 2 errors and 1 warnings. Each kind \
                 once:\n\n1. error, 2 times, from line 2 (2026-12-31 14:05:09) to line 8 (2026-12-31 15:10:00):\n";
    assert!(text.starts_with(start), "{text}");
    assert!(
        text.contains("\tat shop.Prices.of(Prices.java:7)\n\n2. warning, once, in line 7"),
        "{text}"
    );
    assert!(!text.contains("started"), "{text}");
}

#[tokio::test]
async fn times_words_and_lines_choose_what_is_shown() {
    let bench = bench(JAVA);
    let text = bench
        .read(json!({ "path": "app.log", "from": "15:00", "level": "any" }))
        .await;
    assert!(text.contains("1 errors and 0 warnings"), "{text}");
    let text = bench
        .read(json!({ "path": "app.log", "to": "2026-12-31 14:05", "find": "ORDERS" }))
        .await;
    assert!(
        text.contains("1 entries match:\n2: 2026-12-31 14:05:09,001 ERROR"),
        "{text}"
    );
    let text = bench
        .read(json!({ "path": "app.log", "lines": { "from": 3, "to": 4 } }))
        .await;
    assert_eq!(
        text,
        "app.log:\n3: java.lang.NullPointerException: no price\n4: \tat shop.Cart.total(Cart.java:42)"
    );
    let text = bench
        .read(json!({ "path": "app.log", "from": "yesterday" }))
        .await;
    assert!(text.starts_with("yesterday is no time."), "{text}");
    let text = bench
        .read(json!({ "path": "app.log", "find": "nothing" }))
        .await;
    assert!(text.contains("Nothing in it fits."), "{text}");
}

#[tokio::test]
async fn json_and_python_logs_are_understood() {
    let pino = r#"{"level":30,"time":1798725909000,"msg":"ready"}
{"level":50,"time":1798725910000,"msg":"request 7 failed","err":{"message":"no price","stack":"Error: no price\n    at total (cart.js:4:9)"}}
"#;
    let text = bench(pino).read(json!({ "path": "app.log" })).await;
    assert!(text.contains("1 errors"), "{text}");
    assert!(text.contains("1. error, once, in line 2 (2026-12-31 14:05:10):\nrequest 7 failed\nError: no price\n    at total"), "{text}");

    let python = "working\nTraceback (most recent call last):\n  File \"a.py\", line 3, in <module>\nValueError: bad 12\ngoing on\n";
    let text = bench(python).read(json!({ "path": "app.log" })).await;
    assert!(text.contains("1 errors"), "{text}");
    assert!(
        text.ends_with("line 3, in <module>\nValueError: bad 12"),
        "{text}"
    );
}

#[tokio::test]
async fn packed_logs_and_outputs_are_read_and_nothing_outside() {
    let bench = bench("");
    let mut packed = GzEncoder::new(Vec::new(), Compression::fast());
    packed.write_all(JAVA.as_bytes()).expect("memory works");
    put(
        bench.folder.path(),
        "old.log.gz",
        packed.finish().expect("memory works"),
    );
    let text = bench.read(json!({ "path": "old.log.gz" })).await;
    assert!(text.contains("2 errors"), "{text}");

    let number = bench
        .outputs
        .keep(bench.scope.conversation, "serve".into(), JAVA);
    let text = bench.read(json!({ "output": number })).await;
    assert!(text.starts_with("serve, 12 lines."), "{text}");

    std::os::unix::fs::symlink("/etc/hosts", bench.folder.path().join("link")).expect("it is ours");
    let text = bench.read(json!({ "path": "link" })).await;
    assert_eq!(text, "link leads out of the workspace.");
    let text = bench.read(json!({})).await;
    assert_eq!(text, "Say either path or output.");
}

#[test]
fn times_of_usual_programs_are_found() {
    let table = [
        ("2026-12-31T14:05:09.123Z boot", Some("2026-12-31 14:05:09")),
        (
            "2026/12/31 14:05:09 [error] 7#7: gone",
            Some("2026-12-31 14:05:09"),
        ),
        (
            r#"1.2.3.4 - - [31/Dec/2026:14:05:09 +0000] "GET /""#,
            Some("2026-12-31 14:05:09"),
        ),
        ("Jan  2 14:05:09 host app[3]: x", Some("01-02 14:05:09")),
        ("[14:05:09] compiled", Some("14:05:09")),
        ("nothing at 7", None),
    ];
    for (line, expected) in table {
        assert_eq!(time_in(line).as_deref(), expected, "{line}");
    }
}

#[tokio::test]
#[ignore = "takes a few seconds"]
async fn a_very_large_log_is_read_in_seconds() {
    let bench = bench(&JAVA.repeat(20_000));
    let start = std::time::Instant::now();
    let text = bench.read(json!({ "path": "app.log" })).await;
    assert!(text.contains("40000 errors"), "{text}");
    println!("{:?}", start.elapsed());
}
