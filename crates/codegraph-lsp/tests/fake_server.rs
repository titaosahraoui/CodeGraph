//! Project seam with a scripted language server: `analyze(root, &resolver)`
//! where the resolver talks to `fake-lsp-server` (src/bin).

use codegraph_core::{
    Analysis, CancelToken, EdgeKind, HeuristicResolver, JobControl, Language, Resolution,
    SymbolIndex, analyze, walk,
};
use codegraph_lsp::{
    FallbackReason, LanguageStatus, LspOptions, LspResolver, ServerLaunch, Servers,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;
use tempfile::TempDir;

/// A temp project with `files`, plus the fake server's script.
struct Fixture {
    dir: TempDir,
}

impl Fixture {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = TempDir::new().unwrap();
        for (rel, contents) in files {
            let path = dir.path().join("project").join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, contents).unwrap();
        }
        Self { dir }
    }

    fn root(&self) -> std::path::PathBuf {
        self.dir.path().join("project")
    }

    /// A resolver whose Rust server is the fake one, running `script`.
    fn resolver(&self, script: Value) -> LspResolver {
        self.resolver_with(script, false)
    }

    fn resolver_with(&self, script: Value, trusted: bool) -> LspResolver {
        LspResolver::new(
            &self.root(),
            trusted,
            Servers::only(Language::Rust, self.launch(script)),
            fast_options(),
        )
    }

    /// Starts the fake server with `script`.
    fn launch(&self, script: Value) -> ServerLaunch {
        let script_path = self.dir.path().join("script.json");
        std::fs::write(&script_path, script.to_string()).unwrap();
        ServerLaunch {
            program: env!("CARGO_BIN_EXE_fake-lsp-server").into(),
            args: vec![script_path.display().to_string()],
        }
    }

    /// Starts the fake server with `script` as an npm install of a
    /// TypeScript server: `node_modules/.bin/<server>` with `typescript`
    /// beside it. Returns the launch and that `tsserver.js`.
    fn ts_launch(&self, script: Value) -> (ServerLaunch, std::path::PathBuf) {
        let modules = self.dir.path().join("servers/node_modules");
        let bin = modules.join(".bin");
        std::fs::create_dir_all(&bin).unwrap();
        let program = bin.join(format!("fake-lsp-server{}", std::env::consts::EXE_SUFFIX));
        if !program.exists() {
            std::fs::copy(env!("CARGO_BIN_EXE_fake-lsp-server"), &program).unwrap();
        }
        let tsserver = modules.join("typescript/lib/tsserver.js");
        std::fs::create_dir_all(tsserver.parent().unwrap()).unwrap();
        std::fs::write(&tsserver, "").unwrap();
        let launch = ServerLaunch {
            program,
            ..self.launch(script)
        };
        (launch, tsserver)
    }

    fn record_path(&self) -> String {
        self.dir.path().join("received.json").display().to_string()
    }
}

fn fast_options() -> LspOptions {
    LspOptions {
        request_timeout: Duration::from_millis(500),
        ready_timeout: Duration::from_secs(5),
        quiet_period: Duration::from_millis(20),
        initial_grace: Duration::from_millis(100),
        ..LspOptions::default()
    }
}

/// `path:line:character` (0-based) of the first `needle` in `source`.
fn at(path: &str, source: &str, needle: &str) -> String {
    let offset = source
        .find(needle)
        .unwrap_or_else(|| panic!("{needle} not in source"));
    let line = source[..offset].matches('\n').count();
    let col = offset - source[..offset].rfind('\n').map_or(0, |i| i + 1);
    format!("{path}:{line}:{col}")
}

/// A location the fake server answers with: line `line` (0-based) of `path`.
fn loc(path: &str, line: usize) -> Value {
    json!([{ "path": path, "line": line, "character": 0 }])
}

fn edges(a: &Analysis) -> BTreeSet<(String, Resolution, EdgeKind)> {
    a.graph
        .edges()
        .map(|e| (e.id.clone(), e.resolution, e.edge_kind))
        .collect()
}

