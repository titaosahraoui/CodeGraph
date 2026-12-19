// Shared shortest unique trailing path suffix helper (ADR 0003, ADR 0009).

export function normalizePath(path: string): string {
  return path.replace(/\\/g, "/");
}

export function isDeclarationFile(path: string): boolean {
  return /\.(?:d\.ts|d\.mts|d\.cts)$/i.test(path);
}

function baseName(normalized: string): string {
  const slash = normalized.lastIndexOf("/");
  return slash === -1 ? normalized : normalized.slice(slash + 1);
}

/**
 * Computes the shortest unique trailing path suffix across `paths`.
 * Examples:
 * - `["src/a/foo.ts", "src/b/bar.ts"]` -> `foo.ts`, `bar.ts`
 * - `["src/a/index.ts", "src/b/index.ts"]` -> `a/index.ts`, `b/index.ts`
 */
export function shortestUniqueSuffixes(paths: Iterable<string>): Map<string, string> {
  const unique = new Set<string>();
  for (const path of paths) unique.add(normalizePath(path));

  const entries = [...unique].map((path) => {
    const parts = path.split("/");
    return { path, parts, len: 1 };
  });

  let changed = true;
  while (changed) {
    changed = false;
    const buckets = new Map<string, typeof entries>();
    for (const entry of entries) {
      const suffix = entry.parts.slice(-entry.len).join("/");
      const bucket = buckets.get(suffix);
      if (bucket) bucket.push(entry);
      else buckets.set(suffix, [entry]);
    }
    for (const bucket of buckets.values()) {
      if (bucket.length <= 1) continue;
      for (const entry of bucket) {
        if (entry.len < entry.parts.length) {
          entry.len++;
          changed = true;
        }
      }
    }
  }

  const result = new Map<string, string>();
  for (const entry of entries) {
    result.set(entry.path, entry.parts.slice(-entry.len).join("/"));
  }
  return result;
}

/** Formats `path` using a precomputed suffix map (falling back to basename) and optional `:line`. */
export function formatScopedPath(
  path: string,
  suffixMap?: ReadonlyMap<string, string>,
  line?: number,
): string {
  const normalized = normalizePath(path);
  const label = suffixMap?.get(normalized) ?? baseName(normalized);
  return line !== undefined ? `${label}:${line}` : label;
}
