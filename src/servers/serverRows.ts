// What the sidebar's "Language servers" panel shows for each server.

import type { InstallProgress, ServerInfo } from "../types/graph";

export interface ServerRow {
  status: "Installed" | "Not installed" | "Installing";
  /** The executable, why it cannot be installed, or the install step. */
  detail?: string;
  /** `install`: offer the button; `busy`: an install is running, so none; `none`: nothing to do. */
  action: "install" | "busy" | "none";
}

/** `server`'s row while `installing` (one install at a time) runs, if any. */
export function serverRow(server: ServerInfo, installing: InstallProgress | null): ServerRow {
  if (installing?.language === server.language) {
    return { status: "Installing", detail: installing.message, action: "busy" };
  }
  if (server.path) return { status: "Installed", detail: server.path, action: "none" };
  if (server.installBlocker) return { status: "Not installed", detail: server.installBlocker, action: "none" };
  return { status: "Not installed", action: installing ? "busy" : "install" };
}
