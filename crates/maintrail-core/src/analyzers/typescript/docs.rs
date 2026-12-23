//! Deterministic TSDoc/JSDoc opening prose, `@deprecated`, and compact
//! AST-derived signatures for TypeScript/JavaScript symbols (ADR 0003).

use super::text;
use tree_sitter::Node;

const MAX_SIGNATURE_LEN: usize = 200;

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct DocMeta {
    pub summary: Option<String>,
    /// Empty string when `@deprecated` has no reason text.
    pub deprecated: Option<String>,
}

/// Extracts opening prose and `@deprecated` from the TSDoc/JSDoc comment
/// immediately preceding `item` (or its enclosing `export` / `declare` wrapper).
pub(super) fn extract_doc(source: &str, item: Node) -> DocMeta {
    let Some(comment) = preceding_jsdoc(source, item) else {
        return DocMeta::default();
    };
    parse_jsdoc(text(source, comment))
}

fn preceding_jsdoc<'t>(source: &str, item: Node<'t>) -> Option<Node<'t>> {
    let mut anchor = item;
    loop {
        if let Some(found) = adjacent_jsdoc_sibling(source, anchor) {
            return Some(found);
        }
        let parent = anchor.parent()?;
        if matches!(parent.kind(), "export_statement" | "ambient_declaration") {
            anchor = parent;
        } else {
            return None;
        }
    }
}

fn adjacent_jsdoc_sibling<'t>(source: &str, anchor: Node<'t>) -> Option<Node<'t>> {
    let mut next_start_row = anchor.start_position().row;
    let mut prev = anchor.prev_sibling();
    while let Some(sib) = prev {
        if sib.kind() == "comment" {
            // Require no blank line between comment block and declaration.
            if next_start_row.saturating_sub(sib.end_position().row) > 1 {
                return None;
            }
            let raw = text(source, sib);
            if raw.starts_with("/**") && !raw.starts_with("/***") && raw.ends_with("*/") {
                return Some(sib);
            }
            next_start_row = sib.start_position().row;
            prev = sib.prev_sibling();
            continue;
        }
        return None;
    }
    None
}

fn parse_jsdoc(raw: &str) -> DocMeta {
    let inner = raw
        .strip_prefix("/**")
        .and_then(|s| s.strip_suffix("*/"))
        .unwrap_or("");
    let lines: Vec<String> = inner.lines().map(strip_jsdoc_line).collect();

    let mut prose: Vec<&str> = Vec::new();
    let mut in_prose = true;
    let mut deprecated_lines: Vec<String> = Vec::new();
    let mut has_deprecated = false;
    let mut in_deprecated = false;

    for line in &lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if in_prose && !prose.is_empty() {
                in_prose = false;
            }
            in_deprecated = false;
            continue;
        }
        if let Some(rest) = strip_tag(trimmed, "deprecated") {
            in_prose = false;
            has_deprecated = true;
            in_deprecated = true;
            if !rest.is_empty() {
                deprecated_lines.push(rest.to_string());
            }
            continue;
        }
        if trimmed.starts_with('@') {
            in_prose = false;
            in_deprecated = false;
            continue;
        }
        if in_prose {
            prose.push(trimmed);
        } else if in_deprecated {
            deprecated_lines.push(trimmed.to_string());
        }
    }

    let summary = if prose.is_empty() {
        None
    } else {
        let joined = prose.join(" ");
        let cleaned = collapse_ws(&unwrap_inline_links(&joined));
        (!cleaned.is_empty()).then_some(cleaned)
    };

    let deprecated = has_deprecated
        .then(|| collapse_ws(&unwrap_inline_links(&deprecated_lines.join(" "))));

    DocMeta {
        summary,
        deprecated,
    }
}

fn strip_jsdoc_line(line: &str) -> String {
    let trimmed = line.trim_start();
    if let Some(rest) = trimmed.strip_prefix('*') {
        rest.strip_prefix(' ').unwrap_or(rest).trim_end().to_string()
    } else {
        trimmed.trim_end().to_string()
    }
}

