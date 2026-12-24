import type { CodeNode } from "../types/graph";
import type { GroupedNode } from "../layout/grouping";

// Mirror the resolver's eligibility check. A callback parameter can itself
// contain a typed parameter list, so only inspect the outer closing paren.
function eligible(node: CodeNode): boolean {
  if (node.language !== "typescript" || node.summary?.trim()) return false;
  const callable = node.kind !== "class" && node.archetype &&
    ["component", "hook", "effect", "handler", "route", "middleware"].includes(node.archetype);
  if (!callable && !["function", "method", "value"].includes(node.kind)) return false;
  const signature = node.signature?.trim() ?? "";
  if (signature.startsWith(":")) return false;
  let depth = 0;
  let generic = 0;
  for (let i = 0; i < signature.length; i++) {
    const c = signature[i];
    if (!depth && c === "<") generic++;
    if (!depth && c === ">" && generic && signature[i - 1] !== "=") generic--;
    if (generic) continue;
    if (c === "(") depth++;
    if (c === ")" && depth > 0 && --depth === 0) return !signature.slice(i + 1).trimStart().startsWith(":");
  }
  return true;
}

export function hoverTargets(file: CodeNode[], panel?: CodeNode): string[] {
  const nodes = panel ? [...file, panel] : file;
  return [...new Set(nodes.filter(eligible).map(n => n.id))];
}

export function inferredReturn(node: CodeNode, suffix?: string) {
  return suffix?.startsWith("→ ") && eligible(node) ? suffix : undefined;
}

export function enrich(node: CodeNode, metadata?: ReadonlyMap<string, CodeNode>, signatures?: Record<string, string>) {
  const upgrade = metadata?.get(node.id);
  const current = upgrade
    ? { ...node, archetype: upgrade.archetype, archetypeConfidence: upgrade.archetypeConfidence }
    : node;
  const suffix = inferredReturn(current, signatures?.[node.id]);
  if (!suffix) return current;
  return { ...current, signature: [current.signature, suffix].filter(Boolean).join(" ") };
}

/** Apply to already placed cards, never to layout inputs or the engine's raw graph. */
export function enrichCards(nodes: GroupedNode[], decorate: (node: CodeNode) => CodeNode): GroupedNode[] {
  return nodes.map((card) => {
    if (card.type !== "code" && card.type !== "container") return card;
    const node = decorate(card.data.node);
    if (node === card.data.node) return card;
    return { ...card, data: { ...card.data, node } } as typeof card;
  });
}
