//! File seam: `TypeScriptAnalyzer::analyze_file` on TS/JS snippets —
//! definitions, module nodes, call sites (order, contexts, await), render
//! edges and entry points.

use FlowContext::{Callback, Conditional, Loop};
use maintrail_core::analyzers::{
    CalleeExpr, FileAnalysis, LanguageAnalyzer, Receiver, TypeScriptAnalyzer,
};
use maintrail_core::{EdgeKind, EntryKind, FlowContext, Language, NodeKind};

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
        CalleeExpr::Method {
            receiver: Receiver::SelfField { field },
            name,
        } => format!("this.{field}.{name}"),
        CalleeExpr::Method {
            receiver: Receiver::Typed { path, .. },
            name,
        } => format!("({}).{name}", path.join(".")),
        CalleeExpr::StructLiteral { type_name } => format!("{type_name}{{}}"),
        CalleeExpr::Macro { segments } => format!("{}!", segments.join(".")),
        CalleeExpr::Command { name } => format!("cmd:{name}"),
        CalleeExpr::Node { id } => format!("node:{id}"),
        CalleeExpr::ModuleExport {
            specifier,
            export_name,
        } => format!("export:{specifier}#{export_name}"),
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
    node(fa, id).entry_kind
}

fn node<'a>(fa: &'a FileAnalysis, id: &str) -> &'a maintrail_core::CodeNode {
    let full = format!("{}::{id}", fa.file_path);
    &fa.symbols
        .iter()
        .find(|s| s.node.id == full)
        .unwrap_or_else(|| panic!("no node {full} in {:#?}", nodes(fa)))
        .node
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

#[test]
fn tsdoc_summary_deprecated_and_annotated_signatures() {
    let fa = analyze(
        "/** File header separated by blank line. */\n\
         \n\
         /**\n\
          * Loads a {@link User} record via {@linkcode fetchUser} or {@link api.get | API get}.\n\
          * Supports {@linkplain RetryPolicy retries}.\n\
          *\n\
          * Extra details after blank line stay out of summary.\n\
          * @param id - Target identifier\n\
          * @deprecated Use {@link loadUserV2} instead.\n\
          */\n\
         export async function loadUser<T>(id: string, ...tags: string[]): Promise<T> { return null as T; }\n\
         \n\
         /** @deprecated */\n\
         export const legacyFn = (x: number): string => String(x);\n\
         \n\
         /* Regular block comment is not TSDoc. */\n\
         export function plain({ name }: { name: string }, count = 1) {}\n\
         \n\
         /** Parses input values. */\n\
         export function parse(a: string): string;\n\
         export function parse(a: number): number;\n\
         export function parse(a: any) { return a; }\n",
    );

    let load = node(&fa, "loadUser");
    assert_eq!(
        load.summary.as_deref(),
        Some("Loads a User record via fetchUser or API get. Supports retries.")
    );
    assert_eq!(
        load.deprecated.as_deref(),
        Some("Use loadUserV2 instead.")
    );
    assert_eq!(
        load.signature.as_deref(),
        Some("<T>(id: string, ...tags: string[]): Promise<T>")
    );

    let legacy = node(&fa, "legacyFn");
    assert_eq!(legacy.summary, None);
    assert_eq!(legacy.deprecated.as_deref(), Some(""));
    assert_eq!(legacy.signature.as_deref(), Some("(x: number): string"));

    let plain = node(&fa, "plain");
    assert_eq!(plain.summary, None);
    assert_eq!(plain.deprecated, None);
    assert_eq!(
        plain.signature.as_deref(),
        Some("({ name }: { name: string }, count = 1)")
    );

    let parse = node(&fa, "parse");
    assert_eq!(parse.summary.as_deref(), Some("Parses input values."));
    assert_eq!(parse.signature.as_deref(), Some("(a: string): string"));
}

