//! Smoke test: CodeGraph analyzes its own repository (Rust + TypeScript)
//! and shows the UI → Tauri command flows.

use codegraph_core::{EdgeKind, EntryKind, HeuristicResolver, Language, analyze};
use std::path::Path;

#[test]
fn codegraph_analyzes_itself_from_the_react_root_to_the_tauri_commands() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let a = analyze(&repo, &HeuristicResolver);

    let languages: Vec<Language> = a.project.files.iter().map(|f| f.language).collect();
    assert!(languages.contains(&Language::Rust) && languages.contains(&Language::Typescript));
    assert!(
        a.project
            .files
            .iter()
            .all(|f| !f.file_path.contains("node_modules/") && !f.file_path.starts_with("target/")),
    );

    let entry = |id: &str| a.graph.node(id).and_then(|n| n.entry_kind);
    assert_eq!(entry("src/main.tsx::<module>"), Some(EntryKind::Module));
    assert_eq!(entry("src/App.tsx::App"), Some(EntryKind::ReactRoot));

    let has_edge = |from: &str, to: &str, kind: EdgeKind| {
        a.graph
            .edges()
            .any(|e| e.source == from && e.target == to && e.edge_kind == kind)
    };
    assert!(has_edge(
        "src/main.tsx::<module>",
        "src/App.tsx::App",
        EdgeKind::Render
    ));
    // The UI's `invoke("list_entry_points")` reaches the Rust command.
    assert!(has_edge(
        "src/api.ts::listEntryPoints",
        "src-tauri/src/lib.rs::list_entry_points",
        EdgeKind::Call
    ));

    // From the React root, through the UI, into the Rust backend.
    let wf = a.graph.workflow("src/App.tsx::App", None).unwrap();
    let reached = |id: &str| wf.nodes.iter().any(|n| n.id == id);
    assert!(
        reached("src/api.ts::getWorkflow"),
        "the UI asks for workflows"
    );
    assert!(
        reached("src-tauri/src/lib.rs::get_workflow"),
        "and the request reaches the Tauri command"
    );
    assert!(
        wf.nodes
            .iter()
            .any(|n| n.file_path.starts_with("crates/codegraph-core/")),
        "and the engine behind it"
    );
}
