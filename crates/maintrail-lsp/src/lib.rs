//! Language-server call resolution for Maintrail: a thin LSP client over
//! stdio that implements the engine's [`CallResolver`] contract, plus
//! finding and installing the servers.
//!
//! The engine has no async runtime; this crate keeps its own (tokio) and
//! offers blocking calls.
//!
//! [`CallResolver`]: maintrail_core::CallResolver

mod client;
mod install;
mod location;
mod resolve;
mod restricted;
mod servers;

pub use install::{
    InstallStep, NODE_MISSING, detect, detect_for_project, find_on_path, install, locate,
};
pub use resolve::{Fallback, FallbackReason, LanguageStatus, LspOptions, LspResolver};
pub use servers::{
    Availability, Install, PYRIGHT, RUST_ANALYZER, SERVER_KINDS, ServerKind, ServerLaunch, Servers,
    TYPESCRIPT_LANGUAGE_SERVER, kind_for, linked_projects,
};

/// Keeps a child process from opening a console window (Windows GUI apps).
pub(crate) fn no_console_window(command: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}
