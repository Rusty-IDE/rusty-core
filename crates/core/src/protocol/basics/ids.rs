//! Ids. Each has its own type, so one cannot be passed where another belongs.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// One chat, from its first message to its last. Used for history, context and the cache key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ConversationId(pub Uuid);

/// One request and the work done for it. Used for the pass, events, cost and cancel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RunId(pub Uuid);

/// One tool call. Unique within its conversation. It is text because providers choose it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CallId(pub String);
