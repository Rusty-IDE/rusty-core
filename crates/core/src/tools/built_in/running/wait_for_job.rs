//! Waits until a background job has come far enough.

use std::time::Duration;

use tokio::{
    net::TcpStream,
    time::{sleep, timeout, Instant},
};

use crate::protocol::{JobId, JobStatus, Jobs, RunScope, UnknownJob};

/// How often it looks.
const PAUSE: Duration = Duration::from_millis(250);

/// How long a program on this computer may take to accept a connection.
const CONNECT: Duration = Duration::from_secs(1);

/// What has to happen. The first of them is enough, and so is the end of the job.
pub(in super::super) struct Awaited {
    /// It prints this.
    pub text: Option<String>,
    /// Only what it prints after this many bytes counts.
    pub printed_before: usize,
    /// A program accepts connections on this port of this computer.
    ///
    /// Known weakness: it can be another program than the job.
    pub port: Option<u16>,
    pub longest: Duration,
}

/// Why it does not wait any more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) enum Waited {
    Printed(String),
    Reached(u16),
    Ended,
    /// Nothing of it happened in this time.
    TooLong(Duration),
    /// The run was stopped.
    Cancelled,
}

impl Awaited {
    /// Waits for it.
    pub async fn wait(
        self,
        job: JobId,
        jobs: &dyn Jobs,
        scope: &RunScope,
    ) -> Result<Waited, UnknownJob> {
        let since = Instant::now();
        loop {
            if let Some(waited) = self.look(jobs.status(job).await?).await {
                return Ok(waited);
            }
            if since.elapsed() >= self.longest {
                return Ok(Waited::TooLong(self.longest));
            }
            tokio::select! {
                () = scope.cancel.cancelled() => return Ok(Waited::Cancelled),
                () = sleep(PAUSE) => {}
            }
        }
    }

    async fn look(&self, now: JobStatus) -> Option<Waited> {
        let JobStatus::Running { output, printed } = now else {
            return Some(Waited::Ended);
        };
        let text = self.text.as_ref();
        let text = text.filter(|text| after(&output, printed, self.printed_before).contains(*text));
        if let Some(text) = text {
            return Some(Waited::Printed(text.clone()));
        }
        let port = self.port?;
        accepts(port).await.then_some(Waited::Reached(port))
    }
}

/// Whether a program on this computer accepts connections there.
pub(in super::super) async fn accepts(port: u16) -> bool {
    let connected = timeout(CONNECT, TcpStream::connect(("localhost", port))).await;
    matches!(connected, Ok(Ok(_)))
}

/// What came after the first `before` bytes. `output` is the end of all that was `printed`.
pub(in super::super) fn after(output: &str, printed: usize, before: usize) -> &str {
    let new = printed.saturating_sub(before).min(output.len());
    output.get(output.len() - new..).unwrap_or(output)
}
