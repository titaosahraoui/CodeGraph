//! Core graph seam: `CodeGraph::build`, `is_traceable_root`, `cycles`,
//! `workflow` / `truncated`, and `search_nodes` with the 6-kind `EdgeKind`
//! and 3-layer node taxonomy (ADR 0002, ADR 0005, ADR 0009).

use maintrail_core::analyzers::{CallSite, CalleeExpr, DefinedSymbol, FileAnalysis, SourcePos};
use maintrail_core::{
    Archetype, CodeGraph, CodeNode, EdgeKind, FlowContext, Language, NodeKind, OwnerLabel,
    ProjectAnalysis, Resolution, ResolvedCall, is_traceable_root,
};
use std::collections::{BTreeSet, HashMap};

fn node(id: &str, label: &str, kind: NodeKind) -> CodeNode {
    CodeNode {
        id: id.into(),
        label: label.into(),
        kind,
        language: Language::Typescript,
        file_path: id.split("::").next().unwrap().into(),
        parent_id: None,
        line_range: (1, 1),
        is_entry_point: false,
        entry_kind: None,
        display_label: None,
        archetype: None,
        archetype_confidence: None,
        is_exported: None,
        is_default_export: None,
        is_async: None,
        directive: None,
        is_ambient: None,
        summary: None,
        deprecated: None,
        signature: None,
        owner_label: None,
        overload_count: None,
        hooks: Vec::new(),
        returns: None,
        events: Vec::new(),
        rust: None,
        owner_status: None,
        owner_candidates: Vec::new(),
        has_outgoing_traversable_edge: None,
        python: None,
    }
}

fn sym(n: CodeNode) -> DefinedSymbol {
    let name = n.label.clone();
    DefinedSymbol {
        node: n,
        name,
        owner: None,
        trait_name: None,
        module: Vec::new(),
        enclosing_fn: None,
    }
}

fn build(symbols: Vec<CodeNode>, edges: &[(&str, &str, EdgeKind, usize)]) -> CodeGraph {
    let mut call_sites = Vec::new();
    let mut resolved = Vec::new();
    for &(source, target, edge_kind, order) in edges {
        let site_idx = call_sites.len();
        call_sites.push(CallSite {
            caller_id: source.into(),
            callee: CalleeExpr::Plain {
                name: target.into(),
            },
            order,
            edge_kind,
            contexts: Vec::new(),
            is_awaited: false,
            position: SourcePos { line: 0, column: 0 },
            detail: None,
        });
        resolved.push(ResolvedCall {
            file_idx: 0,
            site_idx,
            target_id: target.into(),
            resolution: Resolution::Heuristic,
            dispatch: edge_kind == EdgeKind::Dispatch,
        });
    }
    let project = ProjectAnalysis {
        root: ".".into(),
        files: vec![FileAnalysis {
            file_path: "src/app.ts".into(),
            language: Language::Typescript,
            symbols: symbols.into_iter().map(sym).collect(),
            call_sites,
            imports: Vec::new(),
            module_imports: Vec::new(),
            trait_impls: Vec::new(),
            default_export: None,
            entry_targets: Vec::new(),
            file_shape: maintrail_core::analyzers::FileShape::Normal,
            directive: None,
            export_specs: Vec::new(),
            wiring_values: Vec::new(),
            pending_python_init: None,
        }],
        skipped: Vec::new(),
        modified: HashMap::new(),
    };
    CodeGraph::build(&project, &resolved)
}

