//! Job seam: `analyze_job` / `reanalyze_job` report progress, stop when
//! cancelled, re-parse only changed files and refuse unreadable folders.

use codegraph_core::{
    AnalyzeError, CancelToken, HeuristicResolver, JobControl, Phase, Progress, analyze_job,
    reanalyze_job,
};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

/// A temp project containing `files` (repo-relative path, contents).
fn project(files: &[(&str, &str)]) -> TempDir {
    let dir = TempDir::new().unwrap();
    for (rel, contents) in files {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    dir
}

/// Records every progress report.
#[derive(Default)]
struct Recorder(Mutex<Vec<Progress>>);

impl Recorder {
    fn report(&self, p: Progress) {
        self.0.lock().unwrap().push(p);
    }
    fn reports(&self) -> Vec<Progress> {
        self.0.lock().unwrap().clone()
    }
}

#[test]
fn unreadable_folder_is_an_error_naming_the_folder() {
    let dir = TempDir::new().unwrap();
    let missing = dir.path().join("nope");
    let cancel = CancelToken::default();
    let job = JobControl {
        cancel: &cancel,
        progress: &|_| {},
    };
    let err = analyze_job(&missing, &HeuristicResolver, &job)
        .err()
        .unwrap();
    assert!(matches!(err, AnalyzeError::Unreadable { .. }));
    let message = err.to_string();
    assert!(
        message.contains("nope"),
        "message names the folder: {message}"
    );

    let file = project(&[("a.rs", "fn a() {}")]);
    let not_a_dir = file.path().join("a.rs");
    assert!(matches!(
        analyze_job(&not_a_dir, &HeuristicResolver, &job),
        Err(AnalyzeError::Unreadable { .. })
    ));
}

#[test]
fn progress_walks_through_every_phase_in_order_with_counts() {
    let dir = project(&[
        ("src/main.rs", "fn main() { a(); }\nfn a() {}\n"),
        ("src/b.rs", "fn b() {}\n"),
        ("src/c.rs", "fn c() {}\n"),
    ]);
    let cancel = CancelToken::default();
    let recorder = Recorder::default();
    let job = JobControl {
        cancel: &cancel,
        progress: &|p| recorder.report(p),
    };
    let analysis = analyze_job(dir.path(), &HeuristicResolver, &job).unwrap();
    assert_eq!(analysis.project.files.len(), 3);

    let reports = recorder.reports();
    let mut phases: Vec<Phase> = reports.iter().map(|p| p.phase).collect();
    phases.dedup();
    assert_eq!(
        phases,
        [
            Phase::Walking,
            Phase::Parsing,
            Phase::Indexing,
            Phase::Resolving,
            Phase::Done
        ]
    );
    for p in &reports {
        assert!(p.done <= p.total, "done never exceeds total: {p:?}");
    }
    let parsing_end = reports.iter().rfind(|p| p.phase == Phase::Parsing).unwrap();
    assert_eq!((parsing_end.done, parsing_end.total), (3, 3));
    let walked = reports.iter().rfind(|p| p.phase == Phase::Walking).unwrap();
    assert_eq!(walked.done, 3, "walking reports the files found");
    assert_eq!(reports.last().unwrap().phase, Phase::Done);
}

#[test]
fn a_cancelled_job_stops_with_cancelled_and_reports_no_done() {
    let dir = project(&[("src/main.rs", "fn main() {}\n")]);
    let cancel = CancelToken::default();
    cancel.cancel();
    let recorder = Recorder::default();
    let job = JobControl {
        cancel: &cancel,
        progress: &|p| recorder.report(p),
    };
    assert!(matches!(
        analyze_job(dir.path(), &HeuristicResolver, &job),
        Err(AnalyzeError::Cancelled)
    ));
    assert!(recorder.reports().iter().all(|p| p.phase != Phase::Done));
}

#[test]
fn cancelling_during_parsing_stops_before_the_graph_is_built() {
    let files: Vec<(String, String)> = (0..50)
        .map(|i| (format!("src/f{i}.rs"), format!("fn f{i}() {{}}\n")))
        .collect();
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(p, c)| (p.as_str(), c.as_str()))
        .collect();
    let dir = project(&refs);
    let cancel = CancelToken::default();
    let recorder = Recorder::default();
    let job = JobControl {
        cancel: &cancel,
        progress: &|p| {
            if p.phase == Phase::Parsing && p.done > 0 {
                cancel.cancel();
            }
            recorder.report(p);
        },
    };
    assert!(matches!(
        analyze_job(dir.path(), &HeuristicResolver, &job),
        Err(AnalyzeError::Cancelled)
    ));
    let phases: Vec<Phase> = recorder.reports().iter().map(|p| p.phase).collect();
    assert!(
        !phases.contains(&Phase::Indexing),
        "stopped promptly: {phases:?}"
    );
}

