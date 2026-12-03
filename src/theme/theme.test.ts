import { describe, expect, it } from "vitest";
import { loadTheme, saveTheme, type ThemeStorage } from "./theme";

function memoryStorage(): ThemeStorage {
  const items = new Map<string, string>();
  return {
    getItem: (key) => items.get(key) ?? null,
    setItem: (key, value) => void items.set(key, value),
  };
}

const broken: ThemeStorage = {
  getItem: () => {
    throw new Error("storage disabled");
  },
  setItem: () => {
    throw new Error("storage disabled");
  },
};

describe("theme", () => {
  it("is remembered between sessions", () => {
    const storage = memoryStorage();
    saveTheme(storage, "light");
    expect(loadTheme(storage)).toBe("light");
    saveTheme(storage, "dark");
    expect(loadTheme(storage)).toBe("dark");
  });

  it("is dark until the user picks light", () => {
    expect(loadTheme(memoryStorage())).toBe("dark");
  });

  it("ignores a stored value it does not know", () => {
    const storage = memoryStorage();
    storage.setItem("codegraph.theme", "sepia");
    expect(loadTheme(storage)).toBe("dark");
  });

  it("still works when storage is unavailable", () => {
    expect(loadTheme(broken)).toBe("dark");
    expect(() => saveTheme(broken, "dark")).not.toThrow();
  });
});
