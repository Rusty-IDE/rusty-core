//! Reading errors and numbers of tests. The texts were printed by the real programs, except where a test says so.

use crate::tools::built_in::checking::errors::{problems, test_count, TestCount};

/// The problems as `file:line message`, with `(warning)` behind a warning.
fn read(output: &str) -> Vec<String> {
    let shown = problems(output).into_iter().map(|problem| {
        let line = problem
            .line
            .map_or_else(|| "?".into(), |line| line.to_string());
        let warning = if problem.is_warning { " (warning)" } else { "" };
        format!("{}:{line} {}{warning}", problem.file, problem.message)
    });
    shown.collect()
}

fn count(output: &str) -> Option<(usize, usize)> {
    test_count(output).map(|TestCount { ran, failed }| (ran, failed))
}

const VITEST: &str = "
 ❯ a.test.ts (2 tests | 1 failed) 4ms
     × adds two 3ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 1 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  a.test.ts > sum > adds two
AssertionError: expected 2 to be 3 // Object.is equality

- Expected
+ Received

- 3
+ 2

 ❯ a.test.ts:2:64
      1| import { test, expect, describe } from \"vitest\";

 Test Files  1 failed (1)
      Tests  1 failed | 1 passed (2)
   Start at  22:05:46
";

const CARGO: &str = "running 2 tests
test tests::fine ... ok
test tests::adds ... FAILED

failures:

---- tests::adds stdout ----

thread 'tests::adds' (1863662) panicked at src/lib.rs:3:33:
assertion `left == right` failed: sum
  left: -1
 right: 3
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    tests::adds

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
";

const PYTEST: &str = "    def test_adds():
>       assert helper() == 2
E       assert 1 == 2
E        +  where 1 = helper()

tests/test_a.py:4: AssertionError
_________________________________ test_raises __________________________________

    def test_raises():
