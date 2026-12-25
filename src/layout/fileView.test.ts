import { describe, expect, it } from "vitest";
import type { CallEdge, CodeNode } from "../types/graph";
import type { FileView, ReExportEntry } from "../types/structure";
import { HOOK_ROW, RETURNS_ROW } from "./fileViewLayout";
import {
  fileFolds,
  fileGraph,
  fileViewModel,
  railRows,
  type FileViewOptions,
  type RailSection,
} from "./fileView";

const FILE = "src/card.tsx";

function sym(name: string, over: Partial<CodeNode> = {}): CodeNode {
  const filePath = over.filePath ?? FILE;
  return {
    id: `${filePath}::${name}`,
    label: name.split(".").pop()!,
    kind: "function",
    language: "typescript",
    filePath,
    lineRange: [1, 2],
    isEntryPoint: false,
    ...over,
  };
}
const id = (name: string, file = FILE) => `${file}::${name}`;

function edge(source: string, target: string, over: Partial<CallEdge> = {}): CallEdge {
  return {
    id: `${source}->${target}#1`,
    source,
    target,
    order: 1,
    edgeKind: "call",
    contexts: [],
    isAwaited: false,
    resolution: "lsp",
    isBackEdge: false,
    ...over,
  };
}

const reExport = (label: string, over: Partial<ReExportEntry> = {}): ReExportEntry => ({
  label,
  kind: "function",
  isDefault: false,
  isTypeOnly: false,
  isAmbient: false,
  fromPath: "src/foo.ts",
  ...over,
});

const fileView = (over: Partial<FileView>): FileView => ({
  filePath: FILE,
  nodes: [],
  outgoing: [],
  incoming: [],
  edges: [],
  isBarrel: false,
  reExports: [],
  wiringValues: [],
  ...over,
});

const OPTIONS: FileViewOptions = { showTypes: false, internalOpen: true, hooksOpen: {} };
const model = (over: Partial<FileView>, options: Partial<FileViewOptions> = {}) =>
  fileViewModel(fileView(over), { ...OPTIONS, ...options });
type Model = ReturnType<typeof model>;

const find = (m: Model, nodeId: string) => m.nodes.find((n) => n.id === nodeId);
/** Compartment titles in the centre group, top to bottom. */
const compartments = (m: Model) => m.nodes.flatMap((n) => (n.type === "compartment" ? [n.data.title] : []));
/** The compartment title a canvas node sits in, through any container frames. */
function compartmentOn(m: Model, nodeId: string): string | undefined {
  let n = find(m, nodeId);
  while (n && n.type !== "compartment") n = n.parentId ? find(m, n.parentId) : undefined;
  return n?.type === "compartment" ? n.data.title : undefined;
}
/** Rail contents as `[compartment, row labels]`. */
const rail = (m: Model) => m.rail.map((s) => [s.title, s.rows.map((r) => r.label)]);

