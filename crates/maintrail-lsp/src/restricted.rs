//! Check the directories where rust-analyzer and its Cargo/rustup children start.
//! https://doc.rust-lang.org/cargo/reference/config.html#hierarchical-structure
//! https://rust-lang.github.io/rustup/overrides.html

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use toml::Value;

pub fn outside(root: &Path, program: &Path) -> bool {
    match (root.canonicalize(), program.canonicalize()) {
        (Ok(root), Ok(program)) => !program.starts_with(root),
        _ => false,
    }
}

pub fn check_rust(root: &Path, manifests: &[PathBuf]) -> Result<(), String> {
    let mut seen = HashSet::new();
    for dir in std::iter::once(root).chain(manifests.iter().filter_map(|p| p.parent())) {
        let physical = dir.canonicalize().map_err(|_| blocked(dir))?;
        for parent in dir.ancestors().chain(physical.ancestors()) {
            if !seen.insert(parent.to_owned()) {
                continue;
            }
            check_cargo(&parent.join(".cargo"))?;
            check(&parent.join("rust-toolchain"), |s| {
                channel(s.trim()) || toolchain(s)
            })?;
            check(&parent.join("rust-toolchain.toml"), toolchain)?;
            // Project overrides can turn build scripts back on or supply commands.
            for name in ["rust-analyzer.toml", ".rust-analyzer.toml"] {
                check(&parent.join(name), |_| false)?;
            }
        }
        let home = std::env::var_os("CARGO_HOME")
            .filter(|s| !s.is_empty())
            .map(|path| dir.join(path))
            .or_else(|| std::env::home_dir().map(|p| p.join(".cargo")))
            .ok_or_else(|| "Cannot determine Cargo home for rust-analyzer.".to_owned())?;
        check_cargo(&home)?;
    }
    Ok(())
}

fn blocked(path: &Path) -> String {
    format!(
        "Restricted Mode blocked rust-analyzer because Maintrail cannot verify {}.",
        path.display()
    )
}

fn check(path: &Path, safe: impl FnOnce(&str) -> bool) -> Result<(), String> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Ok(meta)
            if meta.is_file()
                && meta.len() <= 1024 * 1024
                && std::fs::read_to_string(path).is_ok_and(|s| safe(&s)) =>
        {
            Ok(())
        }
        _ => Err(blocked(path)),
    }
}

fn check_cargo(dir: &Path) -> Result<(), String> {
    for name in ["config", "config.toml"] {
        check(&dir.join(name), |s| {
            toml::from_str::<toml::Table>(s).is_ok_and(|config| {
                config.iter().all(|(section, table)| {
                    matches!(section.as_str(), "build" | "term" | "net")
                        && table.as_table().is_some_and(|settings| {
                            settings.iter().all(|(key, value)| {
                                match (section.as_str(), key.as_str(), value) {
                                    ("build", "jobs", Value::Integer(n)) => *n > 0,
                                    ("term", "color", Value::String(s)) => {
                                        matches!(s.as_str(), "auto" | "always" | "never")
                                    }
                                    ("term", "quiet" | "verbose", Value::Boolean(_))
                                    | ("net", "offline", Value::Boolean(true)) => true,
                                    _ => false,
                                }
                            })
                        })
                })
            })
        })?;
    }
    Ok(())
}

fn channel(name: &str) -> bool {
    matches!(name, "stable" | "beta" | "nightly")
}

fn toolchain(s: &str) -> bool {
    toml::from_str::<toml::Table>(s).is_ok_and(|config| {
        config.len() == 1
            && config
                .get("toolchain")
                .and_then(Value::as_table)
                .is_some_and(|settings| {
                    settings.len() == 1
                        && settings
                            .get("channel")
                            .and_then(Value::as_str)
                            .is_some_and(channel)
                })
    })
}
