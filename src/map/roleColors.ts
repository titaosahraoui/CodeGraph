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
  other: "Other",
  mixed: "Mixed",
};

export const roleName = (role: Role): string => NAMES[role];

/** Left-to-right layer of a role (same order as the engine); undefined for other and mixed. */
export function roleColumn(role: Role): number | undefined {
  switch (role) {
    case "entry":
      return 0;
    case "middleware":
    case "page":
      return 1;
    case "router":
    case "layout":
      return 2;
    case "controller":
    case "component":
      return 3;
    case "registry":
    case "hook":
      return 4;
    case "service":
    case "store":
      return 5;
    case "repository":
    case "model":
    case "api":
      return 6;
    case "util":
      return 7;
    default:
      return undefined;
  }
}
