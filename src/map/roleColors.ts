// Role colours: the dot in the Explorer and the accent of file and folder nodes.

import type { Role } from "../types/structure";

/** Readable on both the dark and the light background. */
export const ROLE_COLORS: Record<Role, string> = {
  entry: "#e5a50a",
  middleware: "#d9822b",
  router: "#c75d8e",
  controller: "#4f8ff0",
  registry: "#7a6cf0",
  service: "#3fb27f",
  repository: "#2aa6a6",
  model: "#7ab648",
  util: "#9a9fae",
  page: "#e06c4f",
  layout: "#c4a03a",
  component: "#8e6cd8",
  hook: "#d46fd0",
  store: "#5ab0d8",
  api: "#4fb7c4",
  schema: "#34d399",
  config: "#c8a951",
  types: "#94a3b8",
  barrel: "#c8a951",
  other: "#6f7585",
  mixed: "#5b6070",
};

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
