// Role colors: theme-paired 7 semantic families + neutral (ADR 0007, ADR 0008).

import type { Theme } from "../theme/theme";
import {
  SEMANTIC_FAMILIES,
  familyColorVar,
  type SemanticFamily,
  type ThemeColor,
} from "../theme/tokens";
import type { Role } from "../types/structure";

const ROLE_FAMILY: Record<Role, SemanticFamily> = {
  // UI
  page: "ui",
  layout: "ui",
  component: "ui",
  hook: "ui",
  // Entry / HTTP
  entry: "entry",
  middleware: "entry",
  router: "entry",
  api: "entry",
  // Logic / Callable
  controller: "logic",
  registry: "logic",
  service: "logic",
  util: "logic",
  // Data / Runtime
  store: "data",
  repository: "data",
  model: "data",
  schema: "data",
  // Contract / Type
  types: "contract",
  // Module / Structural
  config: "module",
  barrel: "module",
  // Neutral
  other: "neutral",
  mixed: "neutral",
};

function pairFor(role: Role): ThemeColor {
  const family = SEMANTIC_FAMILIES[ROLE_FAMILY[role]];
  return { dark: family.dark, light: family.light };
}

/** Theme-paired `{ dark, light }` hex values across all 21 structural roles. */
export const ROLE_COLORS: Record<Role, ThemeColor> = {
  entry: pairFor("entry"),
  middleware: pairFor("middleware"),
  router: pairFor("router"),
  controller: pairFor("controller"),
  registry: pairFor("registry"),
  service: pairFor("service"),
  repository: pairFor("repository"),
  model: pairFor("model"),
  util: pairFor("util"),
  page: pairFor("page"),
  layout: pairFor("layout"),
  component: pairFor("component"),
  hook: pairFor("hook"),
  store: pairFor("store"),
  api: pairFor("api"),
  schema: pairFor("schema"),
  config: pairFor("config"),
  types: pairFor("types"),
  barrel: pairFor("barrel"),
  other: pairFor("other"),
  mixed: pairFor("mixed"),
};

/** Semantic family for a structural file/folder role. */
export function roleFamily(role: Role): SemanticFamily {
  return ROLE_FAMILY[role];
}

/** Concrete hex color for `role` in `theme`. */
export function roleColor(role: Role, theme: Theme): string {
  return ROLE_COLORS[role][theme];
}

/** CSS custom property referencing the active theme's color for `role`. */
export function roleColorVar(role: Role): string {
  return familyColorVar(ROLE_FAMILY[role]);
}

const NAMES: Record<Role, string> = {
  entry: "Entry",
  middleware: "Middleware",
  router: "Router",
  controller: "Controller",
  registry: "Registry",
  service: "Service",
  repository: "Repository",
  model: "Model",
  util: "Util",
  page: "Page",
  layout: "Layout",
  component: "Component",
  hook: "Hook",
  store: "Store",
  api: "API",
  schema: "Schema",
  config: "Config",
  types: "Types",
  barrel: "Barrel",
  other: "Other",
  mixed: "Mixed",
};

export const roleName = (role: Role): string => NAMES[role];
