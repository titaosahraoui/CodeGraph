import { describe, expect, it } from "vitest";
import type { Role } from "../types/structure";
import { ROLE_COLORS, roleColor, roleColorVar, roleFamily } from "../map/roleColors";
import { loadTheme, saveTheme, type ThemeStorage } from "./theme";
import {
  BACK_EDGE_TOKENS,
  EDGE_KIND_TOKENS,
  IMPORT_EDGE_TOKENS,
  SEMANTIC_FAMILIES,
  THEME_SURFACES,
  contrastRatio,
  symbolFamily,
} from "./tokens";

function memoryStorage(): ThemeStorage {
  const items = new Map<string, string>();
  return {
    getItem: (key) => items.get(key) ?? null,
    setItem: (key, value) => void items.set(key, value),
  };
}

const broken: ThemeStorage = {
  getItem: () => {
    throw new Error("storage disabled");
  },
  setItem: () => {
    throw new Error("storage disabled");
  },
};

describe("theme", () => {
  it("is remembered between sessions", () => {
    const storage = memoryStorage();
    saveTheme(storage, "light");
    expect(loadTheme(storage)).toBe("light");
    saveTheme(storage, "dark");
    expect(loadTheme(storage)).toBe("dark");
  });

  it("is dark until the user picks light", () => {
    expect(loadTheme(memoryStorage())).toBe("dark");
  });

  it("ignores a stored value it does not know", () => {
    const storage = memoryStorage();
    storage.setItem("codegraph.theme", "sepia");
    expect(loadTheme(storage)).toBe("dark");
  });

  it("still works when storage is unavailable", () => {
    expect(loadTheme(broken)).toBe("dark");
    expect(() => saveTheme(broken, "dark")).not.toThrow();
  });
});

const ALL_ROLES: Role[] = [
  "entry",
  "middleware",
  "router",
  "controller",
  "registry",
  "service",
  "repository",
  "model",
  "util",
  "page",
  "layout",
  "component",
  "hook",
  "store",
  "api",
  "schema",
  "config",
  "types",
  "barrel",
  "other",
  "mixed",
];

