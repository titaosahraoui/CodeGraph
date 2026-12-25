//! File seam: call sites found by `RustAnalyzer::analyze_file` — callee
//! shapes, evaluation order, control-flow contexts, await.

use FlowContext::{Callback, Conditional, Loop};
use maintrail_core::analyzers::{
    CallSite, CalleeExpr, FileAnalysis, LanguageAnalyzer, Receiver, RustAnalyzer, SourcePos,
};
use maintrail_core::{EdgeKind, FlowContext};

fn analyze(src: &str) -> FileAnalysis {
    RustAnalyzer.analyze_file("src/c.rs", src)
}

/// Short, readable form of a callee: `a`, `Foo::new`, `.foo`, `self.g`, `Foo{}`.
fn show(callee: &CalleeExpr) -> String {
    match callee {
        CalleeExpr::Plain { name } => name.clone(),
        CalleeExpr::Path { segments } => segments.join("::"),
        CalleeExpr::Method {
            receiver: Receiver::SelfValue,
            name,
        } => format!("self.{name}"),
        CalleeExpr::Method {
            receiver: Receiver::Other,
            name,
        } => format!(".{name}"),
        CalleeExpr::Method {
            receiver: Receiver::SelfField { field },
            name,
        } => format!("self.{field}.{name}"),
        CalleeExpr::Method {
            receiver: Receiver::Typed { path, .. },
            name,
        } => format!("({}).{name}", path.join("::")),
        CalleeExpr::StructLiteral { type_name } => format!("{type_name}{{}}"),
        CalleeExpr::Macro { segments } => format!("{}!", segments.join("::")),
        CalleeExpr::Command { name } => format!("cmd:{name}"),
        CalleeExpr::Node { id } => format!("node:{id}"),
        CalleeExpr::ModuleExport {
            specifier,
            export_name,
        } => format!("export:{specifier}#{export_name}"),
    }
}

/// The call sites of `caller` (a name in `src/c.rs`), in order.
fn sites<'a>(fa: &'a FileAnalysis, caller: &str) -> Vec<&'a CallSite> {
    let id = format!("src/c.rs::{caller}");
    fa.call_sites.iter().filter(|c| c.caller_id == id).collect()
}

/// `(callee, order)` for every call made by `caller`.
fn order(fa: &FileAnalysis, caller: &str) -> Vec<(String, usize)> {
    sites(fa, caller)
        .iter()
        .map(|c| (show(&c.callee), c.order))
        .collect()
}

/// `(callee, contexts)` for every call made by `caller`.
fn contexts(fa: &FileAnalysis, caller: &str) -> Vec<(String, Vec<FlowContext>)> {
    sites(fa, caller)
        .iter()
        .map(|c| (show(&c.callee), c.contexts.clone()))
        .collect()
}

fn owned(pairs: &[(&str, usize)]) -> Vec<(String, usize)> {
    pairs.iter().map(|&(s, n)| (s.to_string(), n)).collect()
}

#[test]
fn method_chains_are_numbered_left_to_right() {
    let fa = analyze("fn f(x: X) { x.foo().bar(); }");
    assert_eq!(order(&fa, "f"), owned(&[("(X).foo", 1), (".bar", 2)]));
}

#[test]
fn receivers_and_arguments_run_before_the_call() {
    let fa = analyze("fn f() { a().m(b(), c()); }");
    assert_eq!(
        order(&fa, "f"),
        owned(&[("a", 1), ("b", 2), ("c", 3), (".m", 4)])
    );
}

#[test]
fn self_method_calls_are_marked_as_self_receiver() {
    let fa = analyze("struct S;\nimpl S { fn f(&self) { self.g(); other.h(); } }");
    let id = "src/c.rs::S.f";
    let shown: Vec<_> = fa
        .call_sites
        .iter()
        .filter(|c| c.caller_id == id)
        .map(|c| show(&c.callee))
        .collect();
    assert_eq!(shown, ["self.g", ".h"]);
}

