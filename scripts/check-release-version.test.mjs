import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { afterEach, beforeEach, expect, test } from "vitest";
import { releaseProblems } from "./check-release-version.mjs";

const SCRIPT = join(import.meta.dirname, "check-release-version.mjs");
const REPO = dirname(import.meta.dirname);

let root;

function write(path, text) {
  mkdirSync(dirname(join(root, path)), { recursive: true });
  writeFileSync(join(root, path), text);
}

beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), "release-version-"));
  write("package.json", '{ "version": "1.2.3" }');
  write("src-tauri/tauri.conf.json", '{ "version": "1.2.3" }');
  write("src-tauri/Cargo.toml", '[package]\nname = "app"\nversion = "1.2.3"\n\n[dependencies]\ntauri = { version = "2" }\n');
  write("crates/core/Cargo.toml", '[package]\nname = "core"\nversion = "1.2.3"\n');
});

afterEach(() => rmSync(root, { recursive: true, force: true }));

test("accepts a tag that matches every manifest", () => {
  expect(releaseProblems("v1.2.3", root)).toEqual([]);
});

test("names each manifest whose version differs from the tag", () => {
  write("package.json", '{ "version": "1.2.2" }');
  write("crates/core/Cargo.toml", '[package]\nname = "core"\nversion = "1.0.0"\n');

  expect(releaseProblems("v1.2.3", root)).toEqual([
    "package.json has 1.2.2, but the tag is v1.2.3",
    "crates/core/Cargo.toml has 1.0.0, but the tag is v1.2.3",
  ]);
});

test("rejects a manifest whose package version it cannot find", () => {
  write("crates/core/Cargo.toml", '[package]\nname = "core"\n\n[dependencies.serde]\nversion = "1.2.3"\n');

  expect(releaseProblems("v1.2.3", root)).toEqual(["crates/core/Cargo.toml has no version"]);
});

test("reads manifests with Windows line endings", () => {
  write("crates/core/Cargo.toml", '[package]\r\nname = "core"\r\nversion = "1.2.3"\r\n');

  expect(releaseProblems("v1.2.3", root)).toEqual([]);
});

test.each([undefined, "1.2.3", "v1.2", "version-1"])("rejects %s as a release tag", (tag) => {
  expect(releaseProblems(tag, root)).toEqual([expect.stringContaining("vMAJOR.MINOR.PATCH")]);
});

test("this repository's manifests agree on one version", () => {
  const { version } = JSON.parse(readFileSync(join(REPO, "package.json"), "utf8"));

  expect(releaseProblems(`v${version}`, REPO)).toEqual([]);
});

test("the command fails and prints the problems, so the release stops", { timeout: 30_000 }, () => {
  write("package.json", '{ "version": "1.2.2" }');

  const { status, stderr } = spawnSync(process.execPath, [SCRIPT, "v1.2.3"], { cwd: root, encoding: "utf8" });

  expect(status).toBe(1);
  expect(stderr).toContain("package.json has 1.2.2");
});
