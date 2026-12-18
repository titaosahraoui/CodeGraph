//! Job seam, language-server stage: after the heuristic snapshot a job asks
//! the servers (here a scripted in-process resolver) and streams edge
//! upgrades, then reports how each language went.

use codegraph_app_lib::commands::{self, AppState, JobEvent, JobRequest};
use codegraph_app_lib::servers::ServerResolver;
use codegraph_core::walk::ProjectAnalysis;
use codegraph_core::{
    CallResolver, HeuristicResolver, JobControl, Language, SiteAnswer, SiteRef, SymbolIndex,
};
use codegraph_lsp::{Fallback, FallbackReason, LanguageStatus};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tempfile::TempDir;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// How the scripted resolver behaves.
#[derive(Clone, Copy)]
enum Script {
    /// Confirms every heuristic call, one batch per call.
    ConfirmAll,
    /// Waits until the job is cancelled.
    Hang,
    /// Has no server for Rust.
    Missing,
}

/// What happened to the resolvers a state made.
#[derive(Default)]
struct Log {
    /// (root, trusted) of each resolver made, in order.
    made: Vec<(PathBuf, bool)>,
    /// How many were shut down.
    shut_down: usize,
    changed_files: Vec<String>,
}

struct Scripted {
    script: Script,
    log: Arc<Mutex<Log>>,
}

impl ServerResolver for Scripted {
    fn resolve_answers(
        &self,
        project: &ProjectAnalysis,
        index: &SymbolIndex,
        job: &JobControl,
        on_answers: &mut dyn FnMut(Vec<(SiteRef, SiteAnswer)>),
    ) -> Vec<LanguageStatus> {
        let mut status = LanguageStatus {
            language: Language::Rust,
            server: "fake".into(),
            answered: 0,
            total: 0,
            fallback: None,
        };
        match self.script {
            Script::ConfirmAll => {
                for call in HeuristicResolver.resolve(project, index) {
                    status.answered += 1;
                    let site = SiteRef {
                        file_idx: call.file_idx,
                        site_idx: call.site_idx,
                    };
                    let answer = SiteAnswer::Targets {
                        target_id: call.target_id,
                        implementations: vec![],
                    };
                    on_answers(vec![(site, answer)]);
                }
            }
            Script::Hang => {
                while !job.cancel.is_cancelled() {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            Script::Missing => {
                status.fallback = Some(Fallback {
                    reason: FallbackReason::Missing,
                    message: "rust-analyzer is not installed".into(),
                });
            }
        }
        vec![status]
    }

    fn files_changed(&self, files: &[String]) {
        self.log
            .lock()
            .unwrap()
            .changed_files
            .extend_from_slice(files);
    }

    fn shutdown(&self) {
        self.log.lock().unwrap().shut_down += 1;
    }
}

/// A state in `dir` whose resolvers follow `script`, and their log.
fn state_with(dir: &TempDir, script: Script) -> (AppState, Arc<Mutex<Log>>) {
    let log = Arc::new(Mutex::new(Log::default()));
    let made = Arc::clone(&log);
    let state =
        AppState::in_folder(dir.path().to_path_buf()).with_resolvers(move |root, trusted| {
            made.lock()
                .unwrap()
                .made
                .push((root.to_path_buf(), trusted));
            Arc::new(Scripted {
                script,
                log: Arc::clone(&made),
            }) as Arc<dyn ServerResolver>
        });
    (state, log)
}

/// Every event a job emitted, as `(event name, JSON payload)`.
fn run(state: &AppState, request: JobRequest) -> Vec<(String, Value)> {
    let job = commands::start_job(state, request).unwrap();
    let events = Mutex::new(Vec::new());
    let _ = job.run(state, &|e: JobEvent| {
        events
            .lock()
            .unwrap()
            .push((e.name().to_string(), serde_json::to_value(&e).unwrap()))
    });
    events.into_inner().unwrap()
}

/// Event names, consecutive repeats collapsed.
fn names(events: &[(String, Value)]) -> Vec<&str> {
    let mut names: Vec<&str> = events.iter().map(|(n, _)| n.as_str()).collect();
    names.dedup();
    names
}

#[test]
fn server_answers_upgrade_edges_after_the_heuristic_snapshot() {
    let tmp = TempDir::new().unwrap();
    let (state, _) = state_with(&tmp, Script::ConfirmAll);

    let events = run(&state, JobRequest::Open(fixture("hello")));

    assert_eq!(
        names(&events),
        [
            "analysis://progress",
            "analysis://snapshot",
            "analysis://edges-resolved",
            "analysis://resolver-status",
            "analysis://progress",
        ]
    );
    let snapshot = &events
        .iter()
        .find(|(n, _)| n == "analysis://snapshot")
        .unwrap()
        .1;
    assert_eq!(
        snapshot["project"]["heuristicEdgeCount"], 3,
        "the snapshot is the heuristic graph"
    );
    let batches: Vec<&Value> = events
        .iter()
        .filter(|(n, _)| n == "analysis://edges-resolved")
        .map(|(_, j)| j)
        .collect();
    let upgraded: usize = batches
        .iter()
        .map(|b| b["upgraded"].as_array().unwrap().len())
        .sum();
    assert_eq!(upgraded, 3);
    assert!(batches.iter().all(|b| {
        b["upgraded"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["resolution"] == "lsp")
    }));
    assert_eq!(batches.last().unwrap()["heuristicEdgeCount"], 0);
    assert_eq!(batches.last().unwrap()["edgeCount"], 3);
    assert_eq!(events.last().unwrap().1["phase"], "done");
    let status = &events
        .iter()
        .find(|(n, _)| n == "analysis://resolver-status")
        .unwrap()
        .1;
    let snap_rev = snapshot["revision"].as_u64().expect("snapshot revision");
    let mut prev_rev = snap_rev;
    for batch in &batches {
        let rev = batch["revision"].as_u64().expect("batch revision");
        assert!(rev > prev_rev, "{rev} should exceed {prev_rev}");
        prev_rev = rev;
    }
    let status_rev = status["revision"].as_u64().expect("status revision");
    assert!(status_rev > prev_rev, "{status_rev} should exceed {prev_rev}");

    let graph = commands::get_full_graph(&state).unwrap();
    assert!(
        graph
            .edges
            .iter()
            .all(|e| e.resolution == codegraph_core::Resolution::Lsp)
    );
}

#[test]
fn a_language_without_a_server_reports_why_and_keeps_heuristic_edges() {
    let tmp = TempDir::new().unwrap();
    let (state, _) = state_with(&tmp, Script::Missing);

    let events = run(&state, JobRequest::Open(fixture("hello")));

    let status = &events
        .iter()
        .find(|(n, _)| n == "analysis://resolver-status")
        .unwrap()
        .1;
    assert_eq!(
        status["languages"][0]["fallback"],
        serde_json::json!({ "reason": "missing", "message": "rust-analyzer is not installed" })
    );
    assert!(!names(&events).contains(&"analysis://edges-resolved"));
    let graph = commands::get_full_graph(&state).unwrap();
    assert!(
        graph
            .edges
            .iter()
            .all(|e| e.resolution == codegraph_core::Resolution::Heuristic)
    );
}

#[test]
fn cancelling_while_resolving_stops_and_keeps_the_heuristic_project() {
    let tmp = TempDir::new().unwrap();
    let (state, _) = state_with(&tmp, Script::Hang);
    let job = commands::start_job(&state, JobRequest::Open(fixture("hello"))).unwrap();
    let id = job.id();

    let events = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        s.spawn(|| {
            let _ = job.run(&state, &|e: JobEvent| {
                events.lock().unwrap().push(e.name().to_string())
            });
        });
        while !events
            .lock()
            .unwrap()
            .iter()
            .any(|n| n == "analysis://snapshot")
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        commands::cancel_analysis(&state, id);
    });

