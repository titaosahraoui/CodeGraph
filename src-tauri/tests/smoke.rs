//! Smoke test: analysis through the command layer on a fixture project.

use maintrail_app_lib::commands::{self, AppState};
use std::path::Path;

fn fixture(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn typescript_views_agree_on_fixture_symbols_and_trace_roots() {
    let state = AppState::default();
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../crates/maintrail-core/tests/fixtures/ts");
    commands::analyze_project(&state, &root).unwrap();
    let tree = commands::get_project_tree(&state).unwrap();
    let overview = commands::get_overview(&state, &[]).unwrap();
    assert!(!overview.nodes.is_empty());
    for path in [
        "UserCard.tsx",
        "useAuth.ts",
        "server.ts",
        "app/(admin)/users/[id]/route.ts",
        "pages/api/items/[id].ts",
        "contracts.ts",
        "pure_barrel.ts",
        "mixed_barrel.ts",
    ] {
        let entry = tree.iter().find(|e| e.path == path).unwrap();
        let parent = path.rsplit_once('/').map_or("", |(dir, _)| dir);
        let folder = commands::get_folder_view(&state, parent).unwrap();
        assert!(folder.nodes.iter().any(|n| n.path == path), "{path}");
        let file = commands::get_file_view(&state, path).unwrap();
        let details = commands::get_file_details(&state, path).unwrap();
        assert_eq!(entry.role, Some(details.role));
        assert_eq!(file.is_barrel, path == "pure_barrel.ts");
        if file.is_barrel {
            assert!(!file.re_exports.is_empty());
            continue;
        }
        assert!(!file.nodes.is_empty());
        for node in &file.nodes {
            let label = node.display_label.as_deref().unwrap_or(&node.label);
            let hits = commands::search_nodes(&state, label, None).unwrap();
            let found = hits.iter().find(|hit| hit.id == node.id);
            assert_eq!(
                found.is_some(),
                maintrail_core::is_findable_node(node),
                "{}",
                node.id
            );
            if let Some(hit) = found {
                assert_eq!(hit, node);
                if maintrail_core::graph::is_traceable_root(node) {
                    let trace = commands::get_workflow(&state, &node.id, Some(7)).unwrap();
                    assert!(trace.nodes.contains(node));
                    for id in trace.cycles.iter().flatten() {
                        assert!(trace.nodes.iter().any(|n| &n.id == id));
                    }
                }
            }
        }
    }
}

#[test]
fn analyze_then_follow_main_through_the_command_layer() {
    let state = AppState::default();
    assert!(
        commands::list_entry_points(&state).is_err(),
        "no project open yet"
    );

    let summary = commands::analyze_project(&state, &fixture("hello")).unwrap();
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
    let summary = commands::analyze_project(&state, &fixture("hello")).unwrap();
    let json = serde_json::to_value(&summary).unwrap();
    assert_eq!(json["fileCount"], 1);
    assert!(json["rootPath"].as_str().unwrap().ends_with("hello"));
    assert_eq!(json["entryPoints"][0]["entryKind"], "main");
    assert_eq!(json["skipped"], serde_json::json!([]));
}

#[test]
fn workflow_cycles_and_back_edges_round_trip_through_commands() {
    let state = AppState::default();
    commands::analyze_project(&state, &fixture("cycles")).unwrap();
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
    commands::analyze_project(&state, &fixture("hello")).unwrap();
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

    commands::analyze_project(&state, &fixture("hello")).unwrap();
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

    commands::analyze_project(&state, &fixture("hello")).unwrap();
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

#[test]
fn read_snippet_returns_the_node_source_lines() {
    let state = AppState::default();
    assert!(
        commands::read_snippet(&state, "src/main.rs", (5, 7)).is_err(),
        "no project open yet"
    );

    commands::analyze_project(&state, &fixture("hello")).unwrap();
    let snippet = commands::read_snippet(&state, "src/main.rs", (5, 7)).unwrap();
    assert_eq!(snippet, "fn greet(who: String) {\n    shout(who);\n}");
}

#[test]
fn read_snippet_refuses_files_outside_the_project() {
    let state = AppState::default();
    commands::analyze_project(&state, &fixture("hello")).unwrap();
    let outside = fixture("cycles").join("src/main.rs");
    for path in [
        "../cycles/src/main.rs",
        outside.to_str().unwrap(),
        "src/missing.rs",
    ] {
        assert!(
            commands::read_snippet(&state, path, (1, 1)).is_err(),
            "{path} should be refused"
        );
    }
}

/// A fresh, empty directory to stand in for one `PATH` entry; removed on drop.
struct ScratchDir(std::path::PathBuf);

impl ScratchDir {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("maintrail-smoke-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        ScratchDir(dir)
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Puts a `code` launcher that does nothing in `dir`.
fn fake_code(dir: &Path) {
    if cfg!(windows) {
        std::fs::write(dir.join("code.cmd"), "@exit /b 0\r\n").unwrap();
    } else {
        let script = dir.join("code");
        std::fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
}

#[test]
fn open_in_editor_explains_when_code_is_not_on_path() {
    let state = AppState::default();
    commands::analyze_project(&state, &fixture("hello")).unwrap();
    let empty = ScratchDir::new("no-code");
    let err =
        commands::open_in_editor_with(&state, "src/main.rs", 5, empty.0.as_os_str()).unwrap_err();
    assert!(
        err.contains("`code`") && err.contains("PATH"),
        "unclear error: {err}"
    );
    assert!(
        !err.contains("  ") && !err.contains('\n'),
        "stray whitespace: {err:?}"
    );
}

#[test]
fn open_in_editor_runs_code_from_path() {
    let state = AppState::default();
    commands::analyze_project(&state, &fixture("hello")).unwrap();
    let bin = ScratchDir::new("with-code");
    fake_code(&bin.0);
    commands::open_in_editor_with(&state, "src/main.rs", 5, bin.0.as_os_str()).unwrap();
    assert!(
        commands::open_in_editor_with(&state, "../cycles/src/main.rs", 1, bin.0.as_os_str())
            .is_err(),
        "only project files open"
    );
}

#[test]
fn structural_views_round_trip_through_commands() {
    let state = AppState::default();
    assert!(
        commands::get_overview(&state, &[]).is_err(),
        "no project open yet"
    );
    commands::analyze_project(&state, &fixture("hello")).unwrap();

    let overview = commands::get_overview(&state, &[]).unwrap();
    assert_eq!(overview.nodes[0].id, "file:src/main.rs");
    let json = serde_json::to_value(&overview).unwrap();
    assert_eq!(json["nodes"][0]["kind"], "file");
    assert_eq!(json["nodes"][0]["role"], "entry");

    let file = commands::get_file_view(&state, "src/main.rs").unwrap();
    assert!(file.nodes.iter().any(|n| n.label == "greet"));
    assert!(
        commands::get_folder_view(&state, "src")
            .unwrap()
            .nodes
            .len()
            == 1
    );
    let tree = commands::get_project_tree(&state).unwrap();
    assert!(
        tree.iter()
            .any(|e| e.path == "src/main.rs" && e.is_source && e.reached)
    );
    assert_eq!(
        commands::get_file_details(&state, "src/main.rs")
            .unwrap()
            .path,
        "src/main.rs"
    );
    assert!(commands::get_file_details(&state, "nope.rs").is_err());
    assert_eq!(
        commands::get_folder_details(&state, "src")
            .unwrap()
            .file_count,
        1
    );
}