#[test]
fn path_calls_keep_their_segments_without_generics() {
    let fa = analyze(
        "fn f() { crate::db::save(); Self::make(); Vec::<u8>::with_capacity(1); g::<T>(); }",
    );
    assert_eq!(
        order(&fa, "f"),
        owned(&[
            ("crate::db::save", 1),
            ("Self::make", 2),
            ("Vec::with_capacity", 3),
            ("g", 4)
        ])
    );
}

#[test]
fn struct_literals_are_instantiations_and_new_is_a_call() {
    let fa = analyze("fn f() { Foo::new(); Foo { a: g() }; m::Bar { }; Foo::build(); }");
    let kinds: Vec<_> = sites(&fa, "f")
        .iter()
        .map(|c| (show(&c.callee), c.edge_kind))
        .collect();
    assert_eq!(
        kinds,
        [
            ("Foo::new".to_string(), EdgeKind::Call),
            ("g".to_string(), EdgeKind::Call),
            ("Foo{}".to_string(), EdgeKind::Instantiate),
            ("m::Bar".to_string(), EdgeKind::Instantiate),
            ("Foo::build".to_string(), EdgeKind::Call),
        ]
    );
}

#[test]
fn positions_point_at_the_identifier_naming_the_callee() {
    // 0         1         2         3         4
    // 012345678901234567890123456789012345678901234
    // fn f(x: X) { x.go(); a::b::run(); T { }; }
    let fa = analyze("fn f(x: X) { x.go(); a::b::run(); T { }; }");
    let positions: Vec<_> = sites(&fa, "f").iter().map(|c| c.position).collect();
    let at = |column| SourcePos { line: 0, column };
    assert_eq!(positions, [at(15), at(27), at(34)]);
}

#[test]
fn non_ascii_text_before_a_method_call_counts_utf16_columns() {
    let src = "fn f() {\n    let s = \"é😀\"; s.len();\n}";
    let fa = analyze(src);
    let line = src.lines().nth(1).unwrap();
    let byte_col = line.find("len").unwrap();
    // "é" is 2 bytes but 1 UTF-16 unit; "😀" is 4 bytes but 2 units.
    assert_eq!(
        sites(&fa, "f")[0].position,
        SourcePos {
            line: 1,
            column: (byte_col - 1 - 2) as u32
        }
    );
}

fn ctx(pairs: &[(&str, &[FlowContext])]) -> Vec<(String, Vec<FlowContext>)> {
    pairs
        .iter()
        .map(|(s, c)| (s.to_string(), c.to_vec()))
        .collect()
}

#[test]
fn if_branches_are_conditional_but_the_condition_is_not() {
    let fa = analyze("fn f() { if check() { yes() } else { no() } after(); }");
    assert_eq!(
        contexts(&fa, "f"),
        ctx(&[
            ("check", &[]),
            ("yes", &[Conditional]),
            ("no", &[Conditional]),
            ("after", &[])
        ])
    );
}

#[test]
fn if_let_scrutinee_is_sequential_and_body_conditional() {
    let fa = analyze("fn f() { if let Some(x) = get() { use_it(x); } }");
    assert_eq!(
        contexts(&fa, "f"),
        ctx(&[("get", &[]), ("use_it", &[Conditional])])
    );
}

#[test]
fn match_arms_are_conditional_but_the_scrutinee_is_not() {
    let fa = analyze("fn f() { match v() { A => x(), B if guard() => y(), _ => {} } }");
    assert_eq!(
        contexts(&fa, "f"),
        ctx(&[
            ("v", &[]),
            ("x", &[Conditional]),
            ("guard", &[Conditional]),
            ("y", &[Conditional])
        ])
    );
}

#[test]
fn right_side_of_short_circuit_operators_is_conditional() {
    let fa = analyze("fn f() { ok() && z(); a() || b(); c() + d(); }");
    assert_eq!(
        contexts(&fa, "f"),
        ctx(&[
            ("ok", &[]),
            ("z", &[Conditional]),
            ("a", &[]),
            ("b", &[Conditional]),
            ("c", &[]),
            ("d", &[]),
        ])
    );
}

#[test]
fn question_mark_is_not_a_context() {
    let fa = analyze("fn f() -> R { a()?; b()?.c()?; Ok(()) }");
    assert!(sites(&fa, "f").iter().all(|c| c.contexts.is_empty()));
    assert_eq!(
        order(&fa, "f"),
        owned(&[("a", 1), ("b", 2), (".c", 3), ("Ok", 4)])
    );
}

