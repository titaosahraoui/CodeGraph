//! Opening files in VS Code through its `code` launcher.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Runs `code -g path:line`, finding `code` in the directories of `path_var`.
pub fn open_at_line(path: &Path, line: usize, path_var: &OsStr) -> Result<(), String> {
    let code = find_code(path_var)?;
    let mut command = Command::new(&code);
    command
        .arg("-g")
        .arg(format!("{}:{line}", path.display()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // `code` is a .cmd script: don't flash a console window.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let status = command
        .status()
        .map_err(|e| format!("could not run {}: {e}", code.display()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`code -g` failed ({status})"))
    }
}

/// VS Code's `code` launcher, from the directories in `path_var`.
fn find_code(path_var: &OsStr) -> Result<PathBuf, String> {
    let names: &[&str] = if cfg!(windows) {
        &["code.cmd", "code.exe"]
    } else {
        &["code"]
    };
    std::env::split_paths(path_var)
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| {
            "VS Code's `code` command is not on PATH. In VS Code, run \"Shell Command: Install \
             'code' command in PATH\" (macOS/Linux) or reinstall with \"Add to PATH\" (Windows), \
             then restart CodeGraph."
                .to_string()
        })
}
