// File and folder icons from the Material Icon Theme (material-icon-theme): VS Code's lookup, on its manifest.

import type { Theme } from "../theme/theme";

type IconMap = Record<string, string>;

/** The parts of the theme's manifest (dist/material-icons.json) the Explorer reads. */
export interface IconManifest {
  file: string;
  folder: string;
  folderExpanded: string;
  fileExtensions: IconMap;
  fileNames: IconMap;
  folderNames: IconMap;
  folderNamesExpanded: IconMap;
  light?: Partial<Pick<IconManifest, "fileExtensions" | "fileNames" | "folderNames" | "folderNamesExpanded">>;
}

type MapKey = "fileExtensions" | "fileNames" | "folderNames" | "folderNamesExpanded";

/** `key` in the theme's map: the light variant first in the light theme. */
function lookup(manifest: IconManifest, map: MapKey, key: string, theme: Theme): string | undefined {
  return (theme === "light" ? manifest.light?.[map]?.[key] : undefined) ?? manifest[map][key];
}

/**
 * The icon for a file named `name`: its exact name, else its longest compound extension
 * (`vite-env.d.ts` tries `env.d.ts`, `d.ts`, then `ts`), else the default.
 */
export function fileIconName(manifest: IconManifest, name: string, theme: Theme): string {
  const lower = name.toLowerCase();
  const byName = lookup(manifest, "fileNames", lower, theme);
  if (byName) return byName;
  for (let dot = lower.indexOf("."); dot !== -1; dot = lower.indexOf(".", dot + 1)) {
    const byExtension = lookup(manifest, "fileExtensions", lower.slice(dot + 1), theme);
    if (byExtension) return byExtension;
  }
  return manifest.file;
}

/** The icon for a folder named `name`, open or closed. */
export function folderIconName(manifest: IconManifest, name: string, open: boolean, theme: Theme): string {
  const lower = name.toLowerCase();
  const icon = lookup(manifest, open ? "folderNamesExpanded" : "folderNames", lower, theme);
  return icon ?? (open ? manifest.folderExpanded : manifest.folder);
}
