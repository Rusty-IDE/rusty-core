//! The version of the saved form of entries, events and passes.

use serde::{Deserialize, Serialize};

/// Counts the changes of the saved form.
///
/// Every store writes [`CURRENT_FORMAT`] beside each entry, event and compaction it saves. When it loads
/// something older, it converts it first, so the rest of the core only ever sees the current form. Something
/// newer is refused with `StoreError::NewerFormat`, never guessed at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FormatVersion(pub u32);

/// The form this version of the core writes. Raise it with every change that an older version could not read or
/// that changes what was saved before, and add the conversion in the same change.
pub const CURRENT_FORMAT: FormatVersion = FormatVersion(1);