#[test]
fn is_traceable_root_covers_all_kinds_archetypes_and_value_edges() {
    for kind in [NodeKind::Function, NodeKind::Method, NodeKind::Module] {
        assert!(is_traceable_root(&node("a.ts::x", "x", kind)), "{kind:?}");
    }
    for kind in [
        NodeKind::TypeAlias,
        NodeKind::Interface,
        NodeKind::Enum,
        NodeKind::Struct,
        NodeKind::Trait,
        NodeKind::External,
        NodeKind::Class,
    ] {
        assert!(!is_traceable_root(&node("a.ts::x", "x", kind)), "{kind:?}");
    }
    for arch in [
        Archetype::Component,
        Archetype::Hook,
        Archetype::Effect,
        Archetype::Handler,
        Archetype::Route,
        Archetype::Middleware,
        Archetype::Test,
    ] {
        let mut n = node("a.ts::x", "x", NodeKind::Value);
        n.archetype = Some(arch);
        assert!(is_traceable_root(&n), "{arch:?}");
    }
    for arch in [Archetype::Context, Archetype::Schema] {
        let mut n = node("a.ts::x", "x", NodeKind::Function);
        n.archetype = Some(arch);
        assert!(!is_traceable_root(&n), "{arch:?}");
    }

    let mut plain_class_component = node("a.ts::View", "View", NodeKind::Class);
    plain_class_component.archetype = Some(Archetype::Component);
    assert!(is_traceable_root(&plain_class_component));

    let mut value_bare = node("a.ts::v", "v", NodeKind::Value);
    assert!(!is_traceable_root(&value_bare));
    value_bare.has_outgoing_traversable_edge = Some(false);
    assert!(!is_traceable_root(&value_bare));
    value_bare.has_outgoing_traversable_edge = Some(true);
    assert!(is_traceable_root(&value_bare));
}

#[test]
fn value_nodes_compute_has_outgoing_traversable_edge_by_fixed_point() {
    let mut ctx = node("src/app.ts::Ctx", "Ctx", NodeKind::Value);
    ctx.archetype = Some(Archetype::Context);
    let mut route = node("src/app.ts::GET /", "GET /", NodeKind::Function);
    route.archetype = Some(Archetype::Route);
    let graph = build(
        vec![
            node("src/app.ts::app", "app", NodeKind::Value),
            node("src/app.ts::router", "router", NodeKind::Value),
            route,
            node("src/app.ts::cfg", "cfg", NodeKind::Value),
            node("src/app.ts::Cfg", "Cfg", NodeKind::TypeAlias),
            node("src/app.ts::deadA", "deadA", NodeKind::Value),
            node("src/app.ts::deadB", "deadB", NodeKind::Value),
            ctx,
            node("src/app.ts::init", "init", NodeKind::Function),
        ],
        &[
            ("src/app.ts::app", "src/app.ts::router", EdgeKind::Wire, 1),
            ("src/app.ts::router", "src/app.ts::GET /", EdgeKind::Wire, 1),
            ("src/app.ts::cfg", "src/app.ts::Cfg", EdgeKind::TypeRef, 1),
            ("src/app.ts::deadA", "src/app.ts::deadB", EdgeKind::Wire, 1),
            ("src/app.ts::deadB", "src/app.ts::deadA", EdgeKind::Wire, 1),
            ("src/app.ts::Ctx", "src/app.ts::init", EdgeKind::Call, 1),
        ],
    );
    let get = |id| graph.node(id).unwrap();
    assert_eq!(get("src/app.ts::app").has_outgoing_traversable_edge, Some(true));
    assert!(is_traceable_root(get("src/app.ts::app")));
    assert_eq!(get("src/app.ts::router").has_outgoing_traversable_edge, Some(true));
    assert!(is_traceable_root(get("src/app.ts::router")));
    assert_eq!(get("src/app.ts::cfg").has_outgoing_traversable_edge, Some(false));
    assert!(!is_traceable_root(get("src/app.ts::cfg")));
    assert_eq!(get("src/app.ts::deadA").has_outgoing_traversable_edge, Some(false));
    assert!(!is_traceable_root(get("src/app.ts::deadA")));
    assert_eq!(get("src/app.ts::deadB").has_outgoing_traversable_edge, Some(false));
    // Context stays excluded and never reports an outgoing traversable edge.
    assert_eq!(get("src/app.ts::Ctx").has_outgoing_traversable_edge, Some(false));
    assert!(!is_traceable_root(get("src/app.ts::Ctx")));
    // Non-value nodes leave the optional field unset.
    assert_eq!(get("src/app.ts::init").has_outgoing_traversable_edge, None);
}

