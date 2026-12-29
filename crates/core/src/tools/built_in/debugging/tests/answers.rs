//! When a debugger has answered.

use crate::{
    test_support::command,
    tools::{built_in::debugging::known::has_answered, debugger_of, Debugger},
};

/// Taken from the real ones.
#[test]
fn a_prompt_at_the_end_is_an_answer() {
    let table = [
        (Debugger::Pdb, "(Pdb) ", true),
        (Debugger::Pdb, "total 13\n(Pdb) ", true),
        (Debugger::Pdb, "total 13\n", false),
        (Debugger::Jdb, "Deferring breakpoint App.total.\n> ", true),
        (
            Debugger::Jdb,
            "\nBreakpoint hit: line=2\n2  int sum;\n\nmain[1] ",
            true,
        ),
        (Debugger::Jdb, "\nhttp-nio-8080-exec-1[1] ", true),
        (Debugger::Jdb, "Set uncaught java.lang.Throwable\n", false),
        (Debugger::Node, "13\ndebug> ", true),
        (Debugger::Delve, "", false),
    ];
    for (debugger, printed, expected) in table {
        assert_eq!(
            has_answered(Some(debugger), printed),
            expected,
            "{printed:?}"
        );
    }
}

/// These print it at once, also when the program goes on running.
#[test]
fn a_prompt_alone_is_no_answer_from_some() {
    assert!(!has_answered(Some(Debugger::Jdb), "> "));
    assert!(!has_answered(Some(Debugger::Node), "debug> "));
    assert!(!has_answered(Some(Debugger::Lldb), "(lldb) "));
    assert!(has_answered(Some(Debugger::Gdb), "(gdb) "));
}

#[test]
fn an_unknown_program_has_answered_when_it_printed_something() {
    assert!(has_answered(None, "hello"));
    assert!(!has_answered(None, ""));
}

#[test]
fn debuggers_are_known_by_how_they_are_started() {
    let table = [
        ("jdb -attach 5005", Some(Debugger::Jdb)),
        ("/opt/java/bin/jdb App", Some(Debugger::Jdb)),
        ("node inspect app.js", Some(Debugger::Node)),
        ("node app.js inspect", None),
        ("python3 -m pdb app.py", Some(Debugger::Pdb)),
        ("python3.12 -u -m pdb app.py", Some(Debugger::Pdb)),
        ("python3 app.py", None),
        ("dlv test", Some(Debugger::Delve)),
        ("rust-gdb target/debug/app", Some(Debugger::Gdb)),
        ("rust-lldb target/debug/app", Some(Debugger::Lldb)),
        ("bash", None),
    ];
    for (line, expected) in table {
        let words: Vec<_> = line.split(' ').collect();
        assert_eq!(
            debugger_of(&command(words[0], &words[1..])),
            expected,
            "{line}"
        );
    }
}