const MAIN: &str = "fn main() {\n    let r = make();\n    r.save();\n}\nfn make() -> A { A }\nstruct A;\nimpl A {\n    fn save(&self) {}\n}\nstruct B;\nimpl B {\n    fn save(&self) {}\n}\n";

#[test]
fn calls_resolve_through_the_language_server_and_become_lsp_edges() {
    let fx = Fixture::new(&[
        ("Cargo.toml", "[package]\nname = \"p\"\n"),
        ("src/main.rs", MAIN),
    ]);
    let script = json!({
        "progress": true,
        "definitions": {
            at("src/main.rs", MAIN, "make()"): loc("src/main.rs", 4),
            at("src/main.rs", MAIN, "save()"): loc("src/main.rs", 7),
        }
    });

    let a = analyze(&fx.root(), &fx.resolver(script));

    assert_eq!(
        edges(&a),
        BTreeSet::from([
            (
                "src/main.rs::main->src/main.rs::make#1".into(),
                Resolution::Lsp,
                EdgeKind::Call
            ),
            (
                "src/main.rs::main->src/main.rs::A.save#2".into(),
                Resolution::Lsp,
                EdgeKind::Call
            ),
        ]),
        "the ambiguous `save` resolves to A's"
    );
}

#[test]
fn a_definition_outside_the_project_drops_the_edge() {
    // `helper` exists in the project, so the heuristic links it; the server
    // says this call means a function in a dependency.
    let src = "use dep::helper;\nfn main() {\n    helper();\n}\nfn helper() {}\n";
    let fx = Fixture::new(&[
        ("Cargo.toml", "[package]\nname = \"p\"\n"),
        ("src/main.rs", src),
    ]);
    let heuristic = analyze(&fx.root(), &HeuristicResolver);
    assert_eq!(
        heuristic.graph.edges().count(),
        1,
        "the heuristic links the local helper"
    );
    let script = json!({ "definitions": {
        at("src/main.rs", src, "helper();"): loc("../registry/dep/src/lib.rs", 0),
    }});

    let a = analyze(&fx.root(), &fx.resolver(script));

    assert_eq!(edges(&a), BTreeSet::new());
}

/// Runs `resolver` the way the shell does, returning the statuses.
fn statuses(root: &Path, resolver: &LspResolver) -> Vec<LanguageStatus> {
    let project = walk::analyze_files(root, &codegraph_core::default_analyzers());
    let index = SymbolIndex::build(&project);
    let never = CancelToken::default();
    let job = JobControl {
        cancel: &never,
        progress: &|_| {},
    };
    resolver.resolve_answers(&project, &index, &job, &mut |_| {})
}

const SIMPLE: &str = "fn main() {\n    a();\n    b();\n}\nfn a() {}\nfn b() {}\n";

fn simple_project() -> Fixture {
    Fixture::new(&[
        ("Cargo.toml", "[package]\nname = \"p\"\n"),
        ("src/main.rs", SIMPLE),
    ])
}

fn fallback_of(statuses: &[LanguageStatus]) -> Option<(FallbackReason, String)> {
    assert_eq!(statuses.len(), 1);
    statuses[0]
        .fallback
        .as_ref()
        .map(|f| (f.reason, f.message.clone()))
}

fn all_heuristic(a: &Analysis) -> bool {
    a.graph.edges().count() == 2
        && a.graph
            .edges()
            .all(|e| e.resolution == Resolution::Heuristic)
}

#[test]
fn a_server_that_stops_answering_falls_back_to_heuristics() {
    let fx = simple_project();
    let script = json!({ "hangDefinitions": true });

    let a = analyze(&fx.root(), &fx.resolver(script.clone()));
    assert!(all_heuristic(&a));

    let fallback = fallback_of(&statuses(&fx.root(), &fx.resolver(script)));
    assert!(
        matches!(fallback, Some((FallbackReason::TimedOut, _))),
        "{fallback:?}"
    );
}

