//! Structure seam: `analyze(root, HeuristicResolver)` over an Express-style
//! backend and a React front end, then the overview, folder, file views,
//! roles and project tree they produce.

use maintrail_core::structure::{MapNodeKind, MapView, Role};
use maintrail_core::{Analysis, HeuristicResolver, analyze};
use std::fs;
use tempfile::TempDir;

const FILES: &[(&str, &str)] = &[
    (
        "tsconfig.json",
        "{\n // comment\n \"compilerOptions\": { \"baseUrl\": \".\", \"paths\": { \"@/*\": [\"web/*\"], }, },\n}\n",
    ),
    (".gitignore", "ignored.txt\n"),
    ("ignored.txt", "x"),
    ("README.md", "# hi"),
    (
        "server/index.ts",
        "import express from 'express';\n\
         import { authMiddleware } from './middleware/auth.middleware';\n\
         import { adminRouter } from './routers/admin.router';\n\
         import { log } from './util';\n\
         import type { Config } from './types/config';\n\
         const app = express();\n\
         app.use(authMiddleware);\n\
         app.use('/admin', adminRouter);\n\
         log('up');\n",
    ),
    ("server/util.ts", "export function log(m: string) {}\n"),
    (
        "server/types/config.ts",
        "export interface Config { port: number }\n",
    ),
    (
        "server/middleware/auth.middleware.ts",
        "export function authMiddleware(req, res, next) { next(); }\n",
    ),
    (
        "server/middleware/cors.middleware.ts",
        "export function cors(req, res, next) { next(); }\n",
    ),
    (
        "server/middleware/log.middleware.ts",
        "export function logger(req, res, next) { next(); }\n",
    ),
    (
        "server/routers/admin.router.ts",
        "import { Router } from 'express';\n\
         import { adminController } from '../controllers';\n\
         export const adminRouter = Router();\n\
         adminRouter.get('/', adminController.list);\n",
    ),
    (
        "server/controllers/index.ts",
        "export { adminController } from './admin.controller';\n",
    ),
    (
        "server/controllers/admin.controller.ts",
        "import { getAdmins } from '../services/admin.service';\n\
         export const adminController = { list(req, res) { res.json(getAdmins()); } };\n",
    ),
    (
        "server/services/admin.service.ts",
        "export function getAdmins() { return audit(); }\nfunction audit() { return []; }\n",
    ),
    (
        "server/scripts/seed.ts",
        "import { getAdmins } from '../services/admin.service';\ngetAdmins();\n",
    ),
    (
        "server/controllers/admin.controller.test.ts",
        "import { adminController } from './admin.controller';\n\
         it('lists', () => { adminController.list(); });\n",
    ),
    (
        "web/main.tsx",
        "import { createRoot } from 'react-dom/client';\n\
         import App from '@/App';\n\
         createRoot(document.getElementById('root')!).render(<App />);\n",
    ),
    (
        "web/App.tsx",
        "import { lazy } from 'react';\n\
         import { Header } from './components/Header';\n\
         const Admin = lazy(() => import('./pages/Admin'));\n\
         export default function App() { return <main><Header /><Admin /></main>; }\n",
    ),
    (
        "web/pages/Admin.tsx",
        "import { Button } from 'ui-kit';\n\
         import { Header } from '../components/Header';\n\
         import { useAdmins } from '../hooks/useAdmins';\n\
         export default function Admin() {\n\
           const admins = useAdmins();\n\
           return <section><Header /><Button /></section>;\n\
         }\n",
    ),
    (
        "web/components/Header.tsx",
        "export function Header() { return <h1>x</h1>; }\n",
    ),
    (
        "web/hooks/useAdmins.ts",
        "export function useAdmins() { return []; }\n",
    ),
    ("scripts/build.py", "def build():\n    pass\n"),
];

fn fixture() -> (TempDir, Analysis) {
    let dir = TempDir::new().unwrap();
    for (path, content) in FILES {
        let full = dir.path().join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, content).unwrap();
    }
    let analysis = analyze(dir.path(), &HeuristicResolver);
    (dir, analysis)
}

fn ids(view: &MapView) -> Vec<&str> {
    view.nodes.iter().map(|n| n.id.as_str()).collect()
}

fn edge<'a>(
    view: &'a MapView,
    from: &str,
    to: &str,
) -> Option<&'a maintrail_core::structure::MapEdge> {
    view.edges
        .iter()
        .find(|e| e.source == from && e.target == to)
}

#[test]
fn overview_starts_from_every_entry_with_one_hop_and_folders() {
    let (_d, a) = fixture();
    let view = a.overview(&[]);
    let nodes = ids(&view);
    // Entries of both halves, test files and unreached scripts left out.
    assert!(nodes.contains(&"file:server/index.ts"));
    assert!(nodes.contains(&"file:web/main.tsx"));
    assert!(
        !nodes
            .iter()
            .any(|n| n.contains("seed.ts") || n.contains(".test."))
    );
    // Folders stand in for their files, one hop only.
    assert!(nodes.contains(&"dir:server/middleware"));
    assert!(nodes.contains(&"dir:server/routers"));
    assert!(nodes.contains(&"file:server/util.ts"));
    assert!(!nodes.iter().any(|n| n.contains("controllers")));
    // The alias `@/App` is a project import, not a library.
    assert!(edge(&view, "file:web/main.tsx", "file:web/App.tsx").is_some());
    // Libraries make no edge or node.
    assert!(!nodes.iter().any(|n| n.contains("express")));
    // What only a type-only import leads to is marked, for the "Types" toggle to hide.
    let marked: Vec<&str> = view
        .nodes
        .iter()
        .filter(|n| n.type_only)
        .map(|n| n.id.as_str())
        .collect();
    assert_eq!(marked, vec!["dir:server/types"]);
    let mw = view
        .nodes
        .iter()
        .find(|n| n.id == "dir:server/middleware")
        .unwrap();
    assert_eq!(
        (mw.kind, mw.role, mw.file_count),
        (MapNodeKind::Folder, Role::Middleware, 3)
    );
}

#[test]
fn expanding_a_folder_shows_reached_files_and_a_more_stub() {
    let (_d, a) = fixture();
    let view = a.overview(&["dir:server/middleware".to_string()]);
    let nodes = ids(&view);
    assert!(nodes.contains(&"file:server/middleware/auth.middleware.ts"));
    assert!(!nodes.contains(&"file:server/middleware/cors.middleware.ts"));
    let more = view
        .nodes
        .iter()
        .find(|n| n.id == "more:server/middleware")
        .unwrap();
    assert_eq!(
        (more.kind, more.file_count, more.label.as_str()),
        (MapNodeKind::More, 2, "+2 more")
    );
    let file = view
        .nodes
        .iter()
        .find(|n| n.id == "file:server/middleware/auth.middleware.ts")
        .unwrap();
    assert_eq!(file.parent_id.as_deref(), Some("dir:server/middleware"));
    // Only that folder grew: routers stay collapsed.
    assert!(nodes.contains(&"dir:server/routers"));
    assert!(
        edge(
            &view,
            "file:server/index.ts",
            "file:server/middleware/auth.middleware.ts"
        )
        .is_some()
    );
}

#[test]
fn expanding_a_file_shows_its_own_imports_following_barrels() {
    let (_d, a) = fixture();
    let view = a.overview(&[
        "dir:server/routers".to_string(),
        "file:server/routers/admin.router.ts".to_string(),
    ]);
    // `../controllers` is a barrel re-exporting from admin.controller.
    let e = edge(
        &view,
        "file:server/routers/admin.router.ts",
        "dir:server/controllers",
    )
    .expect("router → controllers folder");
    assert_eq!(e.names, vec!["adminController".to_string()]);
    let controllers = view
        .nodes
        .iter()
        .find(|n| n.id == "dir:server/controllers")
        .unwrap();
    assert_eq!(controllers.role, Role::Controller);
    // Expanding the controllers folder reveals the controller, not the barrel.
    let view = a.overview(&[
        "dir:server/routers".to_string(),
        "file:server/routers/admin.router.ts".to_string(),
        "dir:server/controllers".to_string(),
    ]);
    assert!(ids(&view).contains(&"file:server/controllers/admin.controller.ts"));
    assert!(!ids(&view).contains(&"file:server/controllers/index.ts"));
}

