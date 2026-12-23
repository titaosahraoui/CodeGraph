//! File seam: `PythonAnalyzer::analyze_file` on Python snippets —
//! definitions, module nodes, call sites (order, contexts, await) and
//! entry points.

use FlowContext::{Callback, Conditional, Loop};
use maintrail_core::analyzers::{
    CalleeExpr, FileAnalysis, ImportBinding, LanguageAnalyzer, PythonAnalyzer, Receiver,
};
use maintrail_core::{EdgeKind, EntryKind, FlowContext, NodeKind};

fn analyze(src: &str) -> FileAnalysis {
    PythonAnalyzer.analyze_file("pkg/a.py", src)
}

/// Short form of a callee: `a`, `m.f`, `self.g`, `.h`.
fn show(callee: &CalleeExpr) -> String {
    match callee {
        CalleeExpr::Plain { name } => name.clone(),
        CalleeExpr::Path { segments } => segments.join("."),
        CalleeExpr::Method {
            receiver: Receiver::SelfValue,
            name,
        } => format!("self.{name}"),
        CalleeExpr::Method {
            receiver: Receiver::Other,
            name,
        } => format!(".{name}"),
        other => panic!("not a Python callee: {other:?}"),
    }
}

/// Node ids, without the file prefix, with their kinds.
fn nodes(fa: &FileAnalysis) -> Vec<(String, NodeKind)> {
    let prefix = format!("{}::", fa.file_path);
    fa.symbols
        .iter()
        .map(|s| {
            (
                s.node.id.strip_prefix(&prefix).unwrap().to_string(),
                s.node.kind,
            )
        })
        .collect()
}

fn owned(items: &[(&str, NodeKind)]) -> Vec<(String, NodeKind)> {
    items.iter().map(|&(s, k)| (s.to_string(), k)).collect()
}

/// `(callee, order)` of every call made by `caller`.
fn order(fa: &FileAnalysis, caller: &str) -> Vec<(String, usize)> {
    let id = format!("{}::{caller}", fa.file_path);
    fa.call_sites
        .iter()
        .filter(|c| c.caller_id == id)
        .map(|c| (show(&c.callee), c.order))
        .collect()
}

/// `(callee, contexts)` of every call made by `caller`.
fn contexts(fa: &FileAnalysis, caller: &str) -> Vec<(String, Vec<FlowContext>)> {
    let id = format!("{}::{caller}", fa.file_path);
    fa.call_sites
        .iter()
        .filter(|c| c.caller_id == id)
        .map(|c| (show(&c.callee), c.contexts.clone()))
        .collect()
}

fn calls(pairs: &[(&str, usize)]) -> Vec<(String, usize)> {
    pairs.iter().map(|&(s, n)| (s.to_string(), n)).collect()
}

fn ctx(pairs: &[(&str, &[FlowContext])]) -> Vec<(String, Vec<FlowContext>)> {
    pairs
        .iter()
        .map(|&(s, c)| (s.to_string(), c.to_vec()))
        .collect()
}

fn entry(fa: &FileAnalysis, id: &str) -> Option<EntryKind> {
    let id = format!("{}::{id}", fa.file_path);
    fa.symbols
        .iter()
        .find(|s| s.node.id == id)
        .unwrap_or_else(|| panic!("no node {id}: {:?}", nodes(fa)))
        .node
        .entry_kind
}

#[test]
fn definitions_cover_functions_classes_methods_and_nested_functions() {
    let fa = analyze(
        "def top():\n\
         \x20   def inner():\n\
         \x20       pass\n\
         \x20   inner()\n\
         \n\
         async def fetch():\n\
         \x20   pass\n\
         \n\
         class Service:\n\
         \x20   def run(self):\n\
         \x20       pass\n\
         \x20   @staticmethod\n\
         \x20   def make():\n\
         \x20       pass\n\
         \x20   @classmethod\n\
         \x20   async def build(cls):\n\
         \x20       pass\n",
    );
    assert_eq!(
        nodes(&fa),
        owned(&[
            ("top", NodeKind::Function),
            ("top.inner", NodeKind::Function),
            ("fetch", NodeKind::Function),
            ("Service", NodeKind::Class),
            ("Service.run", NodeKind::Method),
            ("Service.make", NodeKind::Method),
            ("Service.build", NodeKind::Method),
        ])
    );
}

