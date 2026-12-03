//! Project seam: a heuristic analysis refined by language-server answers
//! (`Analysis::with_answers`), and the edge changes between the two graphs.

use codegraph_core::{
    Analysis, EdgeKind, HeuristicResolver, Resolution, SiteAnswer, SiteRef, analyze,
};
use std::collections::{BTreeSet, HashMap};
use tempfile::TempDir;

fn analyze_project(files: &[(&str, &str)]) -> (TempDir, Analysis) {
    let dir = TempDir::new().unwrap();
    for (rel, contents) in files {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    let analysis = analyze(dir.path(), &HeuristicResolver);
    (dir, analysis)
}

/// The call site of `caller` with evaluation order `order`.
fn site(a: &Analysis, caller: &str, order: usize) -> SiteRef {
    for (file_idx, file) in a.project.files.iter().enumerate() {
        for (site_idx, s) in file.call_sites.iter().enumerate() {
            if s.caller_id == caller && s.order == order {
                return SiteRef { file_idx, site_idx };
            }
        }
    }
    panic!("no call site {caller}#{order}");
}

fn target(id: &str) -> SiteAnswer {
    SiteAnswer::Targets {
        target_id: id.to_string(),
        implementations: Vec::new(),
    }
}

fn edges(a: &Analysis) -> BTreeSet<(String, Resolution, EdgeKind)> {
    a.graph
        .edges()
        .map(|e| (e.id.clone(), e.resolution, e.edge_kind))
        .collect()
}

const TWO_SAVES: &str = "fn main() { run(); let r = make(); r.save(); }\nfn run() {}\nfn make() -> A { A }\nstruct A;\nimpl A { fn save(&self) {} }\nstruct B;\nimpl B { fn save(&self) {} }\n";

#[test]
fn an_answer_agreeing_with_the_heuristic_upgrades_the_edge_to_lsp() {
    let (_d, a) = analyze_project(&[("src/main.rs", TWO_SAVES)]);
    let answers = HashMap::from([(site(&a, "src/main.rs::main", 1), target("src/main.rs::run"))]);

    let refined = a.with_answers(&answers);

    let changes = refined.graph.changes_from(&a.graph);
    assert_eq!(changes.added, []);
    assert_eq!(changes.removed, Vec::<String>::new());
    let upgraded: Vec<_> = changes
        .upgraded
        .iter()
        .map(|e| (e.id.as_str(), e.resolution))
        .collect();
    assert_eq!(
        upgraded,
        [("src/main.rs::main->src/main.rs::run#1", Resolution::Lsp)]
    );
}

#[test]
fn an_answer_resolves_a_call_the_heuristic_found_ambiguous() {
    let (_d, a) = analyze_project(&[("src/main.rs", TWO_SAVES)]);
    let save = site(&a, "src/main.rs::main", 3);
    assert!(
        !edges(&a).iter().any(|(id, ..)| id.contains("save")),
        "two `save` methods: the heuristic leaves it unresolved"
    );

    let refined = a.with_answers(&HashMap::from([(save, target("src/main.rs::A.save"))]));

    let changes = refined.graph.changes_from(&a.graph);
    let added: Vec<_> = changes
        .added
        .iter()
        .map(|e| (e.id.as_str(), e.resolution))
        .collect();
    assert_eq!(
        added,
        [("src/main.rs::main->src/main.rs::A.save#3", Resolution::Lsp)]
    );
}

#[test]
fn an_answer_disproving_the_heuristic_replaces_its_edge() {
    let (_d, a) = analyze_project(&[("src/main.rs", TWO_SAVES)]);
    let run = site(&a, "src/main.rs::main", 1);

    let refined = a.with_answers(&HashMap::from([(run, target("src/main.rs::make"))]));

    let changes = refined.graph.changes_from(&a.graph);
    assert_eq!(changes.removed, ["src/main.rs::main->src/main.rs::run#1"]);
    let added: Vec<_> = changes.added.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(added, ["src/main.rs::main->src/main.rs::make#1"]);
}

#[test]
fn an_external_answer_drops_the_edge_and_unanswered_sites_stay_heuristic() {
    let (_d, a) = analyze_project(&[("src/main.rs", TWO_SAVES)]);
    let run = site(&a, "src/main.rs::main", 1);

    let refined = a.with_answers(&HashMap::from([(run, SiteAnswer::External)]));

    assert_eq!(
        edges(&refined),
        BTreeSet::from([(
            "src/main.rs::main->src/main.rs::make#2".to_string(),
            Resolution::Heuristic,
            EdgeKind::Call
        )])
    );
}

const SHAPES: &str = "trait Shape { fn area(&self) -> f64; }\nstruct Sq;\nimpl Shape for Sq { fn area(&self) -> f64 { 1.0 } }\nstruct Ci;\nimpl Shape for Ci { fn area(&self) -> f64 { 3.0 } }\nfn main() { let s: &dyn Shape = &Sq; s.area(); }\n";

#[test]
fn a_trait_method_call_dispatches_to_the_declaration_and_each_implementation() {
    let (_d, a) = analyze_project(&[("src/main.rs", SHAPES)]);
    let area = site(&a, "src/main.rs::main", 1);

    let refined = a.with_answers(&HashMap::from([(
        area,
        SiteAnswer::Targets {
            target_id: "src/main.rs::Shape.area".to_string(),
            implementations: vec![
                "src/main.rs::Sq<Shape>.area".to_string(),
                "src/main.rs::Ci<Shape>.area".to_string(),
            ],
        },
    )]));

    let main = "src/main.rs::main";
    assert_eq!(
        edges(&refined),
        BTreeSet::from([
            (
                format!("{main}->src/main.rs::Shape.area#1"),
                Resolution::Lsp,
                EdgeKind::Dispatch
            ),
            (
                format!("{main}->src/main.rs::Sq<Shape>.area#1"),
                Resolution::Lsp,
                EdgeKind::Dispatch
            ),
            (
                format!("{main}->src/main.rs::Ci<Shape>.area#1"),
                Resolution::Lsp,
                EdgeKind::Dispatch
            ),
        ])
    );
}

#[test]
fn definition_at_finds_the_innermost_node_of_any_kind_but_module() {
    let (_d, a) = analyze_project(&[(
        "src/main.rs",
        "fn main() {\n    helper();\n}\nstruct S;\ntrait T {\n    fn m(&self);\n}\nfn helper() {}\n",
    )]);
    let at = |line| {
        a.index
            .definition_at("src/main.rs", line)
            .map(|s| s.node.id.as_str())
    };
    assert_eq!(
        at(2),
        Some("src/main.rs::main"),
        "inside a body: the enclosing function"
    );
    assert_eq!(at(4), Some("src/main.rs::S"));
    assert_eq!(at(6), Some("src/main.rs::T.m"));
    assert_eq!(at(5), Some("src/main.rs::T"));
    assert_eq!(a.index.definition_at("src/other.rs", 1), None);
}
