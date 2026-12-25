//! Heuristic call resolution, observed through the project seam:
//! `analyze(root, &HeuristicResolver)` on small multi-file projects.

use maintrail_core::{Analysis, EdgeKind, HeuristicResolver, Resolution, analyze};
use std::collections::{BTreeMap, BTreeSet};
use tempfile::TempDir;

/// Analyzes a temp project containing `files` (repo-relative path, source).
fn analyze_project(files: &[(&str, &str)]) -> Analysis {
    let dir = TempDir::new().unwrap();
    for (rel, contents) in files {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    analyze(dir.path(), &HeuristicResolver)
}

/// Every edge as `source -> target`.
fn edges(analysis: &Analysis) -> BTreeSet<String> {
    analysis
        .graph
        .full()
        .edges
        .into_iter()
        .map(|e| format!("{} -> {}", e.source, e.target))
        .collect()
}

/// Targets of the edges leaving `caller`.
fn targets_of(analysis: &Analysis, caller: &str) -> BTreeSet<String> {
    analysis
        .graph
        .full()
        .edges
        .into_iter()
        .filter(|e| e.source == caller)
        .map(|e| e.target)
        .collect()
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn imported_function_resolves_across_files() {
    let a = analyze_project(&[
        (
            "src/main.rs",
            "use crate::auth::login;\nfn main() { login(); }\n",
        ),
        ("src/auth.rs", "pub fn login() {}\n"),
    ]);
    assert_eq!(
        targets_of(&a, "src/main.rs::main"),
        set(&["src/auth.rs::login"])
    );
}

#[test]
fn module_path_resolves_in_file_and_mod_rs_layouts() {
    let a = analyze_project(&[
        (
            "src/main.rs",
            "fn main() { crate::auth::login(); db::find(); }\n",
        ),
        ("src/auth.rs", "pub fn login() {}\n"),
        ("src/db/mod.rs", "pub fn find() {}\n"),
    ]);
    assert_eq!(
        targets_of(&a, "src/main.rs::main"),
        set(&["src/auth.rs::login", "src/db/mod.rs::find"])
    );
}

#[test]
fn super_self_aliased_and_module_imports_resolve() {
    let a = analyze_project(&[
        (
            "src/main.rs",
            "use crate::auth as a;\nuse crate::auth::login as sign_in;\nfn main() { a::login(); sign_in(); }\n",
        ),
        (
            "src/auth/mod.rs",
            "pub fn login() { self::check(); token::issue(); }\nfn check() {}\n",
        ),
        ("src/auth/token.rs", "pub fn issue() { super::check(); }\n"),
    ]);
    assert_eq!(
        edges(&a),
        set(&[
            "src/main.rs::main -> src/auth/mod.rs::login",
            "src/auth/mod.rs::login -> src/auth/mod.rs::check",
            "src/auth/mod.rs::login -> src/auth/token.rs::issue",
            "src/auth/token.rs::issue -> src/auth/mod.rs::check",
        ])
    );
}

#[test]
fn inline_module_items_resolve_by_path_and_stay_out_of_plain_scope() {
    let a = analyze_project(&[(
        "src/main.rs",
        "fn main() { net::send(); helper(); }\nmod net { pub fn send() { super::helper(); } fn helper() {} }\nfn helper() {}\n",
    )]);
    assert_eq!(
        edges(&a),
        set(&[
            "src/main.rs::main -> src/main.rs::net.send",
            "src/main.rs::main -> src/main.rs::helper",
            "src/main.rs::net.send -> src/main.rs::helper",
        ])
    );
}

#[test]
fn self_and_self_type_calls_resolve_to_the_owners_methods() {
    let a = analyze_project(&[(
        "src/s.rs",
        "struct S;\nimpl S {\n    fn a(&self) { self.b(); Self::c(); }\n    fn b(&self) {}\n    fn c() -> Self { Self {} }\n}\n",
    )]);
    assert_eq!(
        targets_of(&a, "src/s.rs::S.a"),
        set(&["src/s.rs::S.b", "src/s.rs::S.c"])
    );
    assert_eq!(targets_of(&a, "src/s.rs::S.c"), set(&["src/s.rs::S"]));
}

#[test]
fn self_call_prefers_the_inherent_method_and_falls_back_to_the_trait() {
    let a = analyze_project(&[(
        "src/s.rs",
        "trait Run { fn go(&self); fn helper(&self) {} }\nstruct S;\nimpl S { fn go(&self) { self.helper(); } }\nimpl Run for S { fn go(&self) { self.go(); } }\n",
    )]);
    assert_eq!(
        targets_of(&a, "src/s.rs::S<Run>.go"),
        set(&["src/s.rs::S.go"])
    );
    assert_eq!(
        targets_of(&a, "src/s.rs::S.go"),
        set(&["src/s.rs::Run.helper"])
    );
}

#[test]
fn type_associated_calls_resolve_to_the_types_method_across_files() {
    let a = analyze_project(&[
        (
            "src/main.rs",
            "use crate::foo::Foo;\nfn main() { Foo::new(); crate::bar::Bar::make(); }\n",
        ),
        (
            "src/foo.rs",
            "pub struct Foo;\nimpl Foo { pub fn new() -> Self { Foo } }\n",
        ),
        ("src/bar.rs", "pub struct Bar;\n"),
        (
            "src/bar_impl.rs",
            "use crate::bar::Bar;\nimpl Bar { pub fn make() {} }\n",
        ),
    ]);
    assert_eq!(
        targets_of(&a, "src/main.rs::main"),
        set(&["src/foo.rs::Foo.new", "src/bar_impl.rs::Bar.make"])
    );
}

#[test]
fn unique_global_matches_resolve_for_functions_methods_and_struct_literals() {
    let a = analyze_project(&[
        (
            "src/main.rs",
            "fn main(s: Store) { setup(); s.persist(); Config { x: 1 }; }\n",
        ),
        ("src/boot.rs", "pub fn setup() {}\n"),
        (
            "src/store.rs",
            "pub struct Store;\nimpl Store { pub fn persist(&self) {} }\n",
        ),
        ("src/config.rs", "pub struct Config { pub x: u8 }\n"),
    ]);
    assert_eq!(
        targets_of(&a, "src/main.rs::main"),
        set(&[
            "src/boot.rs::setup",
            "src/store.rs::Store.persist",
            "src/config.rs::Config",
        ])
    );
}

#[test]
fn ambiguous_calls_are_left_unresolved() {
    let a = analyze_project(&[
        ("src/main.rs", "fn main(x: X) { helper(); x.run(); }\n"),
        (
            "src/a.rs",
            "pub fn helper() {}\npub struct A;\nimpl A { pub fn run(&self) {} }\n",
        ),
        (
            "src/b.rs",
            "pub fn helper() {}\npub struct B;\nimpl B { pub fn run(&self) {} }\n",
        ),
    ]);
    assert_eq!(targets_of(&a, "src/main.rs::main"), set(&[]));
}

#[test]
fn a_same_file_candidate_wins_a_tie() {
    let a = analyze_project(&[
        (
            "src/a.rs",
            "fn caller(x: X) { x.run(); }\npub struct A;\nimpl A { pub fn run(&self) {} }\n",
        ),
        (
            "src/b.rs",
            "pub struct B;\nimpl B { pub fn run(&self) {} }\n",
        ),
    ]);
    assert_eq!(
        targets_of(&a, "src/a.rs::caller"),
        set(&["src/a.rs::A.run"])
    );
}

#[test]
fn method_call_on_a_trait_resolves_to_its_declaration_over_the_impls() {
    let a = analyze_project(&[
        ("src/main.rs", "fn main(r: &dyn Resolve) { r.resolve(); }\n"),
        (
            "src/resolve.rs",
            "pub trait Resolve { fn resolve(&self); }\n",
        ),
        (
            "src/a.rs",
            "impl crate::resolve::Resolve for A { fn resolve(&self) {} }\n",
        ),
        (
            "src/b.rs",
            "impl crate::resolve::Resolve for B { fn resolve(&self) {} }\n",
        ),
    ]);
    assert_eq!(
        targets_of(&a, "src/main.rs::main"),
        set(&["src/resolve.rs::Resolve.resolve"])
    );
}

#[test]
fn std_and_third_party_calls_are_dropped() {
    let a = analyze_project(&[
        (
            "src/main.rs",
            "use std::fs::read;\nuse serde_json::to_value;\nfn main(v: Vec<u8>) {\n    std::fs::read(\"x\"); read(\"y\"); to_value(1); serde_json::to_value(2);\n    Vec::new(); String::from(\"s\"); v.push(1); drop(v);\n}\n",
        ),
        // Project symbols sharing names with the external ones.
        ("src/util.rs", "pub fn read() {}\npub fn to_value() {}\n"),
    ]);
    assert_eq!(targets_of(&a, "src/main.rs::main"), set(&[]));
}

#[test]
fn imported_and_same_file_calls_are_syntax_while_global_guesses_are_heuristic() {
    let a = analyze_project(&[
        (
            "src/main.rs",
            "use crate::auth::login;\nfn main() { login(); local(); global_fn(); }\nfn local() {}\n",
        ),
        ("src/auth.rs", "pub fn login() {}\n"),
        ("src/other.rs", "pub fn global_fn() {}\n"),
    ]);
    let by_target: BTreeMap<_, _> = a
        .graph
        .full()
        .edges
        .into_iter()
        .map(|e| (e.target, e.resolution))
        .collect();
    assert_eq!(
        by_target,
        BTreeMap::from([
            ("src/auth.rs::login".to_string(), Resolution::Syntax),
            ("src/main.rs::local".to_string(), Resolution::Syntax),
            ("src/other.rs::global_fn".to_string(), Resolution::Heuristic),
        ])
    );
}

#[test]
fn node_at_answers_the_innermost_function_containing_a_line() {
    let a = analyze_project(&[(
        "src/a.rs",
        "fn outer() {\n    fn inner() {\n        x();\n    }\n}\nstruct S;\nimpl S {\n    fn m(&self) {}\n}\n",
    )]);
    let at = |line| {
        a.index
            .node_at("src/a.rs", line)
            .map(|s| s.node.id.as_str())
    };
    assert_eq!(at(1), Some("src/a.rs::outer"));
    assert_eq!(at(3), Some("src/a.rs::outer.inner"));
    assert_eq!(at(5), Some("src/a.rs::outer"));
    assert_eq!(at(6), None, "structs are not functions");
    assert_eq!(at(8), Some("src/a.rs::S.m"));
    assert_eq!(a.index.node_at("src/missing.rs", 1), None);
}

#[test]
fn std_method_names_on_unknown_receivers_are_not_guessed() {
    let a = analyze_project(&[(
        "src/a.rs",
        "fn caller(v: Vec<u8>, m: Map) { v.push(1); m.get(0); v.iter(); }\npub struct Stack;\nimpl Stack {\n    pub fn push(&mut self) {}\n    pub fn get(&self) {}\n    pub fn iter(&self) {}\n    fn own(&mut self) { self.push(); }\n}\n",
    )]);
    assert_eq!(targets_of(&a, "src/a.rs::caller"), set(&[]));
    // With a known receiver type the project method still resolves.
    assert_eq!(
        targets_of(&a, "src/a.rs::Stack.own"),
        set(&["src/a.rs::Stack.push"])
    );
}

#[test]
fn self_calls_stay_on_the_callers_own_type_when_another_type_shares_its_name() {
    let a = analyze_project(&[
        (
            "src/a.rs",
            "trait Reset { fn reset(&self) {} }\nstruct State;\nimpl Reset for State {}\nimpl State { fn tick(&self) { self.reset(); } }\n",
        ),
        (
            "src/b.rs",
            "struct State;\nimpl State { fn reset(&self) {} }\n",
        ),
    ]);
    assert_eq!(
        targets_of(&a, "src/a.rs::State.tick"),
        set(&["src/a.rs::Reset.reset"])
    );
}

#[test]
fn out_of_scope_same_file_items_do_not_win_the_global_step() {
    let a = analyze_project(&[
        (
            "src/a.rs",
            "fn caller() { helper(); }\nmod inner { fn helper() {} }\n",
        ),
        ("src/b.rs", "pub fn helper() {}\n"),
    ]);
    assert_eq!(
        targets_of(&a, "src/a.rs::caller"),
        set(&["src/b.rs::helper"])
    );
}

#[test]
fn prelude_functions_are_not_matched_to_project_functions_globally() {
    let a = analyze_project(&[
        ("src/main.rs", "fn main(v: Vec<u8>) { drop(v); }\n"),
        ("src/util.rs", "pub fn drop() {}\n"),
    ]);
    assert_eq!(targets_of(&a, "src/main.rs::main"), set(&[]));
}

#[test]
fn self_tuple_constructor_resolves_to_the_owner_type() {
    let a = analyze_project(&[(
        "src/w.rs",
        "struct W(u8);\nimpl W { fn one() -> Self { Self(1) } }\n",
    )]);
    assert_eq!(targets_of(&a, "src/w.rs::W.one"), set(&["src/w.rs::W"]));
}

/// Every edge leaving `caller` as `(target, kind)`.
fn kinds_of(analysis: &Analysis, caller: &str) -> BTreeMap<String, EdgeKind> {
    analysis
        .graph
        .full()
        .edges
        .into_iter()
        .filter(|e| e.source == caller)
        .map(|e| (e.target, e.edge_kind))
        .collect()
}

#[test]
fn type_new_without_a_project_new_does_not_invent_construction() {
    let a = analyze_project(&[
        (
            "src/main.rs",
            "use crate::models::Foo;\nmod models;\nfn main() { Foo::new(); crate::models::Bar::new(); Vec::new(); }\n",
        ),
        ("src/models.rs", "pub struct Foo;\npub struct Bar;\n"),
        (
            "src/repo.rs",
            "pub struct Repo;\nimpl Repo { fn make() -> Self { Self::new() } }\n",
        ),
    ]);
    assert_eq!(kinds_of(&a, "src/main.rs::main"), BTreeMap::new());
    assert_eq!(kinds_of(&a, "src/repo.rs::Repo.make"), BTreeMap::new());
}

#[test]
fn a_project_new_is_a_call_not_an_instantiation() {
    let a = analyze_project(&[(
        "src/main.rs",
        "struct Foo;\nimpl Foo { fn new() -> Self { Foo } }\nfn main() { Foo::new(); }\n",
    )]);
    assert_eq!(
        kinds_of(&a, "src/main.rs::main"),
        BTreeMap::from([("src/main.rs::Foo.new".to_string(), EdgeKind::Call)])
    );
}

#[test]
fn tuple_struct_construction_is_an_instantiation() {
    let a = analyze_project(&[(
        "src/w.rs",
        "struct W(u8);\nimpl W { fn one() -> Self { Self(1) } }\nfn make() { W(2); helper(); }\nfn helper() {}\n",
    )]);
    assert_eq!(
        kinds_of(&a, "src/w.rs::make"),
        BTreeMap::from([
            ("src/w.rs::W".to_string(), EdgeKind::Instantiate),
            ("src/w.rs::helper".to_string(), EdgeKind::Call),
        ])
    );
    assert_eq!(
        kinds_of(&a, "src/w.rs::W.one"),
        BTreeMap::from([("src/w.rs::W".to_string(), EdgeKind::Instantiate)])
    );
}