#[test]
fn lazy_imports_are_dashed_and_names_are_kept() {
    use maintrail_core::ImportMode;
    let (_d, a) = fixture();
    let view = a.overview(&["file:web/App.tsx".to_string()]);
    let lazy = edge(&view, "file:web/App.tsx", "dir:web/pages").expect("lazy page");
    assert_eq!(lazy.mode, ImportMode::Lazy);
    assert!(!lazy.is_type_only);
    let header = edge(&view, "file:web/App.tsx", "dir:web/components").expect("header");
    assert_eq!(header.mode, ImportMode::Static);
    assert!(!header.is_type_only);
    assert_eq!(header.names, vec!["Header".to_string()]);
}

#[test]
fn folder_view_has_files_internal_edges_and_the_boundary() {
    let (_d, a) = fixture();
    let view = a.folder_view("server");
    let nodes = ids(&view);
    assert!(nodes.contains(&"file:server/index.ts"));
    assert!(nodes.contains(&"dir:server/controllers"));
    assert!(edge(&view, "file:server/index.ts", "dir:server/routers").is_some());
    assert!(edge(&view, "dir:server/routers", "dir:server/controllers").is_some());
    let view = a.folder_view("server/controllers");
    // One hop outside, grouped by folder, in both directions.
    let up = edge(
        &view,
        "dir:server/routers",
        "file:server/controllers/admin.controller.ts",
    );
    let down = edge(
        &view,
        "file:server/controllers/admin.controller.ts",
        "dir:server/services",
    );
    assert!(up.is_some() && down.is_some());
    assert!(
        view.nodes
            .iter()
            .find(|n| n.id == "dir:server/services")
            .unwrap()
            .outside
    );
}

#[test]
fn symbol_details_keep_each_site_once_and_include_isolated_symbols() {
    for (path, source) in [
        ("a.rs", "fn f() { f(); g(); g(); } fn g() {} fn alone() {}"),
        (
            "a.py",
            "def f():\n    f()\n    g()\n    g()\ndef g(): pass\ndef alone(): pass\n",
        ),
        (
            "a.ts",
            "function f() { f(); g(); g(); } function g() {} function alone() {}",
        ),
    ] {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join(path), source).unwrap();
        let analysis = analyze(dir.path(), &HeuristicResolver);
        let details = |name| {
            analysis
                .graph
                .symbol_details(&format!("{path}::{name}"))
                .unwrap()
        };
        let f = details("f");
        assert_eq!(f.nodes.len(), 2, "{path}");
        assert_eq!(f.edges.len(), 3, "{path}");
        assert_eq!(details("g").edges.len(), 2, "{path}");
        let alone = details("alone");
        assert_eq!(alone.nodes.len(), 1, "{path}");
        assert!(alone.edges.is_empty(), "{path}");
    }
}

#[test]
fn symbol_details_include_rust_rows_and_owned_methods() {
    let dir = TempDir::new().unwrap();
    fs::write(
        dir.path().join("a.rs"),
        "enum Mode { Fast, Slow } impl Mode { const MAX: u8 = 1; fn run(&self) {} }",
    )
    .unwrap();
    let analysis = analyze(dir.path(), &HeuristicResolver);
    let details = analysis.graph.symbol_details("a.rs::Mode").unwrap();
    let mut labels: Vec<_> = details.nodes.iter().map(|n| n.label.as_str()).collect();
    labels.sort();
    assert_eq!(labels, ["Fast", "MAX", "Mode", "Slow", "run"]);
    assert!(details.edges.is_empty());
}

#[test]
fn file_view_has_internal_flow_and_neighbours_both_ways() {
    let (_d, a) = fixture();
    let view = a.file_view("server/services/admin.service.ts");
    let own: Vec<&str> = view.nodes.iter().map(|n| n.label.as_str()).collect();
    assert!(own.contains(&"getAdmins") && own.contains(&"audit"));
    assert!(
        view.edges
            .iter()
            .any(|e| e.source.ends_with("getAdmins") && e.target.ends_with("audit"))
    );
    let used_by: Vec<&str> = view.incoming.iter().map(|n| n.file_path.as_str()).collect();
    assert!(used_by.contains(&"server/controllers/admin.controller.ts"));

    let view = a.file_view("web/pages/Admin.tsx");
    let out: Vec<&str> = view.outgoing.iter().map(|n| n.label.as_str()).collect();
    assert!(out.contains(&"Header") && out.contains(&"useAdmins"));
    // The library component `Button` is left out.
    assert!(!out.contains(&"Button"));
    assert!(
        view.edges
            .iter()
            .any(|e| e.edge_kind == maintrail_core::EdgeKind::Render)
    );
    let header = a.file_view("web/components/Header.tsx");
    let rendered_by: Vec<&str> = header.incoming.iter().map(|n| n.label.as_str()).collect();
    assert!(rendered_by.contains(&"App") && rendered_by.contains(&"Admin"));
}

#[test]
fn file_view_lists_reexports_but_not_local_export_clauses() {
    let (_d, a) = temp_project(&[
        ("src/foo.ts", "export function foo() {}\nexport interface Shape { id: string }\n"),
        (
            "src/mixed.ts",
            "import { foo } from './foo';\n\
             export { foo };\n\
             export type { Shape } from './foo';\n\
             function localFn() {}\n\
             export { localFn };\n",
        ),
        ("src/lib/index.ts", "export * from '../foo';\nexport { foo as bar } from '../foo';\n"),
        ("src/main.ts", "import { bar } from './lib';\nbar();\n"),
    ]);
    let rows = |path: &str| -> Vec<(String, Option<String>, bool)> {
        a.file_view(path)
            .re_exports
            .into_iter()
            .map(|e| (e.label, e.from_path, e.is_type_only))
            .collect()
    };
    let foo = || Some("src/foo.ts".to_string());
    // Import-then-export is a re-export; `export { localFn }` stays a local symbol.
    assert_eq!(
        rows("src/mixed.ts"),
        vec![("foo".into(), foo(), false), ("Shape".into(), foo(), true)]
    );
    let local = a.file_view("src/mixed.ts");
    let local = local.nodes.iter().find(|n| n.label == "localFn").unwrap();
    assert_eq!(local.is_exported, Some(true));

    let barrel = a.file_view("src/lib/index.ts");
    assert_eq!(barrel.role, Some(Role::Barrel));
    assert!(barrel.nodes.is_empty() && barrel.edges.is_empty());
    assert_eq!(
        rows("src/lib/index.ts"),
        vec![("*".into(), foo(), false), ("bar".into(), foo(), false)]
    );
}

#[test]
fn file_view_tells_barrels_by_their_contents_not_their_role() {
    let (_d, a) = temp_project(&[
        ("src/foo.ts", "export function foo() {}\n"),
        ("src/setup.ts", "globalThis.ready = true;\n"),
        // The project's entry, and nothing but re-exports.
        ("src/index.ts", "export * from './foo';\nexport * from './effects';\n"),
        // Running `./setup` is more than passing symbols on.
        ("src/effects.ts", "import './setup';\nexport * from './foo';\n"),
    ]);
    let root = a.file_view("src/index.ts");
    assert_eq!(root.role, Some(Role::Entry));
    assert!(root.is_barrel);
    let effects = a.file_view("src/effects.ts");
    assert!(!effects.is_barrel);
    assert_eq!(effects.re_exports.len(), 1);
    assert!(!a.file_view("src/foo.ts").is_barrel);
}

