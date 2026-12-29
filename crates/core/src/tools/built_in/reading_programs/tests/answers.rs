//! What is seen in a program of Linux and Windows. All names but one were removed from them.

use super::{
    super::{lists::around, open_program::open_program, overview::overview},
    assert_has, seen, LINUX, LINUX_ARM, WINDOWS,
};

const ALL: [&[u8]; 3] = [LINUX, LINUX_ARM, WINDOWS];

#[tokio::test]
async fn the_overview_says_what_it_is() {
    let linux = seen(LINUX, "overview", "").await;
    assert_has(
        &linux,
        &["Linux library for x86_64\n3 functions found, 2 of them with a name\n"],
    );
    assert_has(
        &linux,
        &[
            "- .text at 0x1660, 88 bytes, code",
            "- .rodata at 0x2e8, 884 bytes",
        ],
    );
    assert!(!linux.contains(".comment"), "it is never loaded: {linux}");
    let arm = seen(LINUX_ARM, "overview", "").await;
    assert_has(&arm, &["Linux library for arm64\n3 functions found"]);
    let windows = seen(WINDOWS, "overview", "").await;
    assert_has(
        &windows,
        &[
            "Windows library for x86_64\n",
            "- msvcrt.dll\n",
            "Uses 2 functions",
        ],
    );
    assert!(!windows.contains("Begins at"), "it has no start: {windows}");
}

#[tokio::test]
async fn names_are_its_own_and_those_it_uses() {
    assert_eq!(
        seen(LINUX, "names", "").await,
        "used: puts\n0x1660 function: run_greeting\n0x16b0 function: long_text"
    );
    let windows = seen(WINDOWS, "names", "PUTS").await;
    assert_eq!(windows, "used: puts of msvcrt.dll");
    assert_eq!(seen(LINUX, "names", "nothing").await, "Nothing found.");
}

#[tokio::test]
async fn texts_are_found_also_those_of_windows() {
    for program in ALL {
        let texts = seen(program, "texts", "Hello").await;
        assert_has(&texts, &[": \"hello from the test program\""]);
        assert_eq!(texts.lines().count(), 1, "{texts}");
    }
    assert_has(
        &seen(WINDOWS, "texts", "").await,
        &["wide text of Windows\""],
    );
}

#[tokio::test]
async fn the_code_of_a_function_ends_with_it() {
    let linux = seen(LINUX, "code", "run_greeting").await;
    assert_has(
        &linux,
        &[
            "run_greeting:\n0x1660 push rbp\n",
            "0x1665 call 0x1680  ; function_1680\n",
        ],
    );
    assert!(!linux.contains("\n0x1680 "), "the next function: {linux}");
    let arm = seen(LINUX_ARM, "code", "run_greeting").await;
    assert_has(&arm, &["0x166c bl 0x168c  ; function_168c\n"]);
    assert!(arm.ends_with("0x1688 ret"), "{arm}");
}

#[tokio::test]
async fn code_is_also_found_by_its_address() {
    let linux = seen(LINUX, "code", "0x1680").await;
    assert_has(
        &linux,
        &["function_1680:\n", "jle 0x1691  ; function_1680+0x11\n"],
    );
    assert_has(
        &linux,
        &[
            "lea rdi, [0x636]  ; \"hello from the test program\"\n",
            "call 0x16d0  ; puts\n",
        ],
    );
    let arm = seen(LINUX_ARM, "code", "0x168c").await;
    assert_has(
        &arm,
        &[
            "add x0, x0, #0x636  ; \"hello from the test program\"\n",
            "bl 0x1700  ; puts\n",
        ],
    );
}

#[tokio::test]
async fn uses_name_the_function_and_the_place() {
    let linux = seen(LINUX, "uses", "puts").await;
    assert_eq!(linux, "in function_1680+0x22: 0x16a2 call 0x16d0  ; puts");
    let arm = seen(LINUX_ARM, "uses", "hello from").await;
    assert_has(&arm, &["in function_168c+0x1c: 0x16a8 add x0, x0, #0x636"]);
    let windows = seen(WINDOWS, "uses", "puts").await;
    assert_has(
        &windows,
        &["in function_180001040+0x23: 0x180001063 call 0x1800010c0  ; puts"],
    );
    for program in ALL {
        assert_has(
            &seen(program, "uses", "never there").await,
            &["A debugger can show that."],
        );
    }
}

/// Rust and Go keep all texts behind each other.
#[tokio::test]
async fn a_text_without_an_end_is_found_too() {
    for program in ALL {
        let uses = seen(program, "uses", "endless").await;
        assert_has(&uses, &["  ; \"endless endless "]);
        assert!(uses.len() < 200, "it is cut: {uses}");
        let texts = seen(program, "texts", "endless").await;
        assert!(texts.len() < 300, "it is cut: {texts}");
    }
}

#[test]
fn a_long_text_is_cut_around_what_is_looked_for() {
    let text = format!("{}Needle{}", "before ".repeat(100), " after".repeat(100));
    let part = around(&text, "needle");
    assert_has(&part, &["before Needle after"]);
    assert_eq!(part.len(), 200);
}

#[test]
fn go_is_recognised_without_names() {
    let mut program = open_program(WINDOWS.to_vec(), None).expect("it is one");
    assert!(!overview(&program).contains("Probably"));
    program.data.extend(b"Go buildinf:");
    assert_has(&overview(&program), &["Probably written in Go\n"]);
}

#[tokio::test]
async fn uses_of_an_address_are_the_calls_to_it() {
    let calls = seen(LINUX, "uses", "0x1680").await;
    assert_eq!(calls.lines().count(), 2, "{calls}");
}
