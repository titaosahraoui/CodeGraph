//! Name-based call resolution with TS/JS scoping: same-file scope → import
//! binding (relative specifiers, re-exports, `export *`) → `this` methods →
//! unique global match. Never guesses: several candidates leave a call
//! unresolved. Bare specifiers (packages) are external: their calls drop.
//! Path aliases come from tsconfig/jsconfig `baseUrl` and `paths`.

use super::SymbolIndex;
use crate::analyzers::{CallSite, CalleeExpr, DefinedSymbol, ImportBinding, Receiver};
use crate::model::{Archetype, EdgeKind, EntryKind, Language, NodeKind};

/// The target of a TS/JS call site, if one can be told.
pub(super) fn resolve_site(site: &CallSite, index: &SymbolIndex) -> Option<String> {
    let accept = target_predicate(site);
    let caller = Caller {
        index,
        symbol: index.get(&site.caller_id)?,
        accept,
        is_type_ref: site.edge_kind == EdgeKind::TypeRef,
    };
    let target = match &site.callee {
        CalleeExpr::Plain { name } => caller.plain(name),
        CalleeExpr::Path { segments } => match segments.as_slice() {
            // `<Layout.Header />`: else the component named by the last segment.
            [object, name] if site.edge_kind == EdgeKind::Render => {
                caller.member(object, name).or_else(|| caller.plain(name))
            }
            [object, name] => caller.member(object, name),
            _ => None,
        },
        CalleeExpr::Method {
            receiver: Receiver::SelfValue,
            name,
        } => caller.this_method(name),
        CalleeExpr::Method {
            receiver: Receiver::Other,
            name,
        } => caller.any_method(name),
        CalleeExpr::Method {
            receiver: Receiver::SelfField { .. } | Receiver::Typed { .. },
            ..
        }
        | CalleeExpr::Macro { .. } => None,
        CalleeExpr::Command { name } => command(index, name),
        CalleeExpr::StructLiteral { .. } => None,
        CalleeExpr::Node { id } => index.get(id),
        CalleeExpr::ModuleExport {
            specifier,
            export_name,
        } => {
            let file = resolve_specifier(index, caller.file(), specifier)?;
            match export(index, &file, export_name, 0, accept, false) {
                Found::Symbol(s) => Some(s),
                _ => None,
            }
        }
    }?;
    let target = match site.edge_kind {
        EdgeKind::Instantiate => index.instantiated(target),
        _ => target,
    };
    Some(target.node.id.clone())
}

type AcceptFn = fn(&DefinedSymbol) -> bool;

fn target_predicate(site: &CallSite) -> AcceptFn {
    match site.edge_kind {
        EdgeKind::Render => is_renderable,
        EdgeKind::Wire => match site.detail.as_deref() {
            Some("useContext") => is_context_wire_target,
            Some("mount" | "use" | "lazy") => is_value_or_callable_wire_target,
            _ => is_callable_wire_target,
        },
        EdgeKind::TypeRef => is_type_target,
        EdgeKind::Call | EdgeKind::Instantiate | EdgeKind::Dispatch => is_callable,
    }
}

/// Globals of JS runtimes and test frameworks: a project function of the
/// same name elsewhere is not what a bare call means.
const GLOBALS: &[&str] = &[
    "setTimeout",
    "setInterval",
    "clearTimeout",
    "clearInterval",
    "queueMicrotask",
    "requestAnimationFrame",
    "fetch",
    "parseInt",
    "parseFloat",
    "isNaN",
    "require",
    "structuredClone",
    "encodeURIComponent",
    "decodeURIComponent",
    "alert",
    "Promise",
    "Error",
    "TypeError",
    "Map",
    "Set",
    "WeakMap",
    "Date",
    "Array",
    "Object",
    "String",
    "Number",
    "Boolean",
    "Symbol",
    "RegExp",
    "URL",
    "expect",
    "beforeEach",
    "afterEach",
    "beforeAll",
    "afterAll",
];

/// Objects whose methods are the runtime's, never the project's.
const GLOBAL_OBJECTS: &[&str] = &[
    "console",
    "Math",
    "JSON",
    "Object",
    "Array",
    "Promise",
    "Reflect",
    "Number",
    "String",
    "Date",
    "Symbol",
    "window",
    "document",
    "globalThis",
    "process",
    "navigator",
    "localStorage",
    "sessionStorage",
];

