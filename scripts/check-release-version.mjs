// Stops a release whose tag doesn't match the version in every manifest.
// Usage, from the repository root: node scripts/check-release-version.mjs v1.2.3

import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const jsonVersion = (text) => JSON.parse(text).version;

/** The version in a Cargo manifest's `[package]` table, not a dependency's. */
const cargoVersion = (text) => {
  const packageTable = text.split(/^\[/m).find((table) => table.startsWith("package]"));
  return packageTable?.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
};

/** What stops `tag` from being released from the project in `root`; empty when nothing does. */
export function releaseProblems(tag, root) {
  if (!/^v\d+\.\d+\.\d+$/.test(tag ?? "")) return [`"${tag ?? ""}" is not a vMAJOR.MINOR.PATCH tag`];

  const crates = readdirSync(join(root, "crates"))
    .map((name) => `crates/${name}/Cargo.toml`)
    .filter((path) => existsSync(join(root, path)));
  const manifests = [
    ["package.json", jsonVersion],
    ["src-tauri/tauri.conf.json", jsonVersion],
    ["src-tauri/Cargo.toml", cargoVersion],
    ...crates.map((path) => [path, cargoVersion]),
  ];

  return manifests.flatMap(([path, versionOf]) => {
    const version = versionOf(readFileSync(join(root, path), "utf8"));
    if (!version) return [`${path} has no version`];
    return `v${version}` === tag ? [] : [`${path} has ${version}, but the tag is ${tag}`];
  });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const problems = releaseProblems(process.argv[2], process.cwd());
  for (const problem of problems) console.error(problem);
  if (problems.length > 0) process.exitCode = 1;
}