#[test]
fn phases_serialize_lowercase_and_progress_camel_case() {
    let json = serde_json::to_value(Progress {
        phase: Phase::Resolving,
        done: 1,
        total: 2,
    })
    .unwrap();
    assert_eq!(
        json,
        serde_json::json!({ "phase": "resolving", "done": 1, "total": 2 })
    );
    for (phase, name) in [
        (Phase::Walking, "walking"),
        (Phase::Parsing, "parsing"),
        (Phase::Indexing, "indexing"),
        (Phase::Done, "done"),
    ] {
        assert_eq!(serde_json::to_value(phase).unwrap(), name);
    }
}

fn set_mtime(path: &Path, time: SystemTime) {
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}

fn mtime(path: &Path) -> SystemTime {
    std::fs::metadata(path).unwrap().modified().unwrap()
}

#[test]
fn reanalyze_reparses_only_files_whose_modified_time_changed() {
    let dir = project(&[
        (
            "src/main.rs",
            "fn main() { a(); }
",
        ),
        (
            "src/a.rs",
            "pub fn a() {}
",
        ),
        (
            "src/same.rs",
            "pub fn same() {}
",
        ),
        (
            "src/gone.rs",
            "pub fn gone() {}
",
        ),
    ]);
    let cancel = CancelToken::default();
    let quiet = JobControl {
        cancel: &cancel,
        progress: &|_| {},
    };
    let before = analyze_job(dir.path(), &HeuristicResolver, &quiet).unwrap();

    let root = dir.path();
    // Changed contents and a new modified time: re-parsed.
    std::fs::write(
        root.join("src/a.rs"),
        "pub fn a() {}
pub fn a2() {}
",
    )
    .unwrap();
    set_mtime(
        &root.join("src/a.rs"),
        SystemTime::now() + Duration::from_secs(60),
    );
    // Changed contents but the same modified time: kept as analyzed before.
    let same = root.join("src/same.rs");
    let same_time = mtime(&same);
    std::fs::write(
        &same,
        "pub fn renamed() {}
",
    )
    .unwrap();
    set_mtime(&same, same_time);
    // Added and removed files.
    std::fs::write(
        root.join("src/new.rs"),
        "pub fn new_one() {}
",
    )
    .unwrap();
    std::fs::remove_file(root.join("src/gone.rs")).unwrap();

    let recorder = Recorder::default();
    let job = JobControl {
        cancel: &cancel,
        progress: &|p| recorder.report(p),
    };
    let after = reanalyze_job(&before, &HeuristicResolver, &job).unwrap();

    let parsing = recorder
        .reports()
        .into_iter()
        .rfind(|p| p.phase == Phase::Parsing)
        .unwrap();
    assert_eq!(
        (parsing.done, parsing.total),
        (2, 2),
        "a.rs and new.rs only"
    );

    let ids: Vec<String> = {
        let mut ids: Vec<_> = after.graph.full().nodes.into_iter().map(|n| n.id).collect();
        ids.sort();
        ids
    };
    assert_eq!(
        ids,
        [
            "src/a.rs::a",
            "src/a.rs::a2",
            "src/main.rs::main",
            "src/new.rs::new_one",
            "src/same.rs::same",
        ]
    );
    assert_eq!(recorder.reports().last().unwrap().phase, Phase::Done);
}

#[test]
fn reanalyze_of_a_folder_that_became_unreadable_is_an_error() {
    let dir = project(&[(
        "src/main.rs",
        "fn main() {}
",
    )]);
    let cancel = CancelToken::default();
    let quiet = JobControl {
        cancel: &cancel,
        progress: &|_| {},
    };
    let root = dir.path().join("proj");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("src/main.rs"),
        "fn main() {}
",
    )
    .unwrap();
    let before = analyze_job(&root, &HeuristicResolver, &quiet).unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    assert!(matches!(
        reanalyze_job(&before, &HeuristicResolver, &quiet),
        Err(AnalyzeError::Unreadable { .. })
    ));
}