/// Methods of built-in types (arrays, strings, maps, promises, DOM,
/// streams, Express responses): on a receiver of unknown type, a project
/// method with one of these names is no more likely the target.
const BUILTIN_METHODS: &[&str] = &[
    "push",
    "pop",
    "shift",
    "unshift",
    "slice",
    "splice",
    "concat",
    "join",
    "map",
    "forEach",
    "filter",
    "reduce",
    "some",
    "every",
    "find",
    "findIndex",
    "includes",
    "indexOf",
    "flat",
    "flatMap",
    "sort",
    "reverse",
    "keys",
    "values",
    "entries",
    "get",
    "set",
    "has",
    "delete",
    "clear",
    "add",
    "then",
    "catch",
    "finally",
    "toString",
    "valueOf",
    "split",
    "trim",
    "replace",
    "replaceAll",
    "startsWith",
    "endsWith",
    "toLowerCase",
    "toUpperCase",
    "padStart",
    "match",
    "test",
    "exec",
    "log",
    "error",
    "warn",
    "info",
    "debug",
    "json",
    "send",
    "status",
    "end",
    "write",
    "emit",
    "on",
    "off",
    "once",
    "addEventListener",
    "removeEventListener",
    "preventDefault",
    "stopPropagation",
    "querySelector",
    "getElementById",
    "appendChild",
    "bind",
    "call",
    "apply",
    "next",
    "resolve",
    "reject",
    "toFixed",
    "at",
    "fill",
];

/// Re-exports may lead to further re-exports; stop after this many hops.
const MAX_HOPS: usize = 6;

/// File extensions a relative specifier may leave out, in the order tried.
const EXTENSIONS: &[&str] = &["ts", "tsx", "js", "jsx", "mjs"];

struct Caller<'a> {
    index: &'a SymbolIndex,
    symbol: &'a DefinedSymbol,
    accept: AcceptFn,
    is_type_ref: bool,
}

/// How an import lookup ended.
enum Found<'a> {
    Symbol(&'a DefinedSymbol),
    /// The name leads out of the project (a package): no edge.
    External,
    /// A namespace (`import * as ns`): the file holding its exports.
    Namespace(String),
    Unknown,
}