#[test]
fn file_view_tells_wiring_values_from_plain_constants() {
    let (_d, a) = temp_project(&[
        ("src/Card.tsx", "export function Card() { return null; }\n"),
        (
            "src/server.tsx",
            "import express, { Router } from 'express';\n\
             import { Card } from './Card';\n\
             const LIMIT = 5;\n\
             export const CONFIG = { port: 3000 };\n\
             const app = express();\n\
             export const usersRouter = Router();\n\
             export const Protected = withAuth(Card);\n\
             app.use(express.json());\n",
        ),
    ]);
    assert_eq!(
        a.file_view("src/server.tsx").wiring_values,
        vec![
            "src/server.tsx::app",
            "src/server.tsx::usersRouter",
            "src/server.tsx::Protected",
        ]
    );
    assert!(a.file_view("src/Card.tsx").wiring_values.is_empty());
}

#[test]
fn project_tree_lists_files_with_roles_and_unreached_flags() {
    let (_d, a) = fixture();
    let tree = a.project_tree();
    let get = |p: &str| {
        tree.iter()
            .find(|e| e.path == p)
            .unwrap_or_else(|| panic!("{p}"))
    };
    assert!(
        tree.iter()
            .all(|e| e.path != "ignored.txt" && !e.path.contains(".git/"))
    );
    assert!(get("server").is_dir);
    let readme = get("README.md");
    assert!(!readme.is_source && readme.role.is_none());
    assert_eq!(get("server/index.ts").role, Some(Role::Entry));
    assert_eq!(
        get("server/services/admin.service.ts").role,
        Some(Role::Service)
    );
    assert!(get("server/services/admin.service.ts").reached);
    // Scripts, tests and files nothing imports are unreached.
    assert!(!get("server/scripts/seed.ts").reached);
    assert!(!get("server/controllers/admin.controller.test.ts").reached);
    assert!(!get("server/middleware/cors.middleware.ts").reached);
}

#[test]
fn details_of_a_file_and_a_folder() {
    let (_d, a) = fixture();
    let d = a.file_details("server/services/admin.service.ts").unwrap();
    let labels: Vec<&str> = d.exports.iter().map(|e| e.label.as_str()).collect();
    assert_eq!((d.role, labels), (Role::Service, vec!["getAdmins"]));
    assert_eq!(d.value_importer_count, 2);
    assert_eq!(d.type_importer_count, 0);
    assert_eq!(d.literal_importer_count, None);
    let idx = a.file_details("server/index.ts").unwrap();
    assert_eq!(idx.value_import_count, 3);
    assert_eq!(idx.type_import_count, 1);
    let barrel = a.file_details("server/controllers/index.ts").unwrap();
    assert_eq!(barrel.role, Role::Barrel);
    assert_eq!(barrel.literal_importer_count, Some(1));
    assert!(barrel.reached);
    let f = a.folder_details("server/middleware");
    assert_eq!((f.file_count, f.roles[0]), (3, (Role::Middleware, 3)));
    assert_eq!(f.unreached_count, 2);
}

#[test]
fn python_files_get_structure_from_call_edges() {
    let dir = TempDir::new().unwrap();
    for (p, c) in [
        (
            "main.py",
            "from lib.tools import run\n\ndef main():\n    run()\n\nmain()\n",
        ),
        ("lib/tools.py", "def run():\n    pass\n"),
    ] {
        let full = dir.path().join(p);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, c).unwrap();
    }
    let a = analyze(dir.path(), &HeuristicResolver);
    let view = a.overview(&[]);
    assert!(
        edge(&view, "file:main.py", "dir:lib").is_some(),
        "{:?}",
        view.edges
    );
}

#[test]
fn path_aliases_follow_extends_and_also_resolve_calls() {
    let dir = TempDir::new().unwrap();
    for (p, c) in [
        (
            "tsconfig.base.json",
            "{ \"compilerOptions\": { \"baseUrl\": \"src\", \"paths\": { \"~/*\": [\"lib/*\"] } } }",
        ),
        ("tsconfig.json", "{ \"extends\": \"./tsconfig.base.json\" }"),
        (
            "src/main.ts",
            "import { go } from '~/tools';\nimport { helper } from 'util/helper';\nexport function main() { go(); helper(); }\n",
        ),
        ("src/lib/tools.ts", "export function go() {}\n"),
        ("src/util/helper.ts", "export function helper() {}\n"),
    ] {
        let full = dir.path().join(p);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, c).unwrap();
    }
    let a = analyze(dir.path(), &HeuristicResolver);
    let view = a.overview(&["dir:src/lib".to_string()]);
    assert!(
        edge(&view, "file:src/main.ts", "file:src/lib/tools.ts").is_some(),
        "{:?}",
        view.edges
    );
    // `baseUrl` alone makes `util/helper` a project import.
    assert_eq!(
        a.file_details("src/util/helper.ts")
            .unwrap()
            .value_importer_count,
        1
    );
    // The heuristic call resolver shares the aliases.
    let calls: Vec<&str> = a.graph.edges().map(|e| e.target.as_str()).collect();
    assert!(
        calls.contains(&"src/lib/tools.ts::go") && calls.contains(&"src/util/helper.ts::helper"),
        "{calls:?}"
    );
}

#[test]
fn expanded_files_stay_expandable_and_entry_only_folders_are_not_entry_coloured() {
    let (_d, a) = fixture();
    let view = a.overview(&[
        "dir:server/routers".to_string(),
        "file:server/routers/admin.router.ts".to_string(),
    ]);
    let router = view
        .nodes
        .iter()
        .find(|n| n.id == "file:server/routers/admin.router.ts")
        .unwrap();
    assert!(
        router.expanded && router.expandable,
        "can be collapsed again"
    );
    let entry = view
        .nodes
        .iter()
        .find(|n| n.id == "file:server/index.ts")
        .unwrap();
    assert!(!entry.expandable);
    assert_eq!(entry.column, Some(0));
    // Controller sits left of service; the frontend's Store left of Service too.
    assert!(Role::Store.column() < Role::Service.column());
}

#[test]
fn test_files_do_not_make_code_reached() {
    let dir = TempDir::new().unwrap();
    for (p, c) in [
        ("index.ts", "import { a } from './a';\na();\n"),
        ("a.ts", "export function a() {}\n"),
        ("only.test.ts", "import { t } from './tested';\nt();\n"),
        ("tested.ts", "export function t() {}\n"),
    ] {
        fs::write(dir.path().join(p), c).unwrap();
    }
    let a = analyze(dir.path(), &HeuristicResolver);
    assert!(!a.file_details("tested.ts").unwrap().reached);
    assert!(a.file_details("a.ts").unwrap().reached);
}