#[test]
fn a_server_that_crashes_falls_back_to_heuristics() {
    let fx = simple_project();
    let script = json!({ "crashAfterDefinitions": 0 });

    let a = analyze(&fx.root(), &fx.resolver(script.clone()));
    assert!(all_heuristic(&a));

    let fallback = fallback_of(&statuses(&fx.root(), &fx.resolver(script)));
    assert!(
        matches!(fallback, Some((FallbackReason::Crashed, _))),
        "{fallback:?}"
    );
}

#[test]
fn a_missing_server_falls_back_with_a_reason() {
    let fx = simple_project();
    let resolver = LspResolver::new(&fx.root(), false, Servers::none(), fast_options());

    assert!(all_heuristic(&analyze(&fx.root(), &resolver)));
    assert_eq!(
        fallback_of(&statuses(&fx.root(), &resolver)),
        Some((
            FallbackReason::Missing,
            "rust-analyzer is not installed".to_string()
        ))
    );
}

#[test]
fn answers_before_a_crash_are_kept() {
    let fx = simple_project();
    let script = json!({
        "crashAfterDefinitions": 1,
        "definitions": { at("src/main.rs", SIMPLE, "a()"): loc("src/main.rs", 4) },
    });
    let resolver = LspResolver::new(
        &fx.root(),
        false,
        Servers::only(Language::Rust, fx.launch(script)),
        LspOptions {
            concurrency: 1,
            ..fast_options()
        },
    );

    let a = analyze(&fx.root(), &resolver);

    let resolutions: BTreeSet<_> = a
        .graph
        .edges()
        .map(|e| (e.target.clone(), e.resolution))
        .collect();
    assert_eq!(
        resolutions,
        BTreeSet::from([
            ("src/main.rs::a".to_string(), Resolution::Lsp),
            ("src/main.rs::b".to_string(), Resolution::Heuristic),
        ])
    );
}

/// A trait `Shape` (method `area` on line 1) with `n` implementations, one
/// per line from line 2, and a `main` calling `s.area()` on the last line.
fn shapes(n: usize) -> String {
    let mut src = String::from("trait Shape {\n    fn area(&self);\n}\n");
    for i in 0..n {
        src += &format!("struct S{i}; impl Shape for S{i} {{ fn area(&self) {{}} }}\n");
    }
    src + "fn main(s: &dyn Shape) { s.area(); }\n"
}

fn dispatch_script(src: &str, n: usize) -> Value {
    let impls: Vec<Value> = (0..n)
        .map(|i| json!({ "path": "src/main.rs", "line": 3 + i, "character": 0 }))
        .collect();
    json!({
        "definitions": { at("src/main.rs", src, "area();"): [{ "path": "src/main.rs", "line": 1, "character": 7 }] },
        "implementations": { "src/main.rs:1:7": impls },
    })
}

#[test]
fn a_trait_method_call_dispatches_to_up_to_five_implementations() {
    let src = shapes(2);
    let fx = Fixture::new(&[
        ("Cargo.toml", "[package]\nname = \"p\"\n"),
        ("src/main.rs", &src),
    ]);

    let a = analyze(&fx.root(), &fx.resolver(dispatch_script(&src, 2)));

    let main = "src/main.rs::main";
    assert_eq!(
        edges(&a),
        BTreeSet::from([
            (
                format!("{main}->src/main.rs::Shape.area#1"),
                Resolution::Lsp,
                EdgeKind::Dispatch
            ),
            (
                format!("{main}->src/main.rs::S0<Shape>.area#1"),
                Resolution::Lsp,
                EdgeKind::Dispatch
            ),
            (
                format!("{main}->src/main.rs::S1<Shape>.area#1"),
                Resolution::Lsp,
                EdgeKind::Dispatch
            ),
        ])
    );
}

#[test]
fn with_more_than_five_implementations_only_the_declaration_is_linked() {
    let src = shapes(6);
    let fx = Fixture::new(&[
        ("Cargo.toml", "[package]\nname = \"p\"\n"),
        ("src/main.rs", &src),
    ]);

    let a = analyze(&fx.root(), &fx.resolver(dispatch_script(&src, 6)));

    assert_eq!(
        edges(&a),
        BTreeSet::from([(
            "src/main.rs::main->src/main.rs::Shape.area#1".to_string(),
            Resolution::Lsp,
            EdgeKind::Dispatch
        )])
    );
}

