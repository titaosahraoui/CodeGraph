//! File seam: definitions and entry points found by `RustAnalyzer::analyze_file`.

use maintrail_core::analyzers::{DefinedSymbol, FileAnalysis, LanguageAnalyzer, RustAnalyzer};
use maintrail_core::{EntryKind, NodeKind};

fn analyze(src: &str) -> FileAnalysis {
    RustAnalyzer.analyze_file("src/d.rs", src)
}

/// The symbol with `id`, or a panic listing every id that exists.
fn sym<'a>(fa: &'a FileAnalysis, id: &str) -> &'a DefinedSymbol {
    fa.symbols
        .iter()
        .find(|s| s.node.id == id)
        .unwrap_or_else(|| {
            let ids: Vec<_> = fa.symbols.iter().map(|s| &s.node.id).collect();
            panic!("no symbol {id}; have {ids:?}")
        })
}

#[test]
fn impl_methods_are_owned_by_their_type_and_parented_to_its_node() {
    let fa =
        analyze("struct Foo;\nimpl Foo {\n    fn new() -> Self { Foo }\n    fn run(&self) {}\n}\n");

    let foo = sym(&fa, "src/d.rs::Foo");
    assert_eq!(foo.node.kind, NodeKind::Struct);

    let new = sym(&fa, "src/d.rs::Foo.new");
    assert_eq!(new.node.kind, NodeKind::Method);
    assert_eq!(new.name, "new");
    assert_eq!(new.node.label, "new");
    assert_eq!(new.owner.as_deref(), Some("Foo"));
    assert_eq!(new.trait_name, None);
    assert_eq!(new.node.parent_id.as_deref(), Some("src/d.rs::Foo"));
    assert_eq!(new.node.line_range, (3, 3));
    assert_eq!(
        sym(&fa, "src/d.rs::Foo.run").node.parent_id.as_deref(),
        Some("src/d.rs::Foo")
    );
}

#[test]
fn method_parent_is_none_when_the_type_lives_in_another_file() {
    let fa = analyze("impl Elsewhere { fn go(&self) {} }");
    let go = sym(&fa, "src/d.rs::Elsewhere.go");
    assert_eq!(go.owner.as_deref(), Some("Elsewhere"));
    assert_eq!(go.node.parent_id, None);
}

#[test]
fn generic_and_path_qualified_impl_types_use_the_bare_type_name() {
    let fa = analyze(
        "struct W<T>(T);\nimpl<T> W<T> { fn get(&self) {} }\nimpl crate::m::Z { fn z() {} }",
    );
    assert_eq!(
        sym(&fa, "src/d.rs::W.get").node.parent_id.as_deref(),
        Some("src/d.rs::W")
    );
    assert_eq!(sym(&fa, "src/d.rs::Z.z").owner.as_deref(), Some("Z"));
}

#[test]
fn trait_impl_methods_are_qualified_with_the_trait() {
    let fa = analyze(
        "struct Foo;\nimpl std::fmt::Display for Foo {\n    fn fmt(&self, f: &mut F) -> R { todo!() }\n}\nimpl Foo { fn fmt(&self) {} }\n",
    );
    let fmt = sym(&fa, "src/d.rs::Foo<Display>.fmt");
    assert_eq!(fmt.node.kind, NodeKind::Method);
    assert_eq!(fmt.owner.as_deref(), Some("Foo"));
    assert_eq!(fmt.trait_name.as_deref(), Some("Display"));
    assert_eq!(fmt.node.parent_id.as_deref(), Some("src/d.rs::Foo"));
    // The inherent `fmt` is a distinct node, not merged with the trait one.
    assert_eq!(sym(&fa, "src/d.rs::Foo.fmt").trait_name, None);
}

#[test]
fn trait_declarations_are_method_nodes_under_the_trait() {
    let fa = analyze("trait Store {\n    fn save(&self);\n    fn load(&self) { self.save() }\n}\n");
    let store = sym(&fa, "src/d.rs::Store");
    assert_eq!(store.node.kind, NodeKind::Trait);
    assert_eq!(store.node.line_range, (1, 4));
    for id in ["src/d.rs::Store.save", "src/d.rs::Store.load"] {
        let m = sym(&fa, id);
        assert_eq!(m.node.kind, NodeKind::Method);
        assert_eq!(m.owner.as_deref(), Some("Store"));
        assert_eq!(m.node.parent_id.as_deref(), Some("src/d.rs::Store"));
    }
}