#[test]
fn mixed_static_and_lazy_imports_merge_to_mixed_and_ambient_files_excluded_from_unreached_count() {
    use maintrail_core::ImportMode;
    use maintrail_core::structure::{ExportEntry, ImportEdge, MapEdge};
    let dir = TempDir::new().unwrap();
    for (p, c) in [
        (
            "src/index.ts",
            "import { a } from './mod';\nexport const go = () => import('./mod');\na();\n",
        ),
        ("src/mod.ts", "export function a() {}\n"),
        ("src/globals.d.ts", "declare const X: number;\n"),
        ("src/orphan.ts", "export const unused = 1;\n"),
        ("src/orphan.test.ts", "export const t = 1;\n"),
    ] {
        let full = dir.path().join(p);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, c).unwrap();
    }
    let a = analyze(dir.path(), &HeuristicResolver);
    let view = a.overview(&[]);
    let e = edge(&view, "file:src/index.ts", "file:src/mod.ts").expect("merged edge");
    assert_eq!(e.mode, ImportMode::Mixed);
    assert!(!e.is_type_only);
    let f = a.folder_details("src");
    // Only orphan.ts counts as unreached (globals.d.ts and orphan.test.ts are excluded).
    assert_eq!(f.unreached_count, 1);

    let import_json = serde_json::to_value(ImportEdge {
        source: "a.ts".into(),
        target: "b.ts".into(),
        names: vec!["Foo".into()],
        mode: ImportMode::Mixed,
        is_type_only: true,
    })
    .unwrap();
    assert_eq!(
        import_json,
        serde_json::json!({
            "source": "a.ts", "target": "b.ts", "names": ["Foo"],
            "mode": "mixed", "isTypeOnly": true
        })
    );
    let map_edge_json = serde_json::to_value(MapEdge {
        id: "file:a.ts->file:b.ts#type".into(),
        source: "file:a.ts".into(),
        target: "file:b.ts".into(),
        names: vec!["Foo".into()],
        mode: ImportMode::Lazy,
        is_type_only: true,
    })
    .unwrap();
    assert_eq!(
        map_edge_json,
        serde_json::json!({
            "id": "file:a.ts->file:b.ts#type",
            "source": "file:a.ts", "target": "file:b.ts", "names": ["Foo"],
            "mode": "lazy", "isTypeOnly": true
        })
    );
    let export_json = serde_json::to_value(ExportEntry {
        node_id: Some("a.ts::Foo".into()),
        label: "Foo".into(),
        kind: maintrail_core::NodeKind::TypeAlias,
        archetype: None,
        archetype_confidence: None,
        is_default: false,
        is_type_only: true,
        is_ambient: false,
        from_path: Some("b.ts".into()),
        original_name: Some("OrigFoo".into()),
        line: Some(3),
        target_node_id: None,
        target_path: None,
        chain: Vec::new(),
        chain_unresolved: false,
    })
    .unwrap();
    assert_eq!(
        export_json,
        serde_json::json!({
            "nodeId": "a.ts::Foo",
            "label": "Foo",
            "kind": "typeAlias",
            "isDefault": false,
            "isTypeOnly": true,
            "isAmbient": false,
            "fromPath": "b.ts",
            "originalName": "OrigFoo",
            "line": 3
        })
    );
}

#[test]
fn implicit_is_type_only_side_effect_mixed_and_ambiguous_flagging() {
    use maintrail_core::ImportMode;
    let dir = TempDir::new().unwrap();
    for (p, c) in [
        ("src/setup.ts", "export function init() {}\ninit();\n"),
        (
            "src/user.ts",
            "export interface User { id: string; }\n\
             export type UserRole = 'admin' | 'member';\n\
             export function formatUser(u: User): string { return u.id; }\n",
        ),
        (
            "src/private_shadow.ts",
            "export interface Shadowed { id: string; }\nfunction Shadowed() {}\n",
        ),
        (
            "src/merged.ts",
            "export interface Merged { id: string; }\nexport function Merged() {}\n",
        ),
        ("src/klass.ts", "export class Box {}\n"),
        ("src/type_barrel.ts", "export type { Box } from './klass';\n"),
        ("src/star_a.ts", "export const dup = 1;\n"),
        ("src/star_b.ts", "export const dup = 2;\n"),
        (
            "src/star_barrel.ts",
            "export * from './star_a';\nexport * from './star_b';\n",
        ),
        ("src/only_type.ts", "export interface OnlyType { x: number; }\n"),
        (
            "src/index.ts",
            "import './setup';\n\
             import { User, formatUser } from './user';\n\
             import { Shadowed } from './private_shadow';\n\
             import { Merged } from './merged';\n\
             import { Box } from './type_barrel';\n\
             import { Missing } from './user';\n\
             import { dup } from './star_barrel';\n\
             import type { OnlyType } from './only_type';\n\
             export const loadType = () => import('./only_type');\n\
             export function run(u: User, m: Merged, b: Box, o: OnlyType) {\n\
               return formatUser(u) + String(Missing) + String(dup);\n\
             }\n",
        ),
    ] {
        let full = dir.path().join(p);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, c).unwrap();
    }
    let a = analyze(dir.path(), &HeuristicResolver);
    let imp = |src: &str, tgt: &str, is_type: bool| {
        a.imports
            .edges
            .iter()
            .find(|e| e.source == src && e.target == tgt && e.is_type_only == is_type)
    };
    // Side-effect import is value / static with empty names.
    let setup = imp("src/index.ts", "src/setup.ts", false).expect("side-effect edge");
    assert_eq!(setup.mode, ImportMode::Static);
    assert!(setup.names.is_empty());

    // Mixed untagged import splits cleanly into value (`formatUser`) + implicit type-only (`User`).
    let user_val = imp("src/index.ts", "src/user.ts", false).expect("value edge to user.ts");
    assert!(user_val.names.contains(&"formatUser".to_string()));
    assert!(!user_val.names.contains(&"User".to_string()));
    let user_ty = imp("src/index.ts", "src/user.ts", true).expect("implicit type-only edge to user.ts");
    assert_eq!(user_ty.names, vec!["User".to_string()]);
    assert_eq!(user_ty.mode, ImportMode::Static);

    // Declaration merging stays value; unexported private helper does not turn exported interface into value.
    assert!(imp("src/index.ts", "src/merged.ts", false).is_some());
    assert!(imp("src/index.ts", "src/merged.ts", true).is_none());
    assert!(imp("src/index.ts", "src/private_shadow.ts", true).is_some());
    assert!(imp("src/index.ts", "src/private_shadow.ts", false).is_none());

    // Explicit `export type { Box }` in barrel makes consumer edge type-only.
    assert!(imp("src/index.ts", "src/klass.ts", true).is_some());
    assert!(imp("src/index.ts", "src/klass.ts", false).is_none());

    // Static type-only + dynamic lazy value stay two separate edges.
    let ot_ty = imp("src/index.ts", "src/only_type.ts", true).expect("type-only edge");
    assert_eq!(ot_ty.mode, ImportMode::Static);
    let ot_val = imp("src/index.ts", "src/only_type.ts", false).expect("lazy value edge");
    assert_eq!(ot_val.mode, ImportMode::Lazy);

    // Unresolved (`Missing`) and ambiguous `export *` (`dup`) stay value and are flagged for Pass 2 LSP.
    assert!(user_val.names.contains(&"Missing".to_string()));
    let amb: Vec<(&str, &str)> = a
        .imports
        .ambiguous_imports
        .iter()
        .map(|b| (b.specifier.as_str(), b.name.as_str()))
        .collect();
    assert!(amb.contains(&("./user", "Missing")), "{amb:#?}");
    assert!(amb.contains(&("./star_barrel", "dup")), "{amb:#?}");
    assert!(
        a.imports
            .ambiguous_imports
            .iter()
            .all(|b| b.position.is_some()),
        "{:#?}",
        a.imports.ambiguous_imports
    );

    // The overview keeps both edges of a pair, and marks what has no value edge.
    let ov = a.overview(&[]);
    let user: Vec<bool> = ov
        .edges
        .iter()
        .filter(|e| e.target == "file:src/user.ts")
        .map(|e| e.is_type_only)
        .collect();
    assert_eq!(user, vec![false, true]);
    assert!(!map_node(&ov, "file:src/user.ts").type_only);
    assert!(map_node(&ov, "file:src/klass.ts").type_only);

    // With verbatimModuleSyntax: true, untagged `User` stays value and nothing is flagged.
    fs::write(
        dir.path().join("tsconfig.json"),
        "{ \"compilerOptions\": { \"verbatimModuleSyntax\": true } }",
    )
    .unwrap();
    let vms = analyze(dir.path(), &HeuristicResolver);
    assert!(
        vms.imports
            .edges
            .iter()
            .any(|e| e.source == "src/index.ts"
                && e.target == "src/user.ts"
                && !e.is_type_only
                && e.names.contains(&"User".to_string())),
        "{:#?}",
        vms.imports.edges
    );
    assert!(
        vms.imports.ambiguous_imports.is_empty(),
        "verbatimModuleSyntax: true must not queue untagged bindings: {:#?}",
        vms.imports.ambiguous_imports
    );
}

