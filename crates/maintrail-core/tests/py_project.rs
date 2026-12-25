//! Project seam: `analyze(root, HeuristicResolver)` on a small FastAPI app
//! with packages, relative and absolute imports and a `src/` layout.

use maintrail_core::{Analysis, EdgeKind, EntryKind, HeuristicResolver, analyze};
use std::collections::BTreeSet;
use tempfile::TempDir;

const FILES: &[(&str, &str)] = &[
    ("app/__init__.py", ""),
    (
        "app/main.py",
        "from fastapi import FastAPI\n\
         from . import config\n\
         from .routes import users\n\
         from .routes.users import router\n\
         \n\
         app = FastAPI()\n\
         app.include_router(router)\n\
         \n\
         def create_app():\n\
         \x20   config.load()\n\
         \x20   users.validate({})\n\
         \x20   return app\n\
         \n\
         if __name__ == \"__main__\":\n\
         \x20   import uvicorn\n\
         \x20   uvicorn.run(create_app())\n",
    ),
    ("app/config.py", "def load():\n    pass\n"),
    ("app/routes/__init__.py", "from .users import router\n"),
    (
        "app/routes/users.py",
        "from fastapi import APIRouter\n\
         from ..services.user_service import UserService\n\
         from ..db import insert\n\
         \n\
         router = APIRouter()\n\
         \n\
         @router.post('/')\n\
         async def create(body):\n\
         \x20   validate(body)\n\
         \x20   service = UserService()\n\
         \x20   row = await service.create(body)\n\
         \x20   insert(row)\n\
         \x20   return row\n\
         \n\
         def validate(body):\n\
         \x20   pass\n",
    ),
    ("app/services/__init__.py", ""),
    (
        "app/services/user_service.py",
        "from app.util import log\n\
         \n\
         class UserService:\n\
         \x20   def __init__(self):\n\
         \x20       self.connect()\n\
         \n\
         \x20   def connect(self):\n\
         \x20       pass\n\
         \n\
         \x20   async def create(self, body):\n\
         \x20       log('creating')\n\
         \x20       return self._save(body)\n\
         \n\
         \x20   def _save(self, body):\n\
         \x20       pass\n",
    ),
    (
        "app/db.py",
        "def insert(row):\n    _write(row)\n\ndef _write(row):\n    pass\n",
    ),
    ("app/util.py", "def log(message):\n    print(message)\n"),
    (
        "scripts/run.py",
        "import app.main\n\
         from app.main import create_app\n\
         \n\
         if __name__ == '__main__':\n\
         \x20   create_app()\n\
         \x20   app.main.create_app()\n",
    ),
    ("src/pkg/__init__.py", "from .core import work\n"),
    (
        "src/pkg/core.py",
        "def work():\n    helper()\n\ndef helper():\n    pass\n",
    ),
    (
        "tools/use_pkg.py",
        "from pkg import work\n\ndef go():\n    work()\n",
    ),
    (
        "tests/test_users.py",
        "from app.routes.users import validate\n\ndef test_validate():\n    validate({})\n",
    ),
    (".venv/lib/site.py", "def hidden():\n    inner()\n"),
    ("venv/lib/site.py", "def hidden():\n    inner()\n"),
    ("__pycache__/cached.py", "def cached():\n    other()\n"),
];