#[test]
fn enums_are_container_nodes() {
    let fa = analyze("enum Mode { A, B }\nimpl Mode { fn is_a(&self) -> bool { true } }");
    assert_eq!(sym(&fa, "src/d.rs::Mode").node.kind, NodeKind::Enum);
    assert_eq!(
        sym(&fa, "src/d.rs::Mode.is_a").node.parent_id.as_deref(),
        Some("src/d.rs::Mode")
    );
}

#[test]
fn items_in_inline_modules_are_qualified_by_module_name() {
    let fa = analyze(
        "mod inner {\n    pub fn deep() {}\n    pub struct S;\n    impl S { fn m(&self) {} }\n}\n",
    );
    let deep = sym(&fa, "src/d.rs::inner.deep");
    assert_eq!(deep.node.kind, NodeKind::Function);
    assert_eq!(deep.node.parent_id.as_deref(), Some("src/d.rs::inner"));
    assert_eq!(
        sym(&fa, "src/d.rs::inner.S.m").node.parent_id.as_deref(),
        Some("src/d.rs::inner.S")
    );
}

#[test]
fn named_nested_fns_are_nodes_under_their_outer_fn_and_named_closures_have_ids() {
    let fa = analyze(
        "fn outer() {\n    let c = |x: i32| x + 1;\n    a();\n    fn local() { b(); }\n    c(1);\n}\n",
    );
    let ids: Vec<_> = fa.symbols.iter().map(|s| s.node.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "src/d.rs::outer",
            "src/d.rs::outer.c",
            "src/d.rs::outer.local"
        ]
    );

    let local = sym(&fa, "src/d.rs::outer.local");
    assert_eq!(local.node.kind, NodeKind::Function);
    assert_eq!(local.node.parent_id.as_deref(), Some("src/d.rs::outer"));
    assert_eq!(local.node.line_range, (4, 4));

    // Calls belong to the innermost named fn.
    let callers: Vec<_> = fa
        .call_sites
        .iter()
        .map(|c| (c.caller_id.as_str(), c.order))
        .collect();
    assert_eq!(
        callers,
        [
            ("src/d.rs::outer", 1),
            ("src/d.rs::outer", 2),
            ("src/d.rs::outer.local", 1)
        ]
    );
}

#[test]
fn nested_fns_inside_methods_are_qualified_under_the_method() {
    let fa = analyze("struct S;\nimpl S { fn m(&self) { fn helper() {} } }");
    let helper = sym(&fa, "src/d.rs::S.m.helper");
    assert_eq!(helper.node.kind, NodeKind::Function);
    assert_eq!(helper.owner, None);
    assert_eq!(helper.node.parent_id.as_deref(), Some("src/d.rs::S.m"));
}

#[test]
fn colliding_ids_get_a_line_suffix_on_the_later_definition() {
    let fa = analyze(
        "struct Foo;\nimpl Foo { fn run(&self) {} }\nimpl Foo {\n    fn run(&self) { go(); }\n}\n#[cfg(unix)]\nfn f() {}\n#[cfg(windows)]\nfn f() {}\n",
    );
    let ids: Vec<_> = fa.symbols.iter().map(|s| s.node.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "src/d.rs::Foo",
            "src/d.rs::Foo.run",
            "src/d.rs::Foo.run@L4",
            "src/d.rs::f",
            "src/d.rs::f@L9",
        ]
    );
    // Calls are attributed to the suffixed id.
    assert_eq!(fa.call_sites[0].caller_id, "src/d.rs::Foo.run@L4");
}