describe("compartments", () => {
  const exported = { isExported: true };

  it("puts callables in Entry & Public API or Internal by whether anything outside can start them", () => {
    const m = model({
      nodes: [
        sym("Card", { ...exported, archetype: "component" }),
        sym("GET /users", { archetype: "route", entryKind: "route" }),
        sym("Root", { entryKind: "reactRoot" }),
        sym("Store", { ...exported, kind: "class" }),
        sym("helper"),
        sym("Cache", { kind: "class" }),
      ],
    });
    expect(compartments(m)).toEqual(["Entry & Public API", "Internal"]);
    for (const name of ["Card", "GET /users", "Root", "Store"]) {
      expect(compartmentOn(m, id(name)), name).toBe("Entry & Public API");
    }
    for (const name of ["helper", "Cache"]) expect(compartmentOn(m, id(name)), name).toBe("Internal");
  });

  it("orders compartments the same way in every file and leaves empty ones out", () => {
    const m = model({
      nodes: [
        sym("Props", { kind: "interface" }),
        sym("Theme", { kind: "value", archetype: "context" }),
        sym("<module>", { kind: "module" }),
        sym("helper"),
        sym("Card", exported),
      ],
      edges: [
        edge(id("Card"), id("Props"), { edgeKind: "typeRef" }),
        edge(id("Card"), id("Theme"), { edgeKind: "wire" }),
      ],
    }, { showTypes: true });
    expect(compartments(m)).toEqual([
      "Entry & Public API",
      "Internal",
      "Module init",
      "Types & Contracts",
      "Schemas, Contexts & Config",
    ]);
  });

  it("sorts declarations into the rail by what they are", () => {
    const m = model({
      nodes: [
        sym("Props", { kind: "interface" }),
        sym("Id", { ...exported, kind: "typeAlias" }),
        sym("Role", { kind: "enum" }),
        sym("Theme", { ...exported, kind: "value", archetype: "context" }),
        sym("UserSchema", { kind: "value", archetype: "schema" }),
        sym("LIMIT", { ...exported, kind: "value" }),
        sym("legacy", { isAmbient: true }),
      ],
    });
    expect(compartments(m)).toEqual([]);
    expect(rail(m)).toEqual([
      ["Types & Contracts", ["Props", "Id", "Role", "legacy"]],
      ["Schemas, Contexts & Config", ["Theme", "UserSchema", "LIMIT"]],
    ]);
  });

  it("treats servers, routers and wrapped components as code, not config", () => {
    const m = model({
      nodes: [
        sym("app", { kind: "value" }),
        sym("usersRouter", { ...exported, kind: "value" }),
        sym("Modal", { ...exported, kind: "value", archetype: "component" }),
      ],
      wiringValues: [id("app"), id("usersRouter")],
    });
    expect(compartmentOn(m, id("app"))).toBe("Module init");
    expect(compartmentOn(m, id("usersRouter"))).toBe("Entry & Public API");
    expect(compartmentOn(m, id("Modal"))).toBe("Entry & Public API");
    expect(m.rail).toEqual([]);
  });

  it("keeps Rust and Python files as one flat group without compartments or a rail", () => {
    const m = model({
      filePath: "src/main.rs",
      nodes: [
        sym("Repo", { filePath: "src/main.rs", language: "rust", kind: "struct" }),
        sym("Repo.find", { filePath: "src/main.rs", language: "rust", kind: "method", parentId: "src/main.rs::Repo" }),
      ],
    });
    expect(m.nodes.filter((n) => n.type === "code").map((n) => n.parentId)).toEqual([
      "centre:src/main.rs",
      "centre:src/main.rs",
    ]);
    expect(m.nodes.map((n) => n.type)).toEqual(["group", "code", "code"]);
    expect(m.rail).toEqual([]);
  });
});

describe("promotion", () => {
  const view: Partial<FileView> = {
    nodes: [
      sym("Props", { kind: "interface" }),
      sym("Unused", { kind: "typeAlias" }),
      sym("Theme", { kind: "value", archetype: "context", isExported: true }),
      sym("Card", { isExported: true, archetype: "component" }),
    ],
    edges: [
      edge(id("Card"), id("Props"), { edgeKind: "typeRef", detail: "Props" }),
      edge(id("Card"), id("Theme"), { edgeKind: "wire", detail: "useContext" }),
    ],
  };
  const promotedBy = (m: Model, name: string) => {
    const n = find(m, id(name));
    return n?.type === "code" ? n.data.promotedBy : undefined;
  };

  it("moves a declaration with a visible edge onto the canvas, under its own compartment", () => {
    const m = model(view);
    expect(compartmentOn(m, id("Theme"))).toBe("Schemas, Contexts & Config");
    expect(rail(m)).toEqual([["Types & Contracts", ["Props", "Unused"]]]);
  });

  it("promotes types while Types is on and returns them to the rail when it is off", () => {
    const on = model(view, { showTypes: true });
    expect(compartmentOn(on, id("Props"))).toBe("Types & Contracts");
    expect(rail(on)).toEqual([["Types & Contracts", ["Unused"]]]);
    expect(on.edges.map((e) => e.id)).toContain(`${id("Card")}->${id("Props")}#typeRef`);

    const off = model(view, { showTypes: false });
    expect(find(off, id("Props"))).toBeUndefined();
    expect(off.edges.map((e) => e.id)).toEqual([`${id("Card")}->${id("Theme")}#wire`]);
    expect(off.hiddenTypeRefs).toBe(1);
    expect(on.hiddenTypeRefs).toBe(0);
  });

  it("omits the rail once every declaration is promoted", () => {
    const m = model({ nodes: view.nodes!.filter((n) => n.label !== "Unused"), edges: view.edges }, { showTypes: true });
    expect(m.rail).toEqual([]);
  });

  it("names the edge that promoted a card, and only on declarations", () => {
    const m = model({
      ...view,
      incoming: [sym("useTheme", { filePath: "src/theme.ts" })],
      edges: [...view.edges!, edge(id("useTheme", "src/theme.ts"), id("Theme"), { edgeKind: "wire" })],
    });
    expect(promotedBy(m, "Theme")).toBe("Card → Theme · wire (useContext), and 1 more");
    expect(promotedBy(m, "Card")).toBeUndefined();
  });

  it("promotes an interface when only one of its methods is connected", () => {
    const m = model({
      nodes: [
        sym("Repo", { kind: "interface" }),
        sym("Repo.find", { kind: "method", parentId: id("Repo") }),
        sym("load", { isExported: true }),
      ],
      edges: [edge(id("load"), id("Repo.find"), { edgeKind: "dispatch" })],
    });
    expect(compartmentOn(m, id("Repo.find"))).toBe("Types & Contracts");
    expect(m.rail).toEqual([]);
  });

  it("says so when a file has declarations but nothing to draw", () => {
    const m = model({ nodes: [sym("Props", { kind: "interface" })] });
    expect(find(m, `centre:${FILE}`)?.data).toMatchObject({
      note: "Nothing connected in this view. The rest of the file is in the Static declarations rail.",
    });
  });
});

