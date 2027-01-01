//! Follows a program until it ends or has to be stopped.

use std::{io, process::ExitStatus, time::Duration};

use futures::{future, stream, Stream, StreamExt};
use tokio::{
    process::Child,
    sync::watch,
    time::{sleep_until, timeout, Instant},
};
use tokio_util::io::ReaderStream;

use super::{process_group::ProcessGroup, CommandEnd, CommandError, CommandResult, Printed};
use crate::protocol::{CommandLimits, LiveEvent, RunScope};

/// How long a program that was asked to end may take, and how long output is still read after a program ended.
const LAST_WORDS: Duration = Duration::from_secs(2);

/// Waits for the program and collects what it prints in `output`. Stops it at a limit or when the run is cancelled.
pub(super) async fn run_to_end(
    mut child: Child,
    limits: Option<CommandLimits>,
    output: &watch::Sender<Printed>,
    scope: &RunScope,
) -> Result<CommandResult, CommandError> {
    let group = ProcessGroup::of(child.id());
    let mut printed = printed_by(&mut child);
    output.send_modify(|output| {
        output.started = true;
        output.process = child.id();
    });
    let ended = follow(&mut child, &mut printed, output, limits, scope).await;
    let by_itself = matches!(ended, Ok(CommandEnd::Exited(_) | CommandEnd::Killed));
    if !by_itself {
        group.ask_to_end();
    }
    // The output closes when the last program that writes to it is gone.
    let rest = async {
        while let Some(piece) = printed.next().await {
            keep(&piece, output, scope);
        }
    };
    drop(timeout(LAST_WORDS, rest).await);
    if by_itself {
        group.let_go();
    }
    let output = output.borrow();
    ended.map(|end| CommandResult {
        end,
        output: output.after(0),
        cut: output.cut(),
    })
}

/// Reads until the program ends, a limit is reached or the run is cancelled. Stops nothing.
async fn follow(
    child: &mut Child,
    printed: &mut (impl Stream<Item = Vec<u8>> + Unpin),
    output: &watch::Sender<Printed>,
    limits: Option<CommandLimits>,
    scope: &RunScope,
) -> Result<CommandEnd, CommandError> {
    let latest = limits.map(|limits| Instant::now() + limits.total);
    let quiet = limits.and_then(|limits| limits.quiet);
    let mut last_print = Instant::now();
    loop {
        let too_quiet = quiet.map(|quiet| last_print + quiet);
        tokio::select! {
            biased;
            () = scope.cancel.cancelled() => return Err(CommandError::Cancelled),
            () = reached(latest) => return Ok(CommandEnd::TookTooLong),
            Some(piece) = printed.next() => {
                last_print = Instant::now();
                keep(&piece, output, scope);
            }
            status = child.wait() => return Ok(how_it_ended(status)),
            () = reached(too_quiet) => return Ok(CommandEnd::WentQuiet),
        }
    }
}

/// Waits for a moment, or for ever when there is none.
async fn reached(moment: Option<Instant>) {
    match moment {
        Some(moment) => sleep_until(moment).await,
        None => future::pending().await,
    }
}

/// Everything the program prints, errors included, as it arrives.
fn printed_by(child: &mut Child) -> impl Stream<Item = Vec<u8>> + Unpin {
    let output = stream::iter(child.stdout.take().map(ReaderStream::new)).flatten();
    let errors = stream::iter(child.stderr.take().map(ReaderStream::new)).flatten();
    stream::select(output, errors).map(|piece| piece.unwrap_or_default().to_vec())
}

fn how_it_ended(status: io::Result<ExitStatus>) -> CommandEnd {
    let code = status.ok().and_then(|status| status.code());
    code.map_or(CommandEnd::Killed, CommandEnd::Exited)
}

/// Shows and keeps what the program just printed.
fn keep(piece: &[u8], output: &watch::Sender<Printed>, scope: &RunScope) {
    if let Some(call) = scope.call.clone() {
        let text = String::from_utf8_lossy(piece).into_owned();
        scope.live.send(LiveEvent::ToolOutput { call, text });
    }
    output.send_modify(|output| output.add(piece));
}