#[test]
fn taxonomy_nodes_and_all_five_facets() {
    let fa = analyze_as(
        "src/mod.tsx",
        "'use client';\n\
         export type UserId = string;\n\
         export enum Role { Admin, User }\n\
         export const enum Flag { On = 1, Off = 0 }\n\
         export const config: AppConfig = { retries: 3 } as const;\n\
         export const userController = {\n\
           list() { return fetchAll(); },\n\
           save: async (id: string) => persist(id),\n\
           limit: 10,\n\
         };\n\
         export namespace MathUtils {\n\
           export function double(n: number) { return n * 2; }\n\
         }\n\
         export function both() {}\n\
         export default both;\n\
         export function serverAction() {\n\
           'use server';\n\
           return save();\n\
         }\n\
         declare const ENV: string;\n\
         declare function ext(): void;\n\
         type Local = number;\n\
         export type { Local };\n\
         export let mutableCount = 0;\n",
    );

    assert_eq!(node(&fa, "UserId").kind, NodeKind::TypeAlias);
    assert_eq!(node(&fa, "UserId").signature.as_deref(), Some("string"));
    assert_eq!(node(&fa, "UserId").is_exported, Some(true));
    assert_eq!(node(&fa, "UserId").is_default_export, Some(false));
    assert_eq!(node(&fa, "UserId").is_ambient, Some(false));
    assert_eq!(node(&fa, "UserId").directive, None);

    assert_eq!(node(&fa, "Role").kind, NodeKind::Enum);
    assert_eq!(node(&fa, "Role").signature.as_deref(), Some("Admin | User"));
    assert_eq!(node(&fa, "Flag").kind, NodeKind::Enum);
    assert_eq!(node(&fa, "Flag").signature.as_deref(), Some("On | Off"));

    assert_eq!(node(&fa, "config").kind, NodeKind::Value);
    assert_eq!(node(&fa, "config").signature.as_deref(), Some(": AppConfig"));
    assert_eq!(
        node(&fa, "config").directive,
        Some(maintrail_core::Directive::Client)
    );

    let ctrl = node(&fa, "userController");
    assert_eq!(ctrl.kind, NodeKind::Value);
    let list = node(&fa, "userController.list");
    assert_eq!(list.kind, NodeKind::Method);
    assert_eq!(list.parent_id.as_deref(), Some("src/mod.tsx::userController"));
    assert_eq!(list.is_async, Some(false));
    let save = node(&fa, "userController.save");
    assert_eq!(save.kind, NodeKind::Method);
    assert_eq!(save.parent_id.as_deref(), Some("src/mod.tsx::userController"));
    assert_eq!(save.is_async, Some(true));
    assert_eq!(order(&fa, "userController.list"), calls(&[("fetchAll", 1)]));
    assert_eq!(order(&fa, "userController.save"), calls(&[("persist", 1)]));

    let ns = node(&fa, "MathUtils");
    assert_eq!(ns.kind, NodeKind::Module);
    assert_eq!(ns.is_exported, Some(true));
    let dbl = node(&fa, "MathUtils.double");
    assert_eq!(dbl.kind, NodeKind::Function);
    assert_eq!(dbl.parent_id.as_deref(), Some("src/mod.tsx::MathUtils"));

    let both = node(&fa, "both");
    assert_eq!(both.is_exported, Some(true));
    assert_eq!(both.is_default_export, Some(true));

    let action = node(&fa, "serverAction");
    assert_eq!(
        action.directive,
        Some(maintrail_core::Directive::Server),
        "inline function prologue overrides file directive"
    );

    assert_eq!(node(&fa, "ENV").kind, NodeKind::Value);
    assert_eq!(node(&fa, "ENV").is_ambient, Some(true));
    assert_eq!(node(&fa, "ENV").directive, None);
    assert_eq!(node(&fa, "ext").is_ambient, Some(true));
    assert_eq!(node(&fa, "ext").directive, None);

    assert_eq!(node(&fa, "Local").is_exported, Some(true));
    assert_eq!(
        node(&fa, "Local").is_ambient,
        Some(false),
        "export type {{ Local }} must not set isAmbient"
    );

    assert_eq!(node(&fa, "mutableCount").kind, NodeKind::Value);
    assert_eq!(node(&fa, "mutableCount").is_exported, Some(true));

    // Declaration files mark every symbol ambient.
    let dts = analyze_as(
        "src/global.d.ts",
        "export interface Env { NODE_ENV: string; }\nexport type Mode = 'dev' | 'prod';\n",
    );
    assert_eq!(node(&dts, "Env").is_ambient, Some(true));
    assert_eq!(node(&dts, "Mode").is_ambient, Some(true));

    // Pure barrel emits no fabricated <module> node.
    let barrel = analyze_as(
        "src/index.ts",
        "export * from './a';\nexport { foo } from './b';\nexport type { Bar } from './c';\n",
    );
    assert!(barrel.symbols.is_empty(), "{:#?}", barrel.symbols);
}

