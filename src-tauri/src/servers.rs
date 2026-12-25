//! Language servers as the shell uses them: the resolver seam a job's
//! language-server stage runs through, and listing and installing servers.

use maintrail_core::structure::AmbiguousImport;
use maintrail_core::walk::ProjectAnalysis;
use maintrail_core::{
    Analysis, JobControl, Language, MetadataUpgrades, SiteAnswer, SiteRef, SymbolIndex,
};
use maintrail_lsp::{
    Install, InstallStep, LanguageStatus, LspOptions, LspResolver, NODE_MISSING, SERVER_KINDS,
    find_on_path, kind_for, locate,
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::Path;
use std::sync::Arc;

/// Language-server resolution for one open project, kept while it is open.
pub trait ServerResolver: Send + Sync {
    /// See [`LspResolver::resolve_answers`].
    fn resolve_answers(
        &self,
        project: &ProjectAnalysis,
        index: &SymbolIndex,
        job: &JobControl,
        on_answers: &mut dyn FnMut(Vec<(SiteRef, SiteAnswer)>),
    ) -> Vec<LanguageStatus>;
    /// See [`LspResolver::resolve_pass2`].
    fn resolve_pass2(
        &self,
        project: &ProjectAnalysis,
        index: &SymbolIndex,
        _ambiguous_imports: &[AmbiguousImport],
        job: &JobControl,
        on_answers: &mut dyn FnMut(Vec<(SiteRef, SiteAnswer)>),
        _on_metadata: &mut dyn FnMut(MetadataUpgrades),
    ) -> Vec<LanguageStatus> {
        self.resolve_answers(project, index, job, on_answers)
    }
    /// See [`LspResolver::hover_signatures`].
    fn hover_signatures(
        &self,
        _analysis: &Analysis,
        _node_ids: &[String],
    ) -> BTreeMap<String, String> {
        BTreeMap::new()
    }
    /// Clears cached hover signatures (called on `reanalyze`).
    fn invalidate_hover_cache(&self) {}
    /// These project files changed on disk since the servers last looked.
    fn files_changed(&self, files: &[String]);
    /// Stops the servers.
    fn shutdown(&self);
}

impl ServerResolver for LspResolver {
    fn resolve_answers(
        &self,
        project: &ProjectAnalysis,
        index: &SymbolIndex,
        job: &JobControl,
        on_answers: &mut dyn FnMut(Vec<(SiteRef, SiteAnswer)>),
    ) -> Vec<LanguageStatus> {
        LspResolver::resolve_answers(self, project, index, job, on_answers)
    }

    fn resolve_pass2(
        &self,
        project: &ProjectAnalysis,
        index: &SymbolIndex,
        ambiguous_imports: &[AmbiguousImport],
        job: &JobControl,
        on_answers: &mut dyn FnMut(Vec<(SiteRef, SiteAnswer)>),
        on_metadata: &mut dyn FnMut(MetadataUpgrades),
    ) -> Vec<LanguageStatus> {
        LspResolver::resolve_pass2(self, project, index, ambiguous_imports, job, on_answers, on_metadata)
    }

    fn hover_signatures(
        &self,
        analysis: &Analysis,
        node_ids: &[String],
    ) -> BTreeMap<String, String> {
        LspResolver::hover_signatures(self, analysis, node_ids)
    }

    fn invalidate_hover_cache(&self) {
        LspResolver::invalidate_hover_cache(self)
    }

    fn files_changed(&self, files: &[String]) {
        LspResolver::files_changed(self, files)
    }

    fn shutdown(&self) {
        LspResolver::shutdown(self)
    }
}

/// Makes the resolver for a project root, trusted or not.
pub type ResolverFactory = dyn Fn(&Path, bool) -> Arc<dyn ServerResolver> + Send + Sync;

/// Resolvers using the servers found on PATH or in `app_data`, looked up
/// each time a project's servers start.
pub fn detecting_resolvers(app_data: &Path) -> Box<ResolverFactory> {
    let app_data = app_data.to_path_buf();
    Box::new(move |root, trusted| {
        let servers = maintrail_lsp::detect_for_project(
            &path_var(), &app_data, (!trusted).then_some(root),
        );
        Arc::new(LspResolver::new(
            root,
            trusted,
            servers,
            LspOptions::default(),
        ))
    })
}

fn path_var() -> std::ffi::OsString {
    std::env::var_os("PATH").unwrap_or_default()
}

/// A language server and whether it is installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub language: Language,
    pub name: String,
    /// The executable used, when installed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Why it cannot be installed from the app, when it cannot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install_blocker: Option<String>,
}

/// Every known server, found on `path_var` or in `app_data`.
pub fn list(path_var: &OsStr, app_data: &Path) -> Vec<ServerInfo> {
    SERVER_KINDS
        .into_iter()
        .map(|kind| ServerInfo {
            language: kind.language,
            name: kind.name.to_string(),
            path: locate(kind, path_var, app_data).map(|l| l.program.display().to_string()),
            install_blocker: match kind.install {
                Install::Npm(_) if find_on_path("npm", path_var).is_none() => {
                    Some(format!("Installing {} {NODE_MISSING}", kind.name))
                }
                _ => None,
            },
        })
        .collect()
}

/// Every known server, looked up on `PATH` and in `app_data`.
pub fn list_installed(app_data: &Path) -> Vec<ServerInfo> {
    list(&path_var(), app_data)
}

/// Installs `language`'s server into `app_data`, reporting each step.
pub fn install(
    language: Language,
    app_data: &Path,
    progress: &(dyn Fn(InstallStep) + Sync),
) -> Result<(), String> {
    maintrail_lsp::install(kind_for(language), &path_var(), app_data, progress).map(|_| ())
}