impl<'a> Caller<'a> {
    fn file(&self) -> &'a str {
        &self.symbol.node.file_path
    }

    /// `name(..)`, `new Name()`, `<Name />`, wire reference, or type reference.
    fn plain(&self, name: &str) -> Option<&'a DefinedSymbol> {
        if let Some(found) = self.in_scope_matching(name, self.accept) {
            return Some(found);
        }
        if let Some(binding) = self.binding(self.file(), name) {
            if binding.is_type_only && !self.is_type_ref {
                return None;
            }
            return match follow(self.index, self.file(), binding, 0, self.accept, self.is_type_ref) {
                Found::Symbol(s) => Some(s),
                _ => None,
            };
        }
        if GLOBALS.contains(&name) || (self.is_type_ref && TS_BUILTIN_TYPES.contains(&name)) {
            return None;
        }
        let global: Vec<_> = self
            .index
            .by_name(name)
            .into_iter()
            .filter(|s| is_top_level_ts(s) && (self.accept)(s))
            .filter(|s| s.node.file_path != self.file())
            .collect();
        only(global)
    }

    /// Ownerless symbols named `name` in the caller's file that are in scope
    /// at the call: declared in the caller (or a function enclosing it),
    /// else at the top level. The innermost scope wins.
    fn in_scope_matching(&self, name: &str, accept: AcceptFn) -> Option<&'a DefinedSymbol> {
        let candidates: Vec<_> = self
            .index
            .in_file(self.file(), name)
            .into_iter()
            .filter(|s| accept(s))
            .collect();
        let mut scope = Some(self.symbol);
        while let Some(function) = scope {
            let declared_here: Vec<_> = candidates
                .iter()
                .copied()
                .filter(|s| s.enclosing_fn.as_deref() == Some(function.node.id.as_str()))
                .collect();
            if !declared_here.is_empty() {
                return only(declared_here);
            }
            scope = function
                .enclosing_fn
                .as_deref()
                .and_then(|id| self.index.get(id));
        }
        only(
            candidates
                .into_iter()
                .filter(|s| s.enclosing_fn.is_none())
                .collect(),
        )
    }

    fn binding(&self, file: &str, name: &str) -> Option<&'a ImportBinding> {
        binding(self.index, file, name)
    }

    /// `object.name(..)`: a namespace import's export, a class's static
    /// method, an object-literal container's method, else a method of an
    /// unknown receiver.
    fn member(&self, object: &str, name: &str) -> Option<&'a DefinedSymbol> {
        let container = if let Some(binding) = self.binding(self.file(), object) {
            if binding.is_type_only && !self.is_type_ref {
                return None;
            }
            match follow(
                self.index,
                self.file(),
                binding,
                0,
                is_member_container,
                self.is_type_ref,
            ) {
                Found::Namespace(file) => {
                    return match export(self.index, &file, name, 0, self.accept, self.is_type_ref) {
                        Found::Symbol(s) => Some(s),
                        _ => None,
                    };
                }
                Found::Symbol(s) => Some(s),
                Found::External => return None,
                Found::Unknown => None,
            }
        } else {
            self.in_scope_matching(object, is_member_container)
        };
        if let Some(container) = container
            && matches!(
                container.node.kind,
                NodeKind::Class | NodeKind::Value | NodeKind::Module
            )
            && let Some(member) = self.index.member(&container.node.id, name)
            && (self.accept)(member)
        {
            return Some(member);
        }
        if GLOBAL_OBJECTS.contains(&object) || self.is_type_ref {
            return None;
        }
        self.any_method(name)
    }

    /// `this.name()`: a method of the class the caller belongs to (also
    /// from a function nested in one of its methods).
    fn this_method(&self, name: &str) -> Option<&'a DefinedSymbol> {
        let mut scope = Some(self.symbol);
        while let Some(function) = scope {
            if function.owner.is_some() {
                let class = self.index.get(function.node.parent_id.as_deref()?)?;
                return self.index.member(&class.node.id, name);
            }
            scope = function
                .enclosing_fn
                .as_deref()
                .and_then(|id| self.index.get(id));
        }
        None
    }

    /// `x.name()` on a receiver of unknown type: the only TS method with
    /// that name in the project.
    fn any_method(&self, name: &str) -> Option<&'a DefinedSymbol> {
        if BUILTIN_METHODS.contains(&name) {
            return None;
        }
        let methods: Vec<_> = self
            .index
            .by_name(name)
            .into_iter()
            .filter(|s| s.owner.is_some() && s.node.language == Language::Typescript)
            .collect();
        only(methods)
    }
}

/// The project file that really defines `name`, as imported from `file`:
/// `file` itself unless it only re-exports the name (a barrel), in which
/// case the re-export is followed. `file` when the name cannot be traced.
pub(crate) fn defining_file(index: &SymbolIndex, file: &str, name: &str) -> String {
    trace_definition(index, file, name, 0).unwrap_or_else(|| file.to_string())
}

fn trace_definition(index: &SymbolIndex, file: &str, name: &str, hops: usize) -> Option<String> {
    if hops > MAX_HOPS {
        return None;
    }
    let scope = index.file_scope(file)?;
    // `export { default } from './x'` binds the name `default` itself.
    let local = match (name, scope.default_export.as_deref()) {
        ("default", Some(local)) => local,
        _ => name,
    };
    if !index
        .in_file(file, local)
        .into_iter()
        .all(|s| s.enclosing_fn.is_some())
    {
        return Some(file.to_string());
    }
    if let Some(binding) = scope
        .imports
        .iter()
        .find(|b| b.local_name == local && b.local_name != "*")
    {
        let [specifier, imported] = binding.path.as_slice() else {
            return None;
        };
        let target = resolve_specifier(index, file, specifier)?;
        // Constants are no symbols: when the trace ends, the file re-exported from is the best answer.
        return trace_definition(index, &target, imported, hops + 1).or(Some(target));
    }
    if name == "default" {
        return None;
    }
    for star in scope.imports.iter().filter(|b| b.local_name == "*") {
        let [specifier, _] = star.path.as_slice() else {
            continue;
        };
        if let Some(target) = resolve_specifier(index, file, specifier)
            && let Some(found) = trace_definition(index, &target, name, hops + 1)
        {
            return Some(found);
        }
    }
    None
}