#[test]
fn wrappers_archetypes_confidence_effects_and_callback_contexts() {
    use maintrail_core::{Archetype, ArchetypeConfidence};

    let fa = analyze_as(
        "src/Dashboard.tsx",
        "import React, { createContext, forwardRef, lazy, memo, useCallback, useEffect, useLayoutEffect, useMemo, useState } from 'react';\n\
         import { z } from 'zod';\n\
         import express, { Router, type NextFunction, type Request, type Response } from 'express';\n\
         \n\
         export const app = express();\n\
         export const apiRouter = Router();\n\
         export const ThemeContext = createContext('light');\n\
         export const UserSchema = z.object({ id: z.string() });\n\
         export const HeuristicSchema = yup.object({ name: yup.string() });\n\
         export function authMw(req: Request, res: Response, next: NextFunction) { next(); }\n\
         export function looseMw(_req: any, _res: any, _next: any) {}\n\
         export const Modal = lazy(() => import('./Modal'));\n\
         export const Card = memo(function Card({ title }: { title: string }) {\n\
           return <div>{title}</div>;\n\
         });\n\
         export const Input = forwardRef<HTMLInputElement, { id: string }>((props, ref) => (\n\
           <input ref={ref} id={props.id} />\n\
         ));\n\
         export function useUsers(userId: string) {\n\
           const [users, setUsers] = useState([]);\n\
           useEffect(() => { fetchUsers(userId); }, [userId]);\n\
           return users;\n\
         }\n\
         export function useConfig() { return { api: '/v1' }; }\n\
         export function Dashboard({ userId }: { userId: string }) {\n\
           const sorted = useMemo(() => sortItems(userId), [userId]);\n\
           const handleRefresh = useCallback(() => reload(userId), [userId]);\n\
           const submit = useCallback(() => send(), []);\n\
           const format = useCallback((v: string) => trim(v), []);\n\
           useEffect(function syncTitle() { setTitle(); }, []);\n\
           useLayoutEffect(() => { measure(); });\n\
           useCallback(() => ping(), []);\n\
           return <><button onClick={submit}>{format(sorted)}</button><Card title='x' /></>;\n\
         }\n",
    );

    // app and Router stay value / None.
    assert_eq!(node(&fa, "app").kind, NodeKind::Value);
    assert_eq!(node(&fa, "app").archetype, None);
    assert_eq!(node(&fa, "apiRouter").kind, NodeKind::Value);
    assert_eq!(node(&fa, "apiRouter").archetype, None);

    // context & schema with direct package imports vs heuristic.
    assert_eq!(node(&fa, "ThemeContext").archetype, Some(Archetype::Context));
    assert_eq!(
        node(&fa, "ThemeContext").archetype_confidence,
        Some(ArchetypeConfidence::Syntax)
    );
    assert_eq!(node(&fa, "UserSchema").archetype, Some(Archetype::Schema));
    assert_eq!(
        node(&fa, "UserSchema").archetype_confidence,
        Some(ArchetypeConfidence::Syntax)
    );
    assert_eq!(
        node(&fa, "HeuristicSchema").archetype,
        Some(Archetype::Schema)
    );
    assert_eq!(
        node(&fa, "HeuristicSchema").archetype_confidence,
        Some(ArchetypeConfidence::Heuristic)
    );

    // middleware: NextFunction from express => syntax; name heuristic => heuristic.
    assert_eq!(node(&fa, "authMw").archetype, Some(Archetype::Middleware));
    assert_eq!(
        node(&fa, "authMw").archetype_confidence,
        Some(ArchetypeConfidence::Syntax)
    );
    assert_eq!(node(&fa, "looseMw").archetype, Some(Archetype::Middleware));
    assert_eq!(
        node(&fa, "looseMw").archetype_confidence,
        Some(ArchetypeConfidence::Heuristic)
    );

    // wrappers unwrapped.
    assert_eq!(node(&fa, "Modal").kind, NodeKind::Value);
    assert_eq!(node(&fa, "Modal").archetype, Some(Archetype::Component));
    assert_eq!(
        node(&fa, "Modal").archetype_confidence,
        Some(ArchetypeConfidence::Syntax)
    );
    assert_eq!(node(&fa, "Card").kind, NodeKind::Function);
    assert_eq!(node(&fa, "Card").archetype, Some(Archetype::Component));
    assert_eq!(node(&fa, "Input").kind, NodeKind::Function);
    assert_eq!(node(&fa, "Input").archetype, Some(Archetype::Component));
    assert_eq!(
        node(&fa, "Input").signature.as_deref(),
        Some("(props, ref)")
    );

    // hooks: calling react hook => syntax, naming only => heuristic.
    assert_eq!(node(&fa, "useUsers").archetype, Some(Archetype::Hook));
    assert_eq!(
        node(&fa, "useUsers").archetype_confidence,
        Some(ArchetypeConfidence::Syntax)
    );
    assert_eq!(node(&fa, "useConfig").archetype, Some(Archetype::Hook));
    assert_eq!(
        node(&fa, "useConfig").archetype_confidence,
        Some(ArchetypeConfidence::Heuristic)
    );

    // assigned useCallback: event-named or event-wired => handler; otherwise None.
    assert_eq!(
        node(&fa, "Dashboard.handleRefresh").archetype,
        Some(Archetype::Handler)
    );
    assert_eq!(
        node(&fa, "Dashboard.submit").archetype,
        Some(Archetype::Handler)
    );
    assert_eq!(node(&fa, "Dashboard.format").archetype, None);

    // Nested effect nodes (incl. named inner fn, deps, mount, every render).
    let hook_effect = node(&fa, "useUsers.effect");
    assert_eq!(hook_effect.archetype, Some(Archetype::Effect));
    assert_eq!(hook_effect.parent_id.as_deref(), Some("src/Dashboard.tsx::useUsers"));
    assert_eq!(hook_effect.display_label.as_deref(), Some("effect (on userId)"));
    assert_eq!(contexts(&fa, "useUsers.effect"), ctx(&[("fetchUsers", &[])]));

    let named_effect = node(&fa, "Dashboard.syncTitle");
    assert_eq!(named_effect.archetype, Some(Archetype::Effect));
    assert_eq!(named_effect.display_label.as_deref(), Some("syncTitle"));
    assert_eq!(contexts(&fa, "Dashboard.syncTitle"), ctx(&[("setTitle", &[])]));

    let layout_effect = node(&fa, "Dashboard.effect");
    assert_eq!(layout_effect.archetype, Some(Archetype::Effect));
    assert_eq!(
        layout_effect.display_label.as_deref(),
        Some("effect (every render)")
    );
    assert_eq!(contexts(&fa, "Dashboard.effect"), ctx(&[("measure", &[])]));

    // useMemo drops FlowContext::Callback and creates no standalone node.
    assert!(
        fa.symbols.iter().all(|s| !s.node.id.contains("sorted")),
        "useMemo must not create a standalone node"
    );
    assert!(
        fa.call_sites
            .iter()
            .any(|c| c.caller_id == "src/Dashboard.tsx::Dashboard"
                && show(&c.callee) == "sortItems"
                && c.contexts.is_empty()),
        "useMemo body must drop Callback context: {:#?}",
        contexts(&fa, "Dashboard")
    );

    // Dashboard itself is a Component because it returns a JSX fragment <>...</>.
    assert_eq!(node(&fa, "Dashboard").archetype, Some(Archetype::Component));
    assert_eq!(
        node(&fa, "Dashboard").archetype_confidence,
        Some(ArchetypeConfidence::Syntax)
    );
}

