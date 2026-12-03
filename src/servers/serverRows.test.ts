import { describe, expect, it } from "vitest";
import type { ServerInfo } from "../types/graph";
import { serverRow } from "./serverRows";

const ra: ServerInfo = { language: "rust", name: "rust-analyzer" };
const pyright: ServerInfo = { language: "python", name: "pyright" };

describe("serverRow", () => {
  it("shows an installed server's path and offers nothing", () => {
    expect(serverRow({ ...ra, path: "C:/bin/rust-analyzer.exe" }, null)).toEqual({
      status: "Installed",
      detail: "C:/bin/rust-analyzer.exe",
      action: "none",
    });
  });

  it("offers to install a missing server", () => {
    expect(serverRow(ra, null)).toEqual({ status: "Not installed", action: "install" });
  });

  it("explains instead when the app cannot install it", () => {
    const blocker = "Installing pyright needs Node.js, which is not on your PATH";
    expect(serverRow({ ...pyright, installBlocker: blocker }, null)).toEqual({
      status: "Not installed",
      detail: blocker,
      action: "none",
    });
  });

  it("shows the install in progress, and blocks other installs meanwhile", () => {
    const installing = { language: "rust" as const, message: "Downloading rust-analyzer… 12 MB", fraction: 0.4 };
    expect(serverRow(ra, installing)).toEqual({ status: "Installing", detail: installing.message, action: "busy" });
    expect(serverRow(pyright, installing)).toEqual({ status: "Not installed", action: "busy" });
  });
});
