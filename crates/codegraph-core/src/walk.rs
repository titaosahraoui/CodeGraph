//! Project walking: find source files and analyze them in parallel.

use crate::analyzers::{AnalyzerSet, FileAnalysis};
use crate::job::{AnalyzeError, CancelToken, JobControl, Phase};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

/// Directories skipped even when no ignore file mentions them.
pub const ALWAYS_SKIP: &[&str] = &[
    "node_modules",
    "target",
    ".venv",
    "venv",
    "dist",
    "build",
    "__pycache__",
    ".git",
];

/// Files larger than this are skipped and reported.
pub const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// A source file that was not analyzed, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedFile {
    pub file_path: String,
    pub reason: String,
}

/// Per-file analyses of a project, sorted by file path.
#[derive(Debug, Clone)]
pub struct ProjectAnalysis {
    pub root: PathBuf,
    pub files: Vec<FileAnalysis>,
    pub skipped: Vec<SkippedFile>,
    /// Modified time of each analyzed or skipped file when it was read, so a
    /// re-analysis can tell which files changed. Files without one are absent.
    pub modified: HashMap<String, SystemTime>,
}

/// Walks `root` (honouring `.gitignore` even outside a git repo, plus
/// [`ALWAYS_SKIP`]) and analyzes every file an analyzer in `set` claims.
/// An unreadable `root` gives an empty analysis; see [`analyze_files_job`].
pub fn analyze_files(root: &Path, set: &AnalyzerSet) -> ProjectAnalysis {
    let cancel = CancelToken::default();
    let job = JobControl {
        cancel: &cancel,
        progress: &|_| {},
    };
    analyze_files_job(root, set, None, &job).unwrap_or_else(|_| ProjectAnalysis {
        root: root.to_path_buf(),
        files: Vec::new(),
        skipped: Vec::new(),
        modified: HashMap::new(),
    })
}

/// [`analyze_files`] as a job: reports the walking and parsing phases,
/// stops when cancelled and fails when `root` is not a readable folder.
///
/// With a `previous` analysis of the same root, a file whose modified time
/// is unchanged keeps its earlier result instead of being parsed again.
pub fn analyze_files_job(
    root: &Path,
    set: &AnalyzerSet,
    previous: Option<&ProjectAnalysis>,
    job: &JobControl,
) -> Result<ProjectAnalysis, AnalyzeError> {
    std::fs::read_dir(root).map_err(|e| AnalyzeError::Unreadable {
        path: root.to_path_buf(),
        reason: e.to_string(),
    })?;
    job.check()?;
    let found = collect_source_files(root, &set.extensions(), job)?;

    let mut modified = HashMap::new();
    let mut results: Vec<Result<FileAnalysis, SkippedFile>> = Vec::new();
    let mut paths = Vec::new();
    for path in found {
        let file_path = rel_path(root, &path);
        // Read the time before the contents: a write in between is caught next time.
        let time = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        match (
            time,
            previous.and_then(|p| p.earlier_result_if_unchanged(&file_path, time)),
        ) {
            (Some(_), Some(earlier)) => results.push(earlier),
            _ => paths.push(path),
        }
        if let Some(time) = time {
            modified.insert(file_path, time);
        }
    }

    let total = paths.len();
    let step = (total / 100).max(1);
    let parsed = AtomicUsize::new(0);
    job.report(Phase::Parsing, 0, total);
    let parsed_results: Vec<Option<Result<FileAnalysis, SkippedFile>>> = paths
        .par_iter()
        .map(|path| {
            if job.cancel.is_cancelled() {
                return None;
            }
            let result = analyze_one(root, path, set);
            let done = parsed.fetch_add(1, Ordering::Relaxed) + 1;
            if done.is_multiple_of(step) || done == total {
                job.report(Phase::Parsing, done, total);
            }
            Some(result)
        })
        .collect();
    job.check()?;

    let mut files = Vec::new();
    let mut skipped = Vec::new();
    results.extend(parsed_results.into_iter().flatten());
    for result in results {
        match result {
            Ok(file) => files.push(file),
            Err(skip) => skipped.push(skip),
        }
    }
    files.sort_by(|a, b| a.file_path.cmp(&b.file_path));
    skipped.sort_by(|a, b| a.file_path.cmp(&b.file_path));
    Ok(ProjectAnalysis {
        root: root.to_path_buf(),
        files,
        skipped,
        modified,
    })
}

impl ProjectAnalysis {
    /// The earlier result for `file_path`, if it was read at modified time `time`.
    fn earlier_result_if_unchanged(
        &self,
        file_path: &str,
        time: Option<SystemTime>,
    ) -> Option<Result<FileAnalysis, SkippedFile>> {
        if time.is_none() || self.modified.get(file_path) != time.as_ref() {
            return None;
        }
        if let Ok(i) = self
            .files
            .binary_search_by(|f| f.file_path.as_str().cmp(file_path))
        {
            return Some(Ok(self.files[i].clone()));
        }
        self.skipped
            .iter()
            .find(|s| s.file_path == file_path)
            .cloned()
            .map(Err)
    }
}

fn analyze_one(root: &Path, path: &Path, set: &AnalyzerSet) -> Result<FileAnalysis, SkippedFile> {
    let file_path = rel_path(root, path);
    let skip = |reason: String| SkippedFile {
        file_path: file_path.clone(),
        reason,
    };

    let len = std::fs::metadata(path)
        .map_err(|e| skip(format!("unreadable: {e}")))?
        .len();
    if len > MAX_FILE_BYTES {
        return Err(skip(format!(
            "too large: {len} bytes (limit {MAX_FILE_BYTES})"
        )));
    }
    let bytes = std::fs::read(path).map_err(|e| skip(format!("unreadable: {e}")))?;
    let source = String::from_utf8(bytes).map_err(|_| skip("not valid UTF-8".to_string()))?;

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    let analyzer = set
        .for_extension(ext)
        .expect("only files with a claimed extension are collected");
    Ok(analyzer.analyze_file(&file_path, &source))
}

/// How often (in files found) walking reports progress.
const WALK_REPORT_EVERY: usize = 64;

fn collect_source_files(
    root: &Path,
    extensions: &[&str],
    job: &JobControl,
) -> Result<Vec<PathBuf>, AnalyzeError> {
    job.report(Phase::Walking, 0, 0);
    let mut paths = Vec::new();
    let walker = ignore::WalkBuilder::new(root)
        .require_git(false)
        .hidden(false)
        // Results must not depend on the machine: ignore user-global git excludes.
        .git_global(false)
        .filter_entry(|entry| {
            !(entry.file_type().is_some_and(|t| t.is_dir())
                && ALWAYS_SKIP.iter().any(|skip| entry.file_name() == *skip))
        })
        .build()
        .filter_map(Result::ok);
    for entry in walker {
        // Checked for every entry, so a tree of non-source files stops too.
        job.check()?;
        let is_source = entry.file_type().is_some_and(|t| t.is_file())
            && entry
                .path()
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| extensions.contains(&e));
        if !is_source {
            continue;
        }
        paths.push(entry.into_path());
        if paths.len() % WALK_REPORT_EVERY == 0 {
            job.report(Phase::Walking, paths.len(), paths.len());
        }
    }
    job.report(Phase::Walking, paths.len(), paths.len());
    paths.sort();
    Ok(paths)
}

/// Repo-relative path with `/` separators on every OS.
fn rel_path(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}