#[test]
fn display_labels_owner_labels_and_overload_counts() {
    use maintrail_core::OwnerLabel;

    // 1. Module init displayLabel vs stable <module> id + Express dynamic path & no USE * node.
    let server = analyze_as(
        "src/server.ts",
        "import express from 'express';\n\
         const USERS_PATH = '/v1/users';\n\
         const app = express();\n\
         app.use(express.json());\n\
         app.use(authMiddleware, auditMiddleware);\n\
         app.use(USERS_PATH, usersRouter);\n\
         app.get(ROUTES.HEALTH, (req, res) => res.send('ok'));\n",
    );
    assert_eq!(node(&server, "<module>").label, "<module>");
    assert_eq!(
        node(&server, "<module>").display_label.as_deref(),
        Some("module init")
    );
    assert!(
        server.symbols.iter().all(|s| !s.node.label.starts_with("USE *")),
        "pathless app.use must never emit synthetic USE * node"
    );
    assert_eq!(
        node(&server, "USE USERS_PATH").display_label.as_deref(),
        Some("USE USERS_PATH")
    );
    assert_eq!(
        node(&server, "USE USERS_PATH").archetype_confidence,
        Some(maintrail_core::ArchetypeConfidence::Syntax)
    );
    assert_eq!(
        node(&server, "GET ROUTES.HEALTH").display_label.as_deref(),
        Some("GET ROUTES.HEALTH")
    );

    // 2. Next.js App Router drops (routeGroup), keeps [id], ignores default export.
    let app_route = analyze_as(
        "src/app/(admin)/users/[id]/route.ts",
        "export async function GET(req: Request) { return list(); }\n\
         export default function ignored() {}\n",
    );
    assert_eq!(
        node(&app_route, "GET").display_label.as_deref(),
        Some("GET /users/[id]")
    );
    assert_eq!(node(&app_route, "ignored").entry_kind, None);
    assert_eq!(node(&app_route, "ignored").archetype, None);

    // Root app/route.ts => "/".
    let root_route = analyze_as("app/route.ts", "export function POST() {}\n");
    assert_eq!(
        node(&root_route, "POST").display_label.as_deref(),
        Some("POST /")
    );

    // 3. Next.js Pages API uses ANY /derived/path (never GET).
    let pages_api = analyze_as(
        "src/pages/api/items/[id].ts",
        "export default async (req: any, res: any) => res.end();\n",
    );
    assert_eq!(
        node(&pages_api, "default").display_label.as_deref(),
        Some("ANY /api/items/[id]")
    );

    // 4. Anonymous default exports use stem, or parent/stem for generic stems; named keeps identifier.
    let btn = analyze_as(
        "src/components/Button.tsx",
        "export default function () { return <button />; }\n",
    );
    assert_eq!(
        node(&btn, "default").display_label.as_deref(),
        Some("default (Button)")
    );
    let page = analyze_as(
        "src/app/dashboard/page.tsx",
        "export default () => <main />;\n",
    );
    assert_eq!(
        node(&page, "default").display_label.as_deref(),
        Some("default (dashboard/page)")
    );
    let named = analyze_as(
        "src/components/Badge.tsx",
        "export default function Badge() { return <span />; }\n",
    );
    assert_eq!(node(&named, "Badge").display_label, None);
    assert_eq!(node(&named, "Badge").is_default_export, Some(true));

    // 5. ownerLabel on class, object literal, component, and test suite children.
    let owned = analyze_as(
        "src/owned.tsx",
        "class User { greet() {} }\n\
         const ctrl = { save() {} };\n\
         function Panel() { const handleClick = () => {}; return <div onClick={handleClick} />; }\n\
         describe('Suite', () => { it('works', () => {}); });\n",
    );
    assert_eq!(
        node(&owned, "User.greet").owner_label,
        Some(OwnerLabel {
            label: "User".into(),
            kind: Some(NodeKind::Class)
        })
    );
    assert_eq!(
        node(&owned, "ctrl.save").owner_label,
        Some(OwnerLabel {
            label: "ctrl".into(),
            kind: Some(NodeKind::Value)
        })
    );
    assert_eq!(
        node(&owned, "Panel.handleClick").owner_label,
        Some(OwnerLabel {
            label: "Panel".into(),
            kind: Some(NodeKind::Function)
        })
    );
    assert_eq!(
        node(&owned, "Suite.works").owner_label,
        Some(OwnerLabel {
            label: "Suite".into(),
            kind: Some(NodeKind::Function)
        })
    );

    // 6. Overloads merge with overloadCount >= 2; single overload stays None.
    let overloads = analyze_as(
        "src/overloads.ts",
        "export function pick(a: string): string;\n\
         export function pick(a: number): number;\n\
         export function pick(a: any) { return a; }\n\
         export function single(a: string): string;\n\
         export function single(a: any) { return a; }\n\
         declare function amb(a: string): void;\n\
         declare function amb(a: number): void;\n",
    );
    assert_eq!(node(&overloads, "pick").overload_count, Some(2));
    assert_eq!(node(&overloads, "single").overload_count, None);
    assert_eq!(node(&overloads, "amb").overload_count, Some(2));
}