#[test]
fn loop_bodies_are_loop_but_a_for_iterable_is_not() {
    let fa = analyze(
        "fn f() { for i in items() { a(i); } while more() { b(); } loop { c(); } while let Some(x) = next() { d(x); } }",
    );
    assert_eq!(
        contexts(&fa, "f"),
        ctx(&[
            ("items", &[]),
            ("a", &[Loop]),
            ("more", &[Loop]),
            ("b", &[Loop]),
            ("c", &[Loop]),
            ("next", &[Loop]),
            ("d", &[Loop]),
        ])
    );
}

#[test]
fn closures_passed_to_iterator_methods_are_loop_other_closures_callback() {
    let fa = analyze(
        "fn f(v: V) { v.iter().map(|x| h(x)).filter(|y| keep(y)).for_each(|z| put(z)); spawn(move || k()); let cb = || later(); }",
    );
    assert_eq!(
        contexts(&fa, "f"),
        ctx(&[
            ("(V).iter", &[]),
            ("h", &[Loop]),
            (".map", &[]),
            ("keep", &[Loop]),
            (".filter", &[]),
            ("put", &[Loop]),
            (".for_each", &[]),
            ("k", &[Callback]),
            ("spawn", &[]),
        ])
    );
}

#[test]
fn async_blocks_are_callback() {
    let fa = analyze("fn f() { let fut = async { work().await; }; run(fut); }");
    assert_eq!(
        contexts(&fa, "f"),
        ctx(&[("work", &[Callback]), ("run", &[])])
    );
}

#[test]
fn nested_contexts_are_kept_outermost_first() {
    let fa = analyze("async fn f() { for i in items() { if p(i) { q().await; } } }");
    assert_eq!(
        contexts(&fa, "f"),
        ctx(&[("items", &[]), ("p", &[Loop]), ("q", &[Loop, Conditional])])
    );
}

#[test]
fn awaited_calls_are_flagged_including_through_question_mark() {
    let fa = analyze(
        "async fn f() -> R { a().await; b().await?; c()?.await; x.m().await; d(); let fut = e(); fut.await; Ok(()) }",
    );
    let awaited: Vec<_> = sites(&fa, "f")
        .iter()
        .map(|c| (show(&c.callee), c.is_awaited))
        .collect();
    let expected: Vec<(String, bool)> = [
        ("a", true),
        ("b", true),
        ("c", true),
        (".m", true),
        ("d", false),
        ("e", false),
        ("Ok", false),
    ]
    .iter()
    .map(|&(s, b)| (s.to_string(), b))
    .collect();
    assert_eq!(awaited, expected);
}

#[test]
fn let_else_block_is_conditional() {
    let fa = analyze("fn f() { let Some(v) = g() else { fail(); return; }; after(v); }");
    assert_eq!(
        contexts(&fa, "f"),
        ctx(&[("g", &[]), ("fail", &[Conditional]), ("after", &[])])
    );
}

#[test]
fn else_if_chains_are_one_level_of_conditional() {
    let fa =
        analyze("fn f() { if a() { x() } else if b() { y() } else if c() { z() } else { w() } }");
    assert_eq!(
        contexts(&fa, "f"),
        ctx(&[
            ("a", &[]),
            ("x", &[Conditional]),
            ("b", &[Conditional]),
            ("y", &[Conditional]),
            ("c", &[Conditional]),
            ("z", &[Conditional]),
            ("w", &[Conditional]),
        ])
    );
}

#[test]
fn turbofish_iterator_methods_still_make_their_closures_loop() {
    let fa = analyze("fn f(v: V) { v.iter().map::<u8, _>(|x| g(x)); }");
    assert_eq!(
        contexts(&fa, "f"),
        ctx(&[("(V).iter", &[]), ("g", &[Loop]), (".map", &[])])
    );
}

#[test]
fn parenthesised_awaited_calls_are_flagged() {
    let fa = analyze("async fn f() { (q()).await; ((r())).await?; }");
    assert!(sites(&fa, "f").iter().all(|c| c.is_awaited));
}