/// The `initializationOptions` the server received.
fn received_options(fx: &Fixture, trusted: bool) -> Value {
    let resolver = fx.resolver_with(json!({ "record": fx.record_path() }), trusted);
    let _ = analyze(&fx.root(), &resolver);
    let params: Value =
        serde_json::from_str(&std::fs::read_to_string(fx.record_path()).unwrap()).unwrap();
    params["initializationOptions"].clone()
}

#[test]
fn an_untrusted_project_starts_rust_analyzer_without_build_scripts_or_proc_macros() {
    let options = received_options(&simple_project(), false);
    assert_eq!(options["cargo"]["buildScripts"]["enable"], false);
    assert_eq!(options["procMacro"]["enable"], false);
    assert_eq!(
        options["checkOnSave"], false,
        "checking would run build scripts"
    );
}

#[test]
fn a_trusted_project_enables_build_scripts_and_proc_macros() {
    let options = received_options(&simple_project(), true);
    assert_eq!(options["cargo"]["buildScripts"]["enable"], true);
    assert_eq!(options["procMacro"]["enable"], true);
}

#[test]
fn every_top_level_cargo_workspace_is_linked() {
    let manifest = "[package]\nname = \"p\"\n";
    let fx = Fixture::new(&[
        (
            "backend/Cargo.toml",
            "[workspace]\nmembers = [\"crates/*\"]\n",
        ),
        ("backend/crates/api/Cargo.toml", manifest),
        ("backend/crates/api/src/main.rs", SIMPLE),
        ("tools/gen/Cargo.toml", manifest),
        ("tools/gen/src/lib.rs", "pub fn f() { g(); }\nfn g() {}\n"),
        ("target/debug/Cargo.toml", manifest),
    ]);

    let linked: Vec<String> = received_options(&fx, false)["linkedProjects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let p = Path::new(p.as_str().unwrap());
            p.strip_prefix(fx.root())
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    assert_eq!(linked, ["backend/Cargo.toml", "tools/gen/Cargo.toml"]);
}

#[test]
fn a_rust_project_without_cargo_toml_falls_back() {
    let fx = Fixture::new(&[("src/main.rs", SIMPLE)]);
    let fallback = fallback_of(&statuses(&fx.root(), &fx.resolver(json!({}))));
    assert!(
        matches!(fallback, Some((FallbackReason::Failed, ref m)) if m.contains("Cargo.toml")),
        "{fallback:?}"
    );
}

#[test]
fn cancelling_stops_pending_language_server_work_promptly() {
    let fx = simple_project();
    let resolver = LspResolver::new(
        &fx.root(),
        false,
        Servers::only(
            Language::Rust,
            fx.launch(json!({ "hangDefinitions": true })),
        ),
        LspOptions {
            request_timeout: Duration::from_secs(60),
            ..fast_options()
        },
    );
    let project = walk::analyze_files(&fx.root(), &codegraph_core::default_analyzers());
    let index = SymbolIndex::build(&project);
    let cancel = CancelToken::default();
    let canceller = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        canceller.cancel();
    });

    let start = std::time::Instant::now();
    let job = JobControl {
        cancel: &cancel,
        progress: &|_| {},
    };
    resolver.resolve_answers(&project, &index, &job, &mut |_| {});

    assert!(
        start.elapsed() < Duration::from_secs(3),
        "took {:?}",
        start.elapsed()
    );
}

#[test]
fn a_server_keeps_running_between_analyses() {
    let fx = simple_project();
    let resolver = fx.resolver(json!({ "record": fx.record_path() }));
    let _ = analyze(&fx.root(), &resolver);
    std::fs::remove_file(fx.record_path()).unwrap();

    let _ = analyze(&fx.root(), &resolver);

    assert!(
        !Path::new(&fx.record_path()).exists(),
        "the second analysis reused the running server instead of starting one"
    );
}