#[test]
fn hooks_state_strip_custom_hook_returns_and_events_facts() {
    use maintrail_core::{EventFact, HookEntry};

    let fa = analyze_as(
        "src/Profile.tsx",
        "import { useCallback, useContext, useEffect, useMemo, useState } from 'react';\n\
         import { ThemeContext } from './theme';\n\
         import { useAuth } from './useAuth';\n\
         \n\
         export function useCounter(initial: number) {\n\
           const [count, setCount] = useState(initial);\n\
           const inc = useCallback(() => setCount(c => c + 1), []);\n\
           return { count, inc, reset: () => setCount(initial) };\n\
         }\n\
         \n\
         export function useToggle(init = false) {\n\
           const [on, setOn] = useState(init);\n\
           return [on, () => setOn(v => !v)] as const;\n\
         }\n\
         \n\
         export function Profile() {\n\
           const theme = useContext(ThemeContext);\n\
           const { user } = useAuth();\n\
           const [tab, setTab] = useState('info');\n\
           const sorted = useMemo(() => sort(user), [user]);\n\
           useMemo(() => derive(theme));\n\
           const handleSave = useCallback(() => save(user), [user]);\n\
           useCallback(() => ping(), []);\n\
           useEffect(() => { track(user); }, [user]);\n\
           app.use(notAHook);\n\
           return (\n\
             <div onKeyDown={() => close()}>\n\
               <button onClick={handleSave}>{sorted}</button>\n\
             </div>\n\
           );\n\
         }\n",
    );

    let counter = node(&fa, "useCounter");
    assert_eq!(
        counter.returns.as_deref(),
        Some("{ count, inc, reset }")
    );
    assert_eq!(
        counter.hooks,
        vec![
            HookEntry {
                name: "useState".into(),
                label: "[count, setCount]".into(),
                line: 6,
                deps: None,
            },
            HookEntry {
                name: "useCallback".into(),
                label: "inc".into(),
                line: 7,
                deps: Some("once".into()),
            },
        ]
    );

    let toggle = node(&fa, "useToggle");
    assert_eq!(
        toggle.returns.as_deref(),
        Some("[on, () => setOn(v => !v)]")
    );

    let profile = node(&fa, "Profile");
    assert_eq!(profile.returns, None);
    assert_eq!(
        profile.hooks,
        vec![
            HookEntry {
                name: "useContext".into(),
                label: "theme".into(),
                line: 17,
                deps: None,
            },
            HookEntry {
                name: "useAuth".into(),
                label: "{ user }".into(),
                line: 18,
                deps: None,
            },
            HookEntry {
                name: "useState".into(),
                label: "[tab, setTab]".into(),
                line: 19,
                deps: None,
            },
            HookEntry {
                name: "useMemo".into(),
                label: "sorted".into(),
                line: 20,
                deps: Some("user".into()),
            },
            HookEntry {
                name: "useMemo".into(),
                label: "memo (every render)".into(),
                line: 21,
                deps: Some("every render".into()),
            },
            HookEntry {
                name: "useCallback".into(),
                label: "handleSave".into(),
                line: 22,
                deps: Some("user".into()),
            },
            HookEntry {
                name: "useCallback".into(),
                label: "callback (once)".into(),
                line: 23,
                deps: Some("once".into()),
            },
        ]
    );
    assert_eq!(
        profile.events,
        vec![
            EventFact {
                prop: "onKeyDown".into(),
                handler: "() => close()".into(),
                line: 27,
                inline: true,
            },
            EventFact {
                prop: "onClick".into(),
                handler: "handleSave".into(),
                line: 28,
                inline: false,
            },
        ]
    );
    // Custom hook call still emits its real CallSite.
    assert!(
        fa.call_sites
            .iter()
            .any(|c| c.caller_id == "src/Profile.tsx::Profile" && show(&c.callee) == "useAuth")
    );
}

