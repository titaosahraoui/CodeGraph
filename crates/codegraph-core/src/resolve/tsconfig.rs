//! tsconfig/jsconfig `baseUrl` and `paths`: which project paths a bare
//! specifier such as `@/services/admin` may stand for. The nearest config
//! above the importing file applies; `extends` is followed within the project.

use crate::analyzers::FileAnalysis;
use crate::model::Language;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;

const CONFIG_NAMES: &[&str] = &["tsconfig.json", "jsconfig.json"];
const MAX_EXTENDS: usize = 8;

/// A `paths` entry: pattern and the repo-relative places it may stand for.
type PathEntry = (String, Vec<String>);

#[derive(Debug, Clone, Default)]
struct AliasConfig {
    /// Repo-relative folder bare specifiers resolve against (`baseUrl`).
    base_url: Option<String>,
    /// `(pattern, replacements)` with replacements repo-relative.
    paths: Vec<PathEntry>,
    /// Explicit `compilerOptions.verbatimModuleSyntax` when present.
    verbatim_module_syntax: Option<bool>,
}

/// Path aliases of a project, by the folder their config sits in.
#[derive(Debug, Default)]
pub(crate) struct PathAliases {
    configs: HashMap<String, AliasConfig>,
}

impl PathAliases {
    /// Reads the configs found in the folders of the TS/JS files of `files`
    /// and their ancestors up to `root`.
    pub(crate) fn load(root: &Path, files: &[FileAnalysis]) -> Self {
        let mut dirs: HashSet<String> = HashSet::new();
        for file in files.iter().filter(|f| f.language == Language::Typescript) {
            let mut dir = parent(&file.file_path);
            loop {
                if !dirs.insert(dir.to_string()) || dir.is_empty() {
                    break;
                }
                dir = parent(dir);
            }
        }
        let mut configs = HashMap::new();
        for dir in dirs {
            for name in CONFIG_NAMES {
                let rel = join(&dir, name);
                if let Some(config) = read_config(root, &rel, 0)
                    && (config.base_url.is_some()
                        || !config.paths.is_empty()
                        || config.verbatim_module_syntax.is_some())
                {
                    configs.insert(dir.clone(), config);
                    break;
                }
            }
        }
        Self { configs }
    }

    /// Repo-relative paths (extension not yet added) a non-relative
    /// `specifier` may name from `from_file`, most specific first.
    pub(crate) fn candidates(&self, from_file: &str, specifier: &str) -> Vec<String> {
        let mut dir = parent(from_file);
        let config = loop {
            if let Some(config) = self.configs.get(dir) {
                break config;
            }
            if dir.is_empty() {
                return Vec::new();
            }
            dir = parent(dir);
        };
        let mut out = Vec::new();
        let mut matches: Vec<(usize, &PathEntry, &str)> = Vec::new();
        for entry in &config.paths {
            if let Some(star) = matches_pattern(&entry.0, specifier) {
                matches.push((entry.0.len(), entry, star));
            }
        }
        // The longest pattern is the most specific.
        matches.sort_by_key(|(len, _, _)| std::cmp::Reverse(*len));
        for (_, (_, replacements), star) in matches {
            out.extend(replacements.iter().map(|r| r.replacen('*', star, 1)));
        }
        if let Some(base) = &config.base_url {
            out.push(normalize(&join(base, specifier)));
        }
        out
    }

    /// Whether the nearest tsconfig/jsconfig above `from_file` sets
    /// `compilerOptions.verbatimModuleSyntax: true`.
    pub(crate) fn verbatim_module_syntax(&self, from_file: &str) -> bool {
        let mut dir = parent(from_file);
        loop {
            if let Some(config) = self.configs.get(dir)
                && let Some(vms) = config.verbatim_module_syntax
            {
                return vms;
            }
            if dir.is_empty() {
                return false;
            }
            dir = parent(dir);
        }
    }
}

/// The part of `specifier` a `*` in `pattern` stands for, if it matches.
fn matches_pattern<'s>(pattern: &str, specifier: &'s str) -> Option<&'s str> {
    match pattern.split_once('*') {
        None => (pattern == specifier).then_some(""),
        Some((prefix, suffix)) => specifier
            .strip_prefix(prefix)?
            .strip_suffix(suffix)
            .filter(|_| specifier.len() >= prefix.len() + suffix.len()),
    }
}

fn read_config(root: &Path, rel: &str, depth: usize) -> Option<AliasConfig> {
    if depth > MAX_EXTENDS {
        return None;
    }
    let text = std::fs::read_to_string(root.join(rel)).ok()?;
    let json: Value = serde_json::from_str(&strip_jsonc(&text)).ok()?;
    let dir = parent(rel);
    let mut config = json
        .get("extends")
        .and_then(Value::as_str)
        .filter(|e| e.starts_with('.'))
        .and_then(|e| {
            let mut target = normalize(&join(dir, e));
            if !target.ends_with(".json") {
                target.push_str(".json");
            }
            read_config(root, &target, depth + 1)
        })
        .unwrap_or_default();
    let options = json.get("compilerOptions");
    if let Some(base) = options
        .and_then(|o| o.get("baseUrl"))
        .and_then(Value::as_str)
    {
        config.base_url = Some(normalize(&join(dir, base)));
    }
    if let Some(paths) = options
        .and_then(|o| o.get("paths"))
        .and_then(Value::as_object)
    {
        let base = config.base_url.clone().unwrap_or_else(|| dir.to_string());
        config.paths = paths
            .iter()
            .map(|(pattern, targets)| {
                let targets = targets
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(|t| normalize(&join(&base, t)))
                    .collect();
                (pattern.clone(), targets)
            })
            .collect();
    }
    if let Some(vms) = options
        .and_then(|o| o.get("verbatimModuleSyntax"))
        .and_then(Value::as_bool)
    {
        config.verbatim_module_syntax = Some(vms);
    }
    Some(config)
}

/// `text` without `//` and `/* */` comments and trailing commas: what
/// tsconfig files may contain beyond JSON.
fn strip_jsonc(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let (mut i, mut in_string) = (0, false);
    while i < chars.len() {
        let c = chars[i];
        if in_string {
            out.push(c);
            if c == '\\' && i + 1 < chars.len() {
                out.push(chars[i + 1]);
                i += 1;
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
            out.push(c);
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i += 2;
            continue;
        } else {
            out.push(c);
        }
        i += 1;
    }
    // Trailing commas before `}` or `]`.
    let bytes: Vec<char> = out.chars().collect();
    let mut cleaned = String::with_capacity(out.len());
    let mut in_string = false;
    for (i, &c) in bytes.iter().enumerate() {
        if in_string {
            if c == '"' && bytes[i - 1] != '\\' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
        } else if c == ',' {
            let next = bytes[i + 1..].iter().find(|c| !c.is_whitespace());
            if matches!(next, Some('}' | ']')) {
                continue;
            }
        }
        cleaned.push(c);
    }
    cleaned
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

fn join(dir: &str, rest: &str) -> String {
    if dir.is_empty() {
        rest.to_string()
    } else {
        format!("{dir}/{rest}")
    }
}

/// `a/./b/../c` → `a/c`.
fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}
