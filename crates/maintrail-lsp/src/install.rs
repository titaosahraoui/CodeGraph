//! Finding language servers (on PATH, then in Maintrail's app-data folder)
//! and installing missing ones into app data.

use crate::servers::{Availability, Install, SERVER_KINDS, ServerKind, ServerLaunch, Servers};
use serde::Serialize;
use std::ffi::OsStr;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// Where a server is, or `None` if it is not installed: on `path_var`
/// first, then in `app_data`. A server whose `--version` must work only
/// counts when it does.
pub fn locate(kind: &ServerKind, path_var: &OsStr, app_data: &Path) -> Option<ServerLaunch> {
    locate_for(kind, path_var, app_data, None)
}

fn locate_for(
    kind: &ServerKind,
    path_var: &OsStr,
    app_data: &Path,
    restricted_root: Option<&Path>,
) -> Option<ServerLaunch> {
    let on_path = find_on_path(kind.binary, path_var);
    let installed = executable_in(&installed_path(kind, app_data));
    [on_path, installed]
        .into_iter()
        .flatten()
        // The version probe itself runs the executable, before LSP initialization.
        .filter(|program| {
            !kind.check_version
                || restricted_root.is_none_or(|root| {
                    program.is_absolute() && crate::restricted::outside(root, program)
                })
        })
        .find(|program| !kind.check_version || version_works(program))
        .map(|program| ServerLaunch {
            program,
            args: kind.args.iter().map(|a| a.to_string()).collect(),
        })
}

/// Every known server, found or missing.
pub fn detect(path_var: &OsStr, app_data: &Path) -> Servers {
    detect_for_project(path_var, app_data, None)
}

/// Exclude project executables before probing versions for a restricted root.
pub fn detect_for_project(
    path_var: &OsStr,
    app_data: &Path,
    restricted_root: Option<&Path>,
) -> Servers {
    SERVER_KINDS
        .into_iter()
        .fold(Servers::none(), |servers, kind| {
            let availability = match locate_for(kind, path_var, app_data, restricted_root) {
                Some(launch) => Availability::Found(launch),
                None => Availability::Missing(format!("{} is not installed", kind.name)),
            };
            servers.with(kind.language, availability)
        })
}

/// A step of an installation, for a person watching.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallStep {
    pub message: String,
    /// How far along (0–1), when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fraction: Option<f64>,
}

/// Why npm-installed servers cannot be installed when Node.js is missing.
pub const NODE_MISSING: &str = "needs Node.js, which is not on your PATH: install it from https://nodejs.org, then restart Maintrail";

/// Installs `kind` into `app_data`, reporting each step; returns the
/// installed executable. Blocks until done.
pub fn install(
    kind: &ServerKind,
    path_var: &OsStr,
    app_data: &Path,
    progress: &(dyn Fn(InstallStep) + Sync),
) -> Result<PathBuf, String> {
    let target = installed_path(kind, app_data);
    match kind.install {
        Install::GithubRelease => install_release(kind, &target, progress)?,
        Install::Npm(packages) => {
            let npm = find_on_path("npm", path_var)
                .ok_or_else(|| format!("Installing {} {NODE_MISSING}", kind.name))?;
            let prefix = node_prefix(app_data);
            std::fs::create_dir_all(&prefix)
                .map_err(|e| format!("cannot create {}: {e}", prefix.display()))?;
            progress(InstallStep {
                message: format!("Installing {} with npm…", packages.join(", ")),
                fraction: None,
            });
            let mut command = Command::new(npm);
            command
                .arg("install")
                .arg("--prefix")
                .arg(&prefix)
                .args(["--no-fund", "--no-audit", "--ignore-scripts"])
                .args(packages)
                .stdin(Stdio::null());
            crate::no_console_window(&mut command);
            let out = command
                .output()
                .map_err(|e| format!("npm could not be started: {e}"))?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr);
                let last = err
                    .lines()
                    .rfind(|l| !l.trim().is_empty())
                    .unwrap_or("no output");
                return Err(format!("npm install failed: {last}"));
            }
        }
    }
    let exe = executable_in(&target)
        .ok_or_else(|| format!("{} was installed but cannot be found", kind.name))?;
    progress(InstallStep {
        message: format!("{} installed", kind.name),
        fraction: Some(1.0),
    });
    Ok(exe)
}

/// Where `kind` lives in `app_data`, without an executable extension.
fn installed_path(kind: &ServerKind, app_data: &Path) -> PathBuf {
    match kind.install {
        Install::GithubRelease => app_data.join("servers").join(kind.binary).join(kind.binary),
        Install::Npm(_) => node_prefix(app_data)
            .join("node_modules/.bin")
            .join(kind.binary),
    }
}

fn node_prefix(app_data: &Path) -> PathBuf {
    app_data.join("servers/node")
}

