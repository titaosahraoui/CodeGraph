// The names shown for a symbol, inside its container and on its own (ADR 0003).

import type { CodeNode, Directive } from "../types/graph";

export function displayLabel(node: Pick<CodeNode, "displayLabel" | "label">): string {
  return node.displayLabel || node.label;
}

/** With its owner in front, for a member drawn away from its container: `User.greet`, `Suite › adds two`. */
export function qualifiedLabel(
  node: Pick<CodeNode, "displayLabel" | "label" | "ownerLabel" | "archetype" | "parentId"> & Partial<Pick<CodeNode, "language" | "rust">>,
): string {
  const name = displayLabel(node);
  if (node.language === "rust") {
    const owner = node.ownerLabel?.label;
    if (!owner) return name;
    const trait = node.rust?.traitName;
    if (trait) return `<${owner} as ${trait}>::${name}`;
    return owner + (/^(task|callback) /.test(name) ? " \u203a " : "::") + name;
  }
  const owner = node.ownerLabel?.label ?? (node.parentId && symbolPath(node.parentId));
  if (!owner) return name;
  const isIdentifier = node.archetype !== "test" && /^[\w$#]+$/.test(name);
  return `${owner}${isIdentifier ? "." : " › "}${name}`;
}

/** A runtime boundary as the source spells it. */
export function directiveLabel(directive: Directive): string {
  return `"use ${directive}"`;
}

/** The symbol part of a node id, without the `@L<line>` that tells duplicates apart. */
function symbolPath(id: string): string {
  return id.slice(id.indexOf("::") + 2).replace(/@L\d+/g, "");
}