#[test]
fn a_node_spans_its_definition_from_the_def_line() {
    let fa = analyze("@decorator\ndef f():\n    pass\n");
    assert_eq!(fa.symbols[0].node.line_range, (2, 3));
    let inner = analyze("def f():\n    def g():\n        pass\n    g()\n");
    let g = inner.symbols.iter().find(|s| s.node.label == "g").unwrap();
    assert_eq!(g.node.parent_id.as_deref(), Some("pkg/a.py::f"));
    assert_eq!(g.enclosing_fn.as_deref(), Some("pkg/a.py::f"));
}

#[test]
fn a_redefined_name_is_told_apart_by_its_line() {
    let fa = analyze("def f():\n    pass\n\ndef f():\n    pass\n");
    assert_eq!(
        nodes(&fa),
        owned(&[("f", NodeKind::Function), ("f@L4", NodeKind::Function)])
    );
}

#[test]
fn lambdas_fold_into_their_function() {
    let fa =
        analyze("def f(xs):\n    g = lambda x: h(x)\n    return sorted(xs, key=lambda y: k(y))\n");
    assert_eq!(nodes(&fa), owned(&[("f", NodeKind::Function)]));
    assert_eq!(
        contexts(&fa, "f"),
        ctx(&[("h", &[Callback]), ("k", &[Callback]), ("sorted", &[]),])
    );
}

#[test]
fn top_level_calls_belong_to_the_module_node() {
    let fa = analyze("setup()\ndef f():\n    pass\nrun()\n");
    assert_eq!(
        nodes(&fa),
        owned(&[("f", NodeKind::Function), ("<module>", NodeKind::Module)])
    );
    assert_eq!(order(&fa, "<module>"), calls(&[("setup", 1), ("run", 2)]));
    assert_eq!(entry(&fa, "<module>"), None);
}

#[test]
fn a_file_without_top_level_calls_has_no_module_node() {
    let fa = analyze("def f():\n    pass\nX = 1\n");
    assert_eq!(nodes(&fa), owned(&[("f", NodeKind::Function)]));
}

#[test]
fn a_main_block_marks_the_module_as_a_main_entry_with_its_calls_last() {
    let fa = analyze(
        "import sys\n\
         if __name__ == '__main__':\n\
         \x20   main(sys.argv)\n\
         \x20   cleanup()\n\
         setup()\n\
         def main(argv):\n\
         \x20   pass\n",
    );
    assert_eq!(entry(&fa, "<module>"), Some(EntryKind::Main));
    assert_eq!(
        contexts(&fa, "<module>"),
        ctx(&[("setup", &[]), ("main", &[]), ("cleanup", &[])])
    );
    assert_eq!(
        order(&fa, "<module>"),
        calls(&[("setup", 1), ("main", 2), ("cleanup", 3)])
    );
}

#[test]
fn a_main_block_without_calls_still_marks_the_module() {
    let fa = analyze("if \"__main__\" == __name__:\n    pass\n");
    assert_eq!(entry(&fa, "<module>"), Some(EntryKind::Main));
}

#[test]
fn route_decorators_mark_route_entries() {
    let fa = analyze(
        "@app.get('/users')\n\
         async def list_users():\n\
         \x20   pass\n\
         @router.post('/users', status_code=201)\n\
         def create():\n\
         \x20   pass\n\
         @bp.route('/x', methods=['GET'])\n\
         def flask_view():\n\
         \x20   pass\n\
         @app.route('/y')\n\
         def other_view():\n\
         \x20   pass\n\
         @cache.get('k')\n\
         def cached():\n\
         \x20   pass\n\
         @functools.lru_cache(maxsize=3)\n\
         def plain():\n\
         \x20   pass\n",
    );
    assert_eq!(entry(&fa, "list_users"), Some(EntryKind::Route));
    assert_eq!(entry(&fa, "create"), Some(EntryKind::Route));
    assert_eq!(entry(&fa, "flask_view"), Some(EntryKind::Route));
    assert_eq!(entry(&fa, "other_view"), Some(EntryKind::Route));
    assert_eq!(entry(&fa, "cached"), None);
    assert_eq!(entry(&fa, "plain"), None);
}

