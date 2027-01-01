//! Which profiler is used, and real ones on small programs in which one function takes the time.

use std::{collections::HashMap, process::Command, sync::Arc};

use serde_json::{json, Value};
use tempfile::TempDir;

use super::{
    profilers::{profiler_for, Measure},
    Profile,
};
use crate::{
    protocol::{RunScope, ToolOutcome},
    test_support::{new_folder, put, run_scope},
    tools::{built_in::running::Program, LocalCommands, TypedTool},
};

fn program(program: &str, arguments: &[&str]) -> Program {
    let value = json!({ "program": program, "arguments": arguments });
    serde_json::from_value(value).expect("it is correct")
}

#[test]
fn the_profiler_of_the_language_is_used() {
    let table = [
        ("python3.12", &["a.py"][..], "cProfile"),
        ("/usr/bin/node", &["a.js"], "the CPU profiler of Node"),
        ("java", &["App"], "Flight Recorder"),
        ("go", &["test", "./cart"], "the profiler of Go"),
        ("dotnet", &["app.dll"], "dotnet-trace"),
        ("ruby", &["a.rb"], "StackProf"),
    ];
    for (name, arguments, expected) in table {
        let found = profiler_for(&program(name, arguments), Measure::Time);
        assert_eq!(found.expect("it is known").name, expected, "{name}");
    }
    for name in ["cargo", "npx", "./mvnw", "php", "go"] {
        let found = profiler_for(&program(name, &["run"]), Measure::Time);
        let text = found.expect_err("it only starts others");
        assert!(text.contains("cannot be measured itself."), "{text}");
    }
}

#[test]
fn the_words_in_braces_are_filled_in() {
    let run = program("go", &["test", "{data}"]);
    let profiler = profiler_for(&run, Measure::Time).expect("it is known");
    let plan = profiler.plan(&run, HashMap::from([("{data}", "/tmp/d".into())]));
    assert_eq!(
        plan.run.in_one_line(),
        "go test {data} -cpuprofile /tmp/d -o /tmp/d.test",
        "what the model wrote stays"
    );
    let report = plan.report.expect("it has one");
    assert_eq!(
        report.in_one_line(),
        "go tool pprof -top -nodecount=30 /tmp/d"
    );
}

struct Bench {
    folder: TempDir,
    scope: RunScope,
}

fn bench(file: &str, text: &str) -> Bench {
    let folder = new_folder();
    put(folder.path(), file, text);
    Bench {
        folder,
        scope: run_scope(),
    }
}

impl Bench {
    async fn call(&self, run: Value, measure: &str) -> ToolOutcome {
        let commands = Arc::new(LocalCommands::new(self.folder.path().into(), None));
        let tool = Profile::new(commands, Arc::default());
        let arguments = json!({ "run": run, "measure": measure, "time_limit_seconds": 60 });
        let arguments = serde_json::from_value(arguments).expect("they are correct");
        tool.run(arguments, &self.scope).await
    }

    /// The line of the report that is about `name`.
    async fn line_about(&self, name: &str, run: &[&str], measure: &str) -> String {
        let run = json!({ "program": run[0], "arguments": run[1..] });
        let outcome = self.call(run, measure).await;
        let ToolOutcome::Done { text, .. } = outcome else {
            panic!("{outcome:?}");
        };
        let found = text.lines().find(|line| line.contains(name));
        found
            .unwrap_or_else(|| panic!("{name} is missing in:\n{text}"))
            .into()
    }
}

#[tokio::test]
async fn a_profiler_that_is_not_there_is_explained() {
    let outcome = bench("a.rb", "")
        .call(json!({ "program": "./ruby" }), "time")
        .await;
    let ToolOutcome::Failed { text, .. } = outcome else {
        panic!("{outcome:?}");
    };
    assert!(
        text.starts_with("StackProf gave no report. It needs the gem stackprof."),
        "{text}"
    );
}

#[tokio::test]
#[ignore = "needs Python"]
async fn real_profiler_of_python() {
    let bench = bench(
        "a.py",
        "def slow():\n    s = 0\n    for i in range(3000000): s += i\n    return s\nkept = ['x' * 1000 + str(i) for i in range(5000)]\nslow()\n",
    );
    bench
        .line_about("(slow)", &["python3", "a.py"], "time")
        .await;
    let line = bench
        .line_about("a.py:5", &["python3", "a.py"], "memory")
        .await;
    assert!(line.trim().starts_with("5."), "{line}");
}

#[tokio::test]
#[ignore = "needs Node"]
async fn real_profiler_of_node() {
    let bench = bench(
        "a.js",
        "function slow() { let s = 0; for (let i = 0; i < 3e8; i++) s += i % 7; return s }\nfunction keeps() { return Array.from({ length: 3e5 }, (_, i) => ({ i })) }\nglobalThis.kept = keeps(); slow();\nconsole.log(globalThis.kept.length)\n",
    );
    let line = bench.line_about("slow  ", &["node", "a.js"], "time").await;
    assert!(line.ends_with("a.js:1"), "{line}");
    bench
        .line_about("a.js:2", &["node", "a.js"], "memory")
        .await;
}

#[tokio::test]
#[ignore = "needs a JDK of version 21"]
async fn real_profiler_of_java() {
    let bench = bench(
        "App.java",
        "public class App { static double slow(int n) { double s = 0; for (int i = 0; i < n; i++) s += Math.sqrt(i); return s; }\n static int makes() { int n = 0; for (int i = 0; i < 300000; i++) n += new byte[1000].length; return n; }\n public static void main(String[] a) { double t = 0; for (int i = 0; i < 30; i++) t += slow(50000000) + makes(); System.out.println(t); } }",
    );
    let compiled = Command::new("javac")
        .arg("App.java")
        .current_dir(bench.folder.path())
        .status();
    assert!(compiled.expect("javac is there").success());
    bench.line_about("App.slow", &["java", "App"], "time").await;
    bench
        .line_about("App.makes", &["java", "App"], "memory")
        .await;
}

#[tokio::test]
#[ignore = "needs a C compiler"]
async fn real_profiler_of_a_compiled_program() {
    let bench = bench(
        "a.c",
        "#include <stdio.h>\n__attribute__((noinline)) double slow(long n) { double s = 0; for (long i = 0; i < n; i++) s += i % 7 * 0.5; return s; }\nint main() { double t = 0; for (int j = 0; j < 150; j++) t += slow(10000000 + j); printf(\"%f\\n\", t); return 0; }\n",
    );
    let compile = ["-O1", "-g", "a.c", "-o", "measured_by_a_test"];
    let compiled = Command::new("cc")
        .args(compile)
        .current_dir(bench.folder.path())
        .status();
    assert!(compiled.expect("a compiler is there").success());
    bench
        .line_about("slow", &["./measured_by_a_test"], "time")
        .await;
    bench
        .line_about("resident set size", &["./measured_by_a_test"], "memory")
        .await;
}
