//! Project seam: `analyze(root, HeuristicResolver)` on a small Express +
//! React app — cross-file imports, routes, the React root and render edges.

use maintrail_core::{Analysis, EdgeKind, EntryKind, HeuristicResolver, analyze};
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
    use EdgeKind::{Call, Instantiate, Render, Wire};
    for expected in [
        // Relative path with an extension to find (`./util` is `util.js`).
        edge("server/index.ts::GET /health", "server/util.js::log", Call),
        // A referenced handler, same file (Express route handler ref is `wire`, ADR 0005).
        edge(
            "server/routes/users.ts::POST /",
            "server/routes/users.ts::createUser",
            Wire,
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
    assert_eq!(item.contexts, vec![maintrail_core::FlowContext::Loop]);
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

#[test]
fn wire_edges_resolve_across_files_and_exclude_non_callables_and_setters() {
    let dir = TempDir::new().unwrap();
    for (rel, text) in [
        (
            "src/ctx.ts",
            "import { createContext } from 'react';\nexport const ThemeContext = createContext('light');\n",
        ),
        (
            "src/constants.ts",
            "export const label = 'Save';\nexport function setCount() {}\n",
        ),
        (
            "src/Card.tsx",
            "export function Card() { return <div />; }\nexport default Card;\n",
        ),
        (
            "src/LazyCard.tsx",
            "export default function LazyCard() { return <span />; }\n",
        ),
        (
            "src/useAuth.ts",
            "export function useAuth() { return {}; }\n",
        ),
        (
            "src/Protected.tsx",
            "import { Card } from './Card';\nexport default withAuth(Card);\n",
        ),
        (
            "src/Page.tsx",
            "import { lazy, memo, useContext, useEffect, useState } from 'react';\n\
             import { ThemeContext } from './ctx';\n\
             import { label } from './constants';\n\
             import { Card } from './Card';\n\
             import { useAuth } from './useAuth';\n\
             export const LazyCard = lazy(() => import('./LazyCard'));\n\
             export const MemoCard = memo(Card);\n\
             export const Wrapped = withAuth(Card);\n\
             export function Page() {\n\
               const theme = useContext(ThemeContext);\n\
               const [count, setCount] = useState(0);\n\
               useAuth();\n\
               useEffect(() => { track(); }, []);\n\
               return (\n\
                 <>\n\
                   <button onClick={label} onKeyDown={setCount}>{theme}{count}</button>\n\
                   <LazyCard />\n\
                 </>\n\
               );\n\
             }\n\
             function track() {}\n",
        ),
        (
            "src/server.ts",
            "import express, { Router } from 'express';\n\
             export const app = express();\n\
             export const usersRouter = Router();\n\
             export const userController = { list() { return findAll(); } };\n\
             export function findAll() { return []; }\n\
             export function authMw(req, res, next) { next(); }\n\
             app.use(authMw);\n\
             app.use('/users', usersRouter);\n\
             usersRouter.use(authMw);\n\
             usersRouter.get('/', userController.list);\n",
        ),
    ] {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let a = analyze(dir.path(), &HeuristicResolver);
    let edge_details: BTreeSet<(String, String, EdgeKind, Option<String>)> = a
        .graph
        .edges()
        .map(|e| (e.source.clone(), e.target.clone(), e.edge_kind, e.detail.clone()))
        .collect();
    for (src, dst, kind, detail) in [
        ("src/Page.tsx::Page", "src/ctx.ts::ThemeContext", EdgeKind::Wire, Some("useContext")),
        ("src/Page.tsx::Page", "src/useAuth.ts::useAuth", EdgeKind::Call, None),
        ("src/Page.tsx::Page", "src/Page.tsx::Page.effect", EdgeKind::Wire, Some("effect")),
        ("src/Page.tsx::Page.effect", "src/Page.tsx::track", EdgeKind::Call, None),
        ("src/Page.tsx::Page", "src/Page.tsx::LazyCard", EdgeKind::Render, None),
        ("src/Page.tsx::LazyCard", "src/LazyCard.tsx::LazyCard", EdgeKind::Wire, Some("lazy")),
        ("src/Page.tsx::MemoCard", "src/Card.tsx::Card", EdgeKind::Wire, Some("memo")),
        ("src/Page.tsx::Wrapped", "src/Card.tsx::Card", EdgeKind::Wire, Some("withAuth")),
        ("src/Protected.tsx::<module>", "src/Card.tsx::Card", EdgeKind::Wire, Some("withAuth")),
        ("src/server.ts::<module>", "src/server.ts::authMw", EdgeKind::Wire, Some("use")),
        ("src/server.ts::USE /users", "src/server.ts::usersRouter", EdgeKind::Wire, Some("mount")),
        ("src/server.ts::usersRouter", "src/server.ts::authMw", EdgeKind::Wire, Some("use")),
        ("src/server.ts::usersRouter", "src/server.ts::GET /", EdgeKind::Wire, Some("route")),
        ("src/server.ts::GET /", "src/server.ts::userController.list", EdgeKind::Wire, Some("get")),
    ] {
        let exp = (src.to_string(), dst.to_string(), kind, detail.map(String::from));
        assert!(edge_details.contains(&exp), "missing {exp:?} in {edge_details:#?}");
    }
    // Non-callable prop value `label` and `useState` setter `setCount` must not produce wire edges.
    assert!(
        !edge_details.iter().any(|(_, dst, kind, _)| *kind == EdgeKind::Wire && (dst.ends_with("::label") || dst.ends_with("::setCount"))),
        "unexpected wire edge to non-callable/setter: {edge_details:#?}"
    );
    // Workflow traces from USE /users through usersRouter -> GET / -> userController.list -> findAll.
    let wf = a.graph.workflow("src/server.ts::USE /users", None).unwrap();
    let wf_nodes: BTreeSet<&str> = wf.nodes.iter().map(|n| n.id.as_str()).collect();
    assert!(wf_nodes.contains("src/server.ts::usersRouter"), "{wf_nodes:#?}");
    assert!(wf_nodes.contains("src/server.ts::GET /"), "{wf_nodes:#?}");
    assert!(wf_nodes.contains("src/server.ts::userController.list"), "{wf_nodes:#?}");
    assert!(wf_nodes.contains("src/server.ts::findAll"), "{wf_nodes:#?}");
}

#[test]
fn type_ref_edges_resolve_across_files_and_stay_out_of_workflow() {
    let dir = TempDir::new().unwrap();
    for (rel, text) in [
        (
            "src/models.ts",
            "export interface BaseEntity { id: string; }\n\
             export interface Identifiable { id: string; }\n\
             export enum UserRole { Admin = 'admin' }\n\
             export interface User extends BaseEntity { role: UserRole; }\n\
             export interface CardProps { user: User; }\n\
             export interface RawConfig { port: number; }\n\
             export interface CastOnly { x: number; }\n\
             export class BaseRepo<T extends BaseEntity> {}\n",
        ),
        (
            "src/impl.tsx",
            "import type { FC } from 'react';\n\
             import type { BaseEntity, BaseRepo, CardProps, CastOnly, Identifiable, RawConfig, User } from './models';\n\
             export class UserRepo extends BaseRepo<User> implements Identifiable {\n\
               current: User;\n\
               find(id: string): Promise<User> {\n\
                 return null as unknown as Promise<User>;\n\
               }\n\
             }\n\
             export const config = { port: 3000 } satisfies RawConfig;\n\
             export const casted = { x: 1 } as CastOnly;\n\
             export const Card: FC<CardProps> = (props) => <div />;\n",
        ),
    ] {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let a = analyze(dir.path(), &HeuristicResolver);
    let refs: BTreeSet<(String, String, Option<String>)> = a
        .graph
        .edges()
        .filter(|e| e.edge_kind == EdgeKind::TypeRef)
        .map(|e| (e.source.clone(), e.target.clone(), e.detail.clone()))
        .collect();
    for (src, dst, detail) in [
        ("src/models.ts::User", "src/models.ts::BaseEntity", Some("extends")),
        ("src/models.ts::User", "src/models.ts::UserRole", Some("field")),
        ("src/models.ts::CardProps", "src/models.ts::User", Some("field")),
        ("src/models.ts::BaseRepo", "src/models.ts::BaseEntity", Some("generic")),
        ("src/impl.tsx::UserRepo", "src/models.ts::BaseRepo", Some("extends")),
        ("src/impl.tsx::UserRepo", "src/models.ts::User", Some("generic")),
        ("src/impl.tsx::UserRepo", "src/models.ts::Identifiable", Some("implements")),
        ("src/impl.tsx::UserRepo", "src/models.ts::User", Some("field")),
        ("src/impl.tsx::UserRepo.find", "src/models.ts::User", Some("generic")),
        ("src/impl.tsx::config", "src/models.ts::RawConfig", Some("satisfies")),
        ("src/impl.tsx::Card", "src/models.ts::CardProps", Some("Props")),
    ] {
        let exp = (src.to_string(), dst.to_string(), detail.map(String::from));
        assert!(refs.contains(&exp), "missing {exp:?} in {refs:#?}");
    }
    // `as CastOnly` emits no typeRef edge.
    assert!(
        !refs.iter().any(|(_, dst, _)| dst.ends_with("::CastOnly")),
        "unexpected cast typeRef: {refs:#?}"
    );
    // `config` has only a typeRef edge, so it is not a Workflow-traversable value root.
    let cfg = a.graph.node("src/impl.tsx::config").unwrap();
    assert_eq!(cfg.has_outgoing_traversable_edge, Some(false));
    // Workflow from Card does not traverse typeRef to CardProps.
    let wf = a.graph.workflow("src/impl.tsx::Card", None).unwrap();
    assert_eq!(wf.nodes.len(), 1);
}
