//! Roles: what part a file or folder plays in the architecture, guessed from
//! names alone. A role decides only colour and column; it never creates or
//! hides an edge.

use crate::analyzers::FileShape;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    Entry,
    Middleware,
    Router,
    Controller,
    Registry,
    Service,
    Repository,
    Model,
    Util,
    Page,
    Layout,
    Component,
    Hook,
    Store,
    Api,
    Schema,
    Config,
    Types,
    Barrel,
    /// A source file whose name matches no role.
    Other,
    /// A folder whose name matches no role and whose files share none.
    Mixed,
}

impl Role {
    /// Left-to-right layer of the role: backend runs Entry → Middleware →
    /// Router → Controller → Registry → Service → Repository/Model/Schema →
    /// Util/Config → Types, frontend Entry → Page → Layout → Component → Hook
    /// → Store → Service/API → Schema → Config → Types. `None` for Barrel,
    /// Other and Mixed, which the layout places itself.
    pub fn column(self) -> Option<u8> {
        Some(match self {
            Role::Entry => 0,
            Role::Middleware | Role::Page => 1,
            Role::Router | Role::Layout => 2,
            Role::Controller | Role::Component => 3,
            Role::Registry | Role::Hook => 4,
            Role::Store => 5,
            Role::Service | Role::Api => 6,
            Role::Repository | Role::Model | Role::Schema => 7,
            Role::Util | Role::Config => 8,
            Role::Types => 9,
            Role::Barrel | Role::Other | Role::Mixed => return None,
        })
    }

    /// The role in running text: `3 service, 1 util`.
    pub fn name(self) -> &'static str {
        match self {
            Role::Entry => "entry",
            Role::Middleware => "middleware",
            Role::Router => "router",
            Role::Controller => "controller",
            Role::Registry => "registry",
            Role::Service => "service",
            Role::Repository => "repository",
            Role::Model => "model",
            Role::Util => "util",
            Role::Page => "page",
            Role::Layout => "layout",
            Role::Component => "component",
            Role::Hook => "hook",
            Role::Store => "store",
            Role::Api => "api",
            Role::Schema => "schema",
            Role::Config => "config",
            Role::Types => "types",
            Role::Barrel => "barrel",
            Role::Other => "other",
            Role::Mixed => "mixed",
        }
    }
}

/// `(name, role)`: file-name suffixes (`admin.controller.ts`, `AdminController.ts`).
const SUFFIXES: &[(&str, Role)] = &[
    ("controller", Role::Controller),
    ("service", Role::Service),
    ("registry", Role::Registry),
    ("router", Role::Router),
    ("routes", Role::Router),
    ("route", Role::Router),
    ("middleware", Role::Middleware),
    ("repository", Role::Repository),
    ("repo", Role::Repository),
    ("model", Role::Model),
    ("entity", Role::Model),
    ("hook", Role::Hook),
    ("store", Role::Store),
    ("context", Role::Store),
    ("api", Role::Api),
    ("utils", Role::Util),
    ("util", Role::Util),
    ("helpers", Role::Util),
    ("helper", Role::Util),
    ("page", Role::Page),
    ("layout", Role::Layout),
    ("types", Role::Types),
    ("schema", Role::Schema),
    ("schemas", Role::Schema),
    ("config", Role::Config),
];

/// Exact file stems (`page.tsx`, `layout.tsx`, `route.ts`, `types.ts`, `schema.ts`, `config.ts`, `env.ts`).
const EXACT_STEMS: &[(&str, Role)] = &[
    ("page", Role::Page),
    ("layout", Role::Layout),
    ("route", Role::Router),
    ("types", Role::Types),
    ("schema", Role::Schema),
    ("schemas", Role::Schema),
    ("config", Role::Config),
    ("env", Role::Config),
];

