// What a collapsed Hooks & state strip says (ADR 0004).

import type { HookEntry } from "../types/graph";

/** React's own hooks, by what a count calls them. Any other `use*` call is a custom hook. */
const BUILT_IN: Readonly<Record<string, string>> = {
  useState: "state",
  useReducer: "reducer",
  useRef: "ref",
  useContext: "context",
  useMemo: "memo",
  useCallback: "callback",
  useId: "id",
  useTransition: "transition",
  useDeferredValue: "deferred",
  useSyncExternalStore: "external store",
  useImperativeHandle: "imperative handle",
  useActionState: "action state",
  useOptimistic: "optimistic",
  useInsertionEffect: "insertion effect",
  use: "use",
};

/** `2 state · 1 memo · 1 custom`. */
export function hookCounts(hooks: readonly HookEntry[]): string {
  const counts = new Map<string, number>();
  let custom = 0;
  for (const { name } of hooks) {
    const kind = BUILT_IN[name.replace(/^React\./, "")];
    if (kind) counts.set(kind, (counts.get(kind) ?? 0) + 1);
    else custom++;
  }
  if (custom > 0) counts.set("custom", custom);
  return [...counts].map(([kind, count]) => `${count} ${kind}`).join(" · ");
}
