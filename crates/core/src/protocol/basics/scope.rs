//! What every waiting operation needs to know about the run it belongs to.

use std::{fmt, sync::Arc, time::Duration};

use tokio_util::sync::CancellationToken;

use crate::protocol::{Access, CallId, ConversationId, LiveEvent, RunId};

/// How long tools and jobs may take to end after they are told to stop. Then they are cut off and recorded as
/// interrupted.
pub const STOP_GRACE: Duration = Duration::from_secs(10);

/// The run an operation belongs to. Passed to everything that waits.
#[derive(Debug, Clone)]
pub struct RunScope {
    /// The run.
    pub run: RunId,
    /// The chat the run belongs to.
    pub conversation: ConversationId,
    /// The tool call it belongs to, when there is one. A background job keeps the call that started it.
    pub call: Option<CallId>,
    /// The access this tool call has to do without, as the pass says. `Commands` refuses when it holds `RunCommands`.
    pub without: Vec<Access>,
    /// Fires when the run is cancelled, or this tool call is out of time.
    pub cancel: CancellationToken,
    /// Where to send events that are only shown.
    pub live: LiveSender,
}

impl RunScope {
    /// The scope of one tool call. It can be cancelled alone, and is cancelled with the run.
    pub fn for_call(&self, call: CallId, without: Vec<Access>) -> Self {
        Self {
            call: Some(call),
            without,
            cancel: self.cancel.child_token(),
            ..self.clone()
        }
    }

    /// The same scope, but nobody sees the live events. For a model a tool asks: its reply is not part of the chat.
    pub fn unseen(&self) -> Self {
        Self {
            live: LiveSender::new(drop),
            ..self.clone()
        }
    }
}

/// Shows events while they happen.
#[derive(Clone)]
pub struct LiveSender(Arc<dyn Fn(LiveEvent) + Send + Sync>);

impl LiveSender {
    /// Gives each event to `show`, which must not wait. It drops an event that nobody has time to read. That is allowed
    /// because everything that matters is also saved.
    pub fn new(show: impl Fn(LiveEvent) + Send + Sync + 'static) -> Self {
        Self(Arc::new(show))
    }

    /// Shows an event.
    pub fn send(&self, event: LiveEvent) {
        (self.0)(event);
    }
}

impl fmt::Debug for LiveSender {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LiveSender")
    }
}