/// Folder names, plural or singular.
const FOLDERS: &[(&str, Role)] = &[
    ("controllers", Role::Controller),
    ("controller", Role::Controller),
    ("services", Role::Service),
    ("service", Role::Service),
    ("registries", Role::Registry),
    ("registry", Role::Registry),
    ("routers", Role::Router),
    ("router", Role::Router),
    ("routes", Role::Router),
    ("route", Role::Router),
    ("middlewares", Role::Middleware),
    ("middleware", Role::Middleware),
    ("repositories", Role::Repository),
    ("repository", Role::Repository),
    ("repos", Role::Repository),
    ("models", Role::Model),
    ("model", Role::Model),
    ("entities", Role::Model),
    ("hooks", Role::Hook),
    ("stores", Role::Store),
    ("store", Role::Store),
    ("contexts", Role::Store),
    ("context", Role::Store),
    ("state", Role::Store),
    ("api", Role::Api),
    ("apis", Role::Api),
    ("utils", Role::Util),
    ("util", Role::Util),
    ("helpers", Role::Util),
    ("pages", Role::Page),
    ("page", Role::Page),
    ("views", Role::Page),
    ("screens", Role::Page),
    ("layouts", Role::Layout),
    ("layout", Role::Layout),
    ("components", Role::Component),
    ("component", Role::Component),
    ("types", Role::Types),
    ("schemas", Role::Schema),
    ("schema", Role::Schema),
    ("configs", Role::Config),
    ("config", Role::Config),
];

/// The role of the source file at `path` (repo-relative, `/` separators):
/// from its name first, else its nearest enclosing folder with a role name.
/// Entry files are decided by the caller (they come from the graph).
pub fn classify_file(path: &str) -> Role {
    let mut parts: Vec<&str> = path.split('/').collect();
    let file = parts.pop().unwrap_or_default();
    if let Some(role) = from_file_name(file) {
        return role;
    }
    parts
        .iter()
        .rev()
        .find_map(|dir| from_folder_name(dir))
        .unwrap_or(Role::Other)
}

/// The role of the source file at `path`, applying whole-file shape (`Barrel`,
/// `Types`) before filename/suffix and folder rules (ADR 0008). Entry files
/// are decided by the caller (they come from the graph).
pub(crate) fn classify_file_with_shape(path: &str, shape: FileShape) -> Role {
    match shape {
        FileShape::Barrel => Role::Barrel,
        FileShape::Types => Role::Types,
        FileShape::Normal => classify_file(path),
    }
}

/// The role of a folder: its own name first, else the role all its source
/// files (`files`, already classified) share, else [`Role::Mixed`].
pub fn classify_folder(path: &str, files: &[Role]) -> Role {
    let name = path.rsplit('/').next().unwrap_or(path);
    if let Some(role) = from_folder_name(name) {
        return role;
    }
    match files.split_first() {
        Some((first, rest)) if *first != Role::Other && rest.iter().all(|r| r == first) => *first,
        _ => Role::Mixed,
    }
}

fn from_folder_name(name: &str) -> Option<Role> {
    let name = name.to_lowercase();
    FOLDERS.iter().find(|(n, _)| *n == name).map(|(_, r)| *r)
}

fn from_file_name(file: &str) -> Option<Role> {
    let file_lower = file.to_lowercase();
    if file_lower.ends_with(".d.ts")
        || file_lower.ends_with(".d.mts")
        || file_lower.ends_with(".d.cts")
    {
        return Some(Role::Types);
    }
    let stem = file.split('.').next().unwrap_or(file);
    let dotted: Vec<String> = file.split('.').skip(1).map(str::to_lowercase).collect();
    // `admin.controller.ts`: a middle part names the role.
    let inner = &dotted[..dotted.len().saturating_sub(1)];
    for part in inner.iter().rev() {
        if let Some((_, role)) = SUFFIXES.iter().find(|(n, _)| n == part) {
            return Some(*role);
        }
    }
    // Exact stems: `page.tsx`, `layout.tsx`, `route.ts`, `types.ts`, `schema.ts`, `config.ts`, `env.ts`.
    let lower = stem.to_lowercase();
    if let Some((_, role)) = EXACT_STEMS.iter().find(|(n, _)| *n == lower) {
        return Some(*role);
    }
    // `useAuth.ts` is a hook, `use-auth.ts` too.
    if let Some(rest) = stem.strip_prefix("use")
        && rest
            .chars()
            .next()
            .is_some_and(|c| c.is_uppercase() || c == '-' || c == '_')
    {
        return Some(Role::Hook);
    }
    // `AdminController.ts`, `admin_service.py`, `auth-middleware.ts`.
    if lower.len() > 3 {
        for (name, role) in SUFFIXES {
            if lower.ends_with(name) && lower.len() > name.len() && name.len() >= 4 {
                let boundary = stem.len() - name.len();
                let before = stem[..boundary].chars().last();
                let camel = stem[boundary..]
                    .chars()
                    .next()
                    .is_some_and(char::is_uppercase);
                if camel || matches!(before, Some('-' | '_')) {
                    return Some(*role);
                }
            }
        }
    }
    None
}
