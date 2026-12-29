//! Makes long command output shorter without losing what matters.
//!
//! `shorten.rs` chooses the rule. Each other file is one rule: a plain function from text to text that knows how one
//! kind of program prints. `any_output.rs` holds what is done for every program.
//!
//! A rule may only leave out what says that all is well, such as progress and passing tests. When a program changes how
//! it prints, its rule finds nothing to leave out and the output is only longer.
//!
//! In four months of chats these rules brought 97% of what today's 21 rules save. To add one, write its function and
//! name it in `shorten.rs`.

mod any_output;
mod cargo;
mod git_diff;
mod maven;
mod shorten;
mod test_runs;

pub(in super::super) use any_output::as_on_screen;
pub(super) use any_output::line_cut;
pub(in super::super) use shorten::shorten;
