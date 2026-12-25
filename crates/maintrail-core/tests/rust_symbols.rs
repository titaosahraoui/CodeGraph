//! Spec 9, F1/F2/F5/F8/F9. Symbol identity is independent of edge answers.
use maintrail_core::{
    HeuristicResolver, NodeKind, OwnerStatus, RustRow, SiteAnswer, SiteRef, analyze,
};

#[test]
fn rust_symbols_survive_scripted_answers() {
    let dir = tempfile::tempdir().unwrap();
    for (path, source) in [
        (
            "f1.rs",
            r#"// report.rs
use std::fmt::{self, Display};

pub struct Row { pub title: String }
pub struct Csv { pub line: String }
pub struct Report { pub title: String }

impl Report {
    pub fn new(title: String) -> Self { Self { title } }
    fn fmt(&self) -> String { normalize(&self.title) }
}
impl Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}", Report::fmt(self)) }
}
impl From<Row> for Report { fn from(row: Row) -> Self { Report::new(row.title) } }
impl From<Csv> for Report { fn from(csv: Csv) -> Self { Report::new(csv.line) } }

fn normalize(s: &str) -> String { s.trim().to_string() }"#,
        ),
        (
            "f2.rs",
            r#"pub trait Repository {
    fn save(&self, id: u32);
    fn save_all(&self, ids: &[u32]) { for id in ids { self.save(*id); } }
}
pub struct Database {}
impl Repository for Database { fn save(&self, id: u32) { write_row(id); } }
pub struct CachedRepo { inner: Box<dyn Repository> }
impl Repository for CachedRepo { fn save(&self, id: u32) { self.inner.save(id); } }

fn write_row(_id: u32) {}
pub fn store(repo: &dyn Repository) { repo.save(1); }
pub fn store_local() { let db = Database {}; db.save(2); }"#,
        ),
        (
            "f5.rs",
            r#"use std::sync::LazyLock;

macro_rules! double { ($x:expr) => { $x * 2 }; }

pub struct Pool { pub size: usize }
pub const MAX: usize = 5;
pub static POOL: LazyLock<Pool> = LazyLock::new(|| make_pool(MAX));
fn make_pool(size: usize) -> Pool { Pool { size } }

pub enum Mode { Idle, Fast(u32), Slow { delay: u32 } }
pub fn pick(fast: bool) -> Mode { if fast { Mode::Fast(1) } else { Mode::Idle } }
pub fn twice(n: u32) -> u32 { double!(n) }"#,
        ),
        (
            "f8.rs",
            r#"#[cfg(windows)]
fn sep() -> char { '\\' }
#[cfg(not(windows))]
fn sep() -> char { '/' }

pub fn join() -> char { sep() }"#,
        ),
        ("a.rs", r#"pub struct Foo {}"#),
        (
            "b.rs",
            r#"use crate::a::Foo;
impl Foo { pub fn run(&self) {} }"#,
        ),
        (
            "c.rs",
            r#"#[cfg(windows)]
use crate::win::Other;
#[cfg(not(windows))]
use crate::unix::Other;
impl Other { pub fn start(&self) {} }"#,
        ),
        (
            "render.rs",
            r#"pub trait Render { fn render(&self); }
impl Render for Vec<u8> { fn render(&self) {} }"#,
        ),
        ("win.rs", "pub struct Other;"),
        ("unix.rs", "pub struct Other;"),
    ] {
        std::fs::write(dir.path().join(path), source).unwrap();
    }
    let analysis = analyze(dir.path(), &HeuristicResolver);
    let file_idx = analysis
        .project
        .files
        .iter()
        .position(|f| f.file_path == "f8.rs")
        .unwrap();
    let answered = analysis.with_answers(
        &[(
            SiteRef {
                file_idx,
                site_idx: 0,
            },
            SiteAnswer::Targets {
                target_id: "f8.rs::sep".into(),
                implementations: vec![],
            },
        )]
        .into(),
    );
    assert_eq!(analysis.graph.full().nodes, answered.graph.full().nodes);
    for graph in [&analysis.graph, &answered.graph] {
        let node = |id: &str| graph.node(id).unwrap_or_else(|| panic!("missing {id}"));
        let facts = |id: &str| node(id).rust.as_deref().unwrap();
        let owner = |id: &str| node(id).owner_label.as_ref().unwrap().label.as_str();
        let report: Vec<_> = graph.nodes().filter(|n| n.file_path == "f1.rs").collect();
        assert_eq!(report.len(), 9);
        assert!(report.iter().all(|n| !n.id.contains("@L")));
        assert_eq!(owner("f1.rs::Report.new"), "Report");
        assert_eq!(facts("f1.rs::Report.fmt").trait_name, None);
        for tr in ["Display", "From<Row>", "From<Csv>"] {
            let method = if tr == "Display" { "fmt" } else { "from" };
            let id = format!("f1.rs::Report<{tr}>.{method}");
            assert_eq!(facts(&id).trait_name.as_deref(), Some(tr));
            assert_eq!(node(&id).parent_id.as_deref(), Some("f1.rs::Report"));
        }
        assert_eq!(owner("f2.rs::Repository.save_all"), "Repository");
        assert_eq!(node("f2.rs::Repository.save").kind, NodeKind::Method);
        for ty in ["Database", "CachedRepo"] {
            let id = format!("f2.rs::{ty}<Repository>.save");
            assert_eq!(owner(&id), ty);
            assert_eq!(facts(&id).trait_name.as_deref(), Some("Repository"));
        }
        assert_eq!(node("f5.rs::double").kind, NodeKind::Macro);
        assert_eq!(
            node("f5.rs::double").display_label.as_deref(),
            Some("double!")
        );
        assert_eq!(node("f5.rs::POOL").kind, NodeKind::Value);
        assert!(facts("f5.rs::MAX").is_const);
        assert_eq!(facts("f5.rs::Pool").fields, ["pub size: usize"]);
        assert_eq!(node("f5.rs::Mode").kind, NodeKind::Enum);
        for v in ["Idle", "Fast", "Slow"] {
            let id = format!("f5.rs::Mode.{v}");
            assert_eq!(node(&id).parent_id.as_deref(), Some("f5.rs::Mode"));
            assert_eq!(facts(&id).row, Some(RustRow::Variant));
        }
        assert_eq!(facts("f5.rs::Mode.Fast").fields, ["u32"]);
        assert!(facts("f8.rs::sep").duplicate_label);
        assert!(facts("f8.rs::sep@L4").duplicate_label);
        assert_eq!(facts("f8.rs::sep").cfg, ["cfg(windows)"]);
        assert_eq!(facts("f8.rs::sep@L4").cfg, ["cfg(not(windows))"]);
        assert_eq!(node("f8.rs::sep@L4").label, "sep");
        let run = node("b.rs::Foo.run");
        assert_eq!(run.file_path, "b.rs");
        assert_eq!(run.parent_id.as_deref(), Some("a.rs::Foo"));
        assert_eq!(run.owner_status, Some(OwnerStatus::Resolved));
        let other = node("c.rs::Other.start");
        assert_eq!(other.owner_status, Some(OwnerStatus::Unresolved));
        assert_eq!(other.parent_id, None);
        assert_eq!(
            other
                .owner_candidates
                .iter()
                .map(|c| c.file_path.as_str())
                .collect::<Vec<_>>(),
            ["unix.rs", "win.rs"]
        );
        assert_eq!(
            node("render.rs::Vec<u8><Render>.render").owner_status,
            Some(OwnerStatus::Library)
        );
        assert_eq!(owner("render.rs::Vec<u8><Render>.render"), "Vec<u8>");
    }
}
