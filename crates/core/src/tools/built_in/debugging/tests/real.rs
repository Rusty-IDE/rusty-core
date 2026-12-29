//! The real debuggers, on a small program that forgets the first number. Each has to stop in it and read the sum.
//!
//! Run them with `cargo test -p rusty-core --lib real_debugger -- --ignored`.

use std::process::Command;

use serde_json::json;

use super::{bench, open, Bench};
use crate::{protocol::Approval, test_support::put};

const JAVA: &str = "public class App {
  static int total(int[] v) {
    int sum = 0;
    for (int i = 1; i < v.length; i++) sum += v[i];
    return sum;
  }
  public static void main(String[] a) throws Exception {
    Thread.sleep(1500);
    System.out.println(\"total \" + total(new int[] {5, 6, 7}));
  }
}";

const JAVASCRIPT: &str = "function total(v) {
  let sum = 0;
  for (let i = 1; i < v.length; i++) sum += v[i];
  return sum;
}
setTimeout(() => console.log('total', total([5, 6, 7])), 1500);
";

const PYTHON: &str = "import time
def total(v):
    sum = 0
    for i in range(1, len(v)):
        sum += v[i]
    return sum
time.sleep(1.5)
print('total', total([5, 6, 7]))
";

fn has(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "{part} is missing in:\n{text}");
    }
}

fn java() -> Bench {
    let bench = bench(Approval::Once);
    put(bench.folder.path(), "App.java", JAVA);
    let mut javac = Command::new("javac");
    let compiled = javac
        .args(["-g", "App.java"])
        .current_dir(bench.folder.path());
    assert!(compiled.status().expect("javac is there").success());
    bench
}

#[tokio::test]
#[ignore = "needs a JDK"]
async fn real_debugger_of_java() {
    let bench = java();
    let say = ["stop at App:5", "run", "locals", "print v.length", "where"];
    let text = bench
        .done(json!({ "open": open("jdb", &["App"]), "say": say }))
        .await;
    has(
        &text,
        &["Breakpoint hit", "sum = 13", "v.length = 3", "App.main"],
    );
    let text = bench.done(json!({ "say": ["cont"] })).await;
    has(&text, &["total 13", "The debugger has ended"]);
}

#[tokio::test]
#[ignore = "needs a JDK"]
async fn real_debugger_attached_to_java() {
    let bench = java();
    let waits = "-agentlib:jdwp=transport=dt_socket,server=y,suspend=y,address=5077";
    let mut java = Command::new("java");
    let server = java.args([waits, "App"]).current_dir(bench.folder.path());
    let mut server = server.spawn().expect("java is there");
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    let say = ["stop in App.total", "cont", "dump v"];
    let text = bench
        .done(json!({ "open": open("jdb", &["-attach", "5077"]), "say": say }))
        .await;
    has(&text, &["Breakpoint hit", "5, 6, 7"]);
    bench.done(json!({ "close": true })).await;
    // Closing the debugger lets the program go on.
    let ended = server.wait().expect("it is ours");
    assert!(ended.success());
}

#[tokio::test]
#[ignore = "needs Node"]
async fn real_debugger_of_javascript() {
    let bench = bench(Approval::Once);
    put(bench.folder.path(), "app.js", JAVASCRIPT);
    let say = ["setBreakpoint('app.js', 4)", "cont", "exec('sum')", "bt"];
    let text = bench
        .done(json!({ "open": open("node", &["inspect", "app.js"]), "say": say }))
        .await;
    has(
        &text,
        &["break in app.js:4", "<< exec('sum')\n13", "total app.js:4"],
    );
}

#[tokio::test]
#[ignore = "needs Node"]
async fn real_debugger_attached_to_javascript() {
    let bench = bench(Approval::Once);
    put(bench.folder.path(), "app.js", JAVASCRIPT);
    let mut node = Command::new("node");
    let server = node.args(["--inspect-brk=127.0.0.1:9277", "app.js"]);
    let server = server.current_dir(bench.folder.path());
    let mut server = server.spawn().expect("node is there");
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    let say = ["setBreakpoint('app.js', 4)", "cont", "exec('sum')"];
    let attach = open("node", &["inspect", "127.0.0.1:9277"]);
    let text = bench.done(json!({ "open": attach, "say": say })).await;
    has(&text, &["break in app.js:4", "<< exec('sum')\n13"]);
    bench.done(json!({ "close": true })).await;
    // Closing the debugger lets the program go on.
    let ended = server.wait().expect("it is ours");
    assert!(ended.success());
}

#[tokio::test]
#[ignore = "needs Python"]
async fn real_debugger_of_python() {
    let bench = bench(Approval::Once);
    put(bench.folder.path(), "app.py", PYTHON);
    let say = ["b 6", "c", "p sum, v", "c"];
    let text = bench
        .done(json!({ "open": open("python3", &["-m", "pdb", "app.py"]), "say": say }))
        .await;
    has(&text, &["-> return sum", "(13, [5, 6, 7])", "total 13"]);
}