#[test]
fn a_definition_in_the_project_but_on_no_node_keeps_the_heuristic_edge() {
    // rust-analyzer answers `Self { .. }` with the `impl` line: no node is there.
    let src = "struct S;\nimpl S {\n    fn new() -> Self { Self }\n}\nfn main() {\n    helper();\n}\nfn helper() {}\n";
    let fx = Fixture::new(&[
        ("Cargo.toml", "[package]\nname = \"p\"\n"),
        ("src/main.rs", src),
    ]);
    let script = json!({ "definitions": {
        at("src/main.rs", src, "helper();"): loc("src/main.rs", 1),
    }});

    let a = analyze(&fx.root(), &fx.resolver(script));

    assert_eq!(
        edges(&a),
        BTreeSet::from([(
            "src/main.rs::main->src/main.rs::helper#1".to_string(),
            Resolution::Heuristic,
            EdgeKind::Call
        )])
    );
}

/// A resolver whose TypeScript server is the fake one, running `script`.
fn ts_resolver(fx: &Fixture, script: Value) -> LspResolver {
    LspResolver::new(
        &fx.root(),
        false,
        Servers::only(Language::Typescript, fx.ts_launch(script).0),
        fast_options(),
    )
}

#[test]
fn typescript_files_open_with_the_language_id_of_their_extension() {
    let fx = Fixture::new(&[
        ("src/a.ts", "export function a() { f(); }\n"),
        ("src/b.tsx", "export function b() { f(); }\n"),
        ("src/c.js", "export function c() { f(); }\n"),
        ("src/d.jsx", "export function d() { f(); }\n"),
        ("src/e.mjs", "export function e() { f(); }\n"),
    ]);
    let opened = fx.dir.path().join("opened.txt");
    let script = json!({ "recordOpened": opened.display().to_string() });

    analyze(&fx.root(), &ts_resolver(&fx, script));

    let mut lines: Vec<String> = std::fs::read_to_string(&opened)
        .unwrap()
        .lines()
        .map(String::from)
        .collect();
    lines.sort();
    assert_eq!(
        lines,
        [
            "src/a.ts typescript",
            "src/b.tsx typescriptreact",
            "src/c.js javascript",
            "src/d.jsx javascriptreact",
            "src/e.mjs javascript",
        ]
    );
}

#[test]
fn a_path_alias_import_resolves_heuristically_and_the_server_confirms_it() {
    let main = "import { helper } from '@/lib/helper';\nexport function run() { helper(); }\n";
    let fx = Fixture::new(&[
        ("src/main.ts", main),
        ("src/lib/helper.ts", "export function helper() {}\n"),
        (
            "tsconfig.json",
            r#"{ "compilerOptions": { "paths": { "@/*": ["src/*"] } } }"#,
        ),
    ]);
    assert_eq!(
        analyze(&fx.root(), &HeuristicResolver)
            .graph
            .edges()
            .count(),
        1,
        "the heuristic reads tsconfig path aliases"
    );
    let script = json!({ "definitions": {
        at("src/main.ts", main, "helper();"): loc("src/lib/helper.ts", 0),
    }});

    let a = analyze(&fx.root(), &ts_resolver(&fx, script));

    assert_eq!(
        edges(&a),
        BTreeSet::from([(
            "src/main.ts::run->src/lib/helper.ts::helper#1".into(),
            Resolution::Lsp,
            EdgeKind::Call
        )])
    );
}

#[test]
fn new_on_a_class_the_server_finds_instantiates_its_constructor() {
    let src = "class Store {\n  constructor() {}\n}\nclass Plain {}\nexport function make() { new Store(); new Plain(); }\n";
    let fx = Fixture::new(&[("src/a.ts", src)]);
    let script = json!({ "definitions": {
        at("src/a.ts", src, "Store();"): loc("src/a.ts", 0),
        at("src/a.ts", src, "Plain();"): loc("src/a.ts", 3),
    }});

    let a = analyze(&fx.root(), &ts_resolver(&fx, script));

    assert_eq!(
        edges(&a),
        BTreeSet::from([
            (
                "src/a.ts::make->src/a.ts::Store.constructor#1".into(),
                Resolution::Lsp,
                EdgeKind::Instantiate
            ),
            (
                "src/a.ts::make->src/a.ts::Plain#2".into(),
                Resolution::Lsp,
                EdgeKind::Instantiate
            ),
        ])
    );
}

