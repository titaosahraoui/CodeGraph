//! Project seam: `analyze(root, resolver)` on directories, then graph queries.

use maintrail_core::{Analysis, FlowContext, HeuristicResolver, analyze};
use std::collections::BTreeSet;
use std::path::Path;
use tempfile::TempDir;

/// A temp project containing `files` (repo-relative path, contents).
fn project(files: &[(&str, &[u8])]) -> TempDir {
    let dir = TempDir::new().unwrap();
    for (rel, contents) in files {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    dir
}

fn run(root: &Path) -> Analysis {
    analyze(root, &HeuristicResolver)
}

fn node_ids(analysis: &Analysis) -> BTreeSet<String> {
    analysis
        .graph
        .full()
        .nodes
        .into_iter()
        .map(|n| n.id)
        .collect()
}

#[test]
fn workflow_from_main_returns_exactly_the_downstream_graph() {
    let dir = project(&[(
        "src/main.rs",
        b"fn main() { a(); d(); }\nfn a() { b(); }\nfn b() {}\nfn d() {}\nfn unrelated() { b(); }\n",
    )]);
    let analysis = run(dir.path());

    let wf = analysis.graph.workflow("src/main.rs::main", None).unwrap();
    let nodes: BTreeSet<_> = wf.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(
        nodes,
        BTreeSet::from([
            "src/main.rs::main",
            "src/main.rs::a",
            "src/main.rs::b",
            "src/main.rs::d"
        ])
    );
    let edges: BTreeSet<_> = wf.edges.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(
        edges,
        BTreeSet::from([
            "src/main.rs::main->src/main.rs::a#1",
            "src/main.rs::main->src/main.rs::d#2",
            "src/main.rs::a->src/main.rs::b#1",
        ])
    );
    assert!(wf.cycles.is_empty());
    assert!(wf.truncated.is_empty());
}

#[test]
fn workflow_of_unknown_root_is_none() {
    let dir = project(&[("src/main.rs", b"fn main() {}\n")]);
    assert!(
        run(dir.path())
            .graph
            .workflow("src/main.rs::nope", None)
            .is_none()
    );
}

#[test]
fn depth_limit_truncates_with_distinct_hidden_callee_counts() {
    use maintrail_core::Truncation;
    let dir = project(&[(
        "src/main.rs",
        b"fn main() { a(); d(); }\nfn a() { b(); b(); e(); d(); }\nfn b() { c(); }\nfn c() {}\nfn d() {}\nfn e() {}\n",
    )]);
    let analysis = run(dir.path());

    let wf0 = analysis
        .graph
        .workflow("src/main.rs::main", Some(0))
        .unwrap();
    assert_eq!(
        wf0.nodes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(),
        ["src/main.rs::main"]
    );
    assert!(wf0.edges.is_empty());
    assert_eq!(
        wf0.truncated,
        [Truncation {
            node_id: "src/main.rs::main".into(),
            hidden_count: 2,
        }]
    );

    let wf1 = analysis
        .graph
        .workflow("src/main.rs::main", Some(1))
        .unwrap();
    let d1_nodes: BTreeSet<&str> = wf1.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(
        d1_nodes,
        BTreeSet::from(["src/main.rs::main", "src/main.rs::a", "src/main.rs::d"])
    );
    assert_eq!(
        wf1.truncated,
        [Truncation {
            node_id: "src/main.rs::a".into(),
            hidden_count: 2,
        }]
    );

    let wf_all = analysis.graph.workflow("src/main.rs::main", None).unwrap();
    assert_eq!(wf_all.nodes.len(), 6);
    assert!(wf_all.truncated.is_empty());
}

#[test]
fn workflow_includes_ancestor_containers_and_does_not_truncate_back_edges() {
    let dir = project(&[(
        "src/main.rs",
        b"trait Store { fn save(&self); }\nstruct Repo;\nimpl Repo {\n    fn new() -> Self { Self {} }\n    fn work(&self) { fn nested() {} nested(); }\n}\nfn main(r: Repo, s: &dyn Store) { r.work(); s.save(); }\nfn ping() { pong(); }\nfn pong() { ping(); }\n",
    )]);
    let analysis = run(dir.path());

    let wf_main = analysis
        .graph
        .workflow("src/main.rs::main", Some(1))
        .unwrap();
    let nodes: BTreeSet<&str> = wf_main.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(
        nodes,
        BTreeSet::from([
            "src/main.rs::main",
            "src/main.rs::Repo.work",
            "src/main.rs::Store.save",
            "src/main.rs::Repo",
            "src/main.rs::Store",
        ])
    );
    assert!(!nodes.contains("src/main.rs::Repo.new"));
    assert_eq!(wf_main.truncated.len(), 1);
    assert_eq!(wf_main.truncated[0].node_id, "src/main.rs::Repo.work");
    assert_eq!(wf_main.truncated[0].hidden_count, 1);

    // Multi-hop parent_id chain: nested -> Repo.work -> Repo.
    let wf_nested = analysis
        .graph
        .workflow("src/main.rs::Repo.work.nested", Some(0))
        .unwrap();
    let nested_nodes: BTreeSet<&str> = wf_nested.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(
        nested_nodes,
        BTreeSet::from([
            "src/main.rs::Repo.work.nested",
            "src/main.rs::Repo.work",
            "src/main.rs::Repo",
        ])
    );
    assert!(wf_nested.truncated.is_empty());

    // At the depth limit, the edge closing the cycle back into the root hides
    // nothing, so it must not report truncation.
    let wf_pong = analysis
        .graph
        .workflow("src/main.rs::pong", Some(1))
        .unwrap();
    let pong_nodes: Vec<&str> = wf_pong.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(pong_nodes, ["src/main.rs::pong", "src/main.rs::ping"]);
    assert!(wf_pong.truncated.is_empty());
}

#[test]
fn always_skip_dirs_are_skipped_without_any_gitignore() {
    let mut files: Vec<(String, &[u8])> = vec![("src/a.rs".into(), b"fn a() {}")];
    for dir in [
        "node_modules",
        "target",
        ".venv",
        "venv",
        "dist",
        "build",
        "__pycache__",
        ".git",
    ] {
        files.push((format!("{dir}/x.rs"), b"fn x() {}"));
        files.push((format!("nested/{dir}/y.rs"), b"fn y() {}"));
    }
    let files: Vec<(&str, &[u8])> = files.iter().map(|(p, c)| (p.as_str(), *c)).collect();
    let dir = project(&files);
    assert_eq!(
        node_ids(&run(dir.path())),
        BTreeSet::from(["src/a.rs::a".to_string()])
    );
}

#[test]
fn gitignore_is_respected_without_a_git_repo() {
    let dir = project(&[
        (".gitignore", b"gen/\n"),
        ("gen/g.rs", b"fn g() {}"),
        ("src/a.rs", b"fn a() {}"),
    ]);
    assert_eq!(
        node_ids(&run(dir.path())),
        BTreeSet::from(["src/a.rs::a".to_string()])
    );
}

#[test]
fn only_files_with_analyzer_extensions_are_read() {
    let dir = project(&[("a.rs", b"fn a() {}"), ("b.txt", b"fn b() {}")]);
    let analysis = run(dir.path());
    assert_eq!(node_ids(&analysis), BTreeSet::from(["a.rs::a".to_string()]));
    assert!(analysis.project.skipped.is_empty());
}

#[test]
fn non_utf8_file_is_skipped_and_reported_not_fatal() {
    let dir = project(&[("bad.rs", &[0xff, 0xfe, 0x00]), ("ok.rs", b"fn ok() {}")]);
    let analysis = run(dir.path());
    assert_eq!(
        node_ids(&analysis),
        BTreeSet::from(["ok.rs::ok".to_string()])
    );
    assert_eq!(analysis.project.skipped.len(), 1);
    assert_eq!(analysis.project.skipped[0].file_path, "bad.rs");
}

#[test]
fn file_over_two_megabytes_is_skipped_and_reported() {
    let mut big = b"fn big() {}\n".to_vec();
    big.resize(2 * 1024 * 1024 + 1, b'\n');
    let dir = project(&[("big.rs", &big), ("ok.rs", b"fn ok() {}")]);
    let analysis = run(dir.path());
    assert_eq!(
        node_ids(&analysis),
        BTreeSet::from(["ok.rs::ok".to_string()])
    );
    assert_eq!(analysis.project.skipped[0].file_path, "big.rs");
}

#[test]
fn ids_and_file_paths_use_forward_slashes() {
    let dir = project(&[("src/deep/er/mod.rs", b"fn f() {}")]);
    let nodes = run(dir.path()).graph.full().nodes;
    assert_eq!(nodes[0].id, "src/deep/er/mod.rs::f");
    assert_eq!(nodes[0].file_path, "src/deep/er/mod.rs");
}

#[test]
fn graph_serializes_to_the_documented_camel_case_shape() {
    let dir = project(&[(
        "src/main.rs",
        b"fn main() {\n    helper();\n}\nfn helper() {}\n",
    )]);
    let wf = run(dir.path())
        .graph
        .workflow("src/main.rs::main", None)
        .unwrap();
    let rust = serde_json::json!({
        "visibility": null, "receiver": null, "isUnsafe": false, "isConst": false,
        "abi": null, "cfg": [], "derives": [], "traitName": null, "implType": null,
        "row": null, "fields": []
    });
    assert_eq!(
        serde_json::to_value(&wf).unwrap(),
        serde_json::json!({
            "nodes": [
                {
                    "id": "src/main.rs::main", "label": "main", "kind": "function",
                    "language": "rust", "filePath": "src/main.rs", "lineRange": [1, 3],
                    "rust": rust, "isAsync": false,
                    "isEntryPoint": true, "entryKind": "main"
                },
                {
                    "id": "src/main.rs::helper", "label": "helper", "kind": "function",
                    "language": "rust", "filePath": "src/main.rs", "lineRange": [4, 4],
                    "rust": rust, "isAsync": false,
                    "isEntryPoint": false
                }
            ],
            "edges": [{
                "id": "src/main.rs::main->src/main.rs::helper#1",
                "source": "src/main.rs::main", "target": "src/main.rs::helper",
                "order": 1, "edgeKind": "call", "contexts": [], "isAwaited": false,
                "resolution": "syntax", "isBackEdge": false
            }],
            "cycles": []
        })
    );
}

#[test]
fn every_enum_value_serializes_as_documented() {
    use maintrail_core::*;
    let names = |v: Vec<serde_json::Value>| -> Vec<String> {
        v.into_iter()
            .map(|x| x.as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        names(vec![
            serde_json::to_value(NodeKind::Function).unwrap(),
            serde_json::to_value(NodeKind::Method).unwrap(),
            serde_json::to_value(NodeKind::Class).unwrap(),
            serde_json::to_value(NodeKind::Struct).unwrap(),
            serde_json::to_value(NodeKind::Trait).unwrap(),
            serde_json::to_value(NodeKind::Interface).unwrap(),
            serde_json::to_value(NodeKind::TypeAlias).unwrap(),
            serde_json::to_value(NodeKind::Enum).unwrap(),
            serde_json::to_value(NodeKind::Macro).unwrap(),
            serde_json::to_value(NodeKind::Value).unwrap(),
            serde_json::to_value(NodeKind::Module).unwrap(),
            serde_json::to_value(NodeKind::External).unwrap(),
        ]),
        [
            "function",
            "method",
            "class",
            "struct",
            "trait",
            "interface",
            "typeAlias",
            "enum",
            "macro",
            "value",
            "module",
            "external"
        ]
    );
    assert_eq!(
        names(vec![
            serde_json::to_value(Archetype::Component).unwrap(),
            serde_json::to_value(Archetype::Hook).unwrap(),
            serde_json::to_value(Archetype::Effect).unwrap(),
            serde_json::to_value(Archetype::Handler).unwrap(),
            serde_json::to_value(Archetype::Route).unwrap(),
            serde_json::to_value(Archetype::Middleware).unwrap(),
            serde_json::to_value(Archetype::Context).unwrap(),
            serde_json::to_value(Archetype::Schema).unwrap(),
            serde_json::to_value(Archetype::Test).unwrap(),
        ]),
        [
            "component",
            "hook",
            "effect",
            "handler",
            "route",
            "middleware",
            "context",
            "schema",
            "test"
        ]
    );
    assert_eq!(
        names(vec![
            serde_json::to_value(ArchetypeConfidence::Heuristic).unwrap(),
            serde_json::to_value(ArchetypeConfidence::Syntax).unwrap(),
            serde_json::to_value(ArchetypeConfidence::Lsp).unwrap(),
        ]),
        ["heuristic", "syntax", "lsp"]
    );
    assert!(ArchetypeConfidence::Heuristic < ArchetypeConfidence::Syntax);
    assert!(ArchetypeConfidence::Syntax < ArchetypeConfidence::Lsp);
    assert_eq!(
        names(vec![
            serde_json::to_value(Directive::Client).unwrap(),
            serde_json::to_value(Directive::Server).unwrap(),
        ]),
        ["client", "server"]
    );
    assert_eq!(
        names(vec![
            serde_json::to_value(EdgeKind::Call).unwrap(),
            serde_json::to_value(EdgeKind::Instantiate).unwrap(),
            serde_json::to_value(EdgeKind::Render).unwrap(),
            serde_json::to_value(EdgeKind::Dispatch).unwrap(),
            serde_json::to_value(EdgeKind::Wire).unwrap(),
            serde_json::to_value(EdgeKind::TypeRef).unwrap(),
        ]),
        ["call", "instantiate", "render", "dispatch", "wire", "typeRef"]
    );
    assert_eq!(
        names(vec![
            serde_json::to_value(ImportMode::Static).unwrap(),
            serde_json::to_value(ImportMode::Lazy).unwrap(),
            serde_json::to_value(ImportMode::Mixed).unwrap(),
        ]),
        ["static", "lazy", "mixed"]
    );
    assert_eq!(
        ImportMode::Static.merge(ImportMode::Static),
        ImportMode::Static
    );
    assert_eq!(ImportMode::Lazy.merge(ImportMode::Lazy), ImportMode::Lazy);
    assert_eq!(
        ImportMode::Static.merge(ImportMode::Lazy),
        ImportMode::Mixed
    );
    assert_eq!(
        ImportMode::Lazy.merge(ImportMode::Static),
        ImportMode::Mixed
    );
    assert_eq!(
        ImportMode::Mixed.merge(ImportMode::Static),
        ImportMode::Mixed
    );
    assert_eq!(
        names(vec![
            serde_json::to_value(FlowContext::Conditional).unwrap(),
            serde_json::to_value(FlowContext::Loop).unwrap(),
            serde_json::to_value(FlowContext::Callback).unwrap(),
        ]),
        ["conditional", "loop", "callback"]
    );
    assert_eq!(
        names(vec![
            serde_json::to_value(Resolution::Lsp).unwrap(),
            serde_json::to_value(Resolution::Syntax).unwrap(),
            serde_json::to_value(Resolution::Heuristic).unwrap(),
        ]),
        ["lsp", "syntax", "heuristic"]
    );
    assert_eq!(
        names(vec![
            serde_json::to_value(EntryKind::Main).unwrap(),
            serde_json::to_value(EntryKind::Route).unwrap(),
            serde_json::to_value(EntryKind::Command).unwrap(),
            serde_json::to_value(EntryKind::Test).unwrap(),
            serde_json::to_value(EntryKind::ReactRoot).unwrap(),
            serde_json::to_value(EntryKind::Module).unwrap(),
        ]),
        ["main", "route", "command", "test", "reactRoot", "module"]
    );
    assert_eq!(
        names(vec![
            serde_json::to_value(Language::Rust).unwrap(),
            serde_json::to_value(Language::Python).unwrap(),
            serde_json::to_value(Language::Typescript).unwrap(),
        ]),
        ["rust", "python", "typescript"]
    );
    let t = serde_json::to_value(Truncation {
        node_id: "a".into(),
        hidden_count: 2,
    })
    .unwrap();
    assert_eq!(t, serde_json::json!({ "nodeId": "a", "hiddenCount": 2 }));

    let node: CodeNode = serde_json::from_value(serde_json::json!({
        "id": "src/App.tsx::App.handleClick",
        "label": "handleClick",
        "kind": "function",
        "language": "typescript",
        "filePath": "src/App.tsx",
        "lineRange": [10, 12],
        "isEntryPoint": false,
        "displayLabel": "handleClick",
        "archetype": "handler",
        "archetypeConfidence": "syntax",
        "isExported": false,
        "isDefaultExport": false,
        "isAsync": true,
        "directive": "client",
        "isAmbient": false,
        "summary": "Saves draft.",
        "signature": "(id: string) => Promise<void>",
        "ownerLabel": { "label": "App" },
        "overloadCount": 2,
        "hasOutgoingTraversableEdge": true
    }))
    .unwrap();
    assert_eq!(
        serde_json::to_value(&node).unwrap(),
        serde_json::json!({
            "id": "src/App.tsx::App.handleClick",
            "label": "handleClick",
            "kind": "function",
            "language": "typescript",
            "filePath": "src/App.tsx",
            "lineRange": [10, 12],
            "isEntryPoint": false,
            "displayLabel": "handleClick",
            "archetype": "handler",
            "archetypeConfidence": "syntax",
            "isExported": false,
            "isDefaultExport": false,
            "isAsync": true,
            "directive": "client",
            "isAmbient": false,
            "summary": "Saves draft.",
            "signature": "(id: string) => Promise<void>",
            "ownerLabel": { "label": "App" },
            "overloadCount": 2,
            "hasOutgoingTraversableEdge": true
        })
    );
    let edge: CallEdge = serde_json::from_value(serde_json::json!({
        "id": "a->b#1",
        "source": "a",
        "target": "b",
        "order": 1,
        "edgeKind": "wire",
        "contexts": [],
        "isAwaited": false,
        "resolution": "heuristic",
        "isBackEdge": false,
        "detail": "onClick"
    }))
    .unwrap();
    assert_eq!(edge.detail.as_deref(), Some("onClick"));
    assert_eq!(
        serde_json::to_value(&edge).unwrap()["detail"],
        serde_json::json!("onClick")
    );
    let plain_edge: CallEdge = serde_json::from_value(serde_json::json!({
        "id": "a->b#2",
        "source": "a",
        "target": "b",
        "order": 2,
        "edgeKind": "call",
        "contexts": [],
        "isAwaited": false,
        "resolution": "heuristic",
        "isBackEdge": false
    }))
    .unwrap();
    assert_eq!(plain_edge.detail, None);
    assert!(
        serde_json::to_value(&plain_edge)
            .unwrap()
            .get("detail")
            .is_none()
    );
}

#[test]
fn entry_points_are_only_entry_nodes_sorted_by_kind_file_and_line() {
    let dir = project(&[
        (
            "src/routes.rs",
            b"#[get(\"/\")]\nfn index() {}\nfn helper() {}\n#[tauri::command]\nfn greet() {}\n",
        ),
        (
            "src/main.rs",
            b"fn other() {}\nfn main() {}\n#[test]\nfn t() {}\n",
        ),
        ("src/b.rs", b"#[get(\"/b\")]\nfn b_route() {}\n"),
    ]);
    let analysis = run(dir.path());
    let ids: Vec<_> = analysis
        .graph
        .entry_points()
        .iter()
        .map(|n| n.id.as_str())
        .collect();
    assert_eq!(
        ids,
        [
            "src/main.rs::main",
            "src/b.rs::b_route",
            "src/routes.rs::index",
            "src/routes.rs::greet",
            "src/main.rs::t",
        ]
    );
}

#[test]
fn edges_carry_contexts_and_await_from_their_call_sites() {
    let dir = project(&[(
        "src/main.rs",
        b"async fn main() {\n    for i in items() {\n        if check(i) { work().await; }\n    }\n}\nfn items() -> V { todo!() }\nfn check(_: u8) -> bool { true }\nasync fn work() {}\n",
    )]);
    let wf = run(dir.path())
        .graph
        .workflow("src/main.rs::main", None)
        .unwrap();
    let edge = wf
        .edges
        .iter()
        .find(|e| e.target == "src/main.rs::work")
        .expect("main -> work edge");
    let json = serde_json::to_value(edge).unwrap();
    assert_eq!(json["id"], "src/main.rs::main->src/main.rs::work#3");
    assert_eq!(json["contexts"], serde_json::json!(["loop", "conditional"]));
    assert_eq!(json["isAwaited"], true);
    let check = wf
        .edges
        .iter()
        .find(|e| e.target == "src/main.rs::check")
        .unwrap();
    assert_eq!(
        serde_json::to_value(check).unwrap()["contexts"],
        serde_json::json!(["loop"])
    );
}

#[test]
fn self_recursion_is_a_cycle_with_a_back_edge() {
    let dir = project(&[("src/main.rs", b"fn main() { r(); }\nfn r() { r(); }\n")]);
    let analysis = run(dir.path());
    let expected = vec![vec!["src/main.rs::r".to_string()]];
    assert_eq!(analysis.graph.cycles(), expected.as_slice());

    let full = analysis.graph.full();
    assert_eq!(full.cycles, expected);
    let back: Vec<&str> = full
        .edges
        .iter()
        .filter(|e| e.is_back_edge)
        .map(|e| e.id.as_str())
        .collect();
    assert_eq!(back, ["src/main.rs::r->src/main.rs::r#1"]);
}

#[test]
fn mutual_recursion_and_seeding_order_pick_one_back_edge_per_cycle_and_sort_sccs() {
    let dir = project(&[
        (
            "src/main.rs",
            b"fn main() { z(); d(); }\nfn z() { a(); }\nfn a() { z(); }\nfn d() { e(); }\nfn e() { a(); }\n",
        ),
        ("src/orphan.rs", b"fn z() { a(); }\nfn a() { z(); }\n"),
    ]);
    let analysis = run(dir.path());
    assert_eq!(
        analysis.graph.cycles(),
        [
            vec!["src/main.rs::a".to_string(), "src/main.rs::z".to_string()],
            vec![
                "src/orphan.rs::a".to_string(),
                "src/orphan.rs::z".to_string(),
            ],
        ]
    );

    let full = analysis.graph.full();
    let back: BTreeSet<&str> = full
        .edges
        .iter()
        .filter(|e| e.is_back_edge)
        .map(|e| e.id.as_str())
        .collect();
    // From entry point `main`, `z` is entered before `a`, so `a -> z` is the back-edge (and `e -> a` is a cross-edge).
    // In `orphan.rs` (unreached by entry points), nodes seed in id order so `a` precedes `z`, making `z -> a` the back-edge.
    assert_eq!(
        back,
        BTreeSet::from([
            "src/main.rs::a->src/main.rs::z#1",
            "src/orphan.rs::z->src/orphan.rs::a#1",
        ])
    );
}

#[test]
fn workflow_follows_cycles_from_any_root_and_marks_back_edges_from_that_root() {
    let dir = project(&[
        (
            "src/main.rs",
            b"fn main() { a(); }\nfn a() { b(); c(); }\nfn b() { a(); }\nfn c() {}\n",
        ),
        ("src/orphan.rs", b"fn x() { x(); }\n"),
    ]);
    let analysis = run(dir.path());

    let wf_main = analysis.graph.workflow("src/main.rs::main", None).unwrap();
    let main_nodes: BTreeSet<&str> = wf_main.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(
        main_nodes,
        BTreeSet::from([
            "src/main.rs::main",
            "src/main.rs::a",
            "src/main.rs::b",
            "src/main.rs::c"
        ])
    );
    assert!(
        wf_main
            .edges
            .iter()
            .any(|e| e.id == "src/main.rs::b->src/main.rs::a#1" && e.is_back_edge)
    );
    assert_eq!(
        wf_main.cycles,
        [vec![
            "src/main.rs::a".to_string(),
            "src/main.rs::b".to_string()
        ]]
    );

    // Started inside the cycle, the workflow still reaches everything `b`
    // leads to, and the edge that closes the cycle is the one back into `b`.
    let wf_b = analysis.graph.workflow("src/main.rs::b", None).unwrap();
    let b_nodes: Vec<&str> = wf_b.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(
        b_nodes,
        ["src/main.rs::b", "src/main.rs::a", "src/main.rs::c"]
    );
    let edges: BTreeSet<(&str, bool)> = wf_b
        .edges
        .iter()
        .map(|e| (e.id.as_str(), e.is_back_edge))
        .collect();
    assert_eq!(
        edges,
        BTreeSet::from([
            ("src/main.rs::b->src/main.rs::a#1", false),
            ("src/main.rs::a->src/main.rs::b#1", true),
            ("src/main.rs::a->src/main.rs::c#2", false),
        ])
    );
    assert_eq!(
        wf_b.cycles,
        [vec![
            "src/main.rs::a".to_string(),
            "src/main.rs::b".to_string()
        ]]
    );

    let wf_depth1 = analysis
        .graph
        .workflow("src/main.rs::main", Some(1))
        .unwrap();
    let d1_nodes: BTreeSet<&str> = wf_depth1.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(
        d1_nodes,
        BTreeSet::from(["src/main.rs::main", "src/main.rs::a"])
    );
    assert!(wf_depth1.cycles.is_empty());
}

fn fixture(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn multi_file_crate_workflow_from_main_connects_across_files() {
    let analysis = run(&fixture("rust_project"));
    let wf = analysis.graph.workflow("src/main.rs::main", None).unwrap();

    let edges: BTreeSet<String> = wf
        .edges
        .iter()
        .map(|e| format!("{} -> {}", e.source, e.target))
        .collect();
    let expected = [
        "src/main.rs::main -> src/routes.rs::serve",
        "src/main.rs::main -> src/auth.rs::login",
        "src/main.rs::main -> src/auth.rs::Session.close",
        "src/routes.rs::serve -> src/routes.rs::greet",
        "src/auth.rs::login -> src/db/query.rs::find_user",
        "src/auth.rs::login -> src/db/mod.rs::audit",
        "src/auth.rs::login -> src/auth.rs::Session.new",
        "src/auth.rs::Session.new -> src/auth.rs::Session",
        "src/auth.rs::Session.close -> src/auth.rs::Session.flush",
        "src/db/mod.rs::audit -> src/db/mod.rs::retry",
        "src/db/mod.rs::retry -> src/db/mod.rs::retry",
    ];
    assert_eq!(edges, expected.iter().map(|e| e.to_string()).collect());
    let nodes: BTreeSet<&str> = wf.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(nodes.len(), 11);
    assert!(!nodes.contains("src/routes.rs::index"));

    let login = wf
        .edges
        .iter()
        .find(|e| e.target == "src/auth.rs::login")
        .unwrap();
    assert_eq!(
        login.contexts,
        [FlowContext::Loop, FlowContext::Conditional]
    );
    assert!(login.is_awaited);
}

#[test]
fn self_analysis_of_the_engine_is_connected_and_fast() {
    let started = std::time::Instant::now();
    let analysis = run(Path::new(env!("CARGO_MANIFEST_DIR")));
    let elapsed = started.elapsed();
    let full = analysis.graph.full();
    assert!(full.nodes.len() >= 20, "{} nodes", full.nodes.len());
    assert!(full.edges.len() >= 20, "{} edges", full.edges.len());
    assert!(analysis.project.skipped.is_empty());
    assert!(elapsed.as_secs_f64() < 5.0, "took {elapsed:?}");
}

fn search_ids(analysis: &Analysis, query: &str, limit: usize) -> Vec<String> {
    analysis
        .graph
        .search_nodes(query, limit)
        .into_iter()
        .map(|n| n.id.clone())
        .collect()
}

#[test]
fn search_nodes_ranks_exact_label_matches_before_partial_ones() {
    let dir = project(&[
        ("src/a.rs", b"fn load_user() {}\nfn reload() {}\n"),
        (
            "src/b.rs",
            b"struct Cache;\nimpl Cache {\n    fn load(&self) {}\n}\nfn load() {}\n",
        ),
    ]);
    let analysis = run(dir.path());
    assert_eq!(
        search_ids(&analysis, "load", 10),
        [
            "src/b.rs::Cache.load",
            "src/b.rs::load",
            "src/a.rs::load_user",
            "src/a.rs::reload",
        ]
    );
}

#[test]
fn search_nodes_respects_the_limit_ignores_case_and_finds_types_too() {
    let dir = project(&[(
        "src/main.rs",
        b"struct Parser;\ntrait ParseExt {}\nimpl Parser {\n    fn parse(&self) {}\n}\nfn Parse_all() {}\nfn parser_config() {}\n",
    )]);
    let analysis = run(dir.path());
    assert_eq!(
        search_ids(&analysis, "PARSE", 10),
        [
            "src/main.rs::Parser.parse",
            "src/main.rs::Parser",
            "src/main.rs::ParseExt",
            "src/main.rs::Parse_all",
            "src/main.rs::parser_config",
        ]
    );
    assert_eq!(search_ids(&analysis, "parse", 2).len(), 2);
    assert!(search_ids(&analysis, "  ", 10).is_empty());
}
