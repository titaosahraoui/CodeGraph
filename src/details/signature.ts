// A definition's signature, read from the start of its source snippet.

/**
 * The text before the body (`{`) or the end of a bodiless declaration (`;`),
 * on one line. Brackets are tracked so `[u8; 4]` does not end it early.
 */
export function signatureOf(snippet: string): string {
  let depth = 0;
  let end = snippet.length;
  for (let i = 0; i < snippet.length; i++) {
    const ch = snippet[i];
    if (ch === "(" || ch === "[") depth++;
    else if (ch === ")" || ch === "]") depth--;
    else if (depth === 0 && (ch === "{" || ch === ";")) {
      end = i;
      break;
    }
  }
  return snippet
    .slice(0, end)
    .replace(/\s+/g, " ")
    .replace(/([([]) /g, "$1")
    .replace(/,? ([)\]])/g, "$1")
    .replace(/,?\s*$/, "")
    .trim();
}