#[test]
fn barrel_following_preserves_direct_edges_and_marks_reached_barrels_only_from_reached_sources() {
    let dir = TempDir::new().unwrap();
    for (p, c) in [
        ("src/index.ts", "import { greet } from './outer';\ngreet();\n"),
        ("src/outer/index.ts", "export * from '../inner';\n"),
        ("src/inner/index.ts", "export { greet } from '../impl';\n"),
        ("src/impl.ts", "export function greet() {}\n"),
        ("src/dead.ts", "import { dead } from './dead_barrel';\ndead();\n"),
        ("src/dead_barrel/index.ts", "export { dead } from '../dead_impl';\n"),
        ("src/dead_impl.ts", "export function dead() {}\n"),
        ("src/spec.test.ts", "import { t } from './test_barrel/barrel';\nt();\n"),
        ("src/test_barrel/barrel.ts", "export { t } from '../test_impl';\n"),
        ("src/test_impl.ts", "export function t() {}\n"),
    ] {
        let full = dir.path().join(p);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, c).unwrap();
    }
    let a = analyze(dir.path(), &HeuristicResolver);
    // Default structural edge follows barrels straight to definer.
    assert!(
        a.imports
            .edges
            .iter()
            .any(|e| e.source == "src/index.ts" && e.target == "src/impl.ts"),
        "{:#?}",
        a.imports.edges
    );
    assert!(
        !a.imports
            .edges
            .iter()
            .any(|e| e.source == "src/index.ts" && e.target == "src/outer/index.ts"),
        "barrel-following must stay direct: {:#?}",
        a.imports.edges
    );
    // Multi-hop barrels imported by a reached file are reached.
    assert!(a.file_details("src/outer/index.ts").unwrap().reached);
    assert!(a.file_details("src/inner/index.ts").unwrap().reached);
    assert!(a.file_details("src/impl.ts").unwrap().reached);
    // Barrels imported only by unreached files or tests stay unreached.
    assert!(!a.file_details("src/dead_barrel/index.ts").unwrap().reached);
    assert!(!a.file_details("src/test_barrel/barrel.ts").unwrap().reached);
}

fn temp_project(files: &[(&str, &str)]) -> (TempDir, Analysis) {
    let dir = TempDir::new().unwrap();
    for (p, c) in files {
        let full = dir.path().join(p);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, c).unwrap();
    }
    let a = analyze(dir.path(), &HeuristicResolver);
    (dir, a)
}

#[test]
fn nextjs_app_router_splits_reachability_and_overview_roots_with_collapsed_fallback() {
    let (_d, a) = temp_project(&[
        (
            "app/layout.tsx",
            "import { Nav } from '../components/Nav';\n\
             export default function RootLayout({ children }: any) { return <Nav>{children}</Nav>; }\n",
        ),
        (
            "app/page.tsx",
            "import { Hero } from '../components/Hero';\n\
             export default function HomePage() { return <Hero />; }\n",
        ),
        (
            "app/dashboard/page.tsx",
            "export default function DashboardPage() { return <div />; }\n",
        ),
        (
            "app/api/users/route.ts",
            "import { listUsers } from '../../../lib/users';\n\
             export async function GET() { return listUsers(); }\n",
        ),
        (
            "components/Nav.tsx",
            "export function Nav({ children }: any) { return <nav>{children}</nav>; }\n",
        ),
        ("components/Hero.tsx", "export function Hero() { return <h1 />; }\n"),
        ("components/Unused.tsx", "export function Unused() { return <p />; }\n"),
        ("lib/users.ts", "export function listUsers() { return []; }\n"),
        (
            "app/page.test.tsx",
            "import { Unused } from '../components/Unused';\n\
             it('renders unused', () => { Unused(); });\n",
        ),
    ]);

    assert_eq!(a.file_details("app/layout.tsx").unwrap().role, Role::Layout);
    assert_eq!(a.file_details("app/page.tsx").unwrap().role, Role::Page);
    assert_eq!(
        a.file_details("app/dashboard/page.tsx").unwrap().role,
        Role::Page
    );
    assert_eq!(
        a.file_details("app/api/users/route.ts").unwrap().role,
        Role::Router
    );

    for reached_path in [
        "app/layout.tsx",
        "app/page.tsx",
        "app/dashboard/page.tsx",
        "app/api/users/route.ts",
        "components/Nav.tsx",
        "components/Hero.tsx",
        "lib/users.ts",
    ] {
        assert!(
            a.file_details(reached_path).unwrap().reached,
            "{reached_path} should be reached"
        );
    }
    assert!(!a.file_details("components/Unused.tsx").unwrap().reached);
    assert!(!a.file_details("app/page.test.tsx").unwrap().reached);

    // No single root entry -> overview collapses route/page files into `dir:app`.
    let view = a.overview(&[]);
    let nodes = ids(&view);
    assert!(nodes.contains(&"dir:app"), "{nodes:#?}");
    assert!(
        !nodes.iter().any(|n| n.starts_with("file:app/")),
        "must not dump route/page files directly onto overview: {nodes:#?}"
    );
    assert!(edge(&view, "dir:app", "dir:components").is_some(), "{:#?}", view.edges);
    assert!(edge(&view, "dir:app", "dir:lib").is_some(), "{:#?}", view.edges);

    // Expanding `dir:app` reveals its route/page/layout files.
    let expanded = a.overview(&["dir:app".to_string()]);
    let exp_ids = ids(&expanded);
    assert!(exp_ids.contains(&"file:app/layout.tsx"), "{exp_ids:#?}");
    assert!(exp_ids.contains(&"file:app/page.tsx"), "{exp_ids:#?}");
    assert!(exp_ids.contains(&"file:app/dashboard/page.tsx"), "{exp_ids:#?}");
    assert!(exp_ids.contains(&"file:app/api/users/route.ts"), "{exp_ids:#?}");
    assert!(!exp_ids.contains(&"file:app/page.test.tsx"), "{exp_ids:#?}");
    let layout_node = expanded
        .nodes
        .iter()
        .find(|n| n.id == "file:app/layout.tsx")
        .unwrap();
    assert_eq!(layout_node.parent_id.as_deref(), Some("dir:app"));
    assert_eq!(layout_node.role, Role::Layout);
}

#[test]
fn nextjs_pages_router_uses_collapsed_pages_folder_and_keeps_page_roles() {
    let (_d, a) = temp_project(&[
        (
            "pages/index.tsx",
            "import { Header } from '../components/Header';\n\
             export default function Index() { return <Header />; }\n",
        ),
        (
            "pages/about.tsx",
            "export default function About() { return <main />; }\n",
        ),
        (
            "pages/api/health.ts",
            "export default function handler(req: any, res: any) { res.end('ok'); }\n",
        ),
        (
            "components/Header.tsx",
            "export function Header() { return <header />; }\n",
        ),
    ]);

    assert_eq!(a.file_details("pages/index.tsx").unwrap().role, Role::Page);
    assert_eq!(a.file_details("pages/about.tsx").unwrap().role, Role::Page);
    assert_eq!(
        a.file_details("pages/api/health.ts").unwrap().role,
        Role::Api
    );
    assert!(a.file_details("pages/index.tsx").unwrap().reached);
    assert!(a.file_details("pages/about.tsx").unwrap().reached);
    assert!(a.file_details("pages/api/health.ts").unwrap().reached);
    assert!(a.file_details("components/Header.tsx").unwrap().reached);

    let view = a.overview(&[]);
    let nodes = ids(&view);
    assert!(nodes.contains(&"dir:pages"), "{nodes:#?}");
    assert!(
        !nodes.contains(&"file:pages/index.tsx"),
        "pages/index.tsx must not become top-level overview Entry: {nodes:#?}"
    );
    assert!(edge(&view, "dir:pages", "dir:components").is_some(), "{:#?}", view.edges);
}

