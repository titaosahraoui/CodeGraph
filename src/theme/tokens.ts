// Shared semantic color tokens, edge encodings, and WCAG contrast helpers (ADR 0007, ADR 0008).

import type { Archetype, CodeNode, EdgeKind, ImportMode, NodeKind } from "../types/graph";
import type { Theme } from "./theme";

export interface ThemeColor {
  readonly dark: string;
  readonly light: string;
}

export type SemanticFamily =
  | "ui"
  | "entry"
  | "logic"
  | "data"
  | "contract"
  | "test"
  | "module"
  | "neutral";

export interface SemanticFamilyToken extends ThemeColor {
  readonly label: string;
  readonly symbols: string;
  readonly roles: string;
}

/** Dark Modern and Light Modern canvas / panel surface colors used for WCAG checks. */
export const THEME_SURFACES: Record<Theme, readonly [string, string]> = {
  dark: ["#1f1f1f", "#181818"],
  light: ["#ffffff", "#f8f8f8"],
};

/**
 * Seven WCAG-AA semantic color families plus neutral (ADR 0007 / ADR 0008).
 * Theme-paired so colored text/badges and borders stay readable on both themes.
 */
export const SEMANTIC_FAMILIES: Record<SemanticFamily, SemanticFamilyToken> = {
  ui: {
    label: "UI",
    symbols: "component, hook, effect",
    roles: "page, layout, component, hook",
    dark: "#a78bfa",
    light: "#6d28d9",
  },
  entry: {
    label: "Entry / HTTP",
    symbols: "route, middleware",
    roles: "entry, middleware, router, api",
    dark: "#f59e0b",
    light: "#b45309",
  },
  logic: {
    label: "Logic / Callable",
    symbols: "function, method, handler, class",
    roles: "controller, registry, service, util",
    dark: "#58a6ff",
    light: "#0369a1",
  },
  data: {
    label: "Data / Runtime",
    symbols: "context, schema",
    roles: "store, repository, model, schema",
    dark: "#34d399",
    light: "#047857",
  },
  contract: {
    label: "Contract / Type",
    symbols: "interface, typeAlias, enum, type re-export",
    roles: "types",
    dark: "#94a3b8",
    light: "#475569",
  },
  test: {
    label: "Test",
    symbols: "test",
    roles: "(reserved)",
    dark: "#f472b6",
    light: "#be185d",
  },
  module: {
    label: "Module / Structural",
    symbols: "module, value, barrel re-export",
    roles: "config, barrel",
    dark: "#c8a951",
    light: "#8a6406",
  },
  neutral: {
    label: "Neutral",
    symbols: "external",
    roles: "other, mixed",
    dark: "#8b92a1",
    light: "#5b6070",
  },
};

export const FAMILY_ORDER: readonly SemanticFamily[] = [
  "ui",
  "entry",
  "logic",
  "data",
  "contract",
  "test",
  "module",
  "neutral",
];

const ARCHETYPE_FAMILY: Record<Archetype, SemanticFamily> = {
  component: "ui",
  hook: "ui",
  effect: "ui",
  route: "entry",
  middleware: "entry",
  handler: "logic",
  context: "data",
  schema: "data",
  test: "test",
};

const KIND_FAMILY: Record<NodeKind, SemanticFamily> = {
  function: "logic",
  macro: "logic",
  method: "logic",
  class: "logic",
  struct: "logic",
  trait: "logic",
  interface: "contract",
  typeAlias: "contract",
  enum: "contract",
  module: "module",
  value: "module",
  external: "neutral",
};

/** Semantic color family for a symbol node: prefers `archetype`, else `kind`. */
export function symbolFamily(node: Pick<CodeNode, "kind" | "archetype">): SemanticFamily {
  if (node.archetype) return ARCHETYPE_FAMILY[node.archetype];
  return KIND_FAMILY[node.kind];
}

export function familyColorVar(family: SemanticFamily): string {
  return `var(--family-${family})`;
}

export type EdgeStartMarker = "none" | "hollowDiamond" | "hollowCircle";
export type EdgeEndMarker = "filledTriangle" | "openChevron" | "hollowTriangle";

