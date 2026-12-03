//! Project seam with real language servers. Opt-in, since they need the
//! servers (installed into Cargo's test tmpdir when not on PATH):
//! `cargo test -p codegraph-lsp --test real_servers -- --ignored`.

use codegraph_core::{EdgeKind, Language, Resolution, analyze};
use codegraph_lsp::{LspOptions, LspResolver, RUST_ANALYZER, Servers, install, locate};
use std::collections::BTreeSet;
use std::path::Path;
use tempfile::TempDir;

fn rust_analyzer() -> Servers {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let app_data = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lsp-servers");
    let launch = locate(&RUST_ANALYZER, &path, &app_data).unwrap_or_else(|| {
        install(&RUST_ANALYZER, &path, &app_data, &|_| {}).expect("rust-analyzer installs");
        locate(&RUST_ANALYZER, &path, &app_data).expect("installed rust-analyzer is found")
    });
    Servers::only(Language::Rust, launch)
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
