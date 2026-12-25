//! Job seam: analysis jobs through the command layer, observed through the
//! events they emit and the state they leave behind.

use maintrail_app_lib::commands::{self, AppState, JobEvent, JobRequest};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tempfile::TempDir;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// An app state whose recent-projects file lives in a temp dir.
fn state_in(dir: &TempDir) -> AppState {
    AppState::with_recents_file(dir.path().join("recent-projects.json"))
}

/// Every event a job emitted, as `(event name, JSON payload)`.
#[derive(Default)]
struct Events(Mutex<Vec<(String, serde_json::Value)>>);

impl Events {
    fn push(&self, event: JobEvent) {
        let json = serde_json::to_value(&event).unwrap();
        self.0
            .lock()
            .unwrap()
            .push((event.name().to_string(), json));
    }
    fn all(&self) -> Vec<(String, serde_json::Value)> {
        self.0.lock().unwrap().clone()
    }
    /// The payload of the first `name` event.
    fn first(&self, name: &str) -> serde_json::Value {
        self.all()
            .into_iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("no {name} event"))
            .1
    }
    fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = self.all().into_iter().map(|(n, _)| n).collect();
        names.dedup();
        names
    }
}

fn run(state: &AppState, request: JobRequest) -> (u64, Events) {
    let job = commands::start_job(state, request).unwrap();
    let id = job.id();
    let events = Events::default();
    let _ = job.run(state, &|e| events.push(e));
    (id, events)
}

#[test]
fn an_analysis_job_reports_progress_then_a_snapshot_and_opens_the_project() {
    let tmp = TempDir::new().unwrap();
    let state = state_in(&tmp);
    let (id, events) = run(&state, JobRequest::Open(fixture("hello")));

    assert_eq!(
        events.names(),
        [
            "analysis://progress",
            "analysis://snapshot",
            "analysis://resolver-status",
            "analysis://progress"
        ],
        "after the snapshot, the language-server stage (no servers here)"
    );
    let all = events.all();
    assert!(all.iter().all(|(_, json)| json["jobId"] == id));
    let mut phases: Vec<_> = all
        .iter()
        .filter(|(n, _)| n == "analysis://progress")
        .map(|(_, json)| json["phase"].as_str().unwrap().to_string())
        .collect();
    phases.dedup();
    assert_eq!(
        phases,
        ["walking", "parsing", "indexing", "resolving", "done"],
        "every phase arrives, in order"
    );

    let snapshot = &events.first("analysis://snapshot");
    assert_eq!(snapshot["project"]["fileCount"], 1);
    assert_eq!(
        snapshot["project"]["entryPoints"][0]["id"],
        "src/main.rs::main"
    );
    assert_eq!(snapshot["project"]["nodeCount"], 4);
    assert_eq!(snapshot["project"]["edgeCount"], 3);
    assert_eq!(snapshot["project"]["heuristicEdgeCount"], 0);
    assert!(commands::get_workflow(&state, "src/main.rs::main", None).is_ok());
}

#[test]
fn an_unreadable_folder_ends_the_job_with_an_error_and_keeps_the_open_project() {
    let tmp = TempDir::new().unwrap();
    let state = state_in(&tmp);
    run(&state, JobRequest::Open(fixture("hello")));

    let (id, events) = run(&state, JobRequest::Open(tmp.path().join("missing")));
    let (name, json) = events.all().last().unwrap().clone();
    assert_eq!(name, "analysis://error");
    assert_eq!(json["jobId"], id);
    let message = json["message"].as_str().unwrap();
    assert!(message.contains("missing"), "names the folder: {message}");
    assert!(
        commands::get_workflow(&state, "src/main.rs::main", None).is_ok(),
        "the previous project stays open"
    );
}

#[test]
fn a_cancelled_job_emits_cancelled_and_opens_nothing() {
    let tmp = TempDir::new().unwrap();
    let state = state_in(&tmp);
    let job = commands::start_job(&state, JobRequest::Open(fixture("hello"))).unwrap();
    commands::cancel_analysis(&state, job.id());
    let events = Events::default();
    let _ = job.run(&state, &|e| events.push(e));

    assert_eq!(events.all().last().unwrap().0, "analysis://cancelled");
    assert!(!events.names().contains(&"analysis://snapshot".to_string()));
    assert!(
        commands::list_entry_points(&state).is_err(),
        "no project open"
    );
}

