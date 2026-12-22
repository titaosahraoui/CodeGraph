// The names shown for a symbol, inside its container and on its own (ADR 0003).

import type { CodeNode } from "../types/graph";

export function displayLabel(node: Pick<CodeNode, "displayLabel" | "label">): string {
  return node.displayLabel || node.label;
}

/** With its owner in front, for a member drawn away from its container: `User.greet`, `Suite › adds two`. */
export function qualifiedLabel(node: Pick<CodeNode, "displayLabel" | "label" | "ownerLabel" | "archetype">): string {
  const name = displayLabel(node);
  if (!node.ownerLabel) return name;
  const isIdentifier = node.archetype !== "test" && /^[\w$#]+$/.test(name);
  return `${node.ownerLabel.label}${isIdentifier ? "." : " › "}${name}`;
}
