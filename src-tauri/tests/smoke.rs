//! Smoke test: analysis through the command layer on a fixture project.

use codegraph_app_lib::commands::{self, AppState};
use std::path::Path;

fn fixture(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn analyze_then_follow_main_through_the_command_layer() {
    let state = AppState::default();
    assert!(
        commands::list_entry_points(&state).is_err(),
        "no project open yet"
    );

    let summary = commands::analyze_project(&state, &fixture("hello"));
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
    let summary = commands::analyze_project(&state, &fixture("hello"));
    let json = serde_json::to_value(&summary).unwrap();
    assert_eq!(json["fileCount"], 1);
    assert!(json["rootPath"].as_str().unwrap().ends_with("hello"));
    assert_eq!(json["entryPoints"][0]["entryKind"], "main");
    assert_eq!(json["skipped"], serde_json::json!([]));
}

#[test]
fn workflow_cycles_and_back_edges_round_trip_through_commands() {
    let state = AppState::default();
    commands::analyze_project(&state, &fixture("cycles"));
    let wf = commands::get_workflow(&state, "src/main.rs::main", None).unwrap();
    let json = serde_json::to_value(&wf).unwrap();
    assert_eq!(
        json["cycles"],
        serde_json::json!([["src/main.rs::ping", "src/main.rs::pong"]])
    );
    let back = json["edges"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["isBackEdge"] == true)
        .expect("back-edge in workflow");
    assert_eq!(back["id"], "src/main.rs::pong->src/main.rs::ping#1");
}

#[test]
fn workflow_depth_limit_and_truncations_round_trip_through_commands() {
    let state = AppState::default();
    commands::analyze_project(&state, &fixture("hello"));
    let wf = commands::get_workflow(&state, "src/main.rs::main", Some(1)).unwrap();
    let json = serde_json::to_value(&wf).unwrap();
    let nodes: Vec<_> = wf.nodes.iter().map(|n| n.id.as_str()).collect();
    assert!(!nodes.contains(&"src/main.rs::shout"));
    assert_eq!(
        json["truncated"],
        serde_json::json!([{ "nodeId": "src/main.rs::greet", "hiddenCount": 1 }])
    );
}

#[test]
fn search_nodes_finds_any_function_to_use_as_a_root() {
    let state = AppState::default();
    assert!(
        commands::search_nodes(&state, "greet", None).is_err(),
        "no project open yet"
    );

    commands::analyze_project(&state, &fixture("hello"));
    let hits = commands::search_nodes(&state, "greet", None).unwrap();
    let ids: Vec<_> = hits.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["src/main.rs::greet"]);
    assert!(commands::get_workflow(&state, &hits[0].id, None).is_ok());
    assert_eq!(
        commands::search_nodes(&state, "s", Some(1)).unwrap().len(),
        1
    );
}

#[test]
fn full_graph_returns_every_node_and_edge_through_commands() {
    let state = AppState::default();
    assert!(
        commands::get_full_graph(&state).is_err(),
        "no project open yet"
    );

    commands::analyze_project(&state, &fixture("hello"));
    let full = commands::get_full_graph(&state).unwrap();
    let mut nodes: Vec<_> = full.nodes.iter().map(|n| n.id.as_str()).collect();
    nodes.sort();
    assert_eq!(
        nodes,
        [
            "src/main.rs::greet",
            "src/main.rs::main",
            "src/main.rs::name",
            "src/main.rs::shout",
        ]
    );
    assert_eq!(full.edges.len(), 3);
    assert!(full.truncated.is_empty());
}