/// The rust-analyzer release asset for this machine.
fn release_asset() -> Result<String, String> {
    let arch = std::env::consts::ARCH;
    let (target, ext) = match std::env::consts::OS {
        "windows" => ("pc-windows-msvc", "zip"),
        "linux" => ("unknown-linux-gnu", "gz"),
        "macos" => ("apple-darwin", "gz"),
        os => return Err(format!("no rust-analyzer release for {os}")),
    };
    Ok(format!("rust-analyzer-{arch}-{target}.{ext}"))
}

fn install_release(
    kind: &ServerKind,
    target: &Path,
    progress: &(dyn Fn(InstallStep) + Sync),
) -> Result<(), String> {
    let asset = release_asset()?;
    let url =
        format!("https://github.com/rust-lang/rust-analyzer/releases/latest/download/{asset}");
    let dir = target.parent().expect("an installed path has a folder");
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;

    progress(InstallStep {
        message: format!("Downloading {}…", kind.name),
        fraction: Some(0.0),
    });
    let archive = download(&url, &dir.join(&asset), &|done, total| {
        progress(InstallStep {
            message: format!("Downloading {}… {} MB", kind.name, done / 1_000_000),
            fraction: total.map(|t| done as f64 / t.max(1) as f64 * 0.9),
        })
    })?;

    progress(InstallStep {
        message: format!("Unpacking {}…", kind.name),
        fraction: Some(0.95),
    });
    let exe = target.with_extension(std::env::consts::EXE_EXTENSION);
    let partial = exe.with_extension("part");
    let unpacked = unpack(&archive, &partial);
    let _ = std::fs::remove_file(&archive);
    unpacked?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("cannot make {} executable: {e}", partial.display()))?;
    }
    std::fs::rename(&partial, &exe).map_err(|e| format!("cannot install {}: {e}", exe.display()))
}

/// Downloads `url` (HTTPS) to `file`, reporting bytes done of the total.
fn download(
    url: &str,
    file: &Path,
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<PathBuf, String> {
    let failed = |e: &dyn std::fmt::Display| format!("download of {url} failed: {e}");
    let mut response = ureq::get(url).call().map_err(|e| failed(&e))?;
    let total = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok());
    let mut reader = response
        .body_mut()
        .with_config()
        .limit(512 * 1024 * 1024)
        .reader();
    let mut out = std::fs::File::create(file).map_err(|e| failed(&e))?;
    let mut buf = vec![0; 64 * 1024];
    let (mut done, mut reported) = (0u64, 0u64);
    loop {
        let n = reader.read(&mut buf).map_err(|e| failed(&e))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| failed(&e))?;
        done += n as u64;
        if done - reported >= 1_000_000 {
            progress(done, total);
            reported = done;
        }
    }
    progress(done, total);
    Ok(file.to_path_buf())
}

/// Writes the one executable in `archive` (`.zip` or `.gz`) to `to`.
fn unpack(archive: &Path, to: &Path) -> Result<(), String> {
    let failed = |e: &dyn std::fmt::Display| format!("cannot unpack {}: {e}", archive.display());
    let file = std::fs::File::open(archive).map_err(|e| failed(&e))?;
    let mut out = std::fs::File::create(to).map_err(|e| failed(&e))?;
    if archive.extension().is_some_and(|e| e == "zip") {
        let mut zip = zip::ZipArchive::new(file).map_err(|e| failed(&e))?;
        let index = (0..zip.len())
            .find(|&i| {
                zip.by_index(i).is_ok_and(|f| {
                    f.name()
                        .is_ok_and(|n| n.ends_with(".exe") || n == "rust-analyzer")
                })
            })
            .ok_or_else(|| failed(&"no executable in the archive"))?;
        let mut entry = zip.by_index(index).map_err(|e| failed(&e))?;
        std::io::copy(&mut entry, &mut out).map_err(|e| failed(&e))?;
    } else {
        let mut gz = flate2::read::GzDecoder::new(file);
        std::io::copy(&mut gz, &mut out).map_err(|e| failed(&e))?;
    }
    Ok(())
}

/// `path` itself, or with an executable extension (`.exe`, `.cmd`), if it exists.
fn executable_in(path: &Path) -> Option<PathBuf> {
    let exts: &[&str] = if cfg!(windows) {
        &["exe", "cmd", "bat"]
    } else {
        &[""]
    };
    exts.iter()
        .map(|ext| {
            if ext.is_empty() {
                path.to_path_buf()
            } else {
                path.with_extension(ext)
            }
        })
        .find(|p| p.is_file())
}

/// `name` in a folder of `path_var`, trying executable extensions on Windows.
pub fn find_on_path(name: &str, path_var: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(path_var)
        .filter(|dir| !dir.as_os_str().is_empty())
        .find_map(|dir| executable_in(&dir.join(name)))
}

/// Whether `<program> --version` succeeds within a few seconds.
fn version_works(program: &Path) -> bool {
    let mut command = Command::new(program);
    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    crate::no_console_window(&mut command);
    let Ok(mut child) = command.spawn() else {
        return false;
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                return false;
            }
        }
    }
}
