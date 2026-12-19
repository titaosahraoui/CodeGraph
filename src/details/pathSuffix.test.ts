import { describe, expect, it } from "vitest";
import { formatScopedPath, isDeclarationFile, shortestUniqueSuffixes } from "./pathSuffix";

describe("shortestUniqueSuffixes", () => {
  it("uses only the basename when all filenames are unique", () => {
    const map = shortestUniqueSuffixes(["src/a/foo.ts", "src/b/bar.ts"]);
    expect(map.get("src/a/foo.ts")).toBe("foo.ts");
    expect(map.get("src/b/bar.ts")).toBe("bar.ts");
  });

  it("expands trailing segments only enough to disambiguate colliding paths", () => {
    const map = shortestUniqueSuffixes([
      "src/a/index.ts",
      "src/b/index.ts",
      "src/c/unique.ts",
      "packages/web/src/components/index.ts",
      "packages/mobile/src/components/index.ts",
    ]);
    expect(map.get("src/a/index.ts")).toBe("a/index.ts");
    expect(map.get("src/b/index.ts")).toBe("b/index.ts");
    expect(map.get("src/c/unique.ts")).toBe("unique.ts");
    expect(map.get("packages/web/src/components/index.ts")).toBe("web/src/components/index.ts");
    expect(map.get("packages/mobile/src/components/index.ts")).toBe("mobile/src/components/index.ts");
  });

  it("treats duplicate identical paths as one file and normalizes backslashes", () => {
    const map = shortestUniqueSuffixes(["src\\a\\index.ts", "src/a/index.ts"]);
    expect(map.get("src/a/index.ts")).toBe("index.ts");
  });

  it("handles a shallow path colliding with a nested path", () => {
    const map = shortestUniqueSuffixes(["index.ts", "src/index.ts"]);
    expect(map.get("index.ts")).toBe("index.ts");
    expect(map.get("src/index.ts")).toBe("src/index.ts");
  });

  it("formats scoped paths with optional line numbers", () => {
    const map = shortestUniqueSuffixes(["src/a/index.ts", "src/b/index.ts"]);
    expect(formatScopedPath("src/a/index.ts", map, 42)).toBe("a/index.ts:42");
    expect(formatScopedPath("src/a/index.ts", map)).toBe("a/index.ts");
    expect(formatScopedPath("src/other.ts", undefined, 7)).toBe("other.ts:7");
  });

  it("recognizes TypeScript declaration files", () => {
    expect(isDeclarationFile("types/global.d.ts")).toBe(true);
    expect(isDeclarationFile("types/esm.d.mts")).toBe(true);
    expect(isDeclarationFile("types/cjs.d.cts")).toBe(true);
    expect(isDeclarationFile("src/types.ts")).toBe(false);
    expect(isDeclarationFile("src/index.ts")).toBe(false);
  });
});
