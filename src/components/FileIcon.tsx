import { fileExtensions, fileNames, file, folder, folderExpanded, folderNames, folderNamesExpanded, light } from "material-icon-theme/dist/material-icons.json";
import { fileIconName, folderIconName, type IconManifest } from "../explorer/fileIcons";
import type { Theme } from "../theme/theme";

const MANIFEST: IconManifest = {
  file,
  folder,
  folderExpanded,
  fileExtensions,
  fileNames,
  folderNames,
  folderNamesExpanded,
  light,
};

// Each icon is its own file (see build.assetsInlineLimit in vite.config.ts): only the ones drawn are loaded.
const ICON_URLS = import.meta.glob<string>("/node_modules/material-icon-theme/icons/*.svg", {
  query: "?url",
  import: "default",
  eager: true,
});

function iconUrl(name: string): string | undefined {
  return ICON_URLS[`/node_modules/material-icon-theme/icons/${name}.svg`];
}

interface Props {
  name: string;
  isDir: boolean;
  open?: boolean;
  theme: Theme;
}

/** A file or folder's Material Icon Theme icon, as in VS Code and Cursor. */
export function FileIcon({ name, isDir, open = false, theme }: Props) {
  const icon = isDir ? folderIconName(MANIFEST, name, open, theme) : fileIconName(MANIFEST, name, theme);
  const url = iconUrl(icon) ?? iconUrl(isDir ? MANIFEST.folder : MANIFEST.file);
  return <img className="file-icon" src={url} alt="" aria-hidden draggable={false} />;
}