describe("neighbours", () => {
  const list = sym("list", { filePath: "ctl.ts", isExported: true });
  const helper = sym("helper", { filePath: "ctl.ts" });
  const getAdmins = sym("getAdmins", { filePath: "svc.ts" });
  const wire = sym("wire", { filePath: "router.ts" });
  const admin = sym("Admin", { filePath: "types.ts", kind: "interface" });
  const view: Partial<FileView> = {
    filePath: "ctl.ts",
    nodes: [list, helper],
    outgoing: [getAdmins, admin],
    incoming: [wire],
    edges: [
      edge(list.id, helper.id),
      edge(list.id, getAdmins.id),
      edge(list.id, admin.id, { edgeKind: "typeRef" }),
      edge(wire.id, list.id),
    ],
  };

  it("groups used-by files on the left, the focused file in the centre and called files on the right", () => {
    const m = model(view);
    expect(find(m, "left:router.ts")?.data).toMatchObject({ side: "left", memberCount: 1 });
    expect(find(m, "centre:ctl.ts")?.data).toMatchObject({ side: "centre", memberCount: 2 });
    expect(find(m, "right:svc.ts")?.data).toMatchObject({ side: "right", path: "svc.ts" });
    expect(find(m, getAdmins.id)).toMatchObject({ parentId: "right:svc.ts" });
  });

  it("labels the two sides", () => {
    const m = model(view);
    expect(find(m, "heading:left")?.data).toMatchObject({ label: "Used by", side: "left" });
    expect(find(m, "heading:right")?.data).toMatchObject({ label: "Callees", side: "right" });
    expect(find(model({ nodes: [list] }), "heading:left")).toBeUndefined();
  });

  it("shows files reached only by type references while Types is on", () => {
    expect(find(model(view), "right:types.ts")).toBeUndefined();
    expect(find(model(view, { showTypes: true }), admin.id)).toMatchObject({ parentId: "right:types.ts" });
  });

  it("draws every call, internal and crossing, keyed by edgeKind and without step numbers", () => {
    const { edges } = model(view);
    expect(edges.map((e) => e.id).sort()).toEqual([
      "ctl.ts::list->ctl.ts::helper#call",
      "ctl.ts::list->svc.ts::getAdmins#call",
      "router.ts::wire->ctl.ts::list#call",
    ]);
    expect(edges.every((e) => e.label === "")).toBe(true);
  });

  it("uses shortest unique trailing path suffixes on group headers", () => {
    const get = sym("get", { filePath: "src/b/index.ts" });
    const own = sym("own", { filePath: "src/a/index.ts" });
    const m = model({ filePath: "src/a/index.ts", nodes: [own], outgoing: [get], edges: [edge(own.id, get.id)] });
    expect(find(m, "centre:src/a/index.ts")?.data.label).toBe("a/index.ts (this file)");
    expect(find(m, "right:src/b/index.ts")?.data.label).toBe("b/index.ts");
  });

  it("keeps a symbol that both uses and is used by the file on the right only", () => {
    const m = model({
      ...view,
      incoming: [getAdmins],
      outgoing: [getAdmins],
      edges: [edge(list.id, getAdmins.id), edge(getAdmins.id, list.id)],
    });
    expect(m.nodes.filter((n) => n.id === getAdmins.id)).toHaveLength(1);
    expect(find(m, getAdmins.id)?.parentId).toBe("right:svc.ts");
  });

  it("names the owner of a neighbour's member, which stands without its container", () => {
    const save = sym("Form.handleSave", {
      filePath: "form.tsx",
      parentId: "form.tsx::Form",
      ownerLabel: { label: "Form", kind: "function" },
    });
    const m = model({ ...view, incoming: [save], edges: [edge(save.id, list.id)] });
    expect(find(m, save.id)?.data.label).toBe("Form.handleSave");
  });
});