#[test]
fn shape_precedence_pure_and_mixed_barrels_and_declaration_only_type_files() {
    let (_d, a) = temp_project(&[
        (
            "src/index.ts",
            "import { UserCard } from './components';\n\
             import type { User } from './services/contracts';\n\
             import { mixedFn } from './services/mixed';\n\
             import { cfg } from './config';\n\
             UserCard({ name: 'a' });\n\
             mixedFn();\n\
             console.log(cfg);\n\
             export const useU = (u: User) => u;\n",
        ),
        (
            "src/components/index.ts",
            "\"use client\";\n\
             // pure re-export barrel\n\
             export { UserCard } from './UserCard';\n\
             export type { UserCardProps } from './UserCard';\n",
        ),
        (
            "src/components/UserCard.tsx",
            "export interface UserCardProps { name: string }\n\
             export function UserCard(props: UserCardProps) { return props.name; }\n",
        ),
        (
            "src/components/index.test.ts",
            "import { UserCard } from './index';\n\
             it('works', () => { UserCard({ name: 't' }); });\n",
        ),
        (
            "src/services/contracts.ts",
            "// declaration-only file inside services/\n\
             export interface User { id: string }\n\
             export type RoleName = 'admin' | 'member';\n\
             export declare const VERSION: string;\n",
        ),
        (
            "src/services/mixed.ts",
            "export { UserCard } from '../components/UserCard';\n\
             export function mixedFn() { return 1; }\n",
        ),
        ("src/services/empty_comments.ts", "// just a comment\n"),
        (
            "src/services/side_effect_barrel.ts",
            "import './mixed';\n\
             export { UserCard } from '../components/UserCard';\n",
        ),
        (
            "src/types/runtime.ts",
            "export function makeId() { return '1'; }\n",
        ),
        (
            "src/config.ts",
            "export const cfg = { port: 3000 };\n",
        ),
        (
            "src/ambient.d.ts",
            "declare module 'virtual:foo' { export const bar: string; }\n",
        ),
        (
            "src/import_then_export_barrel.ts",
            "import { UserCard } from './components/UserCard';\n\
             export { UserCard };\n",
        ),
        (
            "src/type_only_barrel.ts",
            "export type { User } from './services/contracts';\n",
        ),
    ]);

    // Pure barrel beats `components/` folder, tracks non-test literal importers, and stays reached.
    let barrel = a.file_details("src/components/index.ts").unwrap();
    assert_eq!(barrel.role, Role::Barrel);
    assert_eq!(barrel.literal_importer_count, Some(1));
    assert!(barrel.reached);

    // Import-then-export pure barrel and pure type re-export barrel are also Role::Barrel.
    let ite = a.file_details("src/import_then_export_barrel.ts").unwrap();
    assert_eq!(ite.role, Role::Barrel);
    assert_eq!(ite.literal_importer_count, Some(0));
    assert!(!ite.reached);
    assert_eq!(
        a.file_details("src/type_only_barrel.ts").unwrap().role,
        Role::Barrel
    );

    // Declaration-only `.ts` file beats `services/` folder and is reached via `import type`.
    let contracts = a.file_details("src/services/contracts.ts").unwrap();
    assert_eq!(contracts.role, Role::Types);
    assert_eq!(contracts.literal_importer_count, None);
    assert!(contracts.reached);
    assert_eq!(contracts.type_importer_count, 2);

    // Mixed barrel, comment-only file, and side-effect import file keep folder role.
    assert_eq!(a.file_details("src/services/mixed.ts").unwrap().role, Role::Service);
    assert_eq!(
        a.file_details("src/services/mixed.ts")
            .unwrap()
            .literal_importer_count,
        None
    );
    assert_eq!(
        a.file_details("src/services/empty_comments.ts").unwrap().role,
        Role::Service
    );
    assert_eq!(
        a.file_details("src/services/side_effect_barrel.ts").unwrap().role,
        Role::Service
    );

    // Runtime file inside `types/` falls back to folder role; runtime `config.ts` stays Config.
    assert_eq!(a.file_details("src/types/runtime.ts").unwrap().role, Role::Types);
    assert_eq!(a.file_details("src/config.ts").unwrap().role, Role::Config);

    // Unimported ambient `.d.ts` is factually unreached and excluded from `unreached_count`.
    let ambient = a.file_details("src/ambient.d.ts").unwrap();
    assert_eq!(ambient.role, Role::Types);
    assert!(!ambient.reached);
    // In `src/`, direct files are: index.ts (reached), config.ts (reached),
    // ambient.d.ts (excluded), import_then_export_barrel.ts (unreached), type_only_barrel.ts (unreached),
    // plus sub-folders (components/index.test.ts excluded, empty_comments.ts, side_effect_barrel.ts, types/runtime.ts).
    let services = a.folder_details("src/services");
    assert_eq!(services.unreached_count, 2);
    let src_folder = a.folder_details("src");
    assert_eq!(src_folder.unreached_count, 5);

    // Folder view always keeps in-folder barrel and types files visible.
    let comp_view = a.folder_view("src/components");
    assert!(ids(&comp_view).contains(&"file:src/components/index.ts"));
    let svc_view = a.folder_view("src/services");
    assert!(ids(&svc_view).contains(&"file:src/services/contracts.ts"));
}