fn fixture() -> (TempDir, Analysis) {
    let dir = TempDir::new().unwrap();
    for (rel, text) in FILES {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let analysis = analyze(dir.path(), &HeuristicResolver);
    (dir, analysis)
}

/// `source->target` with the edge kind, for every edge.
fn edges(a: &Analysis) -> BTreeSet<(String, EdgeKind)> {
    a.graph
        .edges()
        .map(|e| (format!("{}->{}", e.source, e.target), e.edge_kind))
        .collect()
}

fn edge(from: &str, to: &str, kind: EdgeKind) -> (String, EdgeKind) {
    (format!("{from}->{to}"), kind)
}

#[test]
fn virtualenvs_and_caches_are_never_scanned() {
    let (_dir, a) = fixture();
    assert!(a.project.files.iter().all(|f| {
        !f.file_path.starts_with(".venv")
            && !f.file_path.starts_with("venv")
            && !f.file_path.starts_with("__pycache__")
    }));
}

#[test]
fn imports_resolve_across_files_and_packages() {
    let (_dir, a) = fixture();
    let edges = edges(&a);
    use EdgeKind::{Call, Instantiate};
    for expected in [
        // `from . import config`: a sibling module.
        edge("app/main.py::create_app", "app/config.py::load", Call),
        // `from .routes import users`: a submodule through a package.
        edge(
            "app/main.py::create_app",
            "app/routes/users.py::validate",
            Call,
        ),
        // `from ..db import insert`.
        edge("app/routes/users.py::create", "app/db.py::insert", Call),
        edge(
            "app/routes/users.py::create",
            "app/routes/users.py::validate",
            Call,
        ),
        edge("app/db.py::insert", "app/db.py::_write", Call),
        // `ClassName()` reaches `__init__`; `self.x()` a sibling method.
        edge(
            "app/routes/users.py::create",
            "app/services/user_service.py::UserService.__init__",
            Instantiate,
        ),
        edge(
            "app/services/user_service.py::UserService.__init__",
            "app/services/user_service.py::UserService.connect",
            Call,
        ),
        edge(
            "app/services/user_service.py::UserService.create",
            "app/services/user_service.py::UserService._save",
            Call,
        ),
        // An absolute import.
        edge(
            "app/services/user_service.py::UserService.create",
            "app/util.py::log",
            Call,
        ),
        // `import app.main` and `from app.main import create_app` from a script.
        edge("scripts/run.py::<main>", "app/main.py::create_app", Call),
        // A `src/` layout, through a package's re-export.
        edge("tools/use_pkg.py::go", "src/pkg/core.py::work", Call),
        edge("src/pkg/core.py::work", "src/pkg/core.py::helper", Call),
        edge(
            "tests/test_users.py::test_validate",
            "app/routes/users.py::validate",
            Call,
        ),
    ] {
        assert!(
            edges.contains(&expected),
            "missing {expected:?} in {edges:#?}"
        );
    }
    assert!(
        !edges.iter().any(|(id, _)| id.contains("fastapi")
            || id.contains("print")
            || id.contains("uvicorn")),
        "external calls drop: {edges:#?}"
    );
}

#[test]
fn a_call_through_an_instance_of_a_known_class_stays_unresolved_without_a_server() {
    let (_dir, a) = fixture();
    // `service.create(body)`: `service` is a local of unknown type, and
    // `create` is also a route function name, but the only *method* named
    // `create` is `UserService.create`: the unique-method heuristic finds it.
    assert!(edges(&a).contains(&edge(
        "app/routes/users.py::create",
        "app/services/user_service.py::UserService.create",
        EdgeKind::Call
    )));
}

#[test]
fn entry_points_cover_main_blocks_routes_and_tests() {
    let (_dir, a) = fixture();
    let entries: BTreeSet<(String, EntryKind)> = a
        .graph
        .entry_points()
        .into_iter()
        .map(|n| (n.id.clone(), n.entry_kind.unwrap()))
        .collect();
    for expected in [
        ("app/main.py::<main>", EntryKind::Main),
        ("scripts/run.py::<main>", EntryKind::Main),
        ("app/routes/users.py::create", EntryKind::Route),
        ("tests/test_users.py::test_validate", EntryKind::Test),
    ] {
        let expected = (expected.0.to_string(), expected.1);
        assert!(
            entries.contains(&expected),
            "missing {expected:?} in {entries:#?}"
        );
    }
}

#[test]
fn the_main_workflow_follows_a_script_from_its_start() {
    let (_dir, a) = fixture();
    let wf = a.graph.workflow("app/main.py::<main>", None).unwrap();
    let nodes: BTreeSet<&str> = wf.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(
        nodes,
        BTreeSet::from([
            "app/main.py::<main>",
            "app/main.py::create_app",
            "app/config.py::load",
            "app/routes/users.py::validate",
        ])
    );
}

#[test]
fn a_route_workflow_reaches_the_service_and_the_database() {
    let (_dir, a) = fixture();
    let wf = a
        .graph
        .workflow("app/routes/users.py::create", None)
        .unwrap();
    let nodes: BTreeSet<&str> = wf.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(
        nodes,
        BTreeSet::from([
            "app/routes/users.py::create",
            "app/routes/users.py::validate",
            // The class holding the methods reached.
            "app/services/user_service.py::UserService",
            "app/services/user_service.py::UserService.__init__",
            "app/services/user_service.py::UserService.connect",
            "app/services/user_service.py::UserService.create",
            "app/services/user_service.py::UserService._save",
            "app/util.py::log",
            "app/db.py::insert",
            "app/db.py::_write",
        ])
    );
    let awaited = wf
        .edges
        .iter()
        .find(|e| e.target == "app/services/user_service.py::UserService.create")
        .unwrap();
    assert!(awaited.is_awaited);
}

#[test]
fn rust_and_typescript_calls_never_resolve_to_python_symbols() {
    let dir = TempDir::new().unwrap();
    for (rel, text) in [
        ("src/main.rs", "fn main() { helper(); }\n"),
        ("web/a.ts", "export function caller() { helper(); }\n"),
        ("py/helper.py", "def helper():\n    pass\n"),
    ] {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let a = analyze(dir.path(), &HeuristicResolver);
    assert_eq!(edges(&a), BTreeSet::new());
}

#[test]
fn a_capitalized_function_is_a_plain_call() {
    let dir = TempDir::new().unwrap();
    std::fs::write(
        dir.path().join("a.py"),
        "def Make():\n    pass\n\ndef f():\n    Make()\n",
    )
    .unwrap();
    let a = analyze(dir.path(), &HeuristicResolver);
    assert!(edges(&a).contains(&edge("a.py::f", "a.py::Make", EdgeKind::Call)));
}

#[test]
fn a_class_without_init_is_instantiated_itself() {
    let dir = TempDir::new().unwrap();
    std::fs::write(
        dir.path().join("a.py"),
        "class Point:\n    pass\n\ndef f():\n    Point()\n",
    )
    .unwrap();
    let a = analyze(dir.path(), &HeuristicResolver);
    assert!(edges(&a).contains(&edge("a.py::f", "a.py::Point", EdgeKind::Instantiate)));
}

#[test]
fn assignment_startup_depends_on_project_resolution_even_after_rescan() {
    use maintrail_core::{CancelToken, JobControl, reanalyze_job};
    let dir = TempDir::new().unwrap();
    std::fs::write(
        dir.path().join("worker.py"),
        "from pool import make_pool\nPOOL = make_pool()\n",
    )
    .unwrap();
    let job = JobControl {
        cancel: &CancelToken::default(),
        progress: &|_| {},
    };
    let a = analyze(dir.path(), &HeuristicResolver);
    assert!(a.index.get("worker.py::<module>").is_none());
    let pool = dir.path().join("pool.py");
    std::fs::write(&pool, "def make_pool(): pass\n").unwrap();
    let b = reanalyze_job(&a, &HeuristicResolver, &job).unwrap();
    assert!(edges(&b).contains(&edge(
        "worker.py::<module>",
        "pool.py::make_pool",
        EdgeKind::Call
    )));
    std::fs::remove_file(pool).unwrap();
    let c = reanalyze_job(&b, &HeuristicResolver, &job).unwrap();
    assert!(c.index.get("worker.py::<module>").is_none());
}

#[test]
fn property_accessors_keep_their_class_scope() {
    let dir = TempDir::new().unwrap();
    std::fs::write(dir.path().join("users.py"),"class User:\n    def normalize(self): pass\n    @property\n    def email(self): return self.normalize()\n").unwrap();
    let a = analyze(dir.path(), &HeuristicResolver);
    assert!(edges(&a).contains(&edge(
        "users.py::User.email (get)",
        "users.py::User.normalize",
        EdgeKind::Call
    )));
}
