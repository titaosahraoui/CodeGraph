//! File seam: `TypeScriptAnalyzer::analyze_file` on TS/JS snippets —
//! definitions, module nodes, call sites (order, contexts, await), render
//! edges and entry points.

use FlowContext::{Callback, Conditional, Loop};
use codegraph_core::analyzers::{
    CalleeExpr, FileAnalysis, LanguageAnalyzer, Receiver, TypeScriptAnalyzer,
};
use codegraph_core::{EdgeKind, EntryKind, FlowContext, Language, NodeKind};

fn analyze_as(path: &str, src: &str) -> FileAnalysis {
    TypeScriptAnalyzer.analyze_file(path, src)
}

fn analyze(src: &str) -> FileAnalysis {
    analyze_as("src/a.ts", src)
}

/// Short form of a callee: `a`, `ns.f`, `this.g`, `.h`, `cmd:x`.
fn show(callee: &CalleeExpr) -> String {
    match callee {
        CalleeExpr::Plain { name } => name.clone(),
        CalleeExpr::Path { segments } => segments.join("."),
        CalleeExpr::Method {
            receiver: Receiver::SelfValue,
            name,
        } => format!("this.{name}"),
        CalleeExpr::Method {
            receiver: Receiver::Other,
            name,
        } => format!(".{name}"),
        CalleeExpr::StructLiteral { type_name } => format!("{type_name}{{}}"),
        CalleeExpr::Command { name } => format!("cmd:{name}"),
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
        .unwrap_or_else(|| panic!("no node {id} in {:#?}", nodes(fa)))
        .node
        .entry_kind
}

#[test]
fn functions_are_nodes_and_their_calls_are_ordered() {
    let fa = analyze("function a() { b(c()); }\nfunction b(x) {}\nfunction c() {}\n");

    assert_eq!(fa.language, Language::Typescript);
    assert_eq!(
        nodes(&fa),
        owned(&[
            ("a", NodeKind::Function),
            ("b", NodeKind::Function),
            ("c", NodeKind::Function),
        ])
    );
    assert_eq!(order(&fa, "a"), calls(&[("c", 1), ("b", 2)]));
}

#[test]
fn const_functions_classes_methods_and_interfaces_are_nodes() {
    let fa = analyze(
        "export const load = async () => { fetchIt(); };\n\
         const parse = function () {};\n\
         let notANode = () => {};\n\
         export class Store extends Base {\n\
           constructor() { super(); }\n\
           save() { this.flush(); }\n\
           #flush() {}\n\
           onChange = () => {};\n\
           count = 0;\n\
         }\n\
         interface Repo { find(id: string): void; name: string; }\n",
    );

    assert_eq!(
        nodes(&fa),
        owned(&[
            ("load", NodeKind::Function),
            ("parse", NodeKind::Function),
            ("Store", NodeKind::Class),
            ("Store.constructor", NodeKind::Method),
            ("Store.save", NodeKind::Method),
            ("Store.#flush", NodeKind::Method),
            ("Store.onChange", NodeKind::Method),
            ("Repo", NodeKind::Interface),
            ("Repo.find", NodeKind::Method),
        ])
    );
    let parent = |id: &str| {
        fa.symbols
            .iter()
            .find(|s| s.node.id == format!("src/a.ts::{id}"))
            .unwrap()
            .node
            .parent_id
            .clone()
    };
    assert_eq!(parent("Store.save").as_deref(), Some("src/a.ts::Store"));
    assert_eq!(parent("Repo.find").as_deref(), Some("src/a.ts::Repo"));
    assert_eq!(order(&fa, "load"), calls(&[("fetchIt", 1)]));
    assert_eq!(order(&fa, "Store.save"), calls(&[("this.flush", 1)]));
}

#[test]
fn overload_signatures_merge_into_the_implementation() {
    let fa = analyze(
        "export function pick(a: string): string;\n\
         export function pick(a: number): number;\n\
         export function pick(a: any) { return conv(a); }\n\
         class C {\n\
           m(a: string): void;\n\
           m(a: any) { go(); }\n\
         }\n\
         declare function external(): void;\n",
    );

    assert_eq!(
        nodes(&fa),
        owned(&[
            ("pick", NodeKind::Function),
            ("C", NodeKind::Class),
            ("C.m", NodeKind::Method),
            ("external", NodeKind::Function),
        ])
    );
    assert_eq!(fa.symbols[0].node.line_range, (1, 3));
    assert_eq!(order(&fa, "pick"), calls(&[("conv", 1)]));
    assert_eq!(order(&fa, "C.m"), calls(&[("go", 1)]));
}

#[test]
fn nested_named_functions_are_nodes_inside_their_function() {
    let fa = analyze(
        "function App() {\n  const onClick = () => save();\n  function helper() { log(); }\n  return run(helper);\n}\n",
    );

    assert_eq!(
        nodes(&fa),
        owned(&[
            ("App", NodeKind::Function),
            ("App.onClick", NodeKind::Function),
            ("App.helper", NodeKind::Function),
        ])
    );
    let helper = &fa.symbols[2];
    assert_eq!(helper.enclosing_fn.as_deref(), Some("src/a.ts::App"));
    assert_eq!(order(&fa, "App"), calls(&[("run", 1)]));
    assert_eq!(order(&fa, "App.onClick"), calls(&[("save", 1)]));
}

#[test]
fn top_level_calls_belong_to_a_module_node() {
    let fa = analyze(
        "import { a } from './a';\nsetup();\nconst x = make(a());\nfunction f() { g(); }\n",
    );

    let module = fa.symbols.last().unwrap();
    assert_eq!(module.node.id, "src/a.ts::<module>");
    assert_eq!(module.node.kind, NodeKind::Module);
    assert_eq!(module.node.label, "<module>");
    assert_eq!(module.node.line_range, (1, 4));
    assert!(!module.node.is_entry_point);
    assert_eq!(
        order(&fa, "<module>"),
        calls(&[("setup", 1), ("a", 2), ("make", 3)])
    );
}

#[test]
fn files_without_top_level_calls_have_no_module_node() {
    let fa = analyze("export function f() { g(); }\n");
    assert_eq!(nodes(&fa), owned(&[("f", NodeKind::Function)]));
}

#[test]
fn the_module_of_index_and_main_files_is_an_entry_point() {
    for path in ["src/index.ts", "src/main.tsx", "lib/index.mjs"] {
        let fa = analyze_as(path, "start();\n");
        assert_eq!(entry(&fa, "<module>"), Some(EntryKind::Module), "{path}");
    }
    assert_eq!(
        entry(&analyze_as("src/app.ts", "start();\n"), "<module>"),
        None
    );
}

#[test]
fn conditional_constructs_mark_only_the_governed_calls() {
    let fa = analyze(
        "function f() {\n\
           if (check()) { yes(); } else if (other()) { maybe(); } else { no(); }\n\
           const v = pick() ? left() : right();\n\
           switch (key()) { case 1: one(); break; default: dflt(); }\n\
           try { risky(); } catch (e) { recover(); } finally { always(); }\n\
           ok() && then1(); bad() || else1(); val() ?? fallback();\n\
           x ||= init();\n\
           obj?.method(arg()); fn?.();\n\
         }\n",
    );
    const C: &[FlowContext] = &[Conditional];
    assert_eq!(
        contexts(&fa, "f"),
        ctx(&[
            ("check", &[]),
            ("yes", C),
            ("other", C),
            ("maybe", C),
            ("no", C),
            ("pick", &[]),
            ("left", C),
            ("right", C),
            ("key", &[]),
            ("one", C),
            ("dflt", C),
            ("risky", &[]),
            ("recover", C),
            ("always", &[]),
            ("ok", &[]),
            ("then1", C),
            ("bad", &[]),
            ("else1", C),
            ("val", &[]),
            ("fallback", C),
            ("init", C),
            ("arg", C),
            ("obj.method", C),
            ("fn", C),
        ])
    );
}

#[test]
fn loops_and_callbacks_tag_their_calls() {
    let fa = analyze(
        "function f(items) {\n\
           for (let i = 0; i < n(); i++) { a(); }\n\
           for (const x of list()) { b(x); }\n\
           while (more()) { c(); }\n\
           items.map(x => d(x)).filter(function (x) { return e(x); });\n\
           items.forEach(x => { if (x) g(); });\n\
           setTimeout(() => h(), 10);\n\
           load().then(r => use(r)).catch(err => report(err));\n\
         }\n",
    );
    assert_eq!(
        contexts(&fa, "f"),
        ctx(&[
            ("n", &[Loop]),
            ("a", &[Loop]),
            ("list", &[]),
            ("b", &[Loop]),
            ("more", &[Loop]),
            ("c", &[Loop]),
            ("d", &[Loop]),
            ("items.map", &[]),
            ("e", &[Loop]),
            (".filter", &[]),
            ("g", &[Loop, Conditional]),
            ("items.forEach", &[]),
            ("h", &[Callback]),
            ("setTimeout", &[]),
            ("load", &[]),
            ("use", &[Callback]),
            (".then", &[]),
            ("report", &[Callback]),
            (".catch", &[]),
        ])
    );
}

#[test]
fn awaited_calls_are_flagged() {
    let fa =
        analyze("async function f() { await a(); b(); const r = await (c()); await new D(); }\n");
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
            ("D".to_string(), true),
        ]
    );
}

