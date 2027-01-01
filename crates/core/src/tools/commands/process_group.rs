//! A program and everything it started.

/// Stops all of it when dropped, so nothing keeps running when a tool crashes or is cut off.
///
/// Known weakness: on Windows only the program itself is stopped, by `kill_on_drop`.
pub(in crate::tools) struct ProcessGroup {
    /// The number of the group, which is that of its first process. `None` once it may go on.
    leader: Option<u32>,
}

impl ProcessGroup {
    /// The group a program was started in.
    pub(in crate::tools) fn of(leader: Option<u32>) -> Self {
        Self { leader }
    }

    /// Asks every program in it to end.
    pub(in crate::tools) fn ask_to_end(&self) {
        self.signal(Signal::TERM);
    }

    /// Leaves what is still running alone, after the program itself ended.
    pub(in crate::tools) fn let_go(mut self) {
        self.leader = None;
    }

    #[cfg(unix)]
    fn signal(&self, signal: Signal) {
        let leader = self.leader.and_then(|leader| i32::try_from(leader).ok());
        if let Some(group) = leader.and_then(rustix::process::Pid::from_raw) {
            // It fails only when everything has ended already.
            rustix::process::kill_process_group(group, signal).ok();
        }
    }

    #[cfg(not(unix))]
    fn signal(&self, _: Signal) {}
}

impl Drop for ProcessGroup {
    fn drop(&mut self) {
        self.signal(Signal::KILL);
    }
}

#[cfg(unix)]
use rustix::process::Signal;

#[cfg(not(unix))]
#[allow(clippy::upper_case_acronyms, reason = "named as on Unix")]
enum Signal {
    TERM,
    KILL,
}