#[test]
fn exports_list_true_public_exports_reexports_aliases_and_wildcards_sorted() {
    use maintrail_core::NodeKind;
    let (_d, a) = temp_project(&[
        (
            "src/a.ts",
            "export interface Foo { id: string }\n\
             export function helper() { return 1; }\n\
             export const val = 2;\n\
             export default function mainA() {}\n\
             function privateFn() {}\n\
             it('ignored test', () => { privateFn(); });\n",
        ),
        (
            "src/b.ts",
            "export const z = 1;\nexport const y = 2;\n",
        ),
        ("src/c.ts", "export function cFn() {}\n"),
        (
            "src/express.ts",
            "import express from 'express';\n\
             const app = express();\n\
             app.get('/health', () => {});\n\
             function localSecret() {}\n\
             export function exportedLocal() { return localSecret(); }\n\
             export { exportedLocal as renamedLocal };\n",
        ),
        (
            "src/barrel.ts",
            "import { helper as h } from './a';\n\
             import type { Foo as F } from './a';\n\
             import { z } from './b';\n\
             export { h as renamedHelper };\n\
             export { z };\n\
             export type { F as AliasedFoo };\n\
             export { val, val as vAlias } from './a';\n\
             export { default as MainA } from './a';\n\
             export type { Foo as BarFoo } from './a';\n\
             export * from './b';\n\
             export * as cNs from './c';\n\
             export * from 'external-pkg';\n\
             export function localFn() {}\n\
             export { localFn as localAlias };\n\
             function unexported() {}\n",
        ),
        (
            "src/consumer.ts",
            "import { helper, type Foo } from './a';\n\
             export const lazyA = () => import('./a');\n\
             helper();\n\
             export type Use = Foo;\n",
        ),
    ]);

    let exp_a = a.file_details("src/a.ts").unwrap();
    let labels_a: Vec<(&str, bool)> = exp_a
        .exports
        .iter()
        .map(|e| (e.label.as_str(), e.is_default))
        .collect();
    assert_eq!(
        labels_a,
        vec![
            ("Foo", false),
            ("helper", false),
            ("mainA", true),
            ("val", false),
        ]
    );

    let express = a.file_details("src/express.ts").unwrap();
    let express_labels: Vec<&str> = express.exports.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(express_labels, vec!["exportedLocal", "renamedLocal"]);
    let renamed_local = express
        .exports
        .iter()
        .find(|e| e.label == "renamedLocal")
        .unwrap();
    assert_eq!(renamed_local.from_path, None);
    assert_eq!(renamed_local.original_name.as_deref(), Some("exportedLocal"));
    assert!(renamed_local.node_id.is_some());

    let barrel = a.file_details("src/barrel.ts").unwrap();
    let summary: Vec<(
        &str,
        Option<&str>,
        Option<&str>,
        NodeKind,
        bool,
        bool,
    )> = barrel
        .exports
        .iter()
        .map(|e| {
            (
                e.label.as_str(),
                e.from_path.as_deref(),
                e.original_name.as_deref(),
                e.kind,
                e.is_type_only,
                e.node_id.is_some(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            ("localAlias", None, Some("localFn"), NodeKind::Function, false, true),
            ("localFn", None, None, NodeKind::Function, false, true),
            ("*", Some("src/b.ts"), None, NodeKind::Module, false, false),
            ("*", Some("external-pkg"), None, NodeKind::Module, false, false),
            ("AliasedFoo", Some("src/a.ts"), Some("Foo"), NodeKind::Interface, true, false),
            ("BarFoo", Some("src/a.ts"), Some("Foo"), NodeKind::Interface, true, false),
            ("cNs", Some("src/c.ts"), Some("*"), NodeKind::Module, false, false),
            ("MainA", Some("src/a.ts"), Some("default"), NodeKind::Function, false, false),
            ("renamedHelper", Some("src/a.ts"), Some("helper"), NodeKind::Function, false, false),
            ("val", Some("src/a.ts"), None, NodeKind::Value, false, false),
            ("vAlias", Some("src/a.ts"), Some("val"), NodeKind::Value, false, false),
            ("z", Some("src/b.ts"), None, NodeKind::Value, false, false),
        ]
    );

    // Split import/importer counts and (source, target, is_type_only) edge merging.
    let consumer = a.file_details("src/consumer.ts").unwrap();
    assert_eq!(consumer.value_import_count, 1);
    assert_eq!(consumer.type_import_count, 1);
    let pair: Vec<_> = a
        .imports
        .edges
        .iter()
        .filter(|e| e.source == "src/consumer.ts" && e.target == "src/a.ts")
        .collect();
    assert_eq!(pair.len(), 2, "{pair:#?}");
    let val_edge = pair.iter().find(|e| !e.is_type_only).unwrap();
    let ty_edge = pair.iter().find(|e| e.is_type_only).unwrap();
    assert_eq!(val_edge.mode, maintrail_core::ImportMode::Mixed);
    assert_eq!(ty_edge.mode, maintrail_core::ImportMode::Static);
}

fn map_node<'a>(view: &'a MapView, id: &str) -> &'a maintrail_core::structure::MapNode {
    view.nodes
        .iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("{id} in {:#?}", ids(view)))
}

fn type_only_edge(view: &MapView, from: &str, to: &str) -> bool {
    view.edges
        .iter()
        .any(|e| e.source == from && e.target == to && e.is_type_only)
}

const TYPE_IMPORTS: &[(&str, &str)] = &[
    (
        "src/main.ts",
        "import { save } from './lib/save';\n\
         import type { User } from './lib/user.types';\n\
         import type { Clock } from './lib/clock';\n\
         import type { Env } from './contracts/env';\n\
         save();\n\
         export type Boot = [User, Clock, Env];\n",
    ),
    (
        "src/lib/save.ts",
        "import type { User } from './user.types';\n\
         export function save(u?: User) { return u; }\n",
    ),
    ("src/lib/user.types.ts", "export interface User { id: string }\n"),
    (
        "src/lib/clock.ts",
        "import { tick } from '../time/tick';\n\
         export interface Clock { now: number }\n\
         export const start = () => tick();\n",
    ),
    ("src/lib/unused.ts", "export const unused = 1;\n"),
    ("src/contracts/env.ts", "export interface Env { mode: string }\n"),
    ("src/time/tick.ts", "export function tick() {}\n"),
];

#[test]
fn overview_marks_what_only_type_only_imports_bring_in() {
    let (_d, a) = temp_project(TYPE_IMPORTS);
    let view = a.overview(&[]);
    // `lib` is also imported for its values, `contracts` is not.
    assert!(!map_node(&view, "dir:src/lib").type_only);
    assert!(map_node(&view, "dir:src/contracts").type_only);
    assert!(type_only_edge(&view, "file:src/main.ts", "dir:src/lib"));
    assert!(type_only_edge(&view, "file:src/main.ts", "dir:src/contracts"));

    let view = a.overview(&["dir:src/lib".to_string(), "file:src/lib/clock.ts".to_string()]);
    assert!(!map_node(&view, "file:src/lib/save.ts").type_only);
    assert!(map_node(&view, "file:src/lib/user.types.ts").type_only);
    assert!(map_node(&view, "file:src/lib/clock.ts").type_only);
    // What a type-only file goes on to import is only there because of it.
    assert!(map_node(&view, "dir:src/time").type_only);
    // With "Types" on, only `unused` is left; off, `clock` hides too, and the types file goes uncounted.
    let more = map_node(&view, "more:src/lib");
    assert_eq!((more.file_count, more.file_count_types_off), (1, Some(2)));
}

#[test]
fn more_counts_leave_out_types_files_and_see_into_nested_open_folders() {
    let counts = |view: &MapView, id: &str| {
        let more = map_node(view, id);
        (more.file_count, more.file_count_types_off)
    };
    // `save` is not opened, so nothing shown reaches the types file: opening `save` would not show it either.
    let (_d, a) = temp_project(&[
        ("main.ts", "import { save } from './lib/save';\nsave();\n"),
        (
            "lib/save.ts",
            "import type { User } from './user.types';\nexport function save(u?: User) { return u; }\n",
        ),
        ("lib/user.types.ts", "export interface User { id: string }\n"),
    ]);
    assert_eq!(counts(&a.overview(&["dir:lib".to_string()]), "more:lib"), (1, Some(0)));

    // `a/b` goes with its only file, which is still one of the files of `a`.
    let (_d, a) = temp_project(&[
        ("main.ts", "import { x } from './a/x';\nx();\n"),
        ("a/x.ts", "import type { T } from './b/t';\nexport function x(t?: T) { return t; }\n"),
        ("a/b/t.ts", "export class T {}\n"),
    ]);
    let open = ["dir:a", "file:a/x.ts", "dir:a/b"].map(String::from);
    assert_eq!(counts(&a.overview(&open), "more:a"), (0, Some(1)));
}

#[test]
fn a_type_only_import_does_not_change_how_value_imports_are_drawn() {
    let (_d, a) = temp_project(&[
        (
            "main.ts",
            "import { a, type A } from './svc/a';\na();\nexport type Y = A;\n",
        ),
        (
            "svc/server.ts",
            "import type { A } from './a';\nimport { b } from './b';\nb();\nexport type X = A;\n",
        ),
        ("svc/a.ts", "export interface A { n: 1 }\nexport function a() {}\n"),
        ("svc/b.ts", "export function b() {}\n"),
    ]);
    let view = a.overview(&[]);
    // `main` still points at the folder, though a sibling's type import draws the file itself.
    let from_main: Vec<(&str, bool)> = view
        .edges
        .iter()
        .filter(|e| e.source == "file:main.ts")
        .map(|e| (e.target.as_str(), e.is_type_only))
        .collect();
    assert_eq!(from_main, vec![("dir:svc", false), ("dir:svc", true)]);
    assert!(!map_node(&view, "dir:svc").type_only);
    assert!(type_only_edge(&view, "file:svc/server.ts", "file:svc/a.ts"));
    assert!(map_node(&view, "file:svc/a.ts").type_only);
}