describe("containers", () => {
  const hook = (name: string, line: number) => ({ name, label: name, line });
  const nested: Partial<FileView> = {
    nodes: [
      sym("Card", { isExported: true, archetype: "component", hooks: [hook("useState", 3), hook("useAuth", 4)] }),
      sym("Card.effect", { parentId: id("Card"), archetype: "effect", displayLabel: "effect (on mount)" }),
      sym("Card.handleSave", {
        parentId: id("Card"),
        archetype: "handler",
        ownerLabel: { label: "Card", kind: "function" },
      }),
    ],
  };
  const frame = (m: Model, name: string) => {
    const n = find(m, id(name));
    return n?.type === "container" ? n.data : undefined;
  };

  it("frames a component around its effects and handlers, labelled without the component's name", () => {
    const m = model(nested);
    expect(find(m, id("Card"))).toMatchObject({ type: "container", parentId: "compartment:entry" });
    expect(find(m, id("Card.effect"))).toMatchObject({ type: "code", parentId: id("Card") });
    expect(find(m, id("Card.effect"))?.data.label).toBe("effect (on mount)");
    expect(find(m, id("Card.handleSave"))?.data.label).toBe("handleSave");
  });

  it("puts every frame before what it holds, as React Flow requires of parents", () => {
    const ids = model(nested).nodes.map((n) => n.id);
    for (const n of model(nested).nodes) {
      if (n.parentId) expect(ids.indexOf(n.parentId)).toBeLessThan(ids.indexOf(n.id));
    }
  });

  it("frames an object-literal controller around its methods", () => {
    const m = model({
      nodes: [
        sym("userController", { kind: "value", isExported: true }),
        sym("userController.list", { kind: "method", parentId: id("userController") }),
      ],
    });
    expect(compartmentOn(m, id("userController.list"))).toBe("Entry & Public API");
    expect(find(m, id("userController"))?.type).toBe("container");
  });

  it("leaves a component without nested symbols a flat card, hooks or not", () => {
    const leaf = sym("Leaf", { archetype: "component", hooks: [hook("useState", 2)] });
    const m = model({ nodes: [leaf] });
    expect(find(m, id("Leaf"))?.type).toBe("code");
    expect(fileFolds(fileView({ nodes: [leaf] })).hookRows).toEqual({});
  });

  it("makes room for the Hooks & state rows only while the strip is open", () => {
    const open = frame(model(nested), "Card")!;
    const closed = frame(model(nested, { hooksOpen: { [id("Card")]: false } }), "Card")!;
    expect(open.hooksOpen).toBe(true);
    expect(closed.hooksOpen).toBe(false);
    expect(open.headerHeight - closed.headerHeight).toBe(2 * HOOK_ROW);
    expect(fileFolds(fileView(nested)).hookRows).toEqual({ [id("Card")]: 2 });
  });

  it("makes room for a custom hook's Returns line", () => {
    const withReturns = (returns?: string) =>
      frame(
        model({ nodes: [sym("useAuth", { archetype: "hook", returns }), sym("useAuth.login", { parentId: id("useAuth") })] }),
        "useAuth",
      )!.headerHeight;
    expect(withReturns("{ user, login }") - withReturns()).toBe(RETURNS_ROW);
  });
});

