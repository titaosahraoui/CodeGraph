//! The language servers Maintrail knows, how to start them and with what
//! settings: safe ones by default, the project's own code enabled only for
//! trusted projects.

use maintrail_core::Language;
use maintrail_core::walk::ALWAYS_SKIP;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A language server Maintrail can use.
#[derive(Debug)]
pub struct ServerKind {
    pub language: Language,
    /// The name shown to people, e.g. `rust-analyzer`.
    pub name: &'static str,
    /// The executable's name, without extension.
    pub binary: &'static str,
    pub args: &'static [&'static str],
    /// Whether `<binary> --version` must succeed for an executable to count
    /// as installed (rustup installs a `rust-analyzer` proxy that fails
    /// until its component is added).
    pub check_version: bool,
    /// Whether files must be opened (`didOpen`) before they can be asked about.
    pub open_documents: bool,
    /// The LSP `languageId` of the files it serves.
    pub language_id: &'static str,
    pub install: Install,
}

/// How Maintrail installs a server into its app-data folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Install {
    /// The binary from rust-analyzer's latest GitHub release.
    GithubRelease,
    /// These npm packages (needs Node.js on PATH).
    Npm(&'static [&'static str]),
}

pub const RUST_ANALYZER: ServerKind = ServerKind {
    language: Language::Rust,
    name: "rust-analyzer",
    binary: "rust-analyzer",
    args: &[],
    check_version: true,
    open_documents: false,
    language_id: "rust",
    install: Install::GithubRelease,
};

pub const PYRIGHT: ServerKind = ServerKind {
    language: Language::Python,
    name: "pyright",
    binary: "pyright-langserver",
    args: &["--stdio"],
    check_version: false,
    open_documents: true,
    language_id: "python",
    install: Install::Npm(&["pyright"]),
};

pub const TYPESCRIPT_LANGUAGE_SERVER: ServerKind = ServerKind {
    language: Language::Typescript,
    name: "typescript-language-server",
    binary: "typescript-language-server",
    args: &["--stdio"],
    check_version: false,
    open_documents: true,
    language_id: "typescript",
    // TypeScript 7 is the native port, without the `tsserver.js` the server
    // drives: the last JavaScript line it is.
    install: Install::Npm(&["typescript-language-server", "typescript@6"]),
};

pub const SERVER_KINDS: [&ServerKind; 3] = [&RUST_ANALYZER, &PYRIGHT, &TYPESCRIPT_LANGUAGE_SERVER];

/// The server for `language`.
pub fn kind_for(language: Language) -> &'static ServerKind {
    SERVER_KINDS
        .into_iter()
        .find(|k| k.language == language)
        .expect("every language has a server")
}

/// How to start a server: the executable and its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerLaunch {
    pub program: PathBuf,
    pub args: Vec<String>,
}

/// Whether a language's server can be started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Availability {
    Found(ServerLaunch),
    /// Not installed; the text says what is missing.
    Missing(String),
}

/// The server to use for each language.
#[derive(Debug, Clone, Default)]
pub struct Servers(HashMap<Language, Availability>);

impl Servers {
    /// No server for any language.
    pub fn none() -> Self {
        Self::default()
    }

    /// `launch` for `language`, no server for the others.
    pub fn only(language: Language, launch: ServerLaunch) -> Self {
        Self(HashMap::from([(language, Availability::Found(launch))]))
    }

    pub fn with(mut self, language: Language, availability: Availability) -> Self {
        self.0.insert(language, availability);
        self
    }

    pub fn get(&self, language: Language) -> Availability {
        self.0.get(&language).cloned().unwrap_or_else(|| {
            Availability::Missing(format!("{} is not installed", kind_for(language).name))
        })
    }
}