#[test]
fn entry_points_are_detected_from_main_and_attributes() {
    let fa = analyze(
        r#"fn main() {}
#[tokio::main]
async fn main2() {}
#[actix_web::main]
async fn main3() {}
#[get("/")]
fn index() {}
#[actix_web::post("/x")]
// a comment between attribute and fn
fn create() {}
#[put("/")] fn a_put() {}
#[delete("/")] fn a_delete() {}
#[patch("/")] fn a_patch() {}
#[head("/")] fn a_head() {}
#[options("/")] fn a_options() {}
#[rocket::route(GET, uri = "/")] fn a_route() {}
#[tauri::command]
fn greet() {}
#[test]
fn t1() {}
#[tokio::test]
async fn t2() {}
#[inline]
#[test]
fn t3() {}
#[inline]
fn not_entry() {}
mod m { fn main() {} #[test] fn in_mod() {} }
impl S { #[get("/s")] fn handler(&self) {} }
"#,
    );
    let kinds: Vec<_> = fa
        .symbols
        .iter()
        .map(|s| (s.name.as_str(), s.node.entry_kind, s.node.is_entry_point))
        .collect();
    use EntryKind::*;
    let expected = [
        ("main", Some(Main)),
        ("main2", Some(Main)),
        ("main3", Some(Main)),
        ("index", Some(Route)),
        ("create", Some(Route)),
        ("a_put", Some(Route)),
        ("a_delete", Some(Route)),
        ("a_patch", Some(Route)),
        ("a_head", Some(Route)),
        ("a_options", Some(Route)),
        ("a_route", Some(Route)),
        ("greet", Some(Command)),
        ("t1", Some(Test)),
        ("t2", Some(Test)),
        ("t3", Some(Test)),
        ("not_entry", None),
        ("m", None),
        ("main", None),
        ("in_mod", Some(Test)),
        ("handler", Some(Route)),
    ];
    let expected: Vec<_> = expected.iter().map(|&(n, k)| (n, k, k.is_some())).collect();
    assert_eq!(kinds, expected);
}

#[test]
fn use_declarations_become_import_bindings() {
    let fa = analyze(
        "use crate::auth::{login, session::{Session as S, self}};\nuse super::db;\nuse std::io::Read as _;\nuse a::b::*;\nuse self::x::y as z;\nuse ::ext::thing;\nfn f() { use crate::inner::helper; }\nmod m { use crate::q::Q; }\n",
    );
    let bindings: Vec<_> = fa
        .imports
        .iter()
        .map(|b| (b.local_name.as_str(), b.path.join("::")))
        .collect();
    assert_eq!(
        bindings,
        [
            ("login", "crate::auth::login".to_string()),
            ("S", "crate::auth::session::Session".to_string()),
            ("session", "crate::auth::session".to_string()),
            ("db", "super::db".to_string()),
            ("z", "self::x::y".to_string()),
            ("thing", "ext::thing".to_string()),
            ("helper", "crate::inner::helper".to_string()),
            ("Q", "crate::q::Q".to_string()),
        ]
    );
}

#[test]
fn broken_source_yields_visible_definitions_without_panicking() {
    let fa = analyze("fn ok() {}\nfn broken( {\nstruct Later;\nimpl Later { fn m(&self) {} }\n");
    let ids: Vec<_> = fa.symbols.iter().map(|s| s.node.id.as_str()).collect();
    assert!(ids.contains(&"src/d.rs::ok"), "{ids:?}");
    assert!(ids.contains(&"src/d.rs::Later"), "{ids:?}");

    for garbage in [
        "impl",
        "impl for {",
        "fn",
        "trait T { fn",
        "use ;",
        "use a::{",
        "#[get]",
        "mod m {",
    ] {
        analyze(garbage);
    }
}

#[test]
fn definitions_fixture_snapshot() {
    let fa = RustAnalyzer.analyze_file("src/defs.rs", include_str!("fixtures/rust/defs.rs"));
    insta::assert_json_snapshot!((&fa.symbols, &fa.imports));
}

#[test]
fn impls_for_reference_and_dyn_types_use_the_underlying_type_name() {
    let fa = analyze(
        "struct Foo;\ntrait Tr {}\nimpl<'a> Tr for &'a Foo { fn m(&self) {} }\nimpl dyn Tr { fn d(&self) {} }\nimpl Tr for &mut Foo { fn k(&self) {} }\n",
    );
    let m = sym(&fa, "src/d.rs::Foo<Tr>.m");
    assert_eq!(m.owner.as_deref(), Some("Foo"));
    assert_eq!(m.node.parent_id.as_deref(), Some("src/d.rs::Foo"));
    assert_eq!(
        sym(&fa, "src/d.rs::Tr.d").node.parent_id.as_deref(),
        Some("src/d.rs::Tr")
    );
    assert_eq!(
        sym(&fa, "src/d.rs::Foo<Tr>.k").owner.as_deref(),
        Some("Foo")
    );
}

#[test]
fn impls_for_unnamed_types_get_whitespace_free_ids() {
    let fa = analyze(
        "trait Tr {}\nimpl Tr for [u8] { fn a(&self) {} }\nimpl Tr for (A, B) { fn b(&self) {} }\n",
    );
    sym(&fa, "src/d.rs::[u8]<Tr>.a");
    sym(&fa, "src/d.rs::(A,B)<Tr>.b");
}

#[test]
fn method_parent_prefers_the_type_in_the_same_module() {
    let fa = analyze(
        "mod a { pub struct S; }\nmod b {\n    pub struct S;\n    impl S { fn m(&self) {} }\n}\nstruct S;\nimpl S { fn top(&self) {} }\n",
    );
    assert_eq!(
        sym(&fa, "src/d.rs::b.S.m").node.parent_id.as_deref(),
        Some("src/d.rs::b.S")
    );
    assert_eq!(
        sym(&fa, "src/d.rs::S.top").node.parent_id.as_deref(),
        Some("src/d.rs::S")
    );
}

#[test]
fn methods_of_an_impl_inside_a_fn_keep_the_fn_as_parent_when_the_type_is_elsewhere() {
    let fa = analyze("fn outer() {\n    impl Ext { fn m(&self) {} }\n}\n");
    assert_eq!(
        sym(&fa, "src/d.rs::outer.Ext.m").node.parent_id.as_deref(),
        Some("src/d.rs::outer")
    );
}

#[test]
fn self_with_alias_in_use_lists_binds_the_module() {
    let fa = analyze("use a::b::{c::{self as d}};\nuse crate::{self as me};\n");
    let bindings: Vec<_> = fa
        .imports
        .iter()
        .map(|b| (b.local_name.as_str(), b.path.join("::")))
        .collect();
    assert_eq!(
        bindings,
        [("d", "a::b::c".to_string()), ("me", "crate".to_string())]
    );
}

#[test]
fn every_id_in_a_file_is_unique_even_when_colliding_on_one_line() {
    let fa = analyze("fn f() {} fn f() {} fn f() {}");
    let ids: Vec<_> = fa.symbols.iter().map(|s| s.node.id.as_str()).collect();
    let unique: std::collections::BTreeSet<_> = ids.iter().collect();
    assert_eq!(unique.len(), 3, "{ids:?}");
    assert_eq!(ids[1], "src/d.rs::f@L1");
}

#[test]
fn rust_declaration_facts_and_independent_blocks() {
    let fa = analyze(
        r#"
mod inner {
    #[derive(Debug)]
    pub struct Stack<T>(pub T);
    pub type Alias = Stack<u8>;
    #[cfg(unix)]
    impl<T> Stack<T> {
        pub(super) const MAX: usize = 2;
        pub(crate) async unsafe fn push(&mut self, x: T) {}
    }
    impl Stack<u8> { pub(in crate::inner) const fn len(&self) -> usize { 0 } }
}
unsafe extern "C" fn ffi() {}
fn outer() {
    let cb = move || work();
    on_event(|| registered());
    tokio::spawn(async move { notify().await; });
    v.map(|x| inline(x));
}
"#,
    );
    let node = |suffix: &str| &sym(&fa, &format!("src/d.rs::{suffix}")).node;
    let facts = |suffix: &str| node(suffix).rust.as_deref().unwrap();
    assert_eq!(node("inner.Alias").kind, NodeKind::TypeAlias);
    assert_eq!(facts("inner.Stack").derives, ["derive(Debug)"]);
    assert_eq!(facts("inner.Stack").fields, ["pub T"]);
    assert_eq!(
        facts("inner.Stack.MAX").row,
        Some(maintrail_core::RustRow::AssociatedConstant)
    );
    assert_eq!(
        facts("inner.Stack.MAX").visibility.as_deref(),
        Some("pub(super)")
    );
    let push = facts("inner.Stack.push");
    assert_eq!(push.receiver.as_deref(), Some("&mut self"));
    assert_eq!(push.cfg, ["cfg(unix)"]);
    assert_eq!(push.visibility.as_deref(), Some("pub(crate)"));
    assert!(push.is_unsafe);
    assert_eq!(node("inner.Stack.push").is_async, Some(true));
    assert_eq!(
        node("inner.Stack.push").owner_label.as_ref().unwrap().label,
        "inner::Stack"
    );
    assert!(facts("inner.Stack<u8>.len").is_const);
    assert_eq!(
        facts("inner.Stack<u8>.len").visibility.as_deref(),
        Some("pub(in crate::inner)")
    );
    assert_eq!(facts("ffi").abi.as_deref(), Some(r#"extern "C""#));
    for block in ["cb", "callback (on_event)", "task (tokio::spawn)"] {
        let n = node(&format!("outer.{block}"));
        assert_eq!(n.parent_id.as_deref(), Some("src/d.rs::outer"));
        assert_eq!(
            fa.call_sites
                .iter()
                .filter(|site| site.caller_id == n.id)
                .count(),
            1
        );
    }
    assert_eq!(
        fa.symbols
            .iter()
            .filter(|s| s.enclosing_fn.is_some())
            .count(),
        3
    );
}