#[test]
fn review_regressions_overloads_lazy_and_use_memo_comment() {
    use maintrail_core::Archetype;

    // 1. Interface method overloads merge; private class overloads are excluded from count.
    let iface = analyze(
        "interface Repo {\n\
           find(id: string): User;\n\
           find(ids: string[]): User[];\n\
         }\n\
         class Service {\n\
           private run(a: string): void;\n\
           private run(a: number): void;\n\
           private run(a: any) {}\n\
         }\n",
    );
    assert_eq!(node(&iface, "Repo.find").overload_count, Some(2));
    assert_eq!(node(&iface, "Service.run").overload_count, None);

    // 2. Overloaded component preserves archetype, hooks, and events from implementation.
    let ov_comp = analyze_as(
        "src/Box.tsx",
        "import { useState } from 'react';\n\
         export function Box(props: { mode: 'a' }): JSX.Element;\n\
         export function Box(props: { mode: 'b' }): JSX.Element;\n\
         export function Box(props: any) {\n\
           const [open, setOpen] = useState(false);\n\
           return <button onClick={() => setOpen(!open)} />;\n\
         }\n",
    );
    let box_node = node(&ov_comp, "Box");
    assert_eq!(box_node.overload_count, Some(2));
    assert_eq!(box_node.archetype, Some(Archetype::Component));
    assert_eq!(box_node.hooks.len(), 1);
    assert_eq!(box_node.events.len(), 1);

    // 3. Bare lazy(() => compute()) without dynamic import() is NOT a component.
    let not_lazy = analyze("export const thing = lazy(() => compute());\n");
    assert_eq!(node(&not_lazy, "thing").kind, NodeKind::Value);
    assert_eq!(node(&not_lazy, "thing").archetype, None);

    // 4. Leading comment inside useMemo(...) still drops FlowContext::Callback.
    let memo_comment = analyze(
        "function Comp() { const x = useMemo(/* memo */ () => compute(), []); return x; }\n",
    );
    assert!(
        memo_comment
            .call_sites
            .iter()
            .any(|c| c.caller_id == "src/a.ts::Comp"
                && show(&c.callee) == "compute"
                && c.contexts.is_empty()),
        "useMemo with leading comment must drop Callback context: {:#?}",
        contexts(&memo_comment, "Comp")
    );
}

fn wire_sites(fa: &FileAnalysis) -> Vec<(String, String, Option<String>)> {
    let prefix = format!("{}::", fa.file_path);
    fa.call_sites
        .iter()
        .filter(|s| s.edge_kind == EdgeKind::Wire)
        .map(|s| {
            assert!(
                s.contexts.is_empty() && !s.is_awaited,
                "wire site must have empty contexts and is_awaited=false: {s:?}"
            );
            (
                s.caller_id
                    .strip_prefix(&prefix)
                    .unwrap_or(&s.caller_id)
                    .to_string(),
                show(&s.callee),
                s.detail.clone(),
            )
        })
        .collect()
}

#[test]
fn wire_sites_extract_react_callbacks_effects_context_hocs_and_lazy() {
    let fa = analyze_as(
        "src/View.tsx",
        "import React, { lazy, memo, forwardRef, useContext, useEffect, useState } from 'react';\n\
         import { ThemeContext } from './ctx';\n\
         import { useAuth } from './useAuth';\n\
         import { BaseCard } from './BaseCard';\n\
         export const LazyPage = lazy(() => import('./LazyPage'));\n\
         export const LazyNamed = lazy(() => import('./LazyNamed').then((m) => ({ default: m.Named })));\n\
         export const MemoCard = memo(BaseCard);\n\
         export const ForwardCard = forwardRef(BaseCard);\n\
         export const Protected = withAuth(BaseCard);\n\
         export function View() {\n\
           const theme = useContext(ThemeContext);\n\
           const [count, setCount] = useState(0);\n\
           const auth = useAuth();\n\
           useEffect(() => { track(); }, []);\n\
           useEffect(setupSub, [count]);\n\
           fetch('/api').then(onOk, onErr).catch(onFail).finally(onDone);\n\
           bus.on('msg', onMsg);\n\
           bus.once('ready', onReady);\n\
           el.addEventListener('click', onDomClick);\n\
           console.log(onOk);\n\
           map.set('k', onOk);\n\
           return (\n\
             <>\n\
               <button onClick={handleSave} onKeyDown={setCount} title={label}>ok</button>\n\
               <List renderItem={renderRow} data={items} onSelect={handlers.pick} />\n\
             </>\n\
           );\n\
         }\n",
    );
    let wires = wire_sites(&fa);
    for expected in [
        ("LazyPage", "export:./LazyPage#default", Some("lazy")),
        ("LazyNamed", "export:./LazyNamed#Named", Some("lazy")),
        ("MemoCard", "BaseCard", Some("memo")),
        ("ForwardCard", "BaseCard", Some("forwardRef")),
        ("Protected", "BaseCard", Some("withAuth")),
        ("View", "ThemeContext", Some("useContext")),
        ("View", "node:src/View.tsx::View.effect", Some("effect")),
        ("View", "setupSub", Some("useEffect")),
        ("View", "onOk", Some("then")),
        ("View", "onErr", Some("then")),
        ("View", "onFail", Some("catch")),
        ("View", "onDone", Some("finally")),
        ("View", "onMsg", Some("on")),
        ("View", "onReady", Some("once")),
        ("View", "onDomClick", Some("addEventListener")),
        ("View", "handleSave", Some("onClick")),
        ("View", "renderRow", Some("renderItem")),
        ("View", "handlers.pick", Some("onSelect")),
    ] {
        let exp = (
            expected.0.to_string(),
            expected.1.to_string(),
            expected.2.map(String::from),
        );
        assert!(wires.contains(&exp), "missing {exp:?} in {wires:#?}");
    }
    // Exclusions: useState setter, arbitrary value args, non-callable props.
    assert!(
        !wires.iter().any(|(_, t, _)| t == "setCount"),
        "useState setter must not emit wire: {wires:#?}"
    );
    assert!(
        !wires.iter().any(|(_, t, _)| t == "label" || t == "items"),
        "non-event/render props must not emit wire: {wires:#?}"
    );
    assert!(
        !wires
            .iter()
            .any(|(_, _, d)| matches!(d.as_deref(), Some("log" | "set"))),
        "arbitrary value args must not emit wire: {wires:#?}"
    );
    // Custom hook stays Call, not Wire.
    assert!(
        fa.call_sites
            .iter()
            .any(|s| s.caller_id == "src/View.tsx::View"
                && show(&s.callee) == "useAuth"
                && s.edge_kind == EdgeKind::Call),
        "custom hook call must remain Call"
    );
}