describe("semantic color tokens and WCAG contrast", () => {
  it("maps every semantic family to WCAG AA colors on Dark Modern and Light Modern", () => {
    for (const [family, token] of Object.entries(SEMANTIC_FAMILIES)) {
      for (const bg of THEME_SURFACES.dark) {
        const ratio = contrastRatio(token.dark, bg);
        expect(ratio, `${family} dark ${token.dark} on ${bg}`).toBeGreaterThanOrEqual(4.5);
      }
      for (const bg of THEME_SURFACES.light) {
        const ratio = contrastRatio(token.light, bg);
        expect(ratio, `${family} light ${token.light} on ${bg}`).toBeGreaterThanOrEqual(4.5);
      }
    }
  });

  it("defines theme-paired ROLE_COLORS matching ADR 0008 families for all 21 roles", () => {
    expect(Object.keys(ROLE_COLORS).sort()).toEqual([...ALL_ROLES].sort());
    for (const role of ALL_ROLES) {
      const family = roleFamily(role);
      expect(ROLE_COLORS[role]).toEqual({
        dark: SEMANTIC_FAMILIES[family].dark,
        light: SEMANTIC_FAMILIES[family].light,
      });
      expect(roleColor(role, "dark")).toBe(SEMANTIC_FAMILIES[family].dark);
      expect(roleColor(role, "light")).toBe(SEMANTIC_FAMILIES[family].light);
      expect(roleColorVar(role)).toBe(`var(--family-${family})`);
      for (const bg of THEME_SURFACES.dark) {
        expect(contrastRatio(ROLE_COLORS[role].dark, bg), `role ${role} dark on ${bg}`).toBeGreaterThanOrEqual(4.5);
      }
      for (const bg of THEME_SURFACES.light) {
        expect(contrastRatio(ROLE_COLORS[role].light, bg), `role ${role} light on ${bg}`).toBeGreaterThanOrEqual(4.5);
      }
    }
  });

  it("uses WCAG-compliant contrast for all behavioural, back-edge, and structural edge colors", () => {
    for (const [kind, token] of Object.entries(EDGE_KIND_TOKENS)) {
      for (const bg of THEME_SURFACES.dark) {
        expect(contrastRatio(token.dark, bg), `edge ${kind} dark on ${bg}`).toBeGreaterThanOrEqual(3);
      }
      for (const bg of THEME_SURFACES.light) {
        expect(contrastRatio(token.light, bg), `edge ${kind} light on ${bg}`).toBeGreaterThanOrEqual(3);
      }
    }
    for (const bg of THEME_SURFACES.dark) {
      expect(contrastRatio(BACK_EDGE_TOKENS.dark, bg), `backEdge dark on ${bg}`).toBeGreaterThanOrEqual(4.5);
      expect(contrastRatio(IMPORT_EDGE_TOKENS.value.dark, bg), `import value dark on ${bg}`).toBeGreaterThanOrEqual(4.5);
      expect(contrastRatio(IMPORT_EDGE_TOKENS.typeOnly.dark, bg), `import type dark on ${bg}`).toBeGreaterThanOrEqual(3);
    }
    for (const bg of THEME_SURFACES.light) {
      expect(contrastRatio(BACK_EDGE_TOKENS.light, bg), `backEdge light on ${bg}`).toBeGreaterThanOrEqual(4.5);
      expect(contrastRatio(IMPORT_EDGE_TOKENS.value.light, bg), `import value light on ${bg}`).toBeGreaterThanOrEqual(4.5);
      expect(contrastRatio(IMPORT_EDGE_TOKENS.typeOnly.light, bg), `import type light on ${bg}`).toBeGreaterThanOrEqual(3);
    }
  });

  it("matches exact ADR 0007 and ADR 0008 hex values", () => {
    expect(SEMANTIC_FAMILIES.ui).toMatchObject({ dark: "#a78bfa", light: "#6d28d9" });
    expect(SEMANTIC_FAMILIES.entry).toMatchObject({ dark: "#f59e0b", light: "#b45309" });
    expect(SEMANTIC_FAMILIES.logic).toMatchObject({ dark: "#58a6ff", light: "#0369a1" });
    expect(SEMANTIC_FAMILIES.data).toMatchObject({ dark: "#34d399", light: "#047857" });
    expect(SEMANTIC_FAMILIES.contract).toMatchObject({ dark: "#94a3b8", light: "#475569" });
    expect(SEMANTIC_FAMILIES.test).toMatchObject({ dark: "#f472b6", light: "#be185d" });
    expect(SEMANTIC_FAMILIES.module).toMatchObject({ dark: "#c8a951", light: "#8a6406" });
    expect(SEMANTIC_FAMILIES.neutral).toMatchObject({ dark: "#8b92a1", light: "#5b6070" });
    expect(BACK_EDGE_TOKENS).toEqual({ dark: "#fb923c", light: "#c2410c" });
  });

  it("resolves symbolFamily by preferring archetype over kind", () => {
    expect(symbolFamily({ kind: "function", archetype: "component" })).toBe("ui");
    expect(symbolFamily({ kind: "value", archetype: "component" })).toBe("ui");
    expect(symbolFamily({ kind: "function", archetype: "hook" })).toBe("ui");
    expect(symbolFamily({ kind: "function", archetype: "effect" })).toBe("ui");
    expect(symbolFamily({ kind: "function", archetype: "route" })).toBe("entry");
    expect(symbolFamily({ kind: "function", archetype: "middleware" })).toBe("entry");
    expect(symbolFamily({ kind: "function", archetype: "handler" })).toBe("logic");
    expect(symbolFamily({ kind: "value", archetype: "context" })).toBe("data");
    expect(symbolFamily({ kind: "value", archetype: "schema" })).toBe("data");
    expect(symbolFamily({ kind: "function", archetype: "test" })).toBe("test");
    expect(symbolFamily({ kind: "function" })).toBe("logic");
    expect(symbolFamily({ kind: "method" })).toBe("logic");
    expect(symbolFamily({ kind: "class" })).toBe("logic");
    expect(symbolFamily({ kind: "interface" })).toBe("contract");
    expect(symbolFamily({ kind: "typeAlias" })).toBe("contract");
    expect(symbolFamily({ kind: "enum" })).toBe("contract");
    expect(symbolFamily({ kind: "module" })).toBe("module");
    expect(symbolFamily({ kind: "value" })).toBe("module");
    expect(symbolFamily({ kind: "external" })).toBe("neutral");
  });
});