#[test]
fn folder_view_marks_only_outside_folders_as_type_only() {
    let (_d, a) = temp_project(TYPE_IMPORTS);
    let view = a.folder_view("src/lib");
    assert!(type_only_edge(&view, "file:src/lib/save.ts", "file:src/lib/user.types.ts"));
    // A member stays, whoever imports it.
    assert!(!map_node(&view, "file:src/lib/user.types.ts").type_only);
    assert!(!map_node(&view, "dir:src/time").type_only);
    let view = a.folder_view("src/contracts");
    let main = map_node(&view, "dir:src");
    assert!(main.outside && main.type_only);
}

#[test]
fn folder_view_flags_unreached_members_but_not_ambient_test_or_outside_ones() {
    let (_d, a) = temp_project(&[
        ("src/main.ts", "import { used } from './lib/used';\nused();\n"),
        ("src/lib/used.ts", "export function used() {}\n"),
        ("src/lib/orphan.ts", "import { far } from '../far/far';\nexport const o = far;\n"),
        ("src/lib/globals.d.ts", "declare const X: number;\n"),
        ("src/lib/used.test.ts", "import { used } from './used';\nit('x', () => { used(); });\n"),
        ("src/lib/dead/a.ts", "export const a = 1;\n"),
        ("src/lib/ambient/env.d.ts", "declare const Y: number;\n"),
        ("src/far/far.ts", "export const far = 1;\n"),
    ]);
    let view = a.folder_view("src/lib");
    let flagged: Vec<&str> = view
        .nodes
        .iter()
        .filter(|n| n.unreached)
        .map(|n| n.id.as_str())
        .collect();
    assert_eq!(flagged, vec!["dir:src/lib/dead", "file:src/lib/orphan.ts"]);
    assert!(map_node(&view, "dir:src/far").outside);
}

#[test]
fn cards_carry_the_file_directive_and_a_summary_line() {
    use maintrail_core::Directive;
    let (_d, a) = temp_project(&[
        (
            "src/ui/Card.tsx",
            "\"use client\";\n\
             import { fmt } from '../lib/fmt';\n\
             import type { Id } from '../lib/types';\n\
             export function Card(p: { id: Id }) { return fmt(p.id); }\n\
             export const Small = () => null;\n",
        ),
        ("src/ui/index.ts", "export { Card } from './Card';\nexport * from './Row';\nexport { Small } from './Card';\n"),
        ("src/ui/Row.tsx", "export function Row() { return null; }\n"),
        ("src/lib/fmt.ts", "export function fmt(x: string) { return x; }\n"),
        ("src/lib/types.ts", "export type Id = string;\nexport interface Named { name: string }\n"),
        ("src/lib/date.service.ts", "export function now() { return 0; }\n"),
        ("src/lib/time.service.ts", "export function then() { return 0; }\n"),
        ("src/lib/setup.ts", "console.log('up');\n"),
        ("src/globals.d.ts", "declare const X: number;\n"),
    ]);
    let ui = a.folder_view("src/ui");
    assert_eq!(map_node(&ui, "file:src/ui/Card.tsx").directive, Some(Directive::Client));
    assert_eq!(map_node(&ui, "file:src/ui/Row.tsx").directive, None);
    let tree = a.project_tree();
    let in_tree = |p: &str| tree.iter().find(|e| e.path == p).unwrap().directive;
    assert_eq!(in_tree("src/ui/Card.tsx"), Some(Directive::Client));
    assert_eq!(in_tree("src/ui/Row.tsx"), None);
    let summary = |view: &MapView, id: &str| map_node(view, id).summary.clone().unwrap_or_default();
    // Type-only imports are no dependency to count while "Types" is off.
    assert_eq!(summary(&ui, "file:src/ui/Card.tsx"), "2 exports · 1 dep");
    assert_eq!(summary(&ui, "file:src/ui/index.ts"), "re-export barrel · 2 modules");
    let lib = a.folder_view("src/lib");
    assert_eq!(summary(&lib, "file:src/lib/types.ts"), "2 types");
    assert_eq!(map_node(&lib, "file:src/lib/setup.ts").summary, None);
    let src = a.folder_view("src");
    assert_eq!(summary(&src, "file:src/globals.d.ts"), "ambient declarations");
    // A folder names its commonest roles, unless its own role already says it all.
    assert_eq!(summary(&src, "dir:src/lib"), "5 files · 2 service, 2 other");
    let (_d, a) = temp_project(&[
        ("services/a.ts", "export const a = 1;\n"),
        ("services/b.ts", "export const b = 1;\n"),
    ]);
    assert_eq!(summary(&a.folder_view(""), "dir:services"), "2 files");
}

#[test]
fn reexport_entries_trace_target_declaration_chain_and_unresolved_stop() {
    let (_d, a) = temp_project(&[
        ("src/ui/Button.tsx", "export function Button() { return null; }\n"),
        ("src/ui/index.ts", "export { Button } from './Button';\n"),
        ("src/mid.ts", "export { Missing } from './nowhere';\n"),
        (
            "src/index.ts",
            "export { Button } from './ui';\n\
             export * from './ui/Button';\n\
             export * from 'react';\n\
             export { Missing } from './mid';\n",
        ),
    ]);
    let view = a.file_view("src/index.ts");
    let button = view.re_exports.iter().find(|e| e.label == "Button").unwrap();
    assert_eq!(button.from_path.as_deref(), Some("src/ui/index.ts"));
    assert_eq!(button.target_node_id.as_deref(), Some("src/ui/Button.tsx::Button"));
    assert_eq!(button.target_path.as_deref(), Some("src/ui/Button.tsx"));
    assert_eq!(
        button.chain,
        vec!["src/index.ts", "src/ui/index.ts", "src/ui/Button.tsx"]
    );
    assert!(!button.chain_unresolved);

    let star = view
        .re_exports
        .iter()
        .find(|e| e.label == "*" && e.from_path.as_deref() == Some("src/ui/Button.tsx"))
        .unwrap();
    assert_eq!(star.target_node_id, None);
    assert_eq!(star.target_path.as_deref(), Some("src/ui/Button.tsx"));
    assert_eq!(star.chain, vec!["src/index.ts", "src/ui/Button.tsx"]);
    assert!(!star.chain_unresolved);

    let lib = view
        .re_exports
        .iter()
        .find(|e| e.from_path.as_deref() == Some("react"))
        .unwrap();
    assert_eq!(lib.target_node_id, None);
    assert_eq!(lib.target_path, None);
    assert!(lib.chain.is_empty());
    assert!(!lib.chain_unresolved);

    let missing = view.re_exports.iter().find(|e| e.label == "Missing").unwrap();
    assert_eq!(missing.target_node_id, None);
    assert_eq!(missing.target_path.as_deref(), Some("src/mid.ts"));
    assert_eq!(missing.chain, vec!["src/index.ts", "src/mid.ts"]);
    assert!(missing.chain_unresolved);
}

#[test]
fn symbol_details_includes_owned_methods_of_a_type() {
    let (_d, a) = temp_project(&[(
        "src/repo.rs",
        "pub struct Repo {}\nimpl Repo { pub fn save(&self) {} }\n",
    )]);
    let details = a.graph.symbol_details("src/repo.rs::Repo").unwrap();
    assert!(details.nodes.iter().any(|n| n.id == "src/repo.rs::Repo"));
    assert!(
        details
            .nodes
            .iter()
            .any(|n| n.kind == maintrail_core::NodeKind::Method && n.parent_id.as_deref() == Some("src/repo.rs::Repo")),
        "expected owned method in {:?}",
        details.nodes
    );
}
