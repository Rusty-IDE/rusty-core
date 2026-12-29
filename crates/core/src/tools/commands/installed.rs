//! Whether a program is there, without starting it.

use std::{
    env,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
};

/// Looks for a program as a command in `folder` would. `search_path` is as for [`LocalCommands`](super::LocalCommands).
pub(crate) fn is_installed(program: &str, folder: &Path, search_path: Option<&OsStr>) -> bool {
    let file = format!("{program}{}", env::consts::EXE_SUFFIX);
    // With a "/" it is a file, and only without one a name to look for.
    if program.contains('/') {
        return can_run(&folder.join(file));
    }
    let search_path = search_path
        .map(OsStr::to_owned)
        .or_else(|| env::var_os("PATH"));
    let folders: Vec<PathBuf> = env::split_paths(&search_path.unwrap_or_default()).collect();
    folders.iter().any(|place| can_run(&place.join(&file)))
}

#[cfg(unix)]
fn can_run(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(file).is_ok_and(|about| about.is_file() && about.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn can_run(file: &Path) -> bool {
    fs::metadata(file).is_ok_and(|about| about.is_file())
}