#[test]
fn opening_another_project_cancels_the_running_job_and_replaces_the_project() {
    let tmp = TempDir::new().unwrap();
    let state = state_in(&tmp);
    let first = commands::start_job(&state, JobRequest::Open(fixture("hello"))).unwrap();
    let second = commands::start_job(&state, JobRequest::Open(fixture("cycles"))).unwrap();
    assert_ne!(first.id(), second.id());

    let first_events = Events::default();
    let _ = first.run(&state, &|e| first_events.push(e));
    assert_eq!(first_events.all().last().unwrap().0, "analysis://cancelled");

    let _ = second.run(&state, &|_| {});
    assert!(commands::get_workflow(&state, "src/main.rs::ping", None).is_ok());
    assert!(commands::get_workflow(&state, "src/main.rs::greet", None).is_err());
}

#[test]
fn cancelling_an_old_job_id_leaves_the_current_job_running() {
    let tmp = TempDir::new().unwrap();
    let state = state_in(&tmp);
    let (old, _) = run(&state, JobRequest::Open(fixture("hello")));
    let job = commands::start_job(&state, JobRequest::Open(fixture("cycles"))).unwrap();
    commands::cancel_analysis(&state, old);
    let events = Events::default();
    let _ = job.run(&state, &|e| events.push(e));
    assert!(events.names().contains(&"analysis://snapshot".to_string()));
    assert!(!events.names().contains(&"analysis://cancelled".to_string()));
}

#[test]
fn reanalyze_picks_up_changed_files_of_the_open_project() {
    let tmp = TempDir::new().unwrap();
    let state = state_in(&tmp);
    assert!(
        commands::start_job(&state, JobRequest::Reanalyze).is_err(),
        "no project open yet"
    );

    let proj = tmp.path().join("proj");
    std::fs::create_dir_all(proj.join("src")).unwrap();
    std::fs::write(proj.join("src/main.rs"), "fn main() {}\n").unwrap();
    run(&state, JobRequest::Open(proj.clone()));
    std::fs::write(proj.join("src/extra.rs"), "pub fn extra() {}\n").unwrap();

    let (_, events) = run(&state, JobRequest::Reanalyze);
    let snapshot = events.first("analysis://snapshot");
    assert_eq!(snapshot["project"]["fileCount"], 2);
    assert_eq!(
        commands::search_nodes(&state, "extra", None).unwrap()[0].id,
        "src/extra.rs::extra"
    );
}

#[test]
fn recent_projects_are_most_recent_first_without_duplicates_and_persist() {
    let tmp = TempDir::new().unwrap();
    let state = state_in(&tmp);
    assert!(commands::list_recent_projects(&state).is_empty());

    run(&state, JobRequest::Open(fixture("hello")));
    run(&state, JobRequest::Open(fixture("cycles")));
    run(&state, JobRequest::Open(fixture("hello")));
    run(&state, JobRequest::Open(tmp.path().join("missing")));

    let expected = [
        fixture("hello").display().to_string(),
        fixture("cycles").display().to_string(),
    ];
    assert_eq!(commands::list_recent_projects(&state), expected);
    let reopened = state_in(&tmp);
    assert_eq!(
        commands::list_recent_projects(&reopened),
        expected,
        "kept on disk"
    );
}

#[test]
fn edges_resolved_is_part_of_the_event_contract() {
    use maintrail_app_lib::commands::HoverSignaturesResponse;
    use maintrail_lsp::FallbackReason;
    use std::collections::BTreeMap;

    let event = JobEvent::EdgesResolved {
        job_id: 7,
        revision: 2,
        upgraded: Vec::new(),
        added: Vec::new(),
        removed: vec!["a->b#1".to_string()],
        edge_count: 4,
        heuristic_edge_count: 1,
    };
    assert_eq!(event.name(), "analysis://edges-resolved");
    assert_eq!(
        serde_json::to_value(&event).unwrap(),
        serde_json::json!({
            "jobId": 7, "revision": 2, "upgraded": [], "added": [], "removed": ["a->b#1"],
            "edgeCount": 4, "heuristicEdgeCount": 1
        })
    );

    let meta = JobEvent::MetadataUpgraded {
        job_id: 7,
        revision: 3,
        nodes: Vec::new(),
        import_edges: Vec::new(),
    };
    assert_eq!(meta.name(), "analysis://metadata-upgraded");
    assert_eq!(
        serde_json::to_value(&meta).unwrap(),
        serde_json::json!({
            "jobId": 7, "revision": 3, "nodes": [], "importEdges": []
        })
    );

    let hover = HoverSignaturesResponse {
        revision: 4,
        signatures: BTreeMap::from([("a.ts::foo".to_string(), "→ string".to_string())]),
    };
    assert_eq!(
        serde_json::to_value(&hover).unwrap(),
        serde_json::json!({
            "revision": 4,
            "signatures": { "a.ts::foo": "→ string" }
        })
    );

    assert_eq!(
        serde_json::to_value(FallbackReason::Untrusted).unwrap(),
        "untrusted"
    );
}