/// `initializationOptions` for `kind`, started by `launch`, serving the
/// supplied linked Rust projects.
pub(crate) fn initialization_options(
    kind: &ServerKind,
    launch: &ServerLaunch,
    manifests: &[PathBuf],
    trusted: bool,
) -> Value {
    match kind.language {
        // Build scripts and proc macros run the project's code: only when trusted.
        // Checking runs build scripts too, so it stays off.
        Language::Rust => json!({
            "linkedProjects": manifests
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>(),
            "cargo": { "buildScripts": { "enable": trusted } },
            "procMacro": { "enable": trusted },
            "checkOnSave": false,
            "diagnostics": { "enable": false },
            "files": { "watcher": "server" },
        }),
        // No global plugins. The TypeScript installed beside the server
        // runs, so tsconfig plugins (found next to the TypeScript that runs)
        // and the project's own TypeScript run only when trusted, and then
        // before ours. Automatic type acquisition downloads packages: only
        // for trusted projects too.
        Language::Typescript => {
            let mut options = json!({
                "plugins": [],
                "disableAutomaticTypingAcquisition": !trusted,
            });
            if let Some(tsserver) = bundled_tsserver(launch) {
                let key = if trusted { "fallbackPath" } else { "path" };
                options["tsserver"] = json!({ key: tsserver.display().to_string() });
            }
            options
        }
        Language::Python => Value::Null,
    }
}

fn candidate_node_modules(launch: &ServerLaunch) -> Vec<PathBuf> {
    let Some(dir) = launch.program.parent() else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    if let Some(parent) = dir.parent() {
        dirs.push(parent.to_path_buf());
    }
    dirs.push(dir.join("node_modules"));
    if let Some(parent) = dir.parent() {
        dirs.push(parent.join("lib").join("node_modules"));
    }
    dirs
}

/// The `tsserver.js` of the `typescript` package installed with the
/// server: beside it in `node_modules` (`node_modules/.bin/<server>`), in
/// the `node_modules` next to a global npm shim (Windows), or in
/// `lib/node_modules` beside a global `bin` (Unix).
fn bundled_tsserver(launch: &ServerLaunch) -> Option<PathBuf> {
    candidate_node_modules(launch)
        .into_iter()
        .map(|modules| modules.join("typescript").join("lib").join("tsserver.js"))
        .find(|p| p.is_file())
}

fn is_ts7_dir(ts_dir: &Path) -> bool {
    if ts_dir.join("lib").join("tsserver.js").is_file() {
        return false;
    }
    let Ok(raw) = std::fs::read_to_string(ts_dir.join("package.json")) else {
        return false;
    };
    let Ok(json) = serde_json::from_str::<Value>(&raw) else {
        return false;
    };
    json["version"]
        .as_str()
        .and_then(|v| v.split('.').next())
        .and_then(|major| major.parse::<u32>().ok())
        .is_some_and(|major| major >= 7)
}

/// Whether the project has TypeScript 7 installed without `tsserver.js`.
pub(crate) fn project_is_ts7_only(root: &Path) -> bool {
    is_ts7_dir(&root.join("node_modules").join("typescript"))
}

/// Whether the language server's bundled TypeScript is version 7 without `tsserver.js`.
pub(crate) fn bundled_is_ts7_only(launch: &ServerLaunch) -> bool {
    candidate_node_modules(launch)
        .into_iter()
        .any(|modules| is_ts7_dir(&modules.join("typescript")))
}

pub(crate) fn ts7_requirement_message(server_name: &str) -> String {
    format!(
        "TypeScript 7 detected, but {server_name} requires TypeScript 6 (tsserver.js). Install typescript@6 beside {server_name} or in the project."
    )
}

/// Every top-level `Cargo.toml` under `root`: those with no `Cargo.toml` in
/// a folder above them (inside `root`), so each workspace or standalone
/// crate of a monorepo is linked once. Absolute paths, sorted.
pub fn linked_projects(root: &Path) -> Vec<PathBuf> {
    let mut manifests: Vec<PathBuf> = ignore::WalkBuilder::new(root)
        .require_git(false)
        .hidden(false)
        .git_global(false)
        .filter_entry(|e| {
            !(e.file_type().is_some_and(|t| t.is_dir())
                && ALWAYS_SKIP.iter().any(|skip| e.file_name() == *skip))
        })
        .build()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()) && e.file_name() == "Cargo.toml")
        .map(|e| e.into_path())
        .collect();
    manifests.sort();
    let dirs: Vec<PathBuf> = manifests
        .iter()
        .filter_map(|m| m.parent().map(Path::to_path_buf))
        .collect();
    manifests
        .into_iter()
        .filter(|m| {
            let dir = m.parent().unwrap_or(root);
            !dirs.iter().any(|d| d != dir && dir.starts_with(d))
        })
        .collect()
}
