//! Talking to a program that stays open, such as a debugger.

use std::{collections::VecDeque, convert::Infallible, future::pending};

use tokio::{
    io::AsyncWriteExt,
    process::ChildStdin,
    sync::{mpsc, oneshot, watch},
};

use super::CommandError;
use crate::protocol::RunScope;

/// How much output is kept. The end of it, because that is where errors and summaries are.
const KEPT_BYTES: usize = 2 * 1024 * 1024;

/// The program's side of a conversation. Whoever talks to it holds the other ends.
pub struct Talk {
    /// What to type into it. It gets the end of its input when nobody can send a line any more.
    pub lines: mpsc::Receiver<Line>,
    /// What it prints, as it arrives. Nobody writes to it any more when the program has ended.
    pub printed: watch::Sender<Printed>,
}

/// One line for the program.
#[derive(Debug)]
pub struct Line {
    /// Without the line break.
    pub text: String,
    /// Who types it. The user is asked there, because the run that started the program can be over.
    pub scope: RunScope,
    /// Told whether it was typed. The user may have refused it.
    pub typed: oneshot::Sender<Result<(), CommandError>>,
}

/// What a program printed so far, errors included.
#[derive(Debug, Default)]
pub struct Printed {
    /// Whether the program runs. Until then it may wait for the user.
    pub started: bool,
    /// The number of its process, once it runs. What it starts is in the group with the same number.
    pub process: Option<u32>,
    kept: VecDeque<u8>,
    cut: usize,
}

impl Printed {
    /// Adds what it just printed.
    pub fn add(&mut self, piece: &[u8]) {
        self.kept.extend(piece);
        let too_much = self.kept.len().saturating_sub(KEPT_BYTES);
        self.kept.drain(..too_much);
        self.cut += too_much;
    }

    /// How many bytes it printed.
    pub fn total(&self) -> usize {
        self.cut + self.kept.len()
    }

    /// What it printed after its first `read` bytes, as far as that is kept.
    pub fn after(&self, read: usize) -> String {
        let skip = read.saturating_sub(self.cut);
        let rest: Vec<u8> = self.kept.iter().skip(skip).copied().collect();
        String::from_utf8_lossy(&rest).into_owned()
    }

    /// How many bytes were not kept.
    pub fn cut(&self) -> usize {
        self.cut
    }
}

/// Types each line into the program, for as long as it runs.
pub(super) async fn type_into(
    mut input: Option<ChildStdin>,
    mut lines: mpsc::Receiver<Line>,
) -> Infallible {
    while let (Some(program), Some(line)) = (&mut input, lines.recv().await) {
        let text = format!("{}\n", line.text);
        let typed = program.write_all(text.as_bytes()).await;
        let typed = typed.map_err(|error| CommandError::DidNotStart(error.to_string()));
        // Whoever sent it may have stopped waiting.
        line.typed.send(typed).ok();
    }
    drop(input);
    pending().await
}

#[cfg(test)]
mod tests {
    use super::{Printed, KEPT_BYTES};

    #[test]
    fn what_was_read_is_not_told_again_also_when_the_start_is_gone() {
        let mut printed = Printed::default();
        printed.add(b"one");
        let read = printed.total();
        printed.add(b" two");
        assert_eq!(printed.after(read), " two");
        printed.add(&vec![b'x'; KEPT_BYTES]);
        let read = printed.total();
        assert_eq!((read, printed.cut()), (KEPT_BYTES + 7, 7));
        printed.add(b"three");
        assert_eq!(printed.after(read), "three");
        assert_eq!(printed.after(0).len(), KEPT_BYTES);
    }
}
