//! Project seam: `analyze(root, HeuristicResolver)` on a small Express +
//! React app — cross-file imports, routes, the React root and render edges.

use codegraph_core::{Analysis, EdgeKind, EntryKind, HeuristicResolver, analyze};
use std::collections::BTreeSet;
use tempfile::TempDir;

const FILES: &[(&str, &str)] = &[
    (
        "server/index.ts",
        "import express from 'express';\n\
         import { usersRouter } from './routes/users';\n\
         import { log } from './util';\n\
         const app = express();\n\
         app.use('/users', usersRouter);\n\
         app.get('/health', (req, res) => { log('ok'); res.send('ok'); });\n\
         app.listen(3000);\n",
    ),
    (
        "server/routes/users.ts",
        "import { Router } from 'express';\n\
         import * as db from '../db';\n\
         import UserService from '../services/UserService';\n\
         export const usersRouter = Router();\n\
         usersRouter.get('/', async (req, res) => {\n\
           const service = new UserService();\n\
           res.json(await service.list());\n\
         });\n\
         usersRouter.post('/', createUser);\n\
         export function createUser(req, res) { db.insert(req.body); }\n",
    ),
    (
        "server/db/index.ts",
        "export function insert(row) { validate(row); }\nfunction validate(row) {}\n",
    ),
    (
        "server/services/UserService.ts",
        "export default class UserService {\n\
           constructor() { this.connect(); }\n\
           connect() {}\n\
           async list() { return this.query(); }\n\
           private query() { return []; }\n\
         }\n",
    ),
    (
        "server/util.js",
        "export const log = (m) => console.log(m);\n",
    ),
    (
        "web/main.tsx",
        "import { createRoot } from 'react-dom/client';\n\
         import App from './App';\n\
         createRoot(document.getElementById('root')!).render(<App />);\n",
    ),
    (
        "web/App.tsx",
        "import { Header } from './components';\n\
         import { List } from './components/List.js';\n\
         export default function App() {\n\
           return <main><Header /><List items={[]} /></main>;\n\
         }\n",
    ),
    ("web/components/index.ts", "export * from './Header';\n"),
    (
        "web/components/Header.tsx",
        "export function Header() { return <h1>{title()}</h1>; }\nfunction title() { return 'x'; }\n",
    ),
    (
        "web/components/List.tsx",
        "export const List = ({ items }) => <ul>{items.map(i => <Item key={i} />)}</ul>;\n\
         function Item() { return <li />; }\n",
    ),
    (
        "node_modules/lib/index.js",
        "export function hidden() { inner(); }\n",
    ),
    ("dist/bundle.js", "function bundled() { other(); }\n"),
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
fn node_modules_and_dist_are_never_scanned() {
    let (_dir, a) = fixture();
    assert!(
        a.project
            .files
            .iter()
            .all(|f| !f.file_path.starts_with("node_modules") && !f.file_path.starts_with("dist")),
    );
}

#[test]
fn imports_resolve_across_files() {
    let (_dir, a) = fixture();
    let edges = edges(&a);
    use EdgeKind::{Call, Instantiate, Render};
    for expected in [
        // Relative path with an extension to find (`./util` is `util.js`).
        edge("server/index.ts::GET /health", "server/util.js::log", Call),
        // A referenced handler, same file.
        edge(
            "server/routes/users.ts::POST /",
            "server/routes/users.ts::createUser",
            Call,
        ),
        // A namespace import of a directory's `index`.
        edge(
            "server/routes/users.ts::createUser",
            "server/db/index.ts::insert",
            Call,
        ),
        edge(
            "server/db/index.ts::insert",
            "server/db/index.ts::validate",
            Call,
        ),
        // A default-imported class: `new` reaches its constructor.
        edge(
            "server/routes/users.ts::GET /",
            "server/services/UserService.ts::UserService.constructor",
            Instantiate,
        ),
        edge(
            "server/routes/users.ts::GET /",
            "server/services/UserService.ts::UserService.list",
            Call,
        ),
        // `this.x()` is a sibling method.
        edge(
            "server/services/UserService.ts::UserService.constructor",
            "server/services/UserService.ts::UserService.connect",
            Call,
        ),
        edge(
            "server/services/UserService.ts::UserService.list",
            "server/services/UserService.ts::UserService.query",
            Call,
        ),
        // Default import, a barrel's `export *`, and a `.js` specifier for a `.tsx` file.
        edge("web/main.tsx::<module>", "web/App.tsx::App", Render),
        edge(
            "web/App.tsx::App",
            "web/components/Header.tsx::Header",
            Render,
        ),
        edge("web/App.tsx::App", "web/components/List.tsx::List", Render),
    ] {
        assert!(
            edges.contains(&expected),
            "missing {expected:?} in {edges:#?}"
        );
    }
    assert!(
        !edges
            .iter()
            .any(|(id, _)| id.contains("console") || id.contains("express")),
        "external calls drop: {edges:#?}"
    );
}

#[test]
fn entry_points_cover_modules_routes_and_the_react_root() {
    let (_dir, a) = fixture();
    let entries: BTreeSet<(String, EntryKind)> = a
        .graph
        .entry_points()
        .into_iter()
        .map(|n| (n.id.clone(), n.entry_kind.unwrap()))
        .collect();
    for expected in [
        ("server/index.ts::<module>", EntryKind::Module),
        ("server/index.ts::GET /health", EntryKind::Route),
        ("server/index.ts::USE /users", EntryKind::Route),
        ("server/routes/users.ts::GET /", EntryKind::Route),
        ("server/routes/users.ts::POST /", EntryKind::Route),
        ("web/main.tsx::<module>", EntryKind::Module),
        ("web/App.tsx::App", EntryKind::ReactRoot),
    ] {
        let expected = (expected.0.to_string(), expected.1);
        assert!(
            entries.contains(&expected),
            "missing {expected:?} in {entries:#?}"
        );
    }
}

#[test]
fn the_react_root_workflow_follows_render_edges_down_the_component_tree() {
    let (_dir, a) = fixture();
    let wf = a.graph.workflow("web/App.tsx::App", None).unwrap();
    let nodes: BTreeSet<&str> = wf.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(
        nodes,
        BTreeSet::from([
            "web/App.tsx::App",
            "web/components/Header.tsx::Header",
            "web/components/Header.tsx::title",
            "web/components/List.tsx::List",
            "web/components/List.tsx::Item",
        ])
    );
    let item = wf
        .edges
        .iter()
        .find(|e| e.target == "web/components/List.tsx::Item")
        .unwrap();
    assert_eq!(item.edge_kind, EdgeKind::Render);
    assert_eq!(item.contexts, vec![codegraph_core::FlowContext::Loop]);
}

#[test]
fn a_route_workflow_reaches_the_database() {
    let (_dir, a) = fixture();
    let wf = a
        .graph
        .workflow("server/routes/users.ts::POST /", None)
        .unwrap();
    let nodes: BTreeSet<&str> = wf.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(
        nodes,
        BTreeSet::from([
            "server/routes/users.ts::POST /",
            "server/routes/users.ts::createUser",
            "server/db/index.ts::insert",
            "server/db/index.ts::validate",
        ])
    );
}

#[test]
fn tauri_invokes_reach_rust_commands() {
    let dir = TempDir::new().unwrap();
    for (rel, text) in [
        (
            "src/api.ts",
            "import { invoke } from '@tauri-apps/api/core';\nexport function entries() { return invoke('list_entry_points'); }\n",
        ),
        (
            "src-tauri/src/commands.rs",
            "#[tauri::command]\npub fn list_entry_points() -> Vec<u8> { Vec::new() }\nfn list_entry_points_helper() {}\n",
        ),
    ] {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let a = analyze(dir.path(), &HeuristicResolver);
    assert!(edges(&a).contains(&edge(
        "src/api.ts::entries",
        "src-tauri/src/commands.rs::list_entry_points",
        EdgeKind::Call
    )));
}

#[test]
fn rust_calls_never_resolve_to_typescript_symbols() {
    let dir = TempDir::new().unwrap();
    for (rel, text) in [
        ("src/main.rs", "fn main() { helper(); }\n"),
        ("src/helper.ts", "export function helper() {}\n"),
        ("web/a.ts", "export function caller() { only_rust(); }\n"),
        ("src/lib2.rs", "pub fn only_rust() {}\n"),
    ] {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let a = analyze(dir.path(), &HeuristicResolver);
    assert_eq!(edges(&a), BTreeSet::new());
}

#[test]
fn a_member_tag_resolves_by_its_last_segment() {
    let dir = TempDir::new().unwrap();
    for (rel, text) in [
        (
            "src/Layout.tsx",
            "export function Header() { return <h1 />; }\nexport const Layout = { Header };\n",
        ),
        (
            "src/Page.tsx",
            "import { Layout } from './Layout';\nexport function Page() { return <Layout.Header />; }\n",
        ),
    ] {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let a = analyze(dir.path(), &HeuristicResolver);
    assert!(edges(&a).contains(&edge(
        "src/Page.tsx::Page",
        "src/Layout.tsx::Header",
        EdgeKind::Render
    )));
}
