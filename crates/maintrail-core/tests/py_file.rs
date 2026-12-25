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
fn assigned_lambdas_own_calls_and_inline_lambdas_fold_into_their_function() {
    let fa =
        analyze("def f(xs):\n    g = lambda x: h(x)\n    return sorted(xs, key=lambda y: k(y))\n");
    assert_eq!(
        nodes(&fa),
        owned(&[("f", NodeKind::Function), ("f.g", NodeKind::Function)])
    );
    assert_eq!(order(&fa, "f.g"), calls(&[("h", 1)]));
    assert_eq!(
        contexts(&fa, "f"),
        ctx(&[("k", &[Callback]), ("sorted", &[]),])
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
    assert_eq!(
        nodes(&fa),
        owned(&[("f", NodeKind::Function), ("X", NodeKind::Value)])
    );
}

#[test]
fn main_block_has_its_own_entry_and_order() {
    let fa = analyze(
        "import sys\n\
         if __name__ == '__main__':\n\
         \x20   main(sys.argv)\n\
         \x20   cleanup()\n\
         setup()\n\
         def main(argv):\n\
         \x20   pass\n",
    );
    assert_eq!(order(&fa, "<module>"), calls(&[("setup", 1)]));
    assert_eq!(entry(&fa, "<main>"), Some(EntryKind::Main));
    assert_eq!(
        contexts(&fa, "<main>"),
        ctx(&[("main", &[]), ("cleanup", &[])])
    );
    assert_eq!(order(&fa, "<main>"), calls(&[("main", 1), ("cleanup", 2)]));
}

#[test]
fn a_main_block_without_calls_still_marks_the_module() {
    let fa = analyze("if \"__main__\" == __name__:\n    pass\n");
    assert_eq!(entry(&fa, "<main>"), Some(EntryKind::Main));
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

fn symbol<'a>(fa: &'a FileAnalysis, path: &str) -> &'a maintrail_core::CodeNode {
    &fa.symbols
        .iter()
        .find(|s| s.node.id == format!("{}::{path}", fa.file_path))
        .unwrap_or_else(|| panic!("missing {path}: {:?}", nodes(fa)))
        .node
}

fn labels(fa: &FileAnalysis) -> Vec<String> {
    fa.symbols
        .iter()
        .map(|s| {
            let n = &s.node;
            let name = n.display_label.as_ref().unwrap_or(&n.label);
            n.owner_label
                .as_ref()
                .map_or_else(|| name.clone(), |owner| format!("{}.{name}", owner.label))
        })
        .collect()
}

#[test]
fn class_specializations_rows_and_explicit_aliases() {
    use maintrail_core::PythonClass::*;
    let fa = analyze(
        r#"@dataclasses.dataclass(frozen=True)
class Row:
    email: str
    limit = 5
class Mode(enum.Enum):
    FAST = 1
    SLOW = auto()
class Repo(abc.ABC): pass
class Reader(typing.Protocol[T]): pass
class Record(TypedDict): pass
class Schema(pydantic.BaseModel): pass
type Vector[T] = list[T]
Key: typing.TypeAlias = str
"#,
    );
    for (name, expected) in [
        ("Row", Dataclass),
        ("Mode", Enum),
        ("Repo", Abc),
        ("Reader", Protocol),
        ("Record", TypedDict),
        ("Schema", Pydantic),
    ] {
        let node = symbol(&fa, name);
        assert_eq!(node.kind, NodeKind::Class);
        assert_eq!(node.python.as_ref().unwrap().specialization, Some(expected));
    }
    let rows = &symbol(&fa, "Row").python.as_ref().unwrap().rows;
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.id.is_none()));
    let members = &symbol(&fa, "Mode").python.as_ref().unwrap().rows;
    assert_eq!(members[0].id.as_deref(), Some("pkg/a.py::Mode.FAST"));
    assert_eq!(members[1].id.as_deref(), Some("pkg/a.py::Mode.SLOW"));
    assert_eq!(symbol(&fa, "Vector").kind, NodeKind::TypeAlias);
    assert_eq!(symbol(&fa, "Key").kind, NodeKind::TypeAlias);
    assert_eq!(fa.symbols.len(), 8);
}

