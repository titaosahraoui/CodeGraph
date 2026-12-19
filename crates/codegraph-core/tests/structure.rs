//! Structure seam: `analyze(root, HeuristicResolver)` over an Express-style
//! backend and a React front end, then the overview, folder, file views,
//! roles and project tree they produce.

use codegraph_core::structure::{MapNodeKind, MapView, Role};
use codegraph_core::{Analysis, HeuristicResolver, analyze};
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
) -> Option<&'a codegraph_core::structure::MapEdge> {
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
    // Libraries and type-only imports make no edge or node.
    assert!(
        !nodes
            .iter()
            .any(|n| n.contains("express") || n.contains("types"))
    );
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
    use codegraph_core::ImportMode;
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
            .any(|e| e.edge_kind == codegraph_core::EdgeKind::Render)
    );
    let header = a.file_view("web/components/Header.tsx");
    let rendered_by: Vec<&str> = header.incoming.iter().map(|n| n.label.as_str()).collect();
    assert!(rendered_by.contains(&"App") && rendered_by.contains(&"Admin"));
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
    assert_eq!((d.role, labels), (Role::Service, vec!["audit", "getAdmins"]));
    assert_eq!(d.value_importer_count, 2);
    assert_eq!(d.type_importer_count, 0);
    assert_eq!(d.literal_importer_count, None);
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
    use codegraph_core::ImportMode;
    use codegraph_core::structure::{ExportEntry, ImportEdge, MapEdge};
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
        kind: codegraph_core::NodeKind::TypeAlias,
        archetype: None,
        archetype_confidence: None,
        is_default: false,
        is_type_only: true,
        is_ambient: false,
        from_path: Some("b.ts".into()),
        original_name: Some("OrigFoo".into()),
        line: Some(3),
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
    use codegraph_core::ImportMode;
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

    // Default overview hides isTypeOnly edges.
    let ov = a.overview(&[]);
    assert!(ov.edges.iter().all(|e| !e.is_type_only), "{:#?}", ov.edges);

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