#[test]
fn wire_sites_extract_express_pathless_mount_router_and_default_hoc() {
    let fa = analyze_as(
        "src/server.ts",
        "import express, { Router } from 'express';\n\
         export const app = express();\n\
         export const usersRouter = Router();\n\
         app.use(express.json());\n\
         app.use(authGuard);\n\
         app.use('/users', usersRouter);\n\
         usersRouter.use(rateLimit);\n\
         usersRouter.get('/list', userController.list);\n\
         usersRouter.post('/create', authGuard, createUser);\n",
    );
    let wires = wire_sites(&fa);
    for expected in [
        ("<module>", "authGuard", Some("use")),
        ("USE /users", "usersRouter", Some("mount")),
        (
            "usersRouter",
            "node:src/server.ts::GET /list",
            Some("route"),
        ),
        (
            "usersRouter",
            "node:src/server.ts::POST /create",
            Some("route"),
        ),
        ("usersRouter", "rateLimit", Some("use")),
        ("GET /list", "userController.list", Some("get")),
        ("POST /create", "authGuard", Some("post")),
        ("POST /create", "createUser", Some("post")),
    ] {
        let exp = (
            expected.0.to_string(),
            expected.1.to_string(),
            expected.2.map(String::from),
        );
        assert!(wires.contains(&exp), "missing {exp:?} in {wires:#?}");
    }
    // No synthetic USE * route node.
    assert!(
        !fa.symbols.iter().any(|s| s.node.label.contains("USE *")),
        "pathless app.use must not create synthetic USE *"
    );
    // Top-level export default withAuth(Card) / memo(Card) emit module init -> Card.
    let def_with = analyze_as(
        "src/Protected.tsx",
        "import { Card } from './Card';\nexport default withAuth(Card);\n",
    );
    assert!(
        wire_sites(&def_with).contains(&(
            "<module>".into(),
            "Card".into(),
            Some("withAuth".into())
        )),
        "{:#?}",
        wire_sites(&def_with)
    );
    let def_memo = analyze_as(
        "src/Memo.tsx",
        "import { memo } from 'react';\nimport { Card } from './Card';\nexport default memo(Card);\n",
    );
    assert!(
        wire_sites(&def_memo).contains(&("<module>".into(), "Card".into(), Some("memo".into()))),
        "{:#?}",
        wire_sites(&def_memo)
    );

    // Review regressions: arbitrarily named router pathless `.use(mw)`, plain `render={fn}`,
    // nested `useState` setter exclusion inside `useEffect`.
    let api_fa = analyze_as(
        "src/api.ts",
        "import { Router } from 'express';\n\
         export const api = Router();\n\
         api.use(authMw);\n",
    );
    assert!(
        wire_sites(&api_fa).contains(&("api".into(), "authMw".into(), Some("use".into()))),
        "{:#?}",
        wire_sites(&api_fa)
    );
    let nested_setter = analyze_as(
        "src/Nested.tsx",
        "import { useEffect, useState } from 'react';\n\
         export function Nested() {\n\
           const [open, setOpen] = useState(false);\n\
           useEffect(() => { bus.on('close', setOpen); }, []);\n\
           return <Box render={renderBody} />;\n\
         }\n",
    );
    let nested_wires = wire_sites(&nested_setter);
    assert!(
        nested_wires.contains(&("Nested".into(), "renderBody".into(), Some("render".into()))),
        "{nested_wires:#?}"
    );
    assert!(
        !nested_wires.iter().any(|(_, t, _)| t == "setOpen"),
        "nested useState setter must not emit wire: {nested_wires:#?}"
    );
}

fn type_ref_sites(fa: &FileAnalysis) -> Vec<(String, String, Option<String>)> {
    let prefix = format!("{}::", fa.file_path);
    fa.call_sites
        .iter()
        .filter(|s| s.edge_kind == EdgeKind::TypeRef)
        .map(|s| {
            assert!(
                s.contexts.is_empty() && !s.is_awaited,
                "typeRef site must have empty contexts and is_awaited=false: {s:?}"
            );
            (
                s.caller_id
                    .strip_prefix(&prefix)
                    .unwrap_or(&s.caller_id)
                    .to_string(),
                show(&s.callee),
                s.detail.clone(),
            )
        })
        .collect()
}