describe("collapsing Internal", () => {
  const view: Partial<FileView> = {
    nodes: [
      sym("Card", { isExported: true }),
      sym("used"),
      sym("Idle", { kind: "class" }),
      sym("Idle.run", { kind: "method", parentId: id("Idle") }),
      sym("alone"),
    ],
    edges: [edge(id("Card"), id("used"))],
  };
  const internal = (m: Model) => find(m, "compartment:internal")?.data;

  it("counts the nodes no visible edge touches, nested ones included", () => {
    expect(fileFolds(fileView(view)).internalCount).toBe(3);
    expect(internal(model(view))).toMatchObject({ foldable: 3, open: true });
  });

  it("hides only those, never a connected node or the public API", () => {
    const m = model(view, { internalOpen: false });
    expect(internal(m)).toMatchObject({ foldable: 3, open: false });
    for (const name of ["Card", "used"]) expect(find(m, id(name)), name).toBeDefined();
    for (const name of ["Idle", "Idle.run", "alone"]) expect(find(m, id(name)), name).toBeUndefined();
  });

  it("keeps the compartment and its title when everything in it is hidden", () => {
    const m = model({ nodes: [sym("alone")] }, { internalOpen: false });
    expect(compartments(m)).toEqual(["Internal"]);
    expect(internal(m)).toMatchObject({ foldable: 1, open: false });
  });

  it("counts what only a type reference touches, whether Types is on or off when the file opens", () => {
    const typed = { ...view, edges: [...view.edges!, edge(id("alone"), id("used"), { edgeKind: "typeRef" })] };
    expect(fileFolds(fileView(typed)).internalCount).toBe(3);
    // Folded or not, a visible type reference still keeps its ends on the canvas.
    const m = model(typed, { showTypes: true, internalOpen: false });
    expect(find(m, id("alone"))).toBeDefined();
    expect(find(m, id("Idle"))).toBeUndefined();
  });

  it("has nothing to fold when every internal node is connected", () => {
    const m = model({ nodes: view.nodes!.slice(0, 2), edges: view.edges });
    expect(internal(m)).toMatchObject({ foldable: 0 });
  });
});

describe("re-exports", () => {
  it("of a file with code of its own go to the rail", () => {
    const m = model({ nodes: [sym("localFn", { isExported: true })], reExports: [reExport("foo")] });
    expect(m.barrel).toBe(false);
    expect(compartmentOn(m, id("localFn"))).toBe("Entry & Public API");
    expect(rail(m)).toEqual([["Re-exports", ["foo"]]]);
  });

  it("are all a pure barrel shows: no columns, no rail, no canvas", () => {
    const reExports = [reExport("foo"), reExport("Shape", { isTypeOnly: true })];
    const m = model({ role: "barrel", isBarrel: true, reExports });
    expect(m).toMatchObject({ barrel: true, nodes: [], edges: [], rail: [] });
  });

  it("make a barrel of a root index too, though its role is entry", () => {
    expect(model({ role: "entry", isBarrel: true, reExports: [reExport("foo")] }).barrel).toBe(true);
  });

  it("go to the rail when the file also runs code without defining any", () => {
    const m = model({ role: "util", reExports: [reExport("foo")] });
    expect(m.barrel).toBe(false);
    expect(rail(m)).toEqual([["Re-exports", ["foo"]]]);
    expect(find(m, `centre:${FILE}`)?.data).toHaveProperty("note");
  });
});

describe("railRows", () => {
  const section = (count: number): RailSection => ({
    compartment: "reExports",
    title: "Re-exports",
    rows: Array.from({ length: count }, (_, i) => reExport(`r${i}`)),
  });

  it("caps a compartment at 12 rows until all are asked for", () => {
    expect(railRows(section(12), []).hidden).toBe(0);
    const capped = railRows(section(15), ["types"]);
    expect([capped.rows.length, capped.hidden]).toEqual([12, 3]);
    const all = railRows(section(15), ["reExports"]);
    expect([all.rows.length, all.hidden]).toEqual([15, 0]);
  });
});

describe("fileGraph", () => {
  it("holds the symbols and edges in view, so details never outlive a card", () => {
    const card = sym("Card");
    const user = sym("User", { filePath: "types.ts", kind: "interface" });
    const api = sym("api", { filePath: "api.ts" });
    const props = sym("Props", { kind: "interface" });
    const view = fileView({
      nodes: [card, props],
      outgoing: [api, user],
      edges: [edge(card.id, api.id), edge(card.id, user.id, { edgeKind: "typeRef" })],
    });
    const ids = (showTypes: boolean) => fileGraph(view, showTypes).nodes.map((n) => n.id);
    // The file's own declarations stay: they are in the rail.
    expect(ids(false)).toEqual([card.id, props.id, api.id]);
    expect(ids(true)).toEqual([card.id, props.id, api.id, user.id]);
    expect(fileGraph(view, false).edges.map((e) => e.edgeKind)).toEqual(["call"]);
  });
});

it("keeps Rust variants selectable by ID without drawing standalone cards", () => {
  const mode = sym("Mode", { language: "rust", kind: "enum" });
  const fast = sym("Mode.Fast", { language: "rust", kind: "value", parentId: mode.id,
    rust: { visibility: null, receiver: null, isUnsafe: false, isConst: false, abi: null,
      cfg: [], derives: [], traitName: null, implType: null, row: "variant", fields: ["u32"] } });
  const result = model({ nodes: [mode, fast] });
  expect(find(result, fast.id)).toBeUndefined();
  expect(result.rail[0].rows).toEqual([fast]);
});