#[test]
fn decorators_visibility_binding_and_generator_scope() {
    use maintrail_core::MethodBinding::*;
    let fa = analyze(
        r#"__all__ = ["_Public"]
@final
class _Public:
    @staticmethod
    @unknown("raw")
    async def stream():
        yield 1
    @property
    def x(self): pass
    @x.deleter
    def x(self): pass
def hidden():
    def gen():
        yield 1
@overload
def load(x: str): ...
def load(x): pass
"#,
    );
    let public = symbol(&fa, "_Public");
    assert_eq!(public.is_exported, Some(true));
    let facts = public.python.as_ref().unwrap();
    assert!(facts.non_public && facts.is_final);
    let stream = symbol(&fa, "_Public.stream");
    assert_eq!(stream.is_async, Some(true));
    let facts = stream.python.as_ref().unwrap();
    assert_eq!(facts.binding, Some(Static));
    assert_eq!(facts.decorators, ["@staticmethod", r#"@unknown("raw")"#]);
    assert!(facts.is_generator);
    assert_eq!(symbol(&fa, "hidden").is_exported, Some(false));
    assert!(!symbol(&fa, "hidden").python.as_ref().unwrap().is_generator);
    assert!(
        symbol(&fa, "hidden.gen")
            .python
            .as_ref()
            .unwrap()
            .is_generator
    );
    assert_eq!(
        symbol(&fa, "_Public.x (delete)")
            .python
            .as_ref()
            .unwrap()
            .accessor,
        Some(maintrail_core::Accessor::Delete)
    );
    assert!(symbol(&fa, "load").python.as_ref().unwrap().is_overload);
    assert_eq!(fa.symbols.last().unwrap().node.overload_count, Some(1));
}

#[test]
fn startup_ignores_library_assignments_registrations_and_definitions() {
    let fa = analyze(
        "\"\"\"doc\"\"\"\nimport logging\nlogger = logging.getLogger(__name__)\nMAX = 5\napp.include_router(router)\ndef main(): pass\n",
    );
    assert_eq!(labels(&fa), ["logger", "MAX", "main"]);
    for src in [
        "if debug: pass",
        "for x in xs: pass",
        "logging.basicConfig()",
        "def make(): pass\nX = make()",
    ] {
        assert_eq!(
            symbol(&analyze(src), "<module>").display_label.as_deref(),
            Some("module init")
        );
    }
}

#[test]
fn f1_python_symbols_and_labels() {
    let fa = analyze(
        r#"# users.py
from dataclasses import dataclass

@dataclass
class Row:
    email: str

class User:
    def __init__(self, email: str):
        self._email = email

    @property
    def email(self) -> str:
        return normalize(self._email)

    @email.setter
    def email(self, value: str) -> None:
        self._email = normalize(value)

    @classmethod
    def from_row(cls, row: Row) -> "User":
        return cls(row.email)

    def rename(self, value: str) -> None:
        self.email = value

def normalize(value: str) -> str:
    return value.strip().lower()
"#,
    );
    assert_eq!(
        labels(&fa),
        [
            "Row",
            "User",
            "User.__init__",
            "User.email",
            "User.email (get)",
            "User.email (set)",
            "User.from_row",
            "User.rename",
            "normalize"
        ]
    );
    let property = symbol(&fa, "User.email");
    assert_eq!(property.kind, NodeKind::Value);
    assert!(property.python.as_ref().unwrap().is_property);
    for path in ["User.email (get)", "User.email (set)"] {
        let method = symbol(&fa, path);
        assert_eq!(method.parent_id.as_ref(), Some(&property.id));
        assert_eq!(method.kind, NodeKind::Method);
        assert_eq!(order(&fa, path), calls(&[("normalize", 1)]));
    }
    assert_eq!(
        symbol(&fa, "User.from_row")
            .python
            .as_ref()
            .unwrap()
            .binding,
        Some(maintrail_core::MethodBinding::Class)
    );
}

#[test]
fn f2_python_symbols_and_labels() {
    let fa = analyze(
        r#"from abc import ABC, abstractmethod

class Repository(ABC):
    @abstractmethod
    def save(self, id: int) -> None: ...

    def save_all(self, ids: list[int]) -> None:
        for id in ids:
            self.save(id)

class Database(Repository):
    def save(self, id: int) -> None:
        write_row(id)

class CachedRepo(Repository):
    def __init__(self, inner: Repository) -> None:
        self.inner: Repository = inner

    def save(self, id: int) -> None:
        self.inner.save(id)

def write_row(id: int) -> None: ...

def store(repo: Repository) -> None:
    repo.save(1)

def store_local() -> None:
    db = Database()
    db.save(2)
"#,
    );
    assert_eq!(
        labels(&fa),
        [
            "Repository",
            "Repository.save",
            "Repository.save_all",
            "Database",
            "Database.save",
            "CachedRepo",
            "CachedRepo.__init__",
            "CachedRepo.save",
            "write_row",
            "store",
            "store_local"
        ]
    );
    assert!(
        symbol(&fa, "Repository.save")
            .python
            .as_ref()
            .unwrap()
            .is_abstract
    );
}

#[test]
fn f3_python_symbols_and_labels() {
    let fa = analyze(
        r#"import asyncio
from functools import wraps

def log_calls(func):
    @wraps(func)
    def wrapper(*args, **kwargs):
        return func(*args, **kwargs)
    return wrapper

def audit() -> None: ...

@log_calls
def save() -> None:
    audit()

class Button:
    def __init__(self) -> None:
        self.on_click = save

HANDLERS = {"save": save}

async def notify(id: int) -> None: ...

async def run(ids: list[int]) -> None:
    alias = save
    await notify(0)
    for id in ids:
        asyncio.create_task(notify(id))
"#,
    );
    assert_eq!(
        labels(&fa),
        [
            "log_calls",
            "log_calls.wrapper",
            "audit",
            "save",
            "Button",
            "Button.__init__",
            "HANDLERS",
            "notify",
            "run"
        ]
    );
}

#[test]
fn f5_python_symbols_and_labels() {
    let fa = analyze(
        r#"# worker.py; pool.py defines make_pool
import logging
from .pool import make_pool

logger = logging.getLogger(__name__)
MAX = 5
logging.basicConfig()
POOL = make_pool(MAX)

def main() -> None:
    logger.info("ready")

if __name__ == "__main__":
    main()

print("loaded")
"#,
    );
    assert_eq!(
        labels(&fa),
        ["logger", "MAX", "POOL", "main", "main block", "module init"]
    );
    assert_eq!(order(&fa, "<main>"), calls(&[("main", 1)]));
    assert_eq!(
        order(&fa, "<module>"),
        calls(&[
            ("logging.getLogger", 1),
            ("logging.basicConfig", 2),
            ("make_pool", 3),
            ("print", 4)
        ])
    );
}

#[test]
fn f9_python_symbols_and_labels() {
    let base = analyze(
        r#"# base.py
class Base:
    def save(self) -> None: ...
"#,
    );
    assert_eq!(labels(&base), ["Base", "Base.save"]);
    let fa = analyze(
        r#"
from .base import Base

class Child(Base):
    def save(self) -> None:
        super().save()

def go(child: Child) -> None:
    child.save()
"#,
    );
    assert_eq!(labels(&fa), ["Child", "Child.save", "go"]);
}

#[test]
fn definition_time_calls_and_assigned_lambda_bodies_do_not_mix() {
    let fa = analyze(
        "def make(): pass\nclass A:\n    x = make()\n    def f(self, y=make()): pass\nfactory = (lambda: make())\n",
    );
    assert_eq!(order(&fa, "<module>"), calls(&[("make", 1), ("make", 2)]));
    assert_eq!(order(&fa, "factory"), calls(&[("make", 1)]));
}