#[test]
fn type_ref_sites_cover_declarations_heritage_satisfies_and_skip_casts_and_locals() {
    let fa = analyze_as(
        "src/contracts.tsx",
        "import React, { type FC } from 'react';\n\
         import type { Request } from 'express';\n\
         import type { BaseEntity, Identifiable, User, UserRole, CardProps, RawConfig, AuditMeta, CastOnly, BodyLocal } from './models';\n\
         export interface Entity extends BaseEntity {\n\
           role: UserRole;\n\
         }\n\
         export type Envelope<T extends BaseEntity> = {\n\
           data: T;\n\
           meta: AuditMeta;\n\
         };\n\
         export class Repo<T extends BaseEntity> extends BaseRepo<T> implements Identifiable {\n\
           current: User;\n\
           get(id: string): Promise<User> {\n\
             const local: BodyLocal = {} as CastOnly;\n\
             return Promise.resolve(local as unknown as User);\n\
           }\n\
         }\n\
         export const config = { mode: 'prod' } satisfies RawConfig;\n\
         export const castConfig = { mode: 'dev' } as CastOnly;\n\
         export const Card: FC<CardProps> = (props) => <div />;\n\
         export function handle(req: Request, user: User): Envelope<Entity> {\n\
           return null as unknown as Envelope<Entity>;\n\
         }\n\
         export function fnWithGeneric<Item extends BaseEntity>(item: Item): Array<User> {\n\
           return [];\n\
         }\n",
    );
    let refs = type_ref_sites(&fa);
    for expected in [
        ("Entity", "BaseEntity", Some("extends")),
        ("Entity", "UserRole", Some("field")),
        ("Envelope", "BaseEntity", Some("generic")),
        ("Envelope", "AuditMeta", Some("field")),
        ("Repo", "BaseEntity", Some("generic")),
        ("Repo", "BaseRepo", Some("extends")),
        ("Repo", "Identifiable", Some("implements")),
        ("Repo", "User", Some("field")),
        ("Repo.get", "User", Some("generic")),
        ("config", "RawConfig", Some("satisfies")),
        ("Card", "CardProps", Some("Props")),
        ("handle", "User", Some("param")),
        ("handle", "Envelope", Some("return")),
        ("handle", "Entity", Some("generic")),
        ("fnWithGeneric", "BaseEntity", Some("generic")),
        ("fnWithGeneric", "User", Some("generic")),
    ] {
        let exp = (
            expected.0.to_string(),
            expected.1.to_string(),
            expected.2.map(String::from),
        );
        assert!(refs.contains(&exp), "missing {exp:?} in {refs:#?}");
    }
    // Exclusions: `as` casts, local body annotations, local generic type params, built-ins, libs.
    for forbidden in ["CastOnly", "BodyLocal", "T", "Item", "Promise", "Array", "FC", "Request"] {
        assert!(
            !refs.iter().any(|(_, t, _)| t == forbidden),
            "forbidden typeRef target `{forbidden}` in {refs:#?}"
        );
    }

    // Review regressions: `export default { ... } satisfies Config` and precise `Props` detail.
    let def_sat = analyze_as(
        "src/cfg.ts",
        "import type { AppConfig } from './types';\nexport default { port: 3000 } satisfies AppConfig;\n",
    );
    assert!(
        type_ref_sites(&def_sat).contains(&(
            "<module>".into(),
            "AppConfig".into(),
            Some("satisfies".into())
        )),
        "{:#?}",
        type_ref_sites(&def_sat)
    );
    let prec_props = analyze_as(
        "src/Comp.tsx",
        "import type { Wrapper, CardProps, User } from './types';\n\
         export const Comp: Wrapper<CardProps> = (props: { user: User }) => <div />;\n",
    );
    let pr = type_ref_sites(&prec_props);
    assert!(pr.contains(&("Comp".into(), "Wrapper".into(), Some("type".into()))), "{pr:#?}");
    assert!(pr.contains(&("Comp".into(), "CardProps".into(), Some("Props".into()))), "{pr:#?}");
    assert!(pr.contains(&("Comp".into(), "User".into(), Some("field".into()))), "{pr:#?}");
}

#[test]
fn module_imports_split_mixed_value_and_type_and_preserve_type_names() {
    let fa = analyze_as(
        "src/consumer.ts",
        "import './setup';\n\
         import type { Alpha, Beta } from './types';\n\
         import Def, { run, type Opts } from './mod';\n\
         export type { Gamma } from './types';\n\
         export { helper, type HelperCfg } from './helper';\n\
         export const lazyLoad = () => import('./lazy');\n",
    );
    let summary: Vec<(&str, Vec<&str>, bool, bool, usize)> = fa
        .module_imports
        .iter()
        .map(|m| {
            (
                m.specifier.as_str(),
                m.names.iter().map(String::as_str).collect(),
                m.type_only,
                m.lazy,
                m.name_positions.len(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            ("./setup", vec![], false, false, 0),
            ("./types", vec!["Alpha", "Beta"], true, false, 2),
            ("./mod", vec!["default", "run"], false, false, 2),
            ("./mod", vec!["Opts"], true, false, 1),
            ("./types", vec!["Gamma"], true, false, 1),
            ("./helper", vec!["helper"], false, false, 1),
            ("./helper", vec!["HelperCfg"], true, false, 1),
            ("./lazy", vec![], false, true, 0),
        ]
    );
    // Explicit type-only re-export binding is marked is_type_only.
    assert!(
        fa.imports
            .iter()
            .any(|b| b.local_name == "Gamma" && b.is_type_only),
        "{:#?}",
        fa.imports
    );
    assert!(
        fa.imports
            .iter()
            .any(|b| b.local_name == "helper" && !b.is_type_only),
        "{:#?}",
        fa.imports
    );
}
