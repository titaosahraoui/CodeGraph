import { describe, expect, it } from "vitest";
import { fileIconName, folderIconName, type IconManifest } from "./fileIcons";

const manifest: IconManifest = {
  file: "file",
  folder: "folder",
  folderExpanded: "folder-open",
  fileExtensions: { ts: "typescript", "d.ts": "typescript-def", tsx: "react_ts", toml: "toml" },
  fileNames: { "package.json": "nodejs", ".gitignore": "git" },
  folderNames: { src: "folder-src", components: "folder-components" },
  folderNamesExpanded: { src: "folder-src-open", components: "folder-components-open" },
  light: {
    fileExtensions: { toml: "toml_light" },
    folderNames: { src: "folder-src_light" },
    folderNamesExpanded: { src: "folder-src-open_light" },
  },
};

describe("fileIconName", () => {
  it("matches the extension", () => {
    expect(fileIconName(manifest, "api.ts", "dark")).toBe("typescript");
    expect(fileIconName(manifest, "App.tsx", "dark")).toBe("react_ts");
  });

  it("prefers the longest compound extension", () => {
    expect(fileIconName(manifest, "vite-env.d.ts", "dark")).toBe("typescript-def");
  });

  it("prefers an exact file name, case ignored", () => {
    expect(fileIconName(manifest, "Package.json", "dark")).toBe("nodejs");
    expect(fileIconName(manifest, ".gitignore", "dark")).toBe("git");
  });

  it("falls back to the default file icon", () => {
    expect(fileIconName(manifest, "LICENSE", "dark")).toBe("file");
    expect(fileIconName(manifest, "notes.unknownext", "dark")).toBe("file");
  });

  it("uses the light variant in the light theme, else the dark one", () => {
    expect(fileIconName(manifest, "Cargo.toml", "light")).toBe("toml_light");
    expect(fileIconName(manifest, "api.ts", "light")).toBe("typescript");
  });
});

describe("folderIconName", () => {
  it("matches the folder name, closed or open", () => {
    expect(folderIconName(manifest, "components", false, "dark")).toBe("folder-components");
    expect(folderIconName(manifest, "Components", true, "dark")).toBe("folder-components-open");
  });

  it("falls back to the default folder icon", () => {
    expect(folderIconName(manifest, "misc", false, "dark")).toBe("folder");
    expect(folderIconName(manifest, "misc", true, "dark")).toBe("folder-open");
  });

  it("uses the light variant in the light theme", () => {
    expect(folderIconName(manifest, "src", false, "light")).toBe("folder-src_light");
    expect(folderIconName(manifest, "src", true, "light")).toBe("folder-src-open_light");
  });
});
