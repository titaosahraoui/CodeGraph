//! Spec 9, T43: Rust calls, construction, confidence, receiver types, macros,
//! constants, and payload variants (F1, F2 excluding dispatch, and F5).

use maintrail_core::analyzers::{LanguageAnalyzer, RustAnalyzer, SourcePos};
use maintrail_core::{
    Analysis, EdgeKind, FlowContext, HeuristicResolver, Resolution, analyze, is_traceable_root,
};
use std::collections::BTreeSet;
use tempfile::TempDir;

fn analyze_project(files: &[(&str, &str)]) -> Analysis {
    let dir = TempDir::new().unwrap();
    for (rel, contents) in files {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    analyze(dir.path(), &HeuristicResolver)
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct EdgeSummary {
    source: String,
    target: String,
    kind: EdgeKind,
    resolution: Resolution,
    order: usize,
    contexts: Vec<String>,
    detail: Option<String>,
}

fn edges_of(analysis: &Analysis) -> BTreeSet<EdgeSummary> {
    analysis
        .graph
        .edges()
        .map(|e| EdgeSummary {
            source: e.source.clone(),
            target: e.target.clone(),
            kind: e.edge_kind,
            resolution: e.resolution,
            order: e.order,
            contexts: e.contexts.iter().map(|c| format!("{c:?}")).collect(),
            detail: e.detail.clone(),
        })
        .collect()
}

fn edge(
    source: &str,
    target: &str,
    kind: EdgeKind,
    resolution: Resolution,
    order: usize,
    contexts: Vec<FlowContext>,
    detail: Option<&str>,
) -> EdgeSummary {
    EdgeSummary {
        source: source.into(),
        target: target.into(),
        kind,
        resolution,
        order,
        contexts: contexts.iter().map(|c| format!("{c:?}")).collect(),
        detail: detail.map(String::from),
    }
}

#[test]
fn f1_rust_calls_and_construction() {
    let src = include_str!("fixtures/rust/f1_report.rs");
    let a = analyze_project(&[("report.rs", src)]);

    assert_eq!(
        edges_of(&a),
        BTreeSet::from([
            edge(
                "report.rs::Report.new",
                "report.rs::Report",
                EdgeKind::Instantiate,
                Resolution::Syntax,
                1,
                vec![],
                None,
            ),
            edge(
                "report.rs::Report.fmt",
                "report.rs::normalize",
                EdgeKind::Call,
                Resolution::Syntax,
                1,
                vec![],
                None,
            ),
            edge(
                "report.rs::Report<Display>.fmt",
                "report.rs::Report.fmt",
                EdgeKind::Call,
                Resolution::Syntax,
                1,
                vec![],
                None,
            ),
            edge(
                "report.rs::Report<From<Row>>.from",
                "report.rs::Report.new",
                EdgeKind::Call,
                Resolution::Syntax,
                1,
                vec![],
                None,
            ),
            edge(
                "report.rs::Report<From<Csv>>.from",
                "report.rs::Report.new",
                EdgeKind::Call,
                Resolution::Syntax,
                1,
                vec![],
                None,
            ),
        ])
    );
}

#[test]
fn f2_rust_receiver_types_and_local_construction_excluding_dispatch() {
    let src = include_str!("fixtures/rust/f2_repository.rs");
    let a = analyze_project(&[("f2.rs", src)]);

    // Check every call/construction edge; dispatch candidate expansion belongs to T52.
    let actual = edges_of(&a);
    let expected_non_dispatch = [
        edge(
            "f2.rs::Database<Repository>.save",
            "f2.rs::write_row",
            EdgeKind::Call,
            Resolution::Syntax,
            1,
            vec![],
            None,
        ),
        edge(
            "f2.rs::store_local",
            "f2.rs::Database",
            EdgeKind::Instantiate,
            Resolution::Syntax,
            1,
            vec![],
            None,
        ),
        edge(
            "f2.rs::store_local",
            "f2.rs::Database<Repository>.save",
            EdgeKind::Call,
            Resolution::Syntax,
            2,
            vec![],
            None,
        ),
    ];
    for e in expected_non_dispatch {
        assert!(actual.contains(&e), "missing {e:?} in {actual:?}");
    }
    // Single-step explicit receiver types (`self`, `self.inner: Box<dyn Repository>`,
    // `repo: &dyn Repository`) also resolve to `Repository::save` with `Syntax` confidence.
    for (caller, contexts) in [
        ("f2.rs::Repository.save_all", vec![FlowContext::Loop]),
        ("f2.rs::CachedRepo<Repository>.save", vec![]),
        ("f2.rs::store", vec![]),
    ] {
        let found = actual
            .iter()
            .find(|e| e.source == caller)
            .unwrap_or_else(|| panic!("missing edge from {caller} in {actual:?}"));
        assert_eq!(found.target, "f2.rs::Repository.save");
        assert_eq!(found.kind, EdgeKind::Dispatch);
        assert_eq!(found.resolution, Resolution::Syntax);
        assert_eq!(
            found.contexts,
            contexts.iter().map(|c| format!("{c:?}")).collect::<Vec<_>>()
        );
    }
}

#[test]
fn f5_rust_constants_enums_and_macros() {
    let src = include_str!("fixtures/rust/f5_constants_enums_macros.rs");
    let a = analyze_project(&[("f5.rs", src)]);

    assert_eq!(
        edges_of(&a),
        BTreeSet::from([
            edge(
                "f5.rs::POOL",
                "f5.rs::make_pool",
                EdgeKind::Call,
                Resolution::Syntax,
                1,
                vec![FlowContext::Callback],
                None,
            ),
            edge(
                "f5.rs::make_pool",
                "f5.rs::Pool",
                EdgeKind::Instantiate,
                Resolution::Syntax,
                1,
                vec![],
                None,
            ),
            edge(
                "f5.rs::pick",
                "f5.rs::Mode",
                EdgeKind::Instantiate,
                Resolution::Syntax,
                1,
                vec![FlowContext::Conditional],
                Some("Fast"),
            ),
            edge(
                "f5.rs::twice",
                "f5.rs::double",
                EdgeKind::Call,
                Resolution::Syntax,
                1,
                vec![],
                None,
            ),
        ])
    );

    assert!(is_traceable_root(a.graph.node("f5.rs::POOL").unwrap()));
    for not_traceable in ["f5.rs::MAX", "f5.rs::Mode", "f5.rs::double"] {
        assert!(
            !is_traceable_root(a.graph.node(not_traceable).unwrap()),
            "{not_traceable} must not be traceable"
        );
    }

    // Details of payload variant `Mode::Fast` list `pick`; `Mode::Idle` and `MAX` have none.
    let fast = a.graph.symbol_details("f5.rs::Mode.Fast").unwrap();
    assert!(
        fast.edges
            .iter()
            .any(|e| e.source == "f5.rs::pick" && e.target == "f5.rs::Mode" && e.detail.as_deref() == Some("Fast"))
    );
    assert!(
        a.graph
            .symbol_details("f5.rs::Mode.Idle")
            .unwrap()
            .edges
            .is_empty()
    );
    assert!(
        a.graph
            .symbol_details("f5.rs::MAX")
            .unwrap()
            .edges
            .is_empty()
    );
}

#[test]
fn receiver_types_never_infer_through_return_values_and_cancel_on_reassignment() {
    let a = analyze_project(&[(
        "src/lib.rs",
        r#"
pub struct A {}
impl A {
    pub fn ping(&self) {}
    pub fn pong(&self) {}
}
pub struct B {}
impl B {
    pub fn pong(&self) {}
    pub fn only_b(&self) {}
}
pub struct C {}
impl C {
    pub fn new() -> C { C {} }
    pub fn pong(&self) {}
}
fn make_a() -> A { A {} }
pub struct Tuple(u32);
impl Tuple { pub fn touch(&self) {} }

pub fn through_return() {
    let x = make_a();
    x.pong();
    let y = C::new();
    y.pong();
    let z = make_a();
    z.only_b();
}

pub fn explicit_and_reassigned(a: &A) {
    a.ping();
    let mut x = A {};
    x.ping();
    x = B {};
    x.pong();
    let t = Tuple(1);
    t.touch();
    let mut s = A {};
    let s = make_a();
    s.pong();
}

pub fn annotated_from_call() {
    let x: A = make_a();
    x.ping();
}
"#,
    )]);
    let edges_from = |caller: &str| -> Vec<(String, EdgeKind, Resolution)> {
        let mut out: Vec<_> = a
            .graph
            .edges()
            .filter(|e| e.source == caller)
            .map(|e| (e.target.clone(), e.edge_kind, e.resolution))
            .collect();
        out.sort();
        out
    };

    // Return values never infer `x` or `y` (ambiguous `pong` stays unresolved),
    // and unique method `only_b` is only a `heuristic` guess.
    assert_eq!(
        edges_from("src/lib.rs::through_return"),
        vec![
            ("src/lib.rs::B.only_b".into(), EdgeKind::Call, Resolution::Heuristic),
            ("src/lib.rs::C.new".into(), EdgeKind::Call, Resolution::Syntax),
            ("src/lib.rs::make_a".into(), EdgeKind::Call, Resolution::Syntax),
            ("src/lib.rs::make_a".into(), EdgeKind::Call, Resolution::Syntax),
        ]
    );

    // Explicit param `a: &A`, direct construction `A {}` and `Tuple(1)` resolve with `Syntax`.
    // Reassigning `x = B {}` cancels `A` (so ambiguous `x.pong()` stays unresolved).
    // Shadowing `let s = make_a()` cancels `A` (so `s.pong()` stays unresolved).
    assert_eq!(
        edges_from("src/lib.rs::explicit_and_reassigned"),
        vec![
            ("src/lib.rs::A".into(), EdgeKind::Instantiate, Resolution::Syntax),
            ("src/lib.rs::A".into(), EdgeKind::Instantiate, Resolution::Syntax),
            ("src/lib.rs::A.ping".into(), EdgeKind::Call, Resolution::Syntax),
            ("src/lib.rs::A.ping".into(), EdgeKind::Call, Resolution::Syntax),
            ("src/lib.rs::B".into(), EdgeKind::Instantiate, Resolution::Syntax),
            ("src/lib.rs::Tuple".into(), EdgeKind::Instantiate, Resolution::Syntax),
            ("src/lib.rs::Tuple.touch".into(), EdgeKind::Call, Resolution::Syntax),
            ("src/lib.rs::make_a".into(), EdgeKind::Call, Resolution::Syntax),
        ]
    );

    // Explicit type annotation `let x: A = make_a();` resolves `x.ping()` with `Syntax`.
    assert_eq!(
        edges_from("src/lib.rs::annotated_from_call"),
        vec![
            ("src/lib.rs::A.ping".into(), EdgeKind::Call, Resolution::Syntax),
            ("src/lib.rs::make_a".into(), EdgeKind::Call, Resolution::Syntax),
        ]
    );
}

#[test]
fn payload_variants_and_listed_library_and_project_macros() {
    let a = analyze_project(&[
        (
            "src/macros.rs",
            "pub macro_rules! triple { ($x:expr) => { $x * 3 }; }\n",
        ),
        (
            "src/main.rs",
            r#"
mod macros;
use crate::Mode::Slow;
pub enum Mode { Idle, Fast(u32), Slow { delay: u32 } }
fn step() -> u32 { 1 }
fn check() -> bool { true }
fn item() -> u32 { 2 }
fn other() -> u32 { 3 }
fn log_val(w: &mut String) {
    println!("{}", step());
    assert!(check());
    write!(w, "{}", item());
    let _v = vec![other()];
    let _ = tokio::join!(step(), item());
    let _ = Slow { delay: 4 };
    let _ = Mode::Idle;
    let _ = crate::macros::triple!(1);
    unknown_macro!(step());
}
"#,
        ),
    ]);
    let actual = edges_of(&a);
    let log_edges: Vec<_> = actual
        .iter()
        .filter(|e| e.source == "src/main.rs::log_val")
        .collect();
    let targets: Vec<_> = log_edges
        .iter()
        .map(|e| (e.order, e.target.as_str(), e.kind, e.resolution, e.detail.as_deref()))
        .collect();
    let mut by_order = targets.clone();
    by_order.sort_by_key(|t| t.0);
    assert_eq!(
        by_order,
        vec![
            (1, "src/main.rs::step", EdgeKind::Call, Resolution::Syntax, None),
            (2, "src/main.rs::check", EdgeKind::Call, Resolution::Syntax, None),
            (3, "src/main.rs::item", EdgeKind::Call, Resolution::Syntax, None),
            (4, "src/main.rs::other", EdgeKind::Call, Resolution::Syntax, None),
            (5, "src/main.rs::step", EdgeKind::Call, Resolution::Syntax, None),
            (6, "src/main.rs::item", EdgeKind::Call, Resolution::Syntax, None),
            (7, "src/main.rs::Mode", EdgeKind::Instantiate, Resolution::Syntax, Some("Slow")),
            (8, "src/macros.rs::triple", EdgeKind::Call, Resolution::Syntax, None),
        ]
    );

    // Positions inside library macros point back into the real source file.
    let src = "fn f() {\n    println!(\"{}\", step());\n}\n";
    let fa = RustAnalyzer.analyze_file("src/pos.rs", src);
    let line = src.lines().nth(1).unwrap();
    let col = line.find("step").unwrap() as u32;
    assert_eq!(fa.call_sites[0].position, SourcePos { line: 1, column: col });
}

#[test]
fn typescript_edges_never_use_syntax_confidence() {
    let a = analyze_project(&[
        (
            "src/util.ts",
            "export class Box {}\nexport function helper() { return new Box(); }\n",
        ),
        (
            "src/main.ts",
            "import { helper } from './util';\nfunction local() {}\nexport function main() { local(); return helper(); }\n",
        ),
    ]);
    assert!(a.graph.edges().count() >= 3);
    assert!(
        a.graph.edges().all(|e| e.resolution != Resolution::Syntax),
        "TypeScript edges must never use syntax confidence"
    );
}

#[test]
fn review_regressions_macro_format_args_pattern_shadowing_imported_macros_and_trait_scope() {
    let a = analyze_project(&[
        (
            "src/macros.rs",
            "pub macro_rules! format { ($x:expr) => { $x }; }\n",
        ),
        (
            "src/traits.rs",
            "pub trait Saver { fn save(&self) {} }\npub struct Store {}\nimpl Saver for Store { fn save(&self) {} }\n",
        ),
        (
            "src/caller_no_trait.rs",
            "use crate::traits::Store;\npub fn run(s: &Store) { s.save(); }\n",
        ),
        (
            "src/main.rs",
            r#"
mod macros;
mod traits;
mod caller_no_trait;
use crate::macros::format;

pub struct A {}
impl A { pub fn ping(&self) {} }
pub struct B {}
impl B { pub fn ping(&self) {} }
pub enum Mode { Fast(u32) }
impl Mode { pub fn describe(&self) {} }

fn step() -> u32 { 1 }

pub fn format_args_keep_binding() {
    let x = A {};
    println!("{x}", x = step());
    x.ping();
}

pub fn pattern_shadowing_cancels_binding(items: Vec<B>, opt: Option<B>, pair: (B, B)) {
    let x = A {};
    for x in items { x.ping(); }
    if let Some(x) = opt { x.ping(); }
    let (x, _) = pair;
    x.ping();
}

pub fn imported_macro_shadows_library_macro() {
    format!(step());
    std::tokio::join!(step());
}

pub fn variant_construction_sets_receiver_type() {
    let m = Mode::Fast(1);
    m.describe();
}
"#,
        ),
    ]);
    let edges_from = |caller: &str| -> Vec<(String, EdgeKind, Resolution)> {
        let mut out: Vec<_> = a
            .graph
            .edges()
            .filter(|e| e.source == caller)
            .map(|e| (e.target.clone(), e.edge_kind, e.resolution))
            .collect();
        out.sort();
        out
    };

    // Named format arg `x = step()` must NOT cancel outer `let x = A {}`.
    assert_eq!(
        edges_from("src/main.rs::format_args_keep_binding"),
        vec![
            ("src/main.rs::A".into(), EdgeKind::Instantiate, Resolution::Syntax),
            ("src/main.rs::A.ping".into(), EdgeKind::Call, Resolution::Syntax),
            ("src/main.rs::step".into(), EdgeKind::Call, Resolution::Syntax),
        ]
    );

    // `for x`, `if let Some(x)`, and `let (x, _)` must all shadow outer `let x = A {}`.
    assert_eq!(
        edges_from("src/main.rs::pattern_shadowing_cancels_binding"),
        vec![("src/main.rs::A".into(), EdgeKind::Instantiate, Resolution::Syntax)]
    );

    // Imported project `format!` links to the macro (not expanded as std::format!),
    // and nonexistent `std::tokio::join!` is not expanded as a library macro.
    assert_eq!(
        edges_from("src/main.rs::imported_macro_shadows_library_macro"),
        vec![("src/macros.rs::format".into(), EdgeKind::Call, Resolution::Syntax)]
    );

    // Direct enum-variant construction sets receiver type to the enum.
    assert_eq!(
        edges_from("src/main.rs::variant_construction_sets_receiver_type"),
        vec![
            ("src/main.rs::Mode".into(), EdgeKind::Instantiate, Resolution::Syntax),
            ("src/main.rs::Mode.describe".into(), EdgeKind::Call, Resolution::Syntax),
        ]
    );

    // Cross-file trait impl method without importing the trait stays `Heuristic`, not `Syntax`.
    assert_eq!(
        edges_from("src/caller_no_trait.rs::run"),
        vec![("src/traits.rs::Store<Saver>.save".into(), EdgeKind::Call, Resolution::Heuristic)]
    );
}
