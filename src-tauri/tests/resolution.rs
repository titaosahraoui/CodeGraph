//! Job seam, language-server stage: after the heuristic snapshot a job asks
//! the servers (here a scripted in-process resolver) and streams edge
//! upgrades, then reports how each language went.

use maintrail_app_lib::commands::{self, AppState, JobEvent, JobRequest};
use maintrail_app_lib::servers::ServerResolver;
use maintrail_core::structure::AmbiguousImport;
use maintrail_core::walk::ProjectAnalysis;
use maintrail_core::{
    Analysis, Archetype, ArchetypeConfidence, CallResolver, HeuristicResolver, ImportTypeUpgrade,
    JobControl, Language, MetadataUpgrades, NodeKind, NodeMetadataUpgrade, SiteAnswer, SiteRef,
    SymbolIndex,
};
use maintrail_lsp::{Fallback, FallbackReason, LanguageStatus};
use serde_json::Value;
use std::collections::BTreeMap;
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
    /// Emits edge answers + TS metadata upgrades (optionally crashing mid-run).
    Pass2Metadata { crash: bool },
}

/// What happened to the resolvers a state made.
#[derive(Default)]
struct Log {
    /// (root, trusted) of each resolver made, in order.
    made: Vec<(PathBuf, bool)>,
    /// How many were shut down.
    shut_down: usize,
    changed_files: Vec<String>,
    hover_invalidations: usize,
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
        self.resolve_pass2(project, index, &[], job, on_answers, &mut |_| {})
    }

    fn resolve_pass2(
        &self,
        project: &ProjectAnalysis,
        index: &SymbolIndex,
        ambiguous_imports: &[AmbiguousImport],
        job: &JobControl,
        on_answers: &mut dyn FnMut(Vec<(SiteRef, SiteAnswer)>),
        on_metadata: &mut dyn FnMut(MetadataUpgrades),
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
            Script::Pass2Metadata { crash } => {
                status.language = Language::Typescript;
                status.server = "typescript-language-server".into();
                let mut batch = Vec::new();
                for call in HeuristicResolver.resolve(project, index) {
                    status.answered += 1;
                    batch.push((
                        SiteRef {
                            file_idx: call.file_idx,
                            site_idx: call.site_idx,
                        },
                        SiteAnswer::Targets {
                            target_id: call.target_id,
                            implementations: vec![],
                        },
                    ));
                }
                if !batch.is_empty() {
                    on_answers(batch);
                }
                let mut meta = MetadataUpgrades::default();
                for amb in ambiguous_imports {
                    meta.imports.push(ImportTypeUpgrade {
                        source: amb.source.clone(),
                        target: amb.target.clone(),
                        name: amb.name.clone(),
                        is_type_only: true,
                    });
                }
                for sym in project.files.iter().flat_map(|f| &f.symbols) {
                    if sym.node.archetype_confidence == Some(ArchetypeConfidence::Heuristic) {
                        meta.nodes.push(NodeMetadataUpgrade {
                            node_id: sym.node.id.clone(),
                            archetype: None,
                            archetype_confidence: ArchetypeConfidence::Lsp,
                        });
                    }
                }
                if !meta.is_empty() {
                    on_metadata(meta);
                }
                if crash {
                    status.fallback = Some(Fallback {
                        reason: FallbackReason::Crashed,
                        message: "typescript-language-server crashed mid-run".into(),
                    });
                }
            }
        }
        vec![status]
    }

    fn hover_signatures(
        &self,
        analysis: &Analysis,
        node_ids: &[String],
    ) -> BTreeMap<String, String> {
        if !matches!(self.script, Script::Pass2Metadata { crash: false }) {
            return BTreeMap::new();
        }
        let mut out = BTreeMap::new();
        for id in node_ids {
            if let Some(node) = analysis.graph.node(id)
                && node.kind == NodeKind::Function
                && node.summary.is_none()
            {
                out.insert(id.clone(), "→ string".to_string());
            }
        }
        out
    }

    fn invalidate_hover_cache(&self) {
        self.log.lock().unwrap().hover_invalidations += 1;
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
fn symbol_details_follow_the_project_from_snapshot_to_server_answers() {
    use maintrail_core::Resolution;

    let tmp = TempDir::new().unwrap();
    let (state, _) = state_with(&tmp, Script::ConfirmAll);
    let job = commands::start_job(&state, JobRequest::Open(fixture("hello"))).unwrap();
    let greet = "src/main.rs::greet";
    let before = Mutex::new(None);
    job.run(&state, &|event| {
        if matches!(event, JobEvent::Snapshot { .. }) {
            *before.lock().unwrap() = Some(commands::get_symbol_details(&state, greet).unwrap());
        }
    })
    .unwrap();

    let snapshot = before.into_inner().unwrap().unwrap();
    assert_eq!(snapshot.nodes.len(), 3);
    assert_eq!(snapshot.edges.len(), 2);
    assert!(snapshot.edges.iter().any(|e| e.target == greet));
    assert!(snapshot.edges.iter().any(|e| e.source == greet));
    assert!(
        snapshot
            .edges
            .iter()
            .all(|e| e.resolution == Resolution::Syntax)
    );

    // A depth-zero workflow omits both neighbours. The query still sees both.
    let trace = commands::get_workflow(&state, greet, Some(0)).unwrap();
    assert!(trace.edges.is_empty());
    let current = commands::get_symbol_details(&state, greet).unwrap();
    assert_eq!(current.edges.len(), 2);
    assert!(
        current
            .edges
            .iter()
            .all(|e| e.resolution == Resolution::Lsp)
    );
    assert!(commands::get_symbol_details(&state, "missing").is_err());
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
        snapshot["project"]["heuristicEdgeCount"], 0,
        "the snapshot's local Rust calls are proven by syntax"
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
            .all(|e| e.resolution == maintrail_core::Resolution::Lsp)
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
            .all(|e| e.resolution == maintrail_core::Resolution::Syntax)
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

fn ts_metadata_project(dir: &TempDir) -> PathBuf {
    let proj = dir.path().join("ts-proj");
    std::fs::create_dir_all(proj.join("src")).unwrap();
    std::fs::write(proj.join("src/types.ts"), "export interface OnlyType { id: string }\n").unwrap();
    std::fs::write(
        proj.join("src/barrel.ts"),
        "export * from 'some-pkg';\nexport * from './types';\n",
    )
    .unwrap();
    std::fs::write(
        proj.join("src/main.ts"),
        "import { OnlyType } from './barrel';\nexport function helper() { return 'ok'; }\nexport function useFake() { helper(); return 1; }\nexport type Alias = OnlyType;\n",
    )
    .unwrap();
    proj
}

#[test]
fn metadata_upgraded_emits_before_resolver_status_with_monotonic_revision_and_hover_invalidates() {
    let tmp = TempDir::new().unwrap();
    let proj = ts_metadata_project(&tmp);
    let (state, log) = state_with(&tmp, Script::Pass2Metadata { crash: true });

    let events = run(&state, JobRequest::Open(proj.clone()));
    assert_eq!(
        names(&events),
        [
            "analysis://progress",
            "analysis://snapshot",
            "analysis://edges-resolved",
            "analysis://metadata-upgraded",
            "analysis://resolver-status",
            "analysis://progress",
        ],
        "metadata-upgraded must emit before resolver-status even on partial fallback"
    );

    let snap_rev = events
        .iter()
        .find(|(n, _)| n == "analysis://snapshot")
        .unwrap()
        .1["revision"]
        .as_u64()
        .unwrap();
    let edge_rev = events
        .iter()
        .find(|(n, _)| n == "analysis://edges-resolved")
        .unwrap()
        .1["revision"]
        .as_u64()
        .unwrap();
    let meta_ev = &events
        .iter()
        .find(|(n, _)| n == "analysis://metadata-upgraded")
        .unwrap()
        .1;
    let meta_rev = meta_ev["revision"].as_u64().unwrap();
    let status_rev = events
        .iter()
        .find(|(n, _)| n == "analysis://resolver-status")
        .unwrap()
        .1["revision"]
        .as_u64()
        .unwrap();
    assert!(snap_rev < edge_rev && edge_rev < meta_rev && meta_rev < status_rev);

    let upgraded_nodes = meta_ev["nodes"].as_array().unwrap();
    let fake_node = upgraded_nodes
        .iter()
        .find(|n| n["id"] == "src/main.ts::useFake")
        .expect("useFake upgraded");
    assert!(fake_node["archetype"].is_null());
    assert_eq!(fake_node["archetypeConfidence"], "lsp");
    assert_eq!(fake_node["kind"], "function");
    assert!(
        meta_ev["importEdges"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["source"] == "src/main.ts"
                && e["target"] == "src/types.ts"
                && e["isTypeOnly"] == true)
    );

    // State retains verified edge + metadata upgrade after partial crash.
    let graph = commands::get_full_graph(&state).unwrap();
    let fake = graph.nodes.iter().find(|n| n.id == "src/main.ts::useFake").unwrap();
    assert_eq!(fake.archetype, None);
    assert_eq!(fake.archetype_confidence, Some(ArchetypeConfidence::Lsp));
    assert!(graph.edges.iter().all(|e| e.resolution == maintrail_core::Resolution::Lsp));
    assert_ne!(fake.archetype, Some(Archetype::Hook));

    // In fallback mode (crash), hover returns {} silently with monotonic revision.
    let hover = commands::get_hover_signatures(&state, &["src/main.ts::helper".into()]).unwrap();
    assert!(hover.revision >= status_rev);
    assert!(hover.signatures.is_empty());

    // Now with a healthy server: hover returns signatures, reanalyze invalidates hover cache,
    // and trust change creates a fresh resolver.
    let (live_state, live_log) = state_with(&tmp, Script::Pass2Metadata { crash: false });
    run(&live_state, JobRequest::Open(proj.clone()));
    let hover_live =
        commands::get_hover_signatures(&live_state, &["src/main.ts::helper".into()]).unwrap();
    assert_eq!(
        hover_live.signatures.get("src/main.ts::helper").map(String::as_str),
        Some("→ string")
    );
    assert_eq!(live_log.lock().unwrap().hover_invalidations, 0);

    run(&live_state, JobRequest::Reanalyze);
    assert_eq!(live_log.lock().unwrap().hover_invalidations, 1);

    commands::set_project_trust(&live_state, true).unwrap();
    run(&live_state, JobRequest::Reanalyze);
    assert_eq!(live_log.lock().unwrap().made.len(), 2);
    assert_eq!(live_log.lock().unwrap().shut_down, 1);
    let _ = log;
}
