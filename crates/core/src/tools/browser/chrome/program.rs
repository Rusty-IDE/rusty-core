//! Finds Chrome on this computer and starts it.

use std::{
    env,
    path::{Path, PathBuf},
    process::Stdio,
};

use tempfile::TempDir;
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

use crate::tools::{commands::ProcessGroup, BrowserError};

/// Where the browsers are on a Mac, in the folder for apps of the computer or of the user.
const ON_MAC: [&str; 4] = [
    "Google Chrome.app/Contents/MacOS/Google Chrome",
    "Chromium.app/Contents/MacOS/Chromium",
    "Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    "Brave Browser.app/Contents/MacOS/Brave Browser",
];

/// What they are called on Linux.
const ON_LINUX: [&str; 5] = [
    "google-chrome",
    "google-chrome-stable",
    "chromium",
    "chromium-browser",
    "microsoft-edge",
];

/// Chrome expects its commands in the third file and answers in the fourth. Only a shell can connect them without unsafe code.
/// It becomes Chrome, so no shell stays behind.
const START: &str = r#"exec "$0" "$@" 3<&0 4>&1 0</dev/null 1>/dev/null 2>&1"#;

/// An empty profile with nothing in the way: no questions of a first start, no keychain, and a window in the background is
/// not slowed down.
const OPTIONS: [&str; 11] = [
    "--remote-debugging-pipe",
    "--no-first-run",
    "--no-default-browser-check",
    "--use-mock-keychain",
    "--password-store=basic",
    "--disable-sync",
    "--disable-extensions",
    "--disable-background-networking",
    "--disable-background-timer-throttling",
    "--disable-backgrounding-occluded-windows",
    "--disable-renderer-backgrounding",
];

/// Whether the user can see the browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visible {
    /// In a window of its own.
    Yes,
    /// Not at all. For tests.
    #[cfg(test)]
    No,
}

/// The first browser that is installed.
pub fn find() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        let home = env::home_dir().unwrap_or_default();
        let folders = [PathBuf::from("/Applications"), home.join("Applications")];
        let places = folders
            .iter()
            .flat_map(|folder| ON_MAC.map(|app| folder.join(app)));
        return places.into_iter().find(|file| file.is_file());
    }
    if cfg!(target_os = "linux") {
        let folders = env::split_paths(&env::var_os("PATH")?).collect::<Vec<_>>();
        let places = ON_LINUX
            .iter()
            .flat_map(|name| folders.iter().map(move |folder| folder.join(name)));
        return places.into_iter().find(|file| file.is_file());
    }
    None
}

/// A Chrome that was started. It and everything it started end when this is dropped.
pub struct Running {
    child: Child,
    _group: ProcessGroup,
    /// Is deleted last.
    _profile: TempDir,
}

impl Running {
    /// Starts this browser with an empty profile.
    pub fn start(browser: &Path, visible: Visible) -> Result<Self, BrowserError> {
        let failed = |why: std::io::Error| {
            BrowserError::Failed(format!("The browser could not be started: {why}"))
        };
        let profile = tempfile::Builder::new().prefix("rusty-browser-").tempdir();
        let profile = profile.map_err(failed)?;
        let mut command = Command::new("/bin/sh");
        command.args(["-c", START]).arg(browser).args(OPTIONS);
        let mut folder = std::ffi::OsString::from("--user-data-dir=");
        folder.push(profile.path());
        command.arg(folder);
        match visible {
            Visible::Yes => {}
            #[cfg(test)]
            Visible::No => drop(command.arg("--headless=new")),
        }
        command
            .arg("about:blank")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(unix)]
        command.process_group(0);
        let child = command.spawn().map_err(failed)?;
        Ok(Self {
            _group: ProcessGroup::of(child.id()),
            child,
            _profile: profile,
        })
    }

    /// What it answers, and where commands go. `None` the second time.
    pub fn pipes(&mut self) -> Option<(ChildStdout, ChildStdin)> {
        self.child.stdout.take().zip(self.child.stdin.take())
    }
}
