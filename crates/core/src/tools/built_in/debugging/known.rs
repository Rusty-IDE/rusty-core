//! What differs between the debuggers.

use std::sync::LazyLock;

use regex::Regex;

use crate::tools::Debugger;

/// What a debugger prints when it waits for a line, at the end of its output. The last two are of `jdb`, which names the
/// thread that stands still, such as `main[1] `.
static PROMPT: LazyLock<Regex> = LazyLock::new(|| {
    let prompt = r"(?:debug> |\((?:Pdb|gdb|lldb|dlv)\) |(?:^|\n)(?:> )+|(?:^|\n)[^\n]*\[\d+\] )$";
    Regex::new(prompt).unwrap_or_else(|error| unreachable!("{error}"))
});

/// Whether the program has answered, going by what it printed since the last line.
///
/// Some debuggers print their prompt while the program runs. So from those, a prompt alone is no answer.
pub(super) fn has_answered(debugger: Option<Debugger>, printed: &str) -> bool {
    match debugger {
        // We do not know how it asks for the next line.
        None => !printed.is_empty(),
        Some(Debugger::Jdb | Debugger::Node | Debugger::Lldb) => {
            is_ready(printed) && !only_prompts(printed)
        }
        Some(Debugger::Pdb | Debugger::Gdb | Debugger::Delve) => is_ready(printed),
    }
}

fn is_ready(printed: &str) -> bool {
    PROMPT.is_match(printed)
}

fn only_prompts(printed: &str) -> bool {
    ["debug>", "(lldb)", ">"]
        .iter()
        .fold(printed.to_owned(), |rest, prompt| rest.replace(prompt, ""))
        .trim()
        .is_empty()
}

/// Its most useful commands, for the model.
pub(super) fn commands_of(debugger: Debugger) -> &'static str {
    match debugger {
        Debugger::Jdb => {
            "jdb: stop at shop.OrderService:42 | stop in shop.OrderService.total | catch java.lang.NullPointerException | \
             run (not when attached) | cont | next | step | step up | where | locals | print order.items.size() | \
             dump order | threads | clear. Class names need their package. It waits for a class that is not loaded yet. A \
             \"> \" alone means that the program runs."
        }
        Debugger::Node => {
            "node inspect: it stops before the first line. setBreakpoint('cart.js', 42) | \
             setBreakpoint('cart.js', 42, 'total < 0') | cont | next | step | out | bt | exec('items.length') | \
             list(5) | .exit. A file is given by its name, and one that is not loaded yet is allowed."
        }
        Debugger::Pdb => {
            "pdb: it stops before the first line. b shop/cart.py:42 | b shop/cart.py:42, total < 0 | c | n | s | r | w | \
             u | d | a | p total | pp vars(cart). It starts the program again when that has ended."
        }
        Debugger::Delve => {
            "dlv: b cart.go:42 | cond 1 total < 0 | c | n | s | so | bt | locals | args | p cart.Items | goroutines"
        }
        Debugger::Gdb => {
            "gdb: set pagination off | break cart.c:42 if total < 0 | run | bt | info locals | print total | next | \
             step | finish | continue | info threads | x/16xb address"
        }
        Debugger::Lldb => {
            "lldb: breakpoint set -f cart.c -l 42 -c 'total < 0' | run | bt | frame variable | expression total | next | \
             step | finish | continue | thread list | memory read address"
        }
    }
}