>       raise ValueError(\"bad\")
E       ValueError: bad

tests/test_a.py:7: ValueError
=========================== short test summary info ============================
FAILED tests/test_a.py::test_adds - assert 1 == 2
FAILED tests/test_a.py::test_raises - ValueError: bad
========================= 2 failed, 1 passed in 0.06s ==========================
";

#[test]
fn tests_that_failed_are_read() {
    assert_eq!(
        read(VITEST),
        ["a.test.ts:2 sum > adds two: AssertionError: expected 2 to be 3 // Object.is equality"]
    );
    assert_eq!(
        read(CARGO),
        ["src/lib.rs:3 tests::adds: assertion `left == right` failed: sum, left: -1, right: 3"]
    );
    assert_eq!(
        read(PYTEST),
        [
            "tests/test_a.py:4 test_adds: assert 1 == 2",
            "tests/test_a.py:7 test_raises: ValueError: bad"
        ]
    );
    // Written from the documentation of Jest.
    let jest = "FAIL src/a.test.js\n  ● sum › adds\n\n    expect(received).toBe(expected)\n\n    \
                at check (node_modules/expect/a.js:1:2)\n    at Object.<anonymous> (src/a.test.js:3:17)\n";
    assert_eq!(
        read(jest),
        ["src/a.test.js:3 sum › adds: expect(received).toBe(expected)"]
    );
}

#[test]
fn errors_of_compilers_are_read() {
    let rust = "error[E0308]: mismatched types\n --> src/lib.rs:1:21\n  |\n1 | pub fn a() -> i32 { \"x\" }\n\n\
                warning: function `unused` is never used\n --> src/b.rs:1:4\n  |\n\
                warning: `rs` (lib) generated 1 warning\n";
    assert_eq!(
        read(rust),
        [
            "src/lib.rs:1 mismatched types",
            "src/b.rs:1 function `unused` is never used (warning)"
        ]
    );
    assert_eq!(
        read("ts/a.ts(1,7): error TS2322: Type 'string' is not assignable to type 'number'.\n"),
        ["ts/a.ts:1 error TS2322: Type 'string' is not assignable to type 'number'."]
    );
    let java = "[ERROR] /w/A.java:[1,39] cannot find symbol\n  symbol:   variable missing\n  location: class x.A\n\
                [ERROR] /w/A.java:[1,39] cannot find symbol\n[ERROR]   symbol:   variable missing\n[ERROR]   \
                location: class x.A\n";
    assert_eq!(
        read(java),
        ["/w/A.java:1 cannot find symbol, symbol:   variable missing, location: class x.A"]
    );
    let swift = "/w/a.swift:3:69: error: use of 'add'\n1 | import XCTest\n/w/b.swift:1:13: note: 'add' declared here\n";
    assert_eq!(read(swift), ["/w/a.swift:3 error: use of 'add'"]);
    let ruff = "tests/a.py:1:8: F401 [*] `os` imported but unused\nF841 Unused\n  --> b.py:2:3\n";
    assert_eq!(
        read(ruff),
        [
            "tests/a.py:1 F401 [*] `os` imported but unused",
            "b.py:2 Unused"
        ]
    );
}

/// These follow the documentation of the programs.
#[test]
fn errors_of_programs_that_are_not_installed_here_are_read() {
    let kotlin = "e: file:///w/A.kt:3:5 Unresolved reference: x\nw: /w/B.kt: (4, 1): unused\n";
    assert_eq!(
        read(kotlin),
        [
            "/w/A.kt:3 Unresolved reference: x",
            "/w/B.kt:4 unused (warning)"
        ]
    );
    let eslint = "\n/w/a.js\n  3:10  error  'x' is defined but never used  no-unused-vars\n  4:1  warning  no\n\n✖ 2\n";
    assert_eq!(
        read(eslint),
        [
            "/w/a.js:3 'x' is defined but never used  no-unused-vars",
            "/w/a.js:4 no (warning)"
        ]
    );
    assert_eq!(
        read("./main.go:10:2: undefined: x\n"),
        ["./main.go:10 undefined: x"]
    );
}

#[test]
fn an_unknown_program_is_read_by_its_places() {
    let ruby = "  1) Failure:\nA#test_a [rb/a_test.rb:3]:\nExpected: 3\n  Actual: 2\n";
    assert_eq!(read(ruby), ["rb/a_test.rb:3 A#test_a [rb/a_test.rb:3]:"]);
    let elixir = "** (CompileError) undefined variable\n  lib/a.ex:12\n";
    assert_eq!(
        read(elixir),
        ["lib/a.ex:12 ** (CompileError) undefined variable"]
    );
    let php = "PHP Parse error: unexpected x in src/A.php on line 7\n";
    assert_eq!(
        read(php),
        ["src/A.php:7 PHP Parse error: unexpected x in src/A.php on line 7"]
    );
    let python = "  File \"a/b.py\", line 3, in run\n    x()\n";
    assert_eq!(read(python), ["a/b.py:3 File \"a/b.py\", line 3, in run"]);
    assert_eq!(read("All good at 12:30, version 1.2:3\n"), [""; 0]);
}

#[test]
fn the_number_of_tests_is_read() {
    assert_eq!(count(VITEST), Some((2, 1)));
    assert_eq!(count(&CARGO.repeat(2)), Some((4, 2)));
    assert_eq!(count(PYTEST), Some((3, 2)));
    let swift = "\t Executed 2 tests, with 1 failure (0 unexpected) in 0.1 (0.1) seconds\n";
    assert_eq!(count(&swift.repeat(3)), Some((2, 1)));
    for (output, expected) in [
        ("Tests:       1 failed, 2 skipped, 3 passed, 6 total", Some((4, 1))),
        ("================ 5 passed, 1 warning in 0.10s ================", Some((5, 0))),
        ("[INFO] Tests run: 3, Failures: 0, Errors: 0, Skipped: 0, Time elapsed: 1 s -- in x.A\n[ERROR] Tests run: 3, Failures: 1, Errors: 1, Skipped: 0\n", Some((3, 2))),
        ("\t Executed 2 tests, with 1 failure (0 unexpected) in 0.1 (0.1) seconds", Some((2, 1))),
        ("12 examples, 1 failure", Some((12, 1))),
        ("3 doctests, 5 tests, 0 failures", None),
        ("5 tests, 0 failures", Some((5, 0))),
        ("1 runs, 1 assertions, 1 failures, 0 errors, 0 skips", Some((1, 1))),
        ("Ran 4 tests in 0.1s", Some((4, 0))),
        ("OK (12 tests, 30 assertions)", Some((12, 0))),
        ("Tests: 5, Assertions: 9, Failures: 2.", Some((5, 2))),
        ("Failed!  - Failed:     1, Passed:     4, Skipped:     0, Total:     5", Some((5, 1))),
        ("compiled well", None),
        // The file could not be loaded, which is a failure and not a filter that fits nothing.
        (" Test Files  1 failed (1)\n      Tests  no tests\n", None),
    ] {
        assert_eq!(count(output), expected, "{output}");
    }
}

#[test]
fn a_run_without_tests_is_recognised() {
    for output in [
        "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out",
        " Test Files  1 skipped (1)\n      Tests  2 skipped (2)\n",
        "No test files found, exiting with code 1",
        "============================ 3 deselected in 0.01s =============================",
        "ok  \tx/a\t0.2s [no tests to run]",
        "[INFO] --- surefire:3.2.5:test (default-test) @ jv ---\n[INFO] BUILD SUCCESS",
        "> No tests found for given includes: [*A](--tests filter)",
        "No test matches the given testcase filter `x` in a.dll",
        "Ran 0 tests in 0.000s",
        "No tests were found!!!",
    ] {
        assert_eq!(count(output), Some((0, 0)), "{output}");
    }
    let some = "ok  \tx/a\t0.2s [no tests to run]\nok  \tx/b\t0.2s\n";
    assert_eq!(count(some), None);
}
