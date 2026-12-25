import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { ReExportEntry } from "../types/structure";
import { ReExportRow } from "./StaticDeclarationsRail";

const base: ReExportEntry = {
  label: "Button",
  kind: "function",
  isDefault: false,
  isTypeOnly: false,
  isAmbient: false,
  fromPath: "src/ui/index.ts",
};

describe("ReExportRow", () => {
  it("renders a library re-export as plain text without an arrow or button", () => {
    const html = renderToStaticMarkup(
      <ReExportRow
        entry={{ ...base, fromPath: "react" }}
        filePath="src/index.ts"
        isProjectFile={(p) => p.startsWith("src/")}
        onOpenFile={() => {}}
      />,
    );
    expect(html.startsWith("<div")).toBe(true);
    expect(html).not.toContain("←");
    expect(html).toContain("react (library)");
  });

  it("shows the full chain in the tooltip and an arrow for project re-exports", () => {
    const html = renderToStaticMarkup(
      <ReExportRow
        entry={{
          ...base,
          targetPath: "src/ui/Button.tsx",
          targetNodeId: "src/ui/Button.tsx::Button",
          chain: ["src/index.ts", "src/ui/index.ts", "src/ui/Button.tsx"],
        }}
        filePath="src/index.ts"
        isProjectFile={(p) => p.startsWith("src/")}
        onOpenFile={() => {}}
      />,
    );
    expect(html.startsWith("<button")).toBe(true);
    expect(html).toContain("← ./ui/Button");
    expect(html).toContain("src/index.ts → src/ui/index.ts → src/ui/Button.tsx");
  });

  it("notes an unresolved re-export chain in the tooltip", () => {
    const html = renderToStaticMarkup(
      <ReExportRow
        entry={{
          ...base,
          targetPath: "src/mid.ts",
          chain: ["src/index.ts", "src/mid.ts"],
          chainUnresolved: true,
        }}
        filePath="src/index.ts"
        isProjectFile={(p) => p.startsWith("src/")}
        onOpenFile={() => {}}
      />,
    );
    expect(html).toContain("could not be followed to the end");
  });
});
