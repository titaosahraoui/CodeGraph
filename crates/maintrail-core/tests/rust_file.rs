//! File seam: `RustAnalyzer::analyze_file(rel_path, source)` on inline snippets.

use maintrail_core::analyzers::{
    CalleeExpr, FileAnalysis, LanguageAnalyzer, RustAnalyzer, SourcePos,
};
use maintrail_core::{EdgeKind, EntryKind, Language, NodeKind};

#[test]
fn free_function_becomes_node_with_id_and_one_based_inclusive_range() {
    let src = "fn helper() {\n    let x = 1;\n}\n";
    let fa = RustAnalyzer.analyze_file("src/lib.rs", src);

    assert_eq!(fa.symbols.len(), 1);
    let n = &fa.symbols[0].node;
    assert_eq!(n.id, "src/lib.rs::helper");
    assert_eq!(n.label, "helper");
    assert_eq!(n.kind, NodeKind::Function);
    assert_eq!(n.language, Language::Rust);
    assert_eq!(n.file_path, "src/lib.rs");
    assert_eq!(n.line_range, (1, 3));
    assert!(!n.is_entry_point);
    assert_eq!(n.parent_id, None);
}

#[test]
fn top_level_main_is_main_entry_point() {
    let fa = RustAnalyzer.analyze_file("src/main.rs", "fn main() {}\nfn other() {}\n");
    let main = &fa.symbols[0].node;
    assert!(main.is_entry_point);
    assert_eq!(main.entry_kind, Some(EntryKind::Main));
    let other = &fa.symbols[1].node;
    assert!(!other.is_entry_point);
    assert_eq!(other.entry_kind, None);
}

/// (callee name, order) for every plain call made by `caller_id`.
fn plain_calls(fa: &FileAnalysis, caller_id: &str) -> Vec<(String, usize)> {
    fa.call_sites
        .iter()
        .filter(|c| c.caller_id == caller_id)
        .map(|c| match &c.callee {
            CalleeExpr::Plain { name } => (name.clone(), c.order),
            other => panic!("expected plain callee, got {other:?}"),
        })
        .collect()
}

#[test]
fn calls_are_numbered_in_evaluation_order() {
    let fa = RustAnalyzer.analyze_file("src/c.rs", "fn f() { a(b(), c()); d(); }");
    assert_eq!(
        plain_calls(&fa, "src/c.rs::f"),
        vec![
            ("b".into(), 1),
            ("c".into(), 2),
            ("a".into(), 3),
            ("d".into(), 4)
        ]
    );
}

#[test]
fn each_call_site_is_recorded_separately() {
    let fa = RustAnalyzer.analyze_file("src/c.rs", "fn f() { g(); g(); }\nfn g() {}");
    assert_eq!(
        plain_calls(&fa, "src/c.rs::f"),
        vec![("g".into(), 1), ("g".into(), 2)]
    );
    let site = &fa.call_sites[0];
    assert_eq!(site.edge_kind, EdgeKind::Call);
    assert!(site.contexts.is_empty());
    assert!(!site.is_awaited);
    assert_eq!(site.position, SourcePos { line: 0, column: 9 });
}

#[test]
fn calls_in_different_functions_are_numbered_independently() {
    let fa = RustAnalyzer.analyze_file("src/c.rs", "fn f() { a(); }\nfn g() { b(); c(); }");
    assert_eq!(plain_calls(&fa, "src/c.rs::f"), vec![("a".into(), 1)]);
    assert_eq!(
        plain_calls(&fa, "src/c.rs::g"),
        vec![("b".into(), 1), ("c".into(), 2)]
    );
}

#[test]
fn position_column_counts_utf16_code_units() {
    let src = "fn f() { let s = \"é😀\"; g(); }";
    let fa = RustAnalyzer.analyze_file("src/c.rs", src);
    // "é" is 1 UTF-16 unit (2 bytes), "😀" is 2 units (4 bytes).
    let byte_col = src.find("g()").unwrap();
    assert_eq!(fa.call_sites[0].position.column as usize, byte_col - 1 - 2);
}

#[test]
fn calls_inside_listed_library_macros_are_extracted() {
    let fa = analyze("fn f() { println!(\"{}\", a()); }");
    assert_eq!(plain_calls(&fa, "src/c.rs::f"), vec![("a".into(), 1)]);
}

fn analyze(src: &str) -> FileAnalysis {
    RustAnalyzer.analyze_file("src/c.rs", src)
}

#[test]
fn broken_source_still_yields_nodes() {
    let fa = RustAnalyzer.analyze_file(
        "src/c.rs",
        "fn ok() { a(); }\nfn broken( {\nfn later() {}\n",
    );
    let ids: Vec<_> = fa.symbols.iter().map(|s| s.node.id.as_str()).collect();
    assert!(ids.contains(&"src/c.rs::ok"), "{ids:?}");
}