fn strip_tag<'a>(line: &'a str, tag: &str) -> Option<&'a str> {
    let rest = line.strip_prefix('@')?.strip_prefix(tag)?;
    if rest.is_empty() {
        Some("")
    } else if rest.starts_with(char::is_whitespace) {
        Some(rest.trim())
    } else {
        None
    }
}

/// Replaces `{@link Target}`, `{@link Target label}`, `{@link Target | label}`,
/// `{@linkcode Target}`, and `{@linkplain Target}` with readable inline text.
fn unwrap_inline_links(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("{@link") {
        out.push_str(&rest[..start]);
        let after_prefix = &rest[start + "{@link".len()..];
        let tag_tail = if let Some(t) = after_prefix.strip_prefix("code") {
            t
        } else if let Some(t) = after_prefix.strip_prefix("plain") {
            t
        } else {
            after_prefix
        };
        if !tag_tail.starts_with(char::is_whitespace) {
            out.push_str(&rest[start..start + "{@link".len()]);
            rest = after_prefix;
            continue;
        }
        let Some(end) = tag_tail.find('}') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let body = tag_tail[..end].trim();
        let display = if let Some((_, label)) = body.split_once('|') {
            label.trim()
        } else if let Some((target, label)) = body.split_once(char::is_whitespace) {
            let label = label.trim();
            if label.is_empty() { target } else { label }
        } else {
            body
        };
        out.push_str(display);
        rest = &tag_tail[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Compact single-line signature for a function, method, arrow, or overload signature.
pub(super) fn function_signature(source: &str, fn_node: Node) -> Option<String> {
    let type_params = fn_node
        .child_by_field_name("type_parameters")
        .map(|n| text(source, n));
    let params = if let Some(p) = fn_node.child_by_field_name("parameters") {
        text(source, p).to_string()
    } else if let Some(p) = fn_node.child_by_field_name("parameter") {
        format!("({})", text(source, p))
    } else {
        return None;
    };
    let return_type = fn_node
        .child_by_field_name("return_type")
        .map(|n| text(source, n));
    let mut raw = String::new();
    if let Some(tp) = type_params {
        raw.push_str(tp);
    }
    raw.push_str(&params);
    if let Some(rt) = return_type {
        raw.push_str(rt);
    }
    let compact = collapse_ws(&raw);
    (!compact.is_empty()).then(|| truncate(&compact, MAX_SIGNATURE_LEN))
}

/// Compact single-line RHS signature for a `type` alias declaration.
pub(super) fn type_alias_signature(source: &str, node: Node) -> Option<String> {
    let value = node.child_by_field_name("value")?;
    let compact = collapse_ws(text(source, value));
    (!compact.is_empty()).then(|| truncate(&compact, MAX_SIGNATURE_LEN))
}

/// Compact member preview for an `enum` / `const enum` declaration (`A | B | C`).
pub(super) fn enum_signature(source: &str, node: Node) -> Option<String> {
    let body = node.child_by_field_name("body")?;
    let mut members = Vec::new();
    let mut cursor = body.walk();
    for child in body.named_children(&mut cursor) {
        let name_node = match child.kind() {
            "enum_assignment" => child.child_by_field_name("name"),
            "property_identifier" | "string" => Some(child),
            _ => None,
        };
        if let Some(n) = name_node {
            let member = collapse_ws(text(source, n));
            if !member.is_empty() {
                members.push(member);
            }
        }
    }
    if members.is_empty() {
        return None;
    }
    Some(truncate(&members.join(" | "), MAX_SIGNATURE_LEN))
}

/// Explicit `: Type` annotation on a variable declarator, when present.
pub(super) fn value_type_annotation(source: &str, declarator: Node) -> Option<String> {
    let ty = declarator.child_by_field_name("type")?;
    let compact = collapse_ws(text(source, ty));
    (!compact.is_empty()).then(|| truncate(&compact, MAX_SIGNATURE_LEN))
}

pub(super) fn collapse_ws(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn truncate(input: &str, max_chars: usize) -> String {
    let count = input.chars().count();
    if count <= max_chars {
        return input.to_string();
    }
    let mut out: String = input.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}
