//! The website's Demo replays what the engine finds in the sample project.
//!
//! Re-record it after changing the sample project or the engine:
//! `cargo test -p maintrail-lsp --test demo_recording -- --ignored`.

use maintrail_core::{Analysis, GraphData, HeuristicResolver, Resolution, analyze};
use maintrail_lsp::{LspOptions, LspResolver, RUST_ANALYZER, Servers, install, locate};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// What the Demo needs to run without the engine.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Recording {
    /// The workflow from each function and method, by its id.
    workflows: BTreeMap<String, GraphData>,
    /// The source of each symbol, by its id.
    snippets: BTreeMap<String, String>,
}

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn sample_project() -> PathBuf {
    repo("crates/maintrail-core/tests/fixtures/rust_project")
}

fn recording_path() -> PathBuf {
    repo("website/src/demo/recording.json")
}

fn record(a: &Analysis) -> Recording {
    let root = sample_project();
    let snippet = |file: &str, (start, end): (usize, usize)| {
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        let lines: Vec<&str> = text.lines().skip(start - 1).take(end + 1 - start).collect();
        lines.join("\n")
    };
    Recording {
        workflows: a
            .graph
            .nodes()
            .filter(|n| maintrail_core::is_traceable_root(n))
            .filter_map(|n| Some((n.id.clone(), a.graph.workflow(&n.id, None)?)))
            .collect(),
        snippets: a
            .graph
            .nodes()
            .map(|n| (n.id.clone(), snippet(&n.file_path, n.line_range)))
            .collect(),
    }
}

fn recorded() -> (String, Recording) {
    let text = std::fs::read_to_string(recording_path()).expect("the Demo has been recorded");
    let recording = serde_json::from_str(&text).expect("the recording has the engine's shape");
    (text, recording)
}

/// The one link of the Demo's first workflow that rust-analyzer does not
/// confirm: the literal `Self { user }`. The Demo draws it faded, as the app does.
const UNCONFIRMED: [&str; 1] = ["src/auth.rs::Session.new -> src/auth.rs::Session"];

/// The links of the Demo's first workflow that were only matched by name.
fn unconfirmed(recording: &Recording) -> Vec<String> {
    recording.workflows["src/main.rs::main"]
        .edges
        .iter()
        .filter(|e| e.resolution == Resolution::Heuristic)
        .map(|e| format!("{} -> {}", e.source, e.target))
        .collect()
}

/// Cargo refuses to load a package inside this repository's workspace, which
/// leaves rust-analyzer with nothing to answer from: give it a copy outside.
fn copy_of_sample_project() -> TempDir {
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy(&entry.path(), &target);
            } else {
                std::fs::copy(entry.path(), target).unwrap();
            }
        }
    }
    let dir = TempDir::new().unwrap();
    copy(&sample_project(), dir.path());
    dir
}

/// Without a language server, so it runs everywhere: which symbols there are,
/// their source and what each one calls. Which links are confirmed is left to
/// the recording.
#[test]
fn the_demo_matches_the_sample_project() {
    type Calls = Vec<(String, String, usize)>;
    fn calls(r: &Recording) -> BTreeMap<&str, (Vec<String>, Calls)> {
        r.workflows
            .iter()
            .map(|(root, g)| {
                let mut nodes: Vec<_> = g.nodes.iter().map(|n| n.id.clone()).collect();
                let mut edges: Vec<_> = g
                    .edges
                    .iter()
                    .map(|e| (e.source.clone(), e.target.clone(), e.order))
                    .collect();
                nodes.sort();
                edges.sort();
                (root.as_str(), (nodes, edges))
            })
            .collect()
    }
    let now = record(&analyze(&sample_project(), &HeuristicResolver));
    let (_, recorded) = recorded();
    let hint = "the sample project changed: re-record the Demo (see the top of this file)";

    assert_eq!(recorded.snippets, now.snippets, "{hint}");
    assert_eq!(calls(&recorded), calls(&now), "{hint}");
}

#[test]
fn the_demo_names_no_folder_of_the_machine_it_was_recorded_on() {
    let (text, recorded) = recorded();

    for node in recorded.workflows.values().flat_map(|g| &g.nodes) {
        assert!(node.file_path.starts_with("src/"), "{}", node.file_path);
    }
    for absolute in [":\\\\", ":/", "/home/", "/Users/", "\\\\Users"] {
        assert!(!text.contains(absolute), "found {absolute:?}");
    }
}

#[test]
fn rust_analyzer_confirmed_the_demos_links() {
    let (_, recorded) = recorded();

    assert_eq!(unconfirmed(&recorded), UNCONFIRMED);
}

#[test]
#[ignore = "records the Demo with rust-analyzer (downloads it if missing)"]
fn record_the_demo() {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let app_data = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lsp-servers");
    let launch = locate(&RUST_ANALYZER, &path, &app_data).unwrap_or_else(|| {
        install(&RUST_ANALYZER, &path, &app_data, &|_| {}).expect("rust-analyzer installs");
        locate(&RUST_ANALYZER, &path, &app_data).expect("the installed server is found")
    });
    let project = copy_of_sample_project();
    let root = project.path();
    let servers = Servers::only(RUST_ANALYZER.language, launch);
    let resolver = LspResolver::new(root, false, servers, LspOptions::default());
    let recording = record(&analyze(root, &resolver));
    resolver.shutdown();
    assert_eq!(unconfirmed(&recording), UNCONFIRMED, "not saved");

    let mut json = serde_json::to_string_pretty(&recording).unwrap();
    json.push('\n');
    std::fs::create_dir_all(recording_path().parent().unwrap()).unwrap();
    std::fs::write(recording_path(), json).unwrap();
}
