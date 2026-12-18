//! `insta` fixture snapshots for TypeScript/TSX Pass 1 taxonomy, facets,
//! wrappers, nested `effect` nodes, display labels, TSDoc, signatures,
//! `Hooks & state`, custom hook `Returns`, and `Events` (T25 / #66).

use codegraph_core::analyzers::{LanguageAnalyzer, TypeScriptAnalyzer};

fn snap(rel_path: &str, src: &str) -> serde_json::Value {
    let fa = TypeScriptAnalyzer.analyze_file(rel_path, src);
    serde_json::json!({
        "symbols": fa.symbols,
        "call_sites": fa.call_sites,
    })
}

#[test]
fn react_component_fixture() {
    insta::assert_json_snapshot!(snap(
        "src/components/UserCard.tsx",
        include_str!("fixtures/ts/UserCard.tsx"),
    ));
}

#[test]
fn custom_hook_fixture() {
    insta::assert_json_snapshot!(snap(
        "src/hooks/useAuth.ts",
        include_str!("fixtures/ts/useAuth.ts"),
    ));
}

#[test]
fn express_server_fixture() {
    insta::assert_json_snapshot!(snap(
        "src/server.ts",
        include_str!("fixtures/ts/server.ts"),
    ));
}

#[test]
fn nextjs_app_route_fixture() {
    insta::assert_json_snapshot!(snap(
        "src/app/(admin)/users/[id]/route.ts",
        include_str!("fixtures/ts/app/(admin)/users/[id]/route.ts"),
    ));
}

#[test]
fn nextjs_pages_api_fixture() {
    insta::assert_json_snapshot!(snap(
        "src/pages/api/items/[id].ts",
        include_str!("fixtures/ts/pages/api/items/[id].ts"),
    ));
}

#[test]
fn types_schema_context_fixture() {
    insta::assert_json_snapshot!(snap(
        "src/contracts.ts",
        include_str!("fixtures/ts/contracts.ts"),
    ));
}

#[test]
fn pure_and_mixed_barrels_fixture() {
    let pure = TypeScriptAnalyzer.analyze_file(
        "src/index.ts",
        include_str!("fixtures/ts/pure_barrel.ts"),
    );
    assert!(pure.symbols.is_empty(), "pure barrel must emit no <module> node");
    let mixed = TypeScriptAnalyzer.analyze_file(
        "src/mixed.ts",
        include_str!("fixtures/ts/mixed_barrel.ts"),
    );
    insta::assert_json_snapshot!(serde_json::json!({
        "pure": {
            "symbols": pure.symbols,
            "module_imports": pure.module_imports,
        },
        "mixed": {
            "symbols": mixed.symbols,
            "call_sites": mixed.call_sites,
            "module_imports": mixed.module_imports,
        },
    }));
}