#[test]
fn cycles_exclude_wire_and_type_ref_while_back_edges_keep_wire_only() {
    let graph = build(
        vec![
            node("src/app.ts::callA", "callA", NodeKind::Function),
            node("src/app.ts::callB", "callB", NodeKind::Function),
            node("src/app.ts::wireA", "wireA", NodeKind::Function),
            node("src/app.ts::wireB", "wireB", NodeKind::Function),
            node("src/app.ts::typeA", "typeA", NodeKind::TypeAlias),
            node("src/app.ts::typeB", "typeB", NodeKind::TypeAlias),
            node("src/app.ts::selfWire", "selfWire", NodeKind::Function),
        ],
        &[
            ("src/app.ts::callA", "src/app.ts::callB", EdgeKind::Call, 1),
            ("src/app.ts::callB", "src/app.ts::callA", EdgeKind::Call, 1),
            ("src/app.ts::wireA", "src/app.ts::wireB", EdgeKind::Wire, 1),
            ("src/app.ts::wireB", "src/app.ts::wireA", EdgeKind::Wire, 1),
            ("src/app.ts::typeA", "src/app.ts::typeB", EdgeKind::TypeRef, 1),
            ("src/app.ts::typeB", "src/app.ts::typeA", EdgeKind::TypeRef, 1),
            ("src/app.ts::selfWire", "src/app.ts::selfWire", EdgeKind::Wire, 1),
        ],
    );
    assert_eq!(
        graph.cycles(),
        [vec![
            "src/app.ts::callA".to_string(),
            "src/app.ts::callB".to_string()
        ]]
    );
    let back_edges: BTreeSet<&str> = graph
        .edges()
        .filter(|e| e.is_back_edge)
        .map(|e| e.id.as_str())
        .collect();
    assert_eq!(
        back_edges,
        BTreeSet::from([
            "src/app.ts::callB->src/app.ts::callA#1",
            "src/app.ts::wireB->src/app.ts::wireA#1",
            "src/app.ts::selfWire->src/app.ts::selfWire#1",
        ])
    );

    // Workflow started inside the wire cycle marks the returning wire edge as a back-edge,
    // while keeping cycles empty.
    let wf = graph.workflow("src/app.ts::wireA", None).unwrap();
    assert!(wf.cycles.is_empty());
    assert!(
        wf.edges
            .iter()
            .any(|e| e.id == "src/app.ts::wireB->src/app.ts::wireA#1" && e.is_back_edge)
    );
}