#[test]
fn callee_shapes_and_edge_kinds() {
    let fa = analyze(
        "class K { m() { this.n(); helper(); ns.f(); a.b.c(); new Thing(); new lib.Other(); super.m(); get()(); } }\n",
    );
    let shapes: Vec<(String, EdgeKind)> = fa
        .call_sites
        .iter()
        .map(|c| (show(&c.callee), c.edge_kind))
        .collect();
    assert_eq!(
        shapes,
        vec![
            ("this.n".to_string(), EdgeKind::Call),
            ("helper".to_string(), EdgeKind::Call),
            ("ns.f".to_string(), EdgeKind::Call),
            (".c".to_string(), EdgeKind::Call),
            ("Thing".to_string(), EdgeKind::Instantiate),
            ("lib.Other".to_string(), EdgeKind::Instantiate),
            (".m".to_string(), EdgeKind::Call),
            ("get".to_string(), EdgeKind::Call),
        ]
    );
}

#[test]
fn positions_point_at_the_callee_name() {
    let fa = analyze("function f() {\n  api.load();\n}\n");
    let p = fa.call_sites[0].position;
    assert_eq!((p.line, p.column), (1, 6));
}

#[test]
fn tauri_invoke_calls_name_the_command() {
    let fa = analyze("export function list() { return invoke(\"list_entry_points\", {}); }\n");
    assert_eq!(order(&fa, "list"), calls(&[("cmd:list_entry_points", 1)]));
    let p = fa.call_sites[0].position;
    assert_eq!((p.line, p.column), (0, 39));
}