    let events = events.into_inner().unwrap();
    assert_eq!(
        events.last().unwrap(),
        "analysis://progress",
        "the stage ends with done"
    );
    assert!(!events.contains(&"analysis://resolver-status".to_string()));
    assert!(
        !events.contains(&"analysis://cancelled".to_string()),
        "the job already ended with its snapshot"
    );
    assert!(commands::get_workflow(&state, "src/main.rs::main", None).is_ok());
}

#[test]
fn servers_stay_up_for_the_open_project_and_stop_on_switch_or_quit() {
    let tmp = TempDir::new().unwrap();
    let (state, log) = state_with(&tmp, Script::ConfirmAll);

    run(&state, JobRequest::Open(fixture("hello")));
    run(&state, JobRequest::Reanalyze);
    assert_eq!(
        log.lock().unwrap().made.len(),
        1,
        "re-analysis reuses the servers"
    );
    assert_eq!(log.lock().unwrap().shut_down, 0);

    run(&state, JobRequest::Open(fixture("cycles")));
    assert_eq!(log.lock().unwrap().made.len(), 2);
    assert_eq!(
        log.lock().unwrap().shut_down,
        1,
        "the previous project's servers stopped"
    );

    state.shutdown_servers();
    assert_eq!(log.lock().unwrap().shut_down, 2);
}

#[test]
fn re_analysis_tells_the_servers_which_files_changed() {
    let tmp = TempDir::new().unwrap();
    let (state, log) = state_with(&tmp, Script::ConfirmAll);
    let proj = tmp.path().join("proj");
    std::fs::create_dir_all(proj.join("src")).unwrap();
    std::fs::write(proj.join("src/main.rs"), "fn main() {}\n").unwrap();
    std::fs::write(proj.join("src/same.rs"), "fn same() {}\n").unwrap();
    run(&state, JobRequest::Open(proj.clone()));

    std::fs::write(proj.join("src/extra.rs"), "pub fn extra() {}\n").unwrap();
    run(&state, JobRequest::Reanalyze);

    assert_eq!(log.lock().unwrap().changed_files, ["src/extra.rs"]);
}

#[test]
fn trusting_a_project_is_remembered_and_restarts_its_servers_with_it() {
    let tmp = TempDir::new().unwrap();
    let (state, log) = state_with(&tmp, Script::ConfirmAll);
    let events = run(&state, JobRequest::Open(fixture("hello")));
    let snapshot = &events
        .iter()
        .find(|(n, _)| n == "analysis://snapshot")
        .unwrap()
        .1;
    assert_eq!(
        snapshot["project"]["trusted"], false,
        "untrusted by default"
    );

    commands::set_project_trust(&state, true).unwrap();
    let events = run(&state, JobRequest::Reanalyze);

    let snapshot = &events
        .iter()
        .find(|(n, _)| n == "analysis://snapshot")
        .unwrap()
        .1;
    assert_eq!(snapshot["project"]["trusted"], true);
    let log = log.lock().unwrap();
    assert_eq!(
        log.made,
        [(fixture("hello"), false), (fixture("hello"), true)]
    );
    assert_eq!(log.shut_down, 1, "the untrusted servers stopped");

    let (reopened, _) = state_with(&tmp, Script::ConfirmAll);
    let events = run(&reopened, JobRequest::Open(fixture("hello")));
    let snapshot = &events
        .iter()
        .find(|(n, _)| n == "analysis://snapshot")
        .unwrap()
        .1;
    assert_eq!(snapshot["project"]["trusted"], true, "kept in app data");
}