#[test]
fn workflow_and_truncations_share_is_traceable_root_and_handle_plain_class_instantiate() {
    let mut ctx = node("src/app.ts::AuthCtx", "AuthCtx", NodeKind::Value);
    ctx.archetype = Some(Archetype::Context);
    let mut schema = node("src/app.ts::UserSchema", "UserSchema", NodeKind::Value);
    schema.archetype = Some(Archetype::Schema);
    let mut eff = node("src/app.ts::eff", "eff", NodeKind::Function);
    eff.archetype = Some(Archetype::Effect);
    let mut lazy_comp = node("src/app.ts::LazyPage", "LazyPage", NodeKind::Value);
    lazy_comp.archetype = Some(Archetype::Component);

    let graph = build(
        vec![
            node("src/app.ts::root", "root", NodeKind::Function),
            eff,
            lazy_comp,
            ctx,
            schema,
            node("src/app.ts::Props", "Props", NodeKind::Interface),
            node("src/app.ts::plainVal", "plainVal", NodeKind::Value),
            node("src/app.ts::EmptyClass", "EmptyClass", NodeKind::Class),
            node("src/app.ts::afterClass", "afterClass", NodeKind::Function),
        ],
        &[
            ("src/app.ts::root", "src/app.ts::eff", EdgeKind::Wire, 1),
            ("src/app.ts::root", "src/app.ts::LazyPage", EdgeKind::Wire, 2),
            ("src/app.ts::root", "src/app.ts::AuthCtx", EdgeKind::Wire, 3),
            ("src/app.ts::root", "src/app.ts::UserSchema", EdgeKind::Wire, 4),
            ("src/app.ts::root", "src/app.ts::Props", EdgeKind::TypeRef, 5),
            ("src/app.ts::root", "src/app.ts::plainVal", EdgeKind::Wire, 6),
            ("src/app.ts::root", "src/app.ts::EmptyClass", EdgeKind::Instantiate, 7),
            // Even if a plain class somehow has an outgoing edge, it stays terminal in workflow.
            ("src/app.ts::EmptyClass", "src/app.ts::afterClass", EdgeKind::Call, 1),
        ],
    );

    // At depth 0, `+N more` counts only eff, LazyPage, and EmptyClass (3),
    // excluding AuthCtx, UserSchema, Props (typeRef), and plainVal.
    let wf0 = graph.workflow("src/app.ts::root", Some(0)).unwrap();
    assert_eq!(wf0.truncated.len(), 1);
    assert_eq!(wf0.truncated[0].hidden_count, 3);

    // At depth 1, EmptyClass is included as a terminal node without expanding to afterClass.
    let wf1 = graph.workflow("src/app.ts::root", Some(1)).unwrap();
    let wf1_nodes: BTreeSet<&str> = wf1.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(
        wf1_nodes,
        BTreeSet::from([
            "src/app.ts::root",
            "src/app.ts::eff",
            "src/app.ts::LazyPage",
            "src/app.ts::EmptyClass",
        ])
    );
    assert!(wf1.truncated.is_empty());

    // Even unlimited depth keeps plain class terminal and excludes non-traceable wire/typeRef targets.
    let wf_all = graph.workflow("src/app.ts::root", None).unwrap();
    let all_nodes: BTreeSet<&str> = wf_all.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(all_nodes, wf1_nodes);
    assert_eq!(wf_all.edges.len(), 3);
    assert!(!is_traceable_root(graph.node("src/app.ts::EmptyClass").unwrap()));
}

