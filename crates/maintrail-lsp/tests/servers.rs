//! Finding and installing language servers: on PATH, then in the app-data
//! folder; installs into app data.

use maintrail_lsp::{
    Availability, PYRIGHT, RUST_ANALYZER, TYPESCRIPT_LANGUAGE_SERVER, install, locate,
};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const EXE: &str = std::env::consts::EXE_SUFFIX;

/// Puts a working (or, with `broken`, failing) `rust-analyzer` in `dir`.
fn fake_rust_analyzer(dir: &Path, broken: bool) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let exe = dir.join(format!("rust-analyzer{EXE}"));
    std::fs::copy(env!("CARGO_BIN_EXE_fake-lsp-server"), &exe).unwrap();
    if broken {
        std::fs::write(dir.join("broken"), "").unwrap();
    }
    exe
}

fn path_of(dirs: &[&Path]) -> OsString {
    std::env::join_paths(dirs).unwrap()
}

#[test]
fn restricted_discovery_does_not_probe_project_executables() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("project");
    fake_rust_analyzer(&project, false);
    std::fs::write(project.join("record-probe"), "").unwrap();
    let path = path_of(&[&project]);
    let data = tmp.path().join("data");
    maintrail_lsp::detect_for_project(&path, &data, Some(&project));
    assert!(!project.join("probed").exists());
    maintrail_lsp::detect_for_project(&path, &data, None);
    assert!(project.join("probed").exists());
}

#[test]
fn a_server_on_path_is_found() {
    let tmp = TempDir::new().unwrap();
    let exe = fake_rust_analyzer(&tmp.path().join("bin"), false);

    let found = locate(
        &RUST_ANALYZER,
        &path_of(&[&tmp.path().join("bin")]),
        &tmp.path().join("data"),
    );

    assert_eq!(found.map(|l| l.program), Some(exe));
}

#[test]
fn a_rustup_proxy_without_its_component_does_not_count_and_app_data_is_tried() {
    let tmp = TempDir::new().unwrap();
    fake_rust_analyzer(&tmp.path().join("bin"), true);
    let data = tmp.path().join("data");
    let installed = fake_rust_analyzer(&data.join("servers/rust-analyzer"), false);

    let found = locate(&RUST_ANALYZER, &path_of(&[&tmp.path().join("bin")]), &data);

    assert_eq!(found.map(|l| l.program), Some(installed));
}

#[test]
fn a_server_found_nowhere_is_missing() {
    let tmp = TempDir::new().unwrap();
    fake_rust_analyzer(&tmp.path().join("bin"), true);

    assert_eq!(
        locate(
            &RUST_ANALYZER,
            &path_of(&[&tmp.path().join("bin")]),
            tmp.path()
        ),
        None
    );
    assert_eq!(
        maintrail_lsp::detect(&path_of(&[]), tmp.path()).get(maintrail_core::Language::Python),
        Availability::Missing("pyright is not installed".to_string())
    );
}

#[test]
fn npm_installed_servers_are_found_in_app_data_and_start_with_stdio() {
    let tmp = TempDir::new().unwrap();
    let bin = tmp.path().join("servers/node/node_modules/.bin");
    std::fs::create_dir_all(&bin).unwrap();
    let script = if cfg!(windows) {
        "typescript-language-server.cmd"
    } else {
        "typescript-language-server"
    };
    std::fs::write(bin.join(script), "").unwrap();

    let found = locate(&TYPESCRIPT_LANGUAGE_SERVER, &path_of(&[]), tmp.path()).unwrap();

    assert_eq!(found.program, bin.join(script));
    assert_eq!(found.args, ["--stdio"]);
}

#[test]
fn installing_an_npm_server_without_node_says_so() {
    let tmp = TempDir::new().unwrap();

    let err = install(&PYRIGHT, &path_of(&[tmp.path()]), tmp.path(), &|_| {}).unwrap_err();

    assert!(err.contains("Node.js"), "{err}");
}

/// Downloads the real rust-analyzer: run with `cargo test -- --ignored`.
#[test]
#[ignore = "downloads rust-analyzer from GitHub"]
fn rust_analyzer_installs_from_its_github_release() {
    let tmp = TempDir::new().unwrap();
    let steps = std::sync::Mutex::new(Vec::new());

    let exe = install(&RUST_ANALYZER, &path_of(&[]), tmp.path(), &|s| {
        steps.lock().unwrap().push(s)
    })
    .unwrap();

    assert_eq!(
        locate(&RUST_ANALYZER, &path_of(&[]), tmp.path()).map(|l| l.program),
        Some(exe)
    );
    assert!(!steps.lock().unwrap().is_empty(), "progress was reported");
}