#[test]
fn decorators_are_not_calls() {
    let fa = analyze("@app.get('/x')\ndef f():\n    g()\n");
    assert!(fa.call_sites.iter().all(|c| show(&c.callee) == "g"));
    assert_eq!(fa.call_sites.len(), 1);
}

#[test]
fn tests_are_test_entries() {
    let fa = analyze(
        "def test_login():\n\
         \x20   pass\n\
         def helper():\n\
         \x20   def test_inner():\n\
         \x20       pass\n\
         class TestUsers:\n\
         \x20   def test_create(self):\n\
         \x20       pass\n\
         \x20   def helper(self):\n\
         \x20       pass\n\
         class Users:\n\
         \x20   def test_like_name(self):\n\
         \x20       pass\n",
    );
    assert_eq!(entry(&fa, "test_login"), Some(EntryKind::Test));
    assert_eq!(entry(&fa, "helper"), None);
    assert_eq!(entry(&fa, "helper.test_inner"), None);
    assert_eq!(entry(&fa, "TestUsers.test_create"), Some(EntryKind::Test));
    assert_eq!(entry(&fa, "TestUsers.helper"), None);
    assert_eq!(entry(&fa, "Users.test_like_name"), None);
}

#[test]
fn calls_run_in_evaluation_order() {
    let fa = analyze("def f():\n    a(b(), c(d()))\n    e().g(h())\n");
    assert_eq!(
        order(&fa, "f"),
        calls(&[
            ("b", 1),
            ("d", 2),
            ("c", 3),
            ("a", 4),
            ("e", 5),
            ("h", 6),
            (".g", 7)
        ])
    );
}

#[test]
fn callees_are_classified_by_shape() {
    let fa = analyze(
        "def f(self):\n\
         \x20   plain()\n\
         \x20   self.own()\n\
         \x20   cls.klass()\n\
         \x20   mod.func()\n\
         \x20   pkg.mod.func()\n\
         \x20   self.repo.save()\n\
         \x20   make().use()\n\
         \x20   handlers[0]()\n",
    );
    let shown: Vec<String> = fa.call_sites.iter().map(|c| show(&c.callee)).collect();
    assert_eq!(
        shown,
        vec![
            "plain",
            "self.own",
            "self.klass",
            "mod.func",
            "pkg.mod.func",
            ".save",
            "make",
            ".use"
        ]
    );
}

#[test]
fn capitalized_calls_are_instantiations() {
    let fa = analyze("def f():\n    Foo()\n    mod.Bar()\n    foo()\n");
    let kinds: Vec<EdgeKind> = fa.call_sites.iter().map(|c| c.edge_kind).collect();
    assert_eq!(
        kinds,
        vec![EdgeKind::Instantiate, EdgeKind::Instantiate, EdgeKind::Call]
    );
}

#[test]
fn conditionals_cover_if_elif_else_ternary_match_and_boolean_operators() {
    let fa = analyze(
        "def f(x):\n\
         \x20   if test():\n\
         \x20       a()\n\
         \x20   elif other():\n\
         \x20       b()\n\
         \x20   else:\n\
         \x20       c()\n\
         \x20   d() if t() else e()\n\
         \x20   x and f1() or f2()\n\
         \x20   match subject():\n\
         \x20       case 1:\n\
         \x20           g()\n\
         \x20       case _:\n\
         \x20           h()\n",
    );
    assert_eq!(
        contexts(&fa, "f"),
        ctx(&[
            ("test", &[]),
            ("a", &[Conditional]),
            ("other", &[Conditional]),
            ("b", &[Conditional]),
            ("c", &[Conditional]),
            ("t", &[]),
            ("d", &[Conditional]),
            ("e", &[Conditional]),
            ("f1", &[Conditional]),
            ("f2", &[Conditional]),
            ("subject", &[]),
            ("g", &[Conditional]),
            ("h", &[Conditional]),
        ])
    );
}