#[test]
fn broken_source_does_not_panic() {
    for src in [
        "function (",
        "class { m( }",
        "<div",
        "const = => ;",
        "export default",
    ] {
        analyze_as("src/x.tsx", src);
        analyze(src);
    }
}

#[test]
fn jsx_components_are_ordered_render_sites_and_intrinsics_are_ignored() {
    let fa = analyze_as(
        "src/App.tsx",
        "export function App() {\n\
           return (\n\
             <div>\n\
               <Header title={title()} />\n\
               <Layout.Body>\n\
                 {items.map(i => <Row key={i} />)}\n\
               </Layout.Body>\n\
               <span />\n\
             </div>\n\
           );\n\
         }\n",
    );
    let sites: Vec<(String, usize, EdgeKind, Vec<FlowContext>)> = fa
        .call_sites
        .iter()
        .map(|c| (show(&c.callee), c.order, c.edge_kind, c.contexts.clone()))
        .collect();
    assert_eq!(
        sites,
        vec![
            ("title".to_string(), 1, EdgeKind::Call, vec![]),
            ("Header".to_string(), 2, EdgeKind::Render, vec![]),
            ("Row".to_string(), 3, EdgeKind::Render, vec![Loop]),
            ("items.map".to_string(), 4, EdgeKind::Call, vec![]),
            ("Layout.Body".to_string(), 5, EdgeKind::Render, vec![]),
        ]
    );
    // `<Layout.Body>` is named by its last segment.
    let p = fa.call_sites[4].position;
    assert_eq!((p.line, p.column), (4, 8));
}

#[test]
fn the_component_a_react_root_renders_is_an_entry_target() {
    for src in [
        "createRoot(document.getElementById('root')!).render(<App />);\n",
        "ReactDOM.createRoot(el).render(\n  <React.StrictMode>\n    <App />\n  </React.StrictMode>,\n);\n",
        "const root = createRoot(el);\nroot.render(<App />);\n",
        "ReactDOM.render(<App />, el);\n",
    ] {
        let fa = analyze_as("src/main.tsx", src);
        let targets: Vec<String> = fa
            .entry_targets
            .iter()
            .filter(|t| t.kind == EntryKind::ReactRoot)
            .map(|t| show(&fa.call_sites[t.site_idx].callee))
            .filter(|c| c == "App")
            .collect();
        assert_eq!(targets, vec!["App".to_string()], "{src}");
    }
    let fa = analyze_as(
        "src/a.tsx",
        "function A() { return list.render(<Item />); }\n",
    );
    assert!(fa.entry_targets.is_empty());
}