#[test]
fn search_nodes_finds_all_non_external_symbols_and_matches_display_label_and_owner_label() {
    let mut mod_init = node("src/app.ts::<module>", "<module>", NodeKind::Module);
    mod_init.display_label = Some("module init".into());
    let mut handler = node("src/app.ts::Comp.handleClick", "handleClick", NodeKind::Function);
    handler.display_label = Some("handleClick".into());
    handler.owner_label = Some(OwnerLabel {
        label: "Dashboard".into(),
        kind: Some(NodeKind::Function),
    });
    let mut lazy_comp = node("src/app.ts::LazyPanel", "LazyPanel", NodeKind::Value);
    lazy_comp.archetype = Some(Archetype::Component);
    let mut schema = node("src/app.ts::PanelSchema", "PanelSchema", NodeKind::Value);
    schema.archetype = Some(Archetype::Schema);

    let graph = build(
        vec![
            mod_init,
            handler,
            lazy_comp,
            schema,
            node("src/app.ts::EmptyPanel", "EmptyPanel", NodeKind::Class),
            node("src/app.ts::PanelType", "PanelType", NodeKind::TypeAlias),
            node("src/app.ts::PanelExternal", "PanelExternal", NodeKind::External),
        ],
        &[],
    );

    let ids = |q| {
        graph
            .search_nodes(q, 10)
            .into_iter()
            .map(|n| n.id.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids("module init"), ["src/app.ts::<module>"]);
    assert!(ids("<module>").is_empty());
    assert_eq!(ids("dashboard"), ["src/app.ts::Comp.handleClick"]);
    assert_eq!(ids("dashboard.handleclick"), ["src/app.ts::Comp.handleClick"]);
    assert_eq!(
        ids("panel"),
        [
            "src/app.ts::PanelSchema",
            "src/app.ts::PanelType",
            "src/app.ts::EmptyPanel",
            "src/app.ts::LazyPanel",
        ]
    );
}

#[test]
fn wire_and_type_ref_always_clear_contexts_and_is_awaited_and_terminal_outgoing_stays_suppressed() {
    let project = ProjectAnalysis {
        root: ".".into(),
        files: vec![FileAnalysis {
            file_path: "src/app.ts".into(),
            language: Language::Typescript,
            symbols: vec![
                sym(node("src/app.ts::root", "root", NodeKind::Function)),
                sym(node("src/app.ts::cb", "cb", NodeKind::Function)),
                sym(node("src/app.ts::Props", "Props", NodeKind::Interface)),
                sym(node("src/app.ts::EmptyClass", "EmptyClass", NodeKind::Class)),
                sym(node("src/app.ts::afterClass", "afterClass", NodeKind::Function)),
            ],
            call_sites: vec![
                CallSite {
                    caller_id: "src/app.ts::root".into(),
                    callee: CalleeExpr::Plain { name: "cb".into() },
                    order: 1,
                    edge_kind: EdgeKind::Wire,
                    contexts: vec![FlowContext::Conditional],
                    is_awaited: true,
                    position: SourcePos { line: 0, column: 0 },
                    detail: None,
                },
                CallSite {
                    caller_id: "src/app.ts::root".into(),
                    callee: CalleeExpr::Plain {
                        name: "Props".into(),
                    },
                    order: 2,
                    edge_kind: EdgeKind::TypeRef,
                    contexts: vec![FlowContext::Loop],
                    is_awaited: true,
                    position: SourcePos { line: 0, column: 0 },
                    detail: None,
                },
                CallSite {
                    caller_id: "src/app.ts::root".into(),
                    callee: CalleeExpr::Plain {
                        name: "EmptyClass".into(),
                    },
                    order: 3,
                    edge_kind: EdgeKind::Instantiate,
                    contexts: Vec::new(),
                    is_awaited: false,
                    position: SourcePos { line: 0, column: 0 },
                    detail: None,
                },
                CallSite {
                    caller_id: "src/app.ts::root".into(),
                    callee: CalleeExpr::Plain {
                        name: "afterClass".into(),
                    },
                    order: 4,
                    edge_kind: EdgeKind::Call,
                    contexts: Vec::new(),
                    is_awaited: false,
                    position: SourcePos { line: 0, column: 0 },
                    detail: None,
                },
                CallSite {
                    caller_id: "src/app.ts::EmptyClass".into(),
                    callee: CalleeExpr::Plain {
                        name: "afterClass".into(),
                    },
                    order: 1,
                    edge_kind: EdgeKind::Call,
                    contexts: Vec::new(),
                    is_awaited: false,
                    position: SourcePos { line: 0, column: 0 },
                    detail: None,
                },
            ],
            imports: Vec::new(),
            module_imports: Vec::new(),
            trait_impls: Vec::new(),
            default_export: None,
            entry_targets: Vec::new(),
            file_shape: maintrail_core::analyzers::FileShape::Normal,
            directive: None,
            export_specs: Vec::new(),
            wiring_values: Vec::new(),
            pending_python_init: None,
        }],
        skipped: Vec::new(),
        modified: HashMap::new(),
    };
    let resolved = vec![
        ResolvedCall {
            file_idx: 0,
            site_idx: 0,
            target_id: "src/app.ts::cb".into(),
            resolution: Resolution::Heuristic,
            dispatch: false,
        },
        ResolvedCall {
            file_idx: 0,
            site_idx: 1,
            target_id: "src/app.ts::Props".into(),
            resolution: Resolution::Heuristic,
            dispatch: false,
        },
        ResolvedCall {
            file_idx: 0,
            site_idx: 2,
            target_id: "src/app.ts::EmptyClass".into(),
            resolution: Resolution::Heuristic,
            dispatch: false,
        },
        ResolvedCall {
            file_idx: 0,
            site_idx: 3,
            target_id: "src/app.ts::afterClass".into(),
            resolution: Resolution::Heuristic,
            dispatch: false,
        },
        ResolvedCall {
            file_idx: 0,
            site_idx: 4,
            target_id: "src/app.ts::afterClass".into(),
            resolution: Resolution::Heuristic,
            dispatch: false,
        },
    ];
    let graph = CodeGraph::build(&project, &resolved);
    for kind in [EdgeKind::Wire, EdgeKind::TypeRef] {
        let edge = graph.edges().find(|e| e.edge_kind == kind).unwrap();
        assert!(edge.contexts.is_empty(), "{kind:?} contexts");
        assert!(!edge.is_awaited, "{kind:?} is_awaited");
    }
    let wf = graph.workflow("src/app.ts::root", None).unwrap();
    assert!(
        !wf.edges
            .iter()
            .any(|e| e.source == "src/app.ts::EmptyClass"),
        "terminal plain class must not emit outgoing edges even when target is otherwise included"
    );
}

#[test]
fn ancestors_of_a_trace_bring_no_edges_or_cycles_of_their_own() {
    // Comp renders itself and wires its nested handler; the trace starts at the handler.
    let mut comp = node("src/app.ts::Comp", "Comp", NodeKind::Function);
    comp.archetype = Some(Archetype::Component);
    let mut handler = node("src/app.ts::Comp.save", "save", NodeKind::Function);
    handler.parent_id = Some("src/app.ts::Comp".into());
    let graph = build(
        vec![comp, handler, node("src/app.ts::api", "api", NodeKind::Function)],
        &[
            ("src/app.ts::Comp", "src/app.ts::Comp.save", EdgeKind::Wire, 1),
            ("src/app.ts::Comp", "src/app.ts::Comp", EdgeKind::Render, 2),
            ("src/app.ts::Comp.save", "src/app.ts::api", EdgeKind::Call, 1),
        ],
    );

    let wf = graph.workflow("src/app.ts::Comp.save", None).unwrap();
    let ids: BTreeSet<&str> = wf.nodes.iter().map(|n| n.id.as_str()).collect();
    assert!(ids.contains("src/app.ts::Comp"), "kept, to group by");
    let edges: Vec<_> = wf.edges.iter().map(|e| (e.source.as_str(), e.target.as_str())).collect();
    assert_eq!(edges, [("src/app.ts::Comp.save", "src/app.ts::api")]);
    assert!(wf.cycles.is_empty(), "{:?}", wf.cycles);

    // Reached by the trace, the same node is a full member.
    let wf = graph.workflow("src/app.ts::Comp", None).unwrap();
    assert_eq!(wf.edges.len(), 3);
    assert_eq!(wf.cycles, [["src/app.ts::Comp"]]);
}

#[test]
fn a_depth_limit_counts_a_hidden_callee_that_is_also_an_ancestor() {
    let mut comp = node("src/app.ts::Comp", "Comp", NodeKind::Function);
    comp.archetype = Some(Archetype::Component);
    let mut inner = node("src/app.ts::Comp.inner", "inner", NodeKind::Function);
    inner.parent_id = Some("src/app.ts::Comp".into());
    let graph = build(
        vec![node("src/app.ts::root", "root", NodeKind::Function), comp, inner],
        &[
            ("src/app.ts::root", "src/app.ts::Comp.inner", EdgeKind::Call, 1),
            ("src/app.ts::Comp.inner", "src/app.ts::Comp", EdgeKind::Call, 1),
        ],
    );
    let wf = graph.workflow("src/app.ts::root", Some(1)).unwrap();
    assert_eq!(wf.edges.len(), 1);
    assert_eq!(wf.truncated.len(), 1);
    assert_eq!(wf.truncated[0].node_id, "src/app.ts::Comp.inner");
    assert_eq!(wf.truncated[0].hidden_count, 1);
}
