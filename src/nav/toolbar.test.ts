import { describe, expect, it } from "vitest";
import { DEFAULT_DEPTH, toolbarFor } from "./toolbar";

describe("toolbar", () => {
  it("follows a workflow 7 hops deep by default: component → effect → API → router → route → handler → service", () => {
    expect(DEFAULT_DEPTH).toBe(7);
  });

  it("offers Depth, Unlimited and Group in a workflow only", () => {
    const kinds = ["overview", "folder", "file", "workflow", "full"] as const;
    expect(kinds.filter((k) => toolbarFor(k).workflowControls)).toEqual(["workflow"]);
  });

  it("offers Types in the overview, folder and file views, and says why a workflow has none", () => {
    const kinds = ["overview", "folder", "file", "workflow", "full"] as const;
    expect(kinds.filter((k) => toolbarFor(k).types)).toEqual(["overview", "folder", "file"]);
    expect(toolbarFor("workflow").typesTitle).toBe(
      "Workflow traces runtime & wiring paths only (type references excluded)",
    );
  });
});