export interface EdgeKindToken extends ThemeColor {
  readonly label: string;
  readonly width: number;
  readonly dash?: string;
  readonly roundCap?: boolean;
  readonly opacity?: number;
  readonly startMarker: EdgeStartMarker;
  readonly endMarker: EdgeEndMarker;
}

/** Closed 6-kind behavioural edge encoding tokens (ADR 0007). */
export const EDGE_KIND_TOKENS: Record<EdgeKind, EdgeKindToken> = {
  call: {
    label: "call",
    dark: "#7fb3ff",
    light: "#1d4ed8",
    width: 1.8,
    startMarker: "none",
    endMarker: "filledTriangle",
  },
  render: {
    label: "render",
    dark: "#b794f6",
    light: "#6d28d9",
    width: 1.8,
    startMarker: "none",
    endMarker: "filledTriangle",
  },
  instantiate: {
    label: "instantiate",
    dark: "#34d399",
    light: "#047857",
    width: 1.8,
    startMarker: "hollowDiamond",
    endMarker: "filledTriangle",
  },
  dispatch: {
    label: "dispatch",
    dark: "#facc15",
    light: "#a16207",
    width: 1.8,
    dash: "1.5 4",
    roundCap: true,
    startMarker: "none",
    endMarker: "openChevron",
  },
  wire: {
    label: "wire",
    dark: "#2dd4bf",
    light: "#0f766e",
    width: 1.7,
    dash: "4 3",
    startMarker: "hollowCircle",
    endMarker: "openChevron",
  },
  typeRef: {
    label: "typeRef",
    dark: "#8b94a7",
    light: "#596579",
    width: 1.25,
    dash: "3 4",
    opacity: 0.78,
    startMarker: "none",
    endMarker: "hollowTriangle",
  },
};

export const EDGE_KIND_ORDER: readonly EdgeKind[] = [
  "call",
  "render",
  "instantiate",
  "dispatch",
  "wire",
  "typeRef",
];

export const BACK_EDGE_TOKENS: ThemeColor = {
  dark: "#fb923c",
  light: "#c2410c",
};

export const CONDITIONAL_DASH = "6 4";
export const CONDITIONAL_DISPATCH_DASH = "6 3 1.5 3";
export const FULL_HEURISTIC_OPACITY = 0.6;

export interface ImportEdgeStyleToken extends ThemeColor {
  readonly width: number;
  readonly opacity?: number;
  readonly endMarker: Exclude<EdgeEndMarker, "openChevron">;
  readonly dash: Record<ImportMode, string | undefined>;
}

/** Structural `ImportEdge` encoding matrix: `mode × isTypeOnly` (ADR 0008). */
export const IMPORT_EDGE_TOKENS: Record<"value" | "typeOnly", ImportEdgeStyleToken> = {
  value: {
    dark: "#cbd5e1",
    light: "#334155",
    width: 1.8,
    endMarker: "filledTriangle",
    dash: {
      static: undefined,
      lazy: "6 4",
      mixed: "8 3 2 3",
    },
  },
  typeOnly: {
    dark: "#8b94a7",
    light: "#596579",
    width: 1.25,
    opacity: 0.78,
    endMarker: "hollowTriangle",
    dash: {
      static: "3 4",
      lazy: "1.5 3.5",
      mixed: "5 3 1.5 3",
    },
  },
};

export function edgeKindColorVar(kind: EdgeKind): string {
  return `var(--edge-${kind})`;
}

/** WCAG 2.1 relative luminance for a `#rrggbb` hex color. */
export function relativeLuminance(hex: string): number {
  const clean = hex.trim().replace(/^#/, "");
  if (!/^[0-9a-fA-F]{6}$/.test(clean)) {
    throw new Error(`Expected #rrggbb hex color, got "${hex}"`);
  }
  const channel = (offset: number) => {
    const s = parseInt(clean.slice(offset, offset + 2), 16) / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(0) + 0.7152 * channel(2) + 0.0722 * channel(4);
}

/** WCAG 2.1 contrast ratio between two `#rrggbb` colors (1–21). */
export function contrastRatio(foreground: string, background: string): number {
  const l1 = relativeLuminance(foreground);
  const l2 = relativeLuminance(background);
  const lighter = Math.max(l1, l2);
  const darker = Math.min(l1, l2);
  return (lighter + 0.05) / (darker + 0.05);
}