/// The binding of local name `name` in `file`, if it imports one.
fn binding<'a>(index: &'a SymbolIndex, file: &str, name: &str) -> Option<&'a ImportBinding> {
    index
        .file_scope(file)?
        .imports
        .iter()
        .find(|b| b.local_name == name)
}

/// Result of Pass 1 core cross-file lookup for an untagged TS/JS import binding
/// when `verbatimModuleSyntax` is off (ADR 0006).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BindingKind {
    Value,
    TypeOnly,
    Ambiguous,
}

/// Classifies the imported binding `name` from `target_file` by following
/// explicit `export type` markers and inspecting top-level declarations across
/// re-export chains. Returns `Ambiguous` when unresolved, cyclic, or conflicting.
pub(crate) fn classify_binding(
    index: &SymbolIndex,
    target_file: &str,
    name: &str,
) -> BindingKind {
    let mut visited = std::collections::HashSet::new();
    classify_binding_rec(index, target_file, name, 0, &mut visited).unwrap_or(BindingKind::Ambiguous)
}

fn classify_binding_rec(
    index: &SymbolIndex,
    file: &str,
    name: &str,
    hops: usize,
    visited: &mut std::collections::HashSet<(String, String)>,
) -> Option<BindingKind> {
    if hops > MAX_HOPS || !visited.insert((file.to_string(), name.to_string())) {
        return Some(BindingKind::Ambiguous);
    }
    let scope = index.file_scope(file)?;
    let local = match (name, scope.default_export.as_deref()) {
        ("default", Some(local)) => local,
        _ => name,
    };
    let mut has_type = false;
    let mut has_value = false;
    for sym in index.in_file(file, local) {
        if sym.enclosing_fn.is_some() || sym.owner.is_some() || sym.node.is_exported == Some(false)
        {
            continue;
        }
        match sym.node.kind {
            NodeKind::Interface | NodeKind::TypeAlias => has_type = true,
            NodeKind::Function
            | NodeKind::Class
            | NodeKind::Enum
            | NodeKind::Value
            | NodeKind::Module => has_value = true,
            _ => {}
        }
    }
    if has_value {
        return Some(BindingKind::Value);
    }
    if has_type {
        return Some(BindingKind::TypeOnly);
    }
    let named_bindings: Vec<&ImportBinding> = scope
        .imports
        .iter()
        .filter(|b| b.local_name == local && b.local_name != "*")
        .collect();
    if named_bindings.len() > 1 {
        return Some(BindingKind::Ambiguous);
    }
    if let [binding] = named_bindings.as_slice() {
        if binding.is_type_only {
            return Some(BindingKind::TypeOnly);
        }
        let [specifier, imported] = binding.path.as_slice() else {
            return Some(BindingKind::Ambiguous);
        };
        let Some(target) = resolve_specifier(index, file, specifier) else {
            return Some(BindingKind::Ambiguous);
        };
        if imported == "*" {
            return Some(BindingKind::Ambiguous);
        }
        return classify_binding_rec(index, &target, imported, hops + 1, visited);
    }
    if name == "default" {
        return None;
    }
    let mut found: Option<BindingKind> = None;
    for star in scope.imports.iter().filter(|b| b.local_name == "*") {
        let [specifier, _] = star.path.as_slice() else {
            continue;
        };
        let Some(target) = resolve_specifier(index, file, specifier) else {
            // Re-exporting from a library package makes resolution ambiguous.
            return Some(BindingKind::Ambiguous);
        };
        if let Some(mut kind) = classify_binding_rec(index, &target, name, hops + 1, visited) {
            if star.is_type_only && kind != BindingKind::Ambiguous {
                kind = BindingKind::TypeOnly;
            }
            if found.is_some() {
                return Some(BindingKind::Ambiguous);
            }
            found = Some(kind);
        }
    }
    found
}