#[test]
fn a_local_variable_defined_in_the_caller_is_not_a_call_to_the_caller() {
    let src = "export function Counter() {\n  const [n, setN] = useState(0);\n  setN(n + 1);\n  Counter();\n}\n";
    let fx = Fixture::new(&[("src/a.tsx", src)]);
    let script = json!({ "definitions": {
        at("src/a.tsx", src, "setN(n"): loc("src/a.tsx", 1),
        at("src/a.tsx", src, "Counter();"): loc("src/a.tsx", 0),
    }});

    let a = analyze(&fx.root(), &ts_resolver(&fx, script));

    assert_eq!(
        edges(&a),
        BTreeSet::from([(
            "src/a.tsx::Counter->src/a.tsx::Counter#3".into(),
            Resolution::Lsp,
            EdgeKind::Call
        )]),
        "recursion stays; the local setter is no edge"
    );
}

#[test]
fn the_typescript_server_starts_without_plugins_and_downloads_typings_only_when_trusted() {
    let fx = Fixture::new(&[(
        "src/a.ts",
        "export function a() { b(); }\nfunction b() {}\n",
    )]);
    let options = |trusted| {
        let resolver = LspResolver::new(
            &fx.root(),
            trusted,
            Servers::only(
                Language::Typescript,
                fx.ts_launch(json!({ "record": fx.record_path() })).0,
            ),
            fast_options(),
        );
        let _ = analyze(&fx.root(), &resolver);
        let params: Value =
            serde_json::from_str(&std::fs::read_to_string(fx.record_path()).unwrap()).unwrap();
        params["initializationOptions"].clone()
    };

    let untrusted = options(false);
    assert_eq!(untrusted["plugins"], json!([]));
    assert_eq!(untrusted["disableAutomaticTypingAcquisition"], json!(true));
    assert_eq!(
        options(true)["disableAutomaticTypingAcquisition"],
        json!(false)
    );
}

#[test]
fn the_typescript_server_uses_the_typescript_installed_beside_it() {
    let fx = Fixture::new(&[(
        "src/a.ts",
        "export function a() { b(); }\nfunction b() {}\n",
    )]);
    let (launch, tsserver) = fx.ts_launch(json!({ "record": fx.record_path() }));
    let options = |trusted| {
        let resolver = LspResolver::new(
            &fx.root(),
            trusted,
            Servers::only(Language::Typescript, launch.clone()),
            fast_options(),
        );
        let _ = analyze(&fx.root(), &resolver);
        let params: Value =
            serde_json::from_str(&std::fs::read_to_string(fx.record_path()).unwrap()).unwrap();
        let found = params["initializationOptions"]["tsserver"].clone();
        // Compared with `/` separators: Windows paths may mix them.
        serde_json::from_str::<Value>(&found.to_string().replace("\\\\", "/")).unwrap()
    };
    let expected = json!(tsserver.display().to_string().replace('\\', "/"));

    assert_eq!(
        options(false),
        json!({ "path": expected }),
        "untrusted: never the project's own TypeScript"
    );
    assert_eq!(
        options(true),
        json!({ "fallbackPath": expected }),
        "trusted: the project's TypeScript first"
    );
}

#[test]
fn a_server_that_loads_the_project_when_a_file_opens_is_asked_only_once_loaded() {
    let src = "export function run() { helper(); }\nexport function helper() {}\n";
    let fx = Fixture::new(&[("src/a.ts", src)]);
    let script = json!({
        "loadOnOpen": 300,
        "definitions": { at("src/a.ts", src, "helper();"): loc("src/a.ts", 1) },
    });

    let a = analyze(&fx.root(), &ts_resolver(&fx, script));

    assert_eq!(
        edges(&a),
        BTreeSet::from([(
            "src/a.ts::run->src/a.ts::helper#1".into(),
            Resolution::Lsp,
            EdgeKind::Call
        )])
    );
}