#[test]
fn try_bodies_are_sequential_and_handlers_conditional() {
    let fa = analyze(
        "def f():\n\
         \x20   try:\n\
         \x20       a()\n\
         \x20   except ValueError:\n\
         \x20       b()\n\
         \x20   else:\n\
         \x20       c()\n\
         \x20   finally:\n\
         \x20       d()\n",
    );
    assert_eq!(
        contexts(&fa, "f"),
        ctx(&[
            ("a", &[]),
            ("b", &[Conditional]),
            ("c", &[]),
            ("d", &[Conditional]),
        ])
    );
}

#[test]
fn loops_and_comprehensions_are_loop_context() {
    let fa = analyze(
        "def f():\n\
         \x20   for i in items():\n\
         \x20       a(i)\n\
         \x20   while more():\n\
         \x20       b()\n\
         \x20   xs = [c(i) for i in src() if keep(i)]\n\
         \x20   total(x for x in ys())\n\
         \x20   with ctx() as m:\n\
         \x20       d()\n",
    );
    assert_eq!(
        contexts(&fa, "f"),
        ctx(&[
            ("items", &[]),
            ("a", &[Loop]),
            ("more", &[Loop]),
            ("b", &[Loop]),
            ("src", &[]),
            ("keep", &[Loop]),
            ("c", &[Loop]),
            ("ys", &[]),
            ("total", &[]),
            ("ctx", &[]),
            ("d", &[]),
        ])
    );
}

#[test]
fn contexts_nest_outermost_first() {
    let fa = analyze("def f():\n    for i in x:\n        if i:\n            a()\n");
    assert_eq!(contexts(&fa, "f"), ctx(&[("a", &[Loop, Conditional])]));
}

#[test]
fn await_is_flagged_and_async_blocks_behave_like_sync_ones() {
    let fa = analyze(
        "async def f():\n\
         \x20   await a()\n\
         \x20   b()\n\
         \x20   x = (await c()).d()\n\
         \x20   async with lock() as l:\n\
         \x20       e()\n\
         \x20   async for i in stream():\n\
         \x20       await g(i)\n",
    );
    let awaited: Vec<(String, bool)> = fa
        .call_sites
        .iter()
        .map(|c| (show(&c.callee), c.is_awaited))
        .collect();
    assert_eq!(
        awaited,
        vec![
            ("a".to_string(), true),
            ("b".to_string(), false),
            ("c".to_string(), true),
            (".d".to_string(), false),
            ("lock".to_string(), false),
            ("e".to_string(), false),
            ("stream".to_string(), false),
            ("g".to_string(), true),
        ]
    );
    let by_name: std::collections::HashMap<_, _> = contexts(&fa, "f").into_iter().collect();
    assert_eq!(by_name["g"], vec![Loop]);
    assert_eq!(by_name["e"], Vec::<FlowContext>::new());
}

#[test]
fn nested_functions_keep_their_own_calls() {
    let fa = analyze("def f():\n    def g():\n        h()\n    g()\n");
    assert_eq!(order(&fa, "f"), calls(&[("g", 1)]));
    assert_eq!(order(&fa, "f.g"), calls(&[("h", 1)]));
}

#[test]
fn imports_bind_local_names() {
    let fa = analyze(
        "import os.path\n\
         import json as j\n\
         from . import sibling\n\
         from ..pkg import thing as other, more\n\
         from m import *\n",
    );
    let b = |local: &str, module: &str, imported: &str| ImportBinding {
        local_name: local.to_string(),
        path: vec![module.to_string(), imported.to_string()],
        is_type_only: false,
    };
    assert_eq!(
        fa.imports,
        vec![
            b("os", "os", "*"),
            b("os.path", "os.path", "*"),
            b("j", "json", "*"),
            b("sibling", ".", "sibling"),
            b("other", "..pkg", "thing"),
            b("more", "..pkg", "more"),
            b("*", "m", "*"),
        ]
    );
}

#[test]
fn broken_source_never_panics() {
    for src in [
        "def (",
        "class :\n  def",
        "if __name__ ==",
        "@\n",
        "\u{0}",
        "",
    ] {
        analyze(src);
    }
}