/// What an import binding in `from_file` brings in.
fn follow<'a>(
    index: &'a SymbolIndex,
    from_file: &str,
    binding: &ImportBinding,
    hops: usize,
    accept: AcceptFn,
    allow_type_only: bool,
) -> Found<'a> {
    if binding.is_type_only && !allow_type_only {
        return Found::Unknown;
    }
    let [specifier, imported] = binding.path.as_slice() else {
        return Found::Unknown;
    };
    let Some(file) = resolve_specifier(index, from_file, specifier) else {
        return if specifier.starts_with('.') {
            Found::Unknown
        } else {
            Found::External
        };
    };
    if imported == "*" {
        return Found::Namespace(file);
    }
    export(index, &file, imported, hops + 1, accept, allow_type_only)
}

/// The project symbol `file` exports as `name`: declared there, imported
/// and re-exported, or re-exported by an `export *`.
fn export<'a>(
    index: &'a SymbolIndex,
    file: &str,
    name: &str,
    hops: usize,
    accept: AcceptFn,
    allow_type_only: bool,
) -> Found<'a> {
    if hops > MAX_HOPS {
        return Found::Unknown;
    }
    let Some(scope) = index.file_scope(file) else {
        return Found::Unknown;
    };
    let local = if name == "default" {
        match &scope.default_export {
            Some(local) => local.as_str(),
            None => return Found::Unknown,
        }
    } else {
        name
    };
    let declared: Vec<_> = index
        .in_file(file, local)
        .into_iter()
        .filter(|s| s.enclosing_fn.is_none() && accept(s))
        .collect();
    if let Some(found) = only(declared) {
        return Found::Symbol(found);
    }
    if let Some(binding) = scope
        .imports
        .iter()
        .find(|b| b.local_name == local && b.local_name != "*")
    {
        return follow(index, file, binding, hops, accept, allow_type_only);
    }
    if name == "default" {
        return Found::Unknown;
    }
    // `export * from './x'`: the first star re-export that has it.
    for star in scope.imports.iter().filter(|b| b.local_name == "*") {
        if star.is_type_only && !allow_type_only {
            continue;
        }
        let [specifier, _] = star.path.as_slice() else {
            continue;
        };
        if let Some(target) = resolve_specifier(index, file, specifier)
            && let found @ Found::Symbol(_) =
                export(index, &target, name, hops + 1, accept, allow_type_only)
        {
            return found;
        }
    }
    Found::Unknown
}

/// The analyzed file a specifier names, seen from `from_file`: relative as
/// written, with an extension added, as a directory's `index`, or (for
/// `./x.js`) the TypeScript source it stands for; or through a tsconfig
/// `baseUrl`/`paths` alias. `None` for packages.
pub(crate) fn resolve_specifier(
    index: &SymbolIndex,
    from_file: &str,
    specifier: &str,
) -> Option<String> {
    if !specifier.starts_with('.') {
        return index
            .aliases()
            .candidates(from_file, specifier)
            .iter()
            .find_map(|base| find_file(index, base));
    }
    let mut parts: Vec<&str> = from_file.split('/').collect();
    parts.pop();
    for segment in specifier.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    find_file(index, &parts.join("/"))
}

/// The analyzed file `base` stands for, probing extensions and `index`.
fn find_file(index: &SymbolIndex, base: &str) -> Option<String> {
    let mut candidates = vec![base.to_string()];
    if let Some((stem, ext)) = base.rsplit_once('.')
        && matches!(ext, "js" | "jsx" | "mjs")
    {
        candidates.extend(["ts", "tsx"].map(|e| format!("{stem}.{e}")));
    }
    candidates.extend(EXTENSIONS.iter().map(|e| format!("{base}.{e}")));
    candidates.extend(EXTENSIONS.iter().map(|e| format!("{base}/index.{e}")));
    candidates.into_iter().find(|c| index.has_file(c))
}

/// `invoke("name")`: the Tauri command `name`, if exactly one is defined.
fn command<'a>(index: &'a SymbolIndex, name: &str) -> Option<&'a DefinedSymbol> {
    only(
        index
            .by_name(name)
            .into_iter()
            .filter(|s| s.node.entry_kind == Some(EntryKind::Command))
            .collect(),
    )
}