#[test]
fn an_untrusted_project_is_not_served_by_its_own_typescript() {
    let src = "export function run() { helper(); }\nexport function helper() {}\n";
    let fx = Fixture::new(&[("src/a.ts", src)]);
    // The bare fake server: no `typescript` installed beside it.
    let launch = fx.launch(json!({ "definitions": {
        at("src/a.ts", src, "helper();"): loc("src/a.ts", 1),
    }}));
    let run = |trusted| {
        let resolver = LspResolver::new(
            &fx.root(),
            trusted,
            Servers::only(Language::Typescript, launch.clone()),
            fast_options(),
        );
        statuses(&fx.root(), &resolver)
    };

    let (reason, message) = fallback_of(&run(false)).expect("untrusted falls back");
    assert_eq!(reason, FallbackReason::Failed);
    assert!(message.contains("TypeScript"), "{message}");
    assert_eq!(
        fallback_of(&run(true)),
        None,
        "trusted may use the project's"
    );
}

/// A resolver whose Python server is the fake one, running `script`.
fn py_resolver(fx: &Fixture, script: Value) -> LspResolver {
    LspResolver::new(
        &fx.root(),
        false,
        Servers::only(Language::Python, fx.launch(script)),
        fast_options(),
    )
}

#[test]
fn python_files_open_as_python_and_the_server_starts_rooted_at_the_project() {
    let fx = Fixture::new(&[
        ("app/a.py", "def a():\n    f()\n"),
        ("app/b.py", "def b():\n    f()\n"),
    ]);
    let opened = fx.dir.path().join("opened.txt");
    let script = json!({
        "recordOpened": opened.display().to_string(),
        "record": fx.record_path(),
    });

    analyze(&fx.root(), &py_resolver(&fx, script));

    let mut lines: Vec<String> = std::fs::read_to_string(&opened)
        .unwrap()
        .lines()
        .map(String::from)
        .collect();
    lines.sort();
    assert_eq!(lines, ["app/a.py python", "app/b.py python"]);
    let params: Value =
        serde_json::from_str(&std::fs::read_to_string(fx.record_path()).unwrap()).unwrap();
    // No interpreter or virtualenv is configured: pyright finds its own.
    assert!(params["initializationOptions"].is_null());
    let root = params["rootUri"].as_str().unwrap();
    assert!(root.ends_with("/project/"), "{root}");
}

#[test]
fn pyright_answers_upgrade_python_edges_and_unanswered_calls_stay_heuristic() {
    let src = "class Store:\n    def __init__(self):\n        pass\n\n    def save(self):\n        pass\n\ndef make():\n    pass\n\ndef run(x):\n    s = Store()\n    s.save()\n    x.save()\n    make()\n";
    let fx = Fixture::new(&[("a.py", src)]);
    // pyright knows `s` is a `Store`, cannot infer `x`, and sees `make`.
    let script = json!({ "definitions": {
        at("a.py", src, "Store()"): loc("a.py", 0),
        at("a.py", src, "save()\n    x"): loc("a.py", 4),
    }});

    let a = analyze(&fx.root(), &py_resolver(&fx, script));

    assert_eq!(
        edges(&a),
        BTreeSet::from([
            // The class: its `__init__` is what runs.
            (
                "a.py::run->a.py::Store.__init__#1".into(),
                Resolution::Lsp,
                EdgeKind::Instantiate
            ),
            (
                "a.py::run->a.py::Store.save#2".into(),
                Resolution::Lsp,
                EdgeKind::Call
            ),
            // Unanswered: `x.save()` falls to the unique-method heuristic,
            // `make()` to the same-file scope.
            (
                "a.py::run->a.py::Store.save#3".into(),
                Resolution::Heuristic,
                EdgeKind::Call
            ),
            (
                "a.py::run->a.py::make#4".into(),
                Resolution::Heuristic,
                EdgeKind::Call
            ),
        ])
    );
}