#[test]
fn express_routes_are_entry_nodes_named_after_method_and_path() {
    let fa = analyze(
        "const app = express();\n\
         app.get('/users', (req, res) => { res.json(listUsers()); });\n\
         router.post(\"/login\", auth, controllers.login);\n\
         app.use('/api', apiRouter);\n\
         app.use(express.json());\n",
    );
    assert_eq!(entry(&fa, "GET /users"), Some(EntryKind::Route));
    assert_eq!(entry(&fa, "POST /login"), Some(EntryKind::Route));
    assert_eq!(entry(&fa, "USE /api"), Some(EntryKind::Route));
    assert_eq!(
        order(&fa, "GET /users"),
        calls(&[("listUsers", 1), ("res.json", 2)])
    );
    assert_eq!(
        order(&fa, "POST /login"),
        calls(&[("auth", 1), ("controllers.login", 2)])
    );
    assert_eq!(
        order(&fa, "<module>"),
        calls(&[("express", 1), ("express.json", 2), ("app.use", 3)])
    );
}

#[test]
fn nextjs_route_handlers_and_api_pages_are_routes() {
    let fa = analyze_as(
        "app/api/users/route.ts",
        "export async function GET(req: Request) { return list(); }\n\
         export const POST = async () => create();\n\
         function helper() {}\n\
         export function other() {}\n",
    );
    assert_eq!(entry(&fa, "GET"), Some(EntryKind::Route));
    assert_eq!(entry(&fa, "POST"), Some(EntryKind::Route));
    assert_eq!(entry(&fa, "helper"), None);
    assert_eq!(entry(&fa, "other"), None);

    let fa = analyze_as("src/routes.ts", "export function GET() {}\n");
    assert_eq!(entry(&fa, "GET"), None, "not a Next.js route file");

    let fa = analyze_as(
        "pages/api/hello.ts",
        "export default function handler(req, res) { res.end(); }\n",
    );
    assert_eq!(entry(&fa, "handler"), Some(EntryKind::Route));

    let fa = analyze_as(
        "src/pages/api/items.js",
        "const handler = async (req, res) => {};\nexport default handler;\n",
    );
    assert_eq!(entry(&fa, "handler"), Some(EntryKind::Route));

    let fa = analyze_as(
        "pages/api/anon.ts",
        "export default async (req, res) => { go(); };\n",
    );
    assert_eq!(entry(&fa, "default"), Some(EntryKind::Route));
    assert_eq!(order(&fa, "default"), calls(&[("go", 1)]));
    assert_eq!(fa.default_export.as_deref(), Some("default"));
}

#[test]
fn test_blocks_are_test_entry_points() {
    let fa = analyze(
        "describe('auth', () => {\n\
           beforeEach(() => reset());\n\
           it('logs in', async () => { await login(); });\n\
           test.only('logs out', () => logout());\n\
         });\n",
    );
    assert_eq!(entry(&fa, "auth"), Some(EntryKind::Test));
    assert_eq!(entry(&fa, "auth.logs in"), Some(EntryKind::Test));
    assert_eq!(entry(&fa, "auth.logs out"), Some(EntryKind::Test));
    assert_eq!(
        contexts(&fa, "auth"),
        ctx(&[("reset", &[Callback]), ("beforeEach", &[])])
    );
    assert_eq!(order(&fa, "auth.logs in"), calls(&[("login", 1)]));
    assert_eq!(order(&fa, "auth.logs out"), calls(&[("logout", 1)]));
    assert!(fa.symbols.iter().all(|s| s.node.kind != NodeKind::Module));
}

#[test]
fn imports_and_reexports_bind_local_names_to_specifier_and_export() {
    let fa = analyze(
        "import D, { a as b, c } from './x';\n\
         import * as ns from '../y';\n\
         export * from './z';\n\
         export { q as r } from './w';\n\
         const lib = require('./lib');\n\
         const { one, two: three } = require('./nums');\n\
         import React from 'react';\n",
    );
    let bindings: Vec<String> = fa
        .imports
        .iter()
        .map(|b| format!("{}={}", b.local_name, b.path.join(":")))
        .collect();
    assert_eq!(
        bindings,
        vec![
            "D=./x:default",
            "b=./x:a",
            "c=./x:c",
            "ns=../y:*",
            "*=./z:*",
            "r=./w:q",
            "lib=./lib:*",
            "one=./nums:one",
            "three=./nums:two",
            "React=react:default",
        ]
    );
}
