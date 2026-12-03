//! Analysis as a job: progress reports, cancellation and failures.

use serde::Serialize;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The stage an analysis is in, in the order they run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    /// Finding source files; `done` counts them, `total` grows with it.
    Walking,
    /// Parsing the files that need it; `total` is how many.
    Parsing,
    Indexing,
    Resolving,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub phase: Phase,
    pub done: usize,
    pub total: usize,
}

/// Shared flag asking a job to stop. Cloning shares it.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// What a running job is watched and steered by.
pub struct JobControl<'a> {
    pub cancel: &'a CancelToken,
    /// Called from any thread, possibly concurrently.
    pub progress: &'a (dyn Fn(Progress) + Sync),
}

impl JobControl<'_> {
    pub(crate) fn report(&self, phase: Phase, done: usize, total: usize) {
        (self.progress)(Progress { phase, done, total });
    }

    pub(crate) fn check(&self) -> Result<(), AnalyzeError> {
        if self.cancel.is_cancelled() {
            Err(AnalyzeError::Cancelled)
        } else {
            Ok(())
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnalyzeError {
    Cancelled,
    /// The project folder cannot be listed.
    Unreadable {
        path: PathBuf,
        reason: String,
    },
}

impl fmt::Display for AnalyzeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AnalyzeError::Cancelled => write!(f, "analysis cancelled"),
            AnalyzeError::Unreadable { path, reason } => {
                write!(f, "cannot read folder {}: {reason}", path.display())
            }
        }
    }
}

impl std::error::Error for AnalyzeError {}
