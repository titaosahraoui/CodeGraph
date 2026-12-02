//! Project walking: find source files and analyze them in parallel.

use crate::analyzers::{AnalyzerSet, FileAnalysis};
use rayon::prelude::*;
use serde::Serialize;
use std::path::{Path, PathBuf};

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
}

/// Walks `root` (honouring `.gitignore` even outside a git repo, plus
/// [`ALWAYS_SKIP`]) and analyzes every file an analyzer in `set` claims.
pub fn analyze_files(root: &Path, set: &AnalyzerSet) -> ProjectAnalysis {
    let paths = collect_source_files(root, &set.extensions());
    let results: Vec<Result<FileAnalysis, SkippedFile>> = paths
        .par_iter()
        .map(|path| analyze_one(root, path, set))
        .collect();

    let mut files = Vec::new();
    let mut skipped = Vec::new();
    for result in results {
        match result {
            Ok(file) => files.push(file),
            Err(skip) => skipped.push(skip),
        }
    }
    files.sort_by(|a, b| a.file_path.cmp(&b.file_path));
    skipped.sort_by(|a, b| a.file_path.cmp(&b.file_path));
    ProjectAnalysis {
        root: root.to_path_buf(),
        files,
        skipped,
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

fn collect_source_files(root: &Path, extensions: &[&str]) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = ignore::WalkBuilder::new(root)
        .require_git(false)
        .hidden(false)
        // Results must not depend on the machine: ignore user-global git excludes.
        .git_global(false)
        .filter_entry(|entry| {
            !(entry.file_type().is_some_and(|t| t.is_dir())
                && ALWAYS_SKIP.iter().any(|skip| entry.file_name() == *skip))
        })
        .build()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_some_and(|t| t.is_file()))
        .map(|entry| entry.into_path())
        .filter(|path| {
            path.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| extensions.contains(&e))
        })
        .collect();
    paths.sort();
    paths
}

/// Repo-relative path with `/` separators on every OS.
fn rel_path(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}
