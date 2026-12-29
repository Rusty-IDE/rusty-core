//! What each mode allows.

use crate::protocol::{Access, Mode};

/// The access a run can have at most in this mode. A parent run only takes away from it.
///
/// Commands additionally ask the user each time. Files changed in virtual mode are changed in memory only.
pub fn access_in(mode: Mode) -> &'static [Access] {
    use Access::{
        AskUser, KeepNotes, Network, ReadFiles, RunCommands, SavePlan, StartAgents, WriteFiles,
    };
    match mode {
        Mode::Execute => &[
            ReadFiles,
            AskUser,
            KeepNotes,
            Network,
            StartAgents,
            WriteFiles,
            RunCommands,
        ],
        Mode::Plan => &[
            ReadFiles,
            AskUser,
            KeepNotes,
            Network,
            StartAgents,
            SavePlan,
        ],
        Mode::Virtual => &[
            ReadFiles,
            AskUser,
            KeepNotes,
            Network,
            StartAgents,
            WriteFiles,
        ],
    }
}

/// The access of a tool that only reads. A sub-agent gets such tools when it does not ask for others.
pub(super) const READING: &[Access] = &[Access::ReadFiles, Access::Network];
