//! Project seam with real language servers. Opt-in, since they need the
//! servers (installed into Cargo's test tmpdir when not on PATH):
//! `cargo test -p codegraph-lsp --test real_servers -- --ignored`.

use codegraph_core::{EdgeKind, Resolution, analyze};
use codegraph_lsp::{
    LspOptions, LspResolver, PYRIGHT, RUST_ANALYZER, ServerKind, Servers,
    TYPESCRIPT_LANGUAGE_SERVER, install, locate,
};
use std::collections::BTreeSet;
use std::path::Path;
use tempfile::TempDir;

/// `kind`, from PATH or Cargo's test tmpdir, installed there if missing.
fn server(kind: &ServerKind) -> Servers {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let app_data = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lsp-servers");
    let launch = locate(kind, &path, &app_data).unwrap_or_else(|| {
        install(kind, &path, &app_data, &|_| {}).expect("the server installs");
        locate(kind, &path, &app_data).expect("the installed server is found")
    });
    Servers::only(kind.language, launch)
}

fn rust_analyzer() -> Servers {
    server(&RUST_ANALYZER)
}

fn write_files(root: &Path, files: &[(&str, &str)]) {
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn edge_set(a: &codegraph_core::Analysis) -> BTreeSet<(String, Resolution, EdgeKind)> {
    a.graph
        .edges()
        .map(|e| {
            (
                format!("{}->{}", e.source, e.target),
                e.resolution,
                e.edge_kind,
            )
        })
        .collect()
}

const MAIN: &str = r#"mod store;
use store::{Repo, Db, Cache};

trait Shape { fn area(&self) -> f64; }
struct Sq;
impl Shape for Sq { fn area(&self) -> f64 { 1.0 } }

fn main() {
    let db = Db;
    db.save();
    let cache = Cache;
    cache.save();
    let shape: &dyn Shape = &Sq;
    shape.area();
    let v = vec![1];
    println!("{}", v.len());
    total(&db);
}

fn total(repo: &dyn Repo) -> usize { repo.count() }
"#;

const STORE: &str = r#"pub trait Repo { fn count(&self) -> usize; }
pub struct Db;
impl Db { pub fn save(&self) {} }
impl Repo for Db { fn count(&self) -> usize { 0 } }
pub struct Cache;
impl Cache { pub fn save(&self) {} }
"#;

#[test]
#[ignore = "needs rust-analyzer (downloads it if missing)"]
fn rust_analyzer_resolves_typed_receivers_and_dispatch() {
    let dir = TempDir::new().unwrap();
    for (rel, text) in [
        (
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        ),
        ("src/main.rs", MAIN),
        ("src/store.rs", STORE),
    ] {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let resolver = LspResolver::new(dir.path(), false, rust_analyzer(), LspOptions::default());

    let a = analyze(dir.path(), &resolver);
    resolver.shutdown();

    let edges: BTreeSet<(String, Resolution, EdgeKind)> = a
        .graph
        .edges()
        .map(|e| {
            (
                format!("{}->{}", e.source, e.target),
                e.resolution,
                e.edge_kind,
            )
        })
        .collect();
    let lsp =
        |from: &str, to: &str, kind| (format!("src/main.rs::{from}->{to}"), Resolution::Lsp, kind);
    for expected in [
        lsp("main", "src/store.rs::Db.save", EdgeKind::Call),
        lsp("main", "src/store.rs::Cache.save", EdgeKind::Call),
        lsp("main", "src/main.rs::Shape.area", EdgeKind::Dispatch),
        lsp("main", "src/main.rs::Sq<Shape>.area", EdgeKind::Dispatch),
        lsp("main", "src/main.rs::total", EdgeKind::Call),
        lsp("total", "src/store.rs::Repo.count", EdgeKind::Dispatch),
        lsp("total", "src/store.rs::Db<Repo>.count", EdgeKind::Dispatch),
    ] {
        assert!(
            edges.contains(&expected),
            "missing {expected:?} in {edges:#?}"
        );
    }
    assert!(
        !edges.iter().any(|(id, ..)| id.contains("len")),
        "std's `len` is external: {edges:#?}"
    );
}

const TS_MAIN: &str = r#"import { createRoot } from "react-dom/client";
import { App } from "@/App";
createRoot(document.body).render(<App />);
"#;

const TS_APP: &str = r#"import { useState } from "react";
import { Store } from "@/store";
export function App() {
  const [n, setN] = useState(0);
  const store = new Store();
  setN(store.count());
  return <Panel />;
}
function Panel() { return <div />; }
"#;

const TS_STORE: &str = r#"export class Store {
  constructor() {}
  count(): number { return 1; }
}
"#;

#[test]
#[ignore = "needs typescript-language-server (installs it with npm if missing)"]
fn typescript_language_server_resolves_aliases_jsx_and_constructors() {
    let dir = TempDir::new().unwrap();
    write_files(
        dir.path(),
        &[
            (
                "tsconfig.json",
                r#"{ "compilerOptions": { "jsx": "react-jsx", "baseUrl": ".", "paths": { "@/*": ["src/*"] } } }"#,
            ),
            ("src/main.tsx", TS_MAIN),
            ("src/App.tsx", TS_APP),
            ("src/store.ts", TS_STORE),
        ],
    );
    let resolver = LspResolver::new(
        dir.path(),
        false,
        server(&TYPESCRIPT_LANGUAGE_SERVER),
        LspOptions::default(),
    );

    let a = analyze(dir.path(), &resolver);
    resolver.shutdown();

    let edges = edge_set(&a);
    let lsp = |from: &str, to: &str, kind| (format!("{from}->{to}"), Resolution::Lsp, kind);
    for expected in [
        lsp(
            "src/main.tsx::<module>",
            "src/App.tsx::App",
            EdgeKind::Render,
        ),
        lsp(
            "src/App.tsx::App",
            "src/store.ts::Store.constructor",
            EdgeKind::Instantiate,
        ),
        lsp(
            "src/App.tsx::App",
            "src/store.ts::Store.count",
            EdgeKind::Call,
        ),
        lsp("src/App.tsx::App", "src/App.tsx::Panel", EdgeKind::Render),
    ] {
        assert!(
            edges.contains(&expected),
            "missing {expected:?} in {edges:#?}"
        );
    }
    assert!(
        !edges
            .iter()
            .any(|(id, ..)| id == "src/App.tsx::App->src/App.tsx::App"),
        "the local setter is no call to App: {edges:#?}"
    );
}

const PY_SERVICE: &str = r#"class Store:
    def __init__(self):
        self.rows = []

    def size(self):
        return len(self.rows)

def make_store():
    return Store()
"#;

const PY_MAIN: &str = r#"from service import make_store

def report(thing):
    return thing.size()

def main():
    store = make_store()
    store.size()
    report(store)

if __name__ == "__main__":
    main()
"#;

#[test]
#[ignore = "needs pyright (installs it with npm if missing)"]
fn pyright_resolves_inferred_receivers_and_leaves_duck_typing_heuristic() {
    let dir = TempDir::new().unwrap();
    write_files(
        dir.path(),
        &[("service.py", PY_SERVICE), ("main.py", PY_MAIN)],
    );
    let resolver = LspResolver::new(dir.path(), false, server(&PYRIGHT), LspOptions::default());

    let a = analyze(dir.path(), &resolver);
    resolver.shutdown();

    let edges = edge_set(&a);
    let edge = |from: &str, to: &str, resolution, kind| (format!("{from}->{to}"), resolution, kind);
    for expected in [
        edge(
            "main.py::<module>",
            "main.py::main",
            Resolution::Lsp,
            EdgeKind::Call,
        ),
        edge(
            "main.py::main",
            "service.py::make_store",
            Resolution::Lsp,
            EdgeKind::Call,
        ),
        // `store` is inferred from `make_store()`'s return type.
        edge(
            "main.py::main",
            "service.py::Store.size",
            Resolution::Lsp,
            EdgeKind::Call,
        ),
        edge(
            "service.py::make_store",
            "service.py::Store.__init__",
            Resolution::Lsp,
            EdgeKind::Instantiate,
        ),
    ] {
        assert!(
            edges.contains(&expected),
            "missing {expected:?} in {edges:#?}"
        );
    }
    // `thing` has no annotation: pyright cannot say what it is, and the
    // call keeps the heuristic answer (the only `size` method).
    assert!(
        edges.contains(&edge(
            "main.py::report",
            "service.py::Store.size",
            Resolution::Heuristic,
            EdgeKind::Call,
        )),
        "{edges:#?}"
    );
}