/// Built-in TypeScript utility and runtime type names ignored for `typeRef` edges.
pub(crate) const TS_BUILTIN_TYPES: &[&str] = &[
    "Partial",
    "Required",
    "Readonly",
    "Record",
    "Pick",
    "Omit",
    "Exclude",
    "Extract",
    "NonNullable",
    "Parameters",
    "ConstructorParameters",
    "ReturnType",
    "InstanceType",
    "ThisParameterType",
    "OmitThisParameter",
    "ThisType",
    "Awaited",
    "Uppercase",
    "Lowercase",
    "Capitalize",
    "Uncapitalize",
    "Promise",
    "Array",
    "ReadonlyArray",
    "Map",
    "Set",
    "WeakMap",
    "WeakSet",
    "Date",
    "RegExp",
    "Error",
    "TypeError",
    "RangeError",
    "SyntaxError",
    "Symbol",
    "Function",
    "Object",
    "Number",
    "String",
    "Boolean",
    "BigInt",
    "NoInfer",
    "Iterable",
    "Iterator",
    "AsyncIterable",
    "AsyncIterator",
    "Generator",
    "AsyncGenerator",
    "PropertyKey",
    "PromiseLike",
    "ArrayLike",
    "HTMLElement",
    "HTMLInputElement",
    "HTMLButtonElement",
    "HTMLDivElement",
    "Element",
    "Node",
    "Event",
    "MouseEvent",
    "KeyboardEvent",
    "FormEvent",
    "ChangeEvent",
    "Request",
    "Response",
    "Headers",
    "URL",
    "URLSearchParams",
    "FormData",
    "Blob",
    "File",
    "AbortSignal",
    "AbortController",
    "ReadableStream",
    "WritableStream",
    "BodyInit",
    "HeadersInit",
    "RequestInit",
    "ResponseInit",
];

fn is_top_level_ts(s: &DefinedSymbol) -> bool {
    s.node.language == Language::Typescript && s.owner.is_none() && s.enclosing_fn.is_none()
}

/// What a name can call or construct: functions and classes.
fn is_callable(s: &DefinedSymbol) -> bool {
    matches!(s.node.kind, NodeKind::Function | NodeKind::Class)
}

/// What a JSX tag can render: functions, classes, and `lazy` component values.
fn is_renderable(s: &DefinedSymbol) -> bool {
    is_callable(s)
        || (s.node.kind == NodeKind::Value && s.node.archetype == Some(Archetype::Component))
}

/// Wire target for event props, callbacks, HOCs, and route handlers (excludes non-callable values).
fn is_callable_wire_target(s: &DefinedSymbol) -> bool {
    matches!(
        s.node.kind,
        NodeKind::Function | NodeKind::Method | NodeKind::Class
    ) || (s.node.kind == NodeKind::Value && s.node.archetype == Some(Archetype::Component))
}

/// Wire target for `useContext(Ctx)`: allows `Context` / non-schema value nodes too.
fn is_context_wire_target(s: &DefinedSymbol) -> bool {
    is_callable_wire_target(s)
        || (s.node.kind == NodeKind::Value && s.node.archetype != Some(Archetype::Schema))
}

/// Wire target for Express `mount`/`use` and `lazy()` dynamic imports (routers, components, values).
fn is_value_or_callable_wire_target(s: &DefinedSymbol) -> bool {
    matches!(
        s.node.kind,
        NodeKind::Function | NodeKind::Method | NodeKind::Class | NodeKind::Value
    )
}

/// Containers that may own nested methods accessed via `object.method`.
fn is_member_container(s: &DefinedSymbol) -> bool {
    matches!(
        s.node.kind,
        NodeKind::Class | NodeKind::Value | NodeKind::Module
    )
}

/// Compile-time targets valid for `typeRef` edges.
fn is_type_target(s: &DefinedSymbol) -> bool {
    matches!(
        s.node.kind,
        NodeKind::Interface | NodeKind::TypeAlias | NodeKind::Enum | NodeKind::Class
    )
}

fn only(candidates: Vec<&DefinedSymbol>) -> Option<&DefinedSymbol> {
    match candidates.as_slice() {
        [one] => Some(one),
        _ => None,
    }
}
