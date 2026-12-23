import { describe, expect, it } from "vitest";
import type { GraphData } from "../types/graph";
import { dataUrlContents, exportFileName, graphJson, imageFrame } from "./exportGraph";

describe("exportFileName", () => {
  it("names the project and the workflow root", () => {
    expect(exportFileName("C:\\code\\hello", "main", "svg")).toBe("hello-main.svg");
    expect(exportFileName("/home/me/shop/", "handle_order", "png")).toBe("shop-handle_order.png");
  });

  it("names the full graph when there is no root", () => {
    expect(exportFileName("/p/shop", null, "json")).toBe("shop-full-graph.json");
  });

  it("replaces characters a file name cannot hold", () => {
    expect(exportFileName("/p/my app", "Db::query<T>", "svg")).toBe("my-app-Db-query-T.svg");
    expect(exportFileName("/p/shop", "GET /users/[id]", "json")).toBe("shop-GET-users-[id].json");
    expect(exportFileName("/p/shop", "Comp › effect (on id)", "png")).toBe("shop-Comp-effect-(on-id).png");
    expect(exportFileName("/p/shop", "a\u0007b", "png")).toBe("shop-a-b.png");
  });

  it("still names a root with nothing usable in its label, or far too much", () => {
    expect(exportFileName("/p/shop", "/*", "svg")).toBe("shop-workflow.svg");
    expect(exportFileName("/p/shop", "x".repeat(400), "svg")).toBe(`shop-${"x".repeat(80)}.svg`);
  });
});

describe("graphJson", () => {
  it("is the graph data, indented, ending with a newline", () => {
    const graph: GraphData = { nodes: [], edges: [], cycles: [["a", "b"]] };
    const json = graphJson(graph);
    expect(json).toBe('{\n  "nodes": [],\n  "edges": [],\n  "cycles": [\n    [\n      "a",\n      "b"\n    ]\n  ]\n}\n');
  });
});

describe("imageFrame", () => {
  it("frames the nodes at full size with padding around them", () => {
    expect(imageFrame({ x: -100, y: 50, width: 400, height: 200 }, 40, 8000)).toEqual({
      width: 480,
      height: 280,
      x: 140,
      y: -10,
      zoom: 1,
    });
  });

  it("scales a graph too large for the longest side down to fit", () => {
    expect(imageFrame({ x: 0, y: 0, width: 16000, height: 1000 }, 40, 8000)).toEqual({
      width: 8000,
      height: 575,
      x: 40,
      y: 40,
      zoom: 0.495,
    });
  });
});

describe("dataUrlContents", () => {
  it("keeps a PNG as its base64 payload", () => {
    expect(dataUrlContents("data:image/png;base64,iVBORw0KGgo=")).toEqual({ base64: "iVBORw0KGgo=" });
  });

  it("decodes an SVG data URL to its text", () => {
    expect(dataUrlContents("data:image/svg+xml;charset=utf-8,%3Csvg%20a%3D%221%2C2%22%2F%3E")).toEqual({
      text: '<svg a="1,2"/>',
    });
  });
});
