//! Smoke test: analysis through the command layer on a fixture project.

use codegraph_app_lib::commands::{self, AppState};
use std::path::Path;

fn fixture() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/hello"))
}

#[test]
fn analyze_then_follow_main_through_the_command_layer() {
    let state = AppState::default();
    assert!(
        commands::list_entry_points(&state).is_err(),
        "no project open yet"
    );

    let summary = commands::analyze_project(&state, fixture());
    assert_eq!(summary.file_count, 1);
    assert!(summary.skipped.is_empty());
    let entries: Vec<_> = summary.entry_points.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(entries, ["src/main.rs::main"]);
    assert_eq!(
        commands::list_entry_points(&state).unwrap(),
        summary.entry_points
    );

    let wf = commands::get_workflow(&state, "src/main.rs::main", None).unwrap();
    let edges: Vec<_> = wf.edges.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(
        edges,
        [
            "src/main.rs::main->src/main.rs::name#1",
            "src/main.rs::main->src/main.rs::greet#2",
            "src/main.rs::greet->src/main.rs::shout#1",
        ]
    );
    assert!(commands::get_workflow(&state, "src/main.rs::nope", None).is_err());
}

#[test]
fn summary_serializes_camel_case_for_the_front_end() {
    let state = AppState::default();
    let summary = commands::analyze_project(&state, fixture());
    let json = serde_json::to_value(&summary).unwrap();
    assert_eq!(json["fileCount"], 1);
    assert!(json["rootPath"].as_str().unwrap().ends_with("hello"));
    assert_eq!(json["entryPoints"][0]["entryKind"], "main");
    assert_eq!(json["skipped"], serde_json::json!([]));
}
