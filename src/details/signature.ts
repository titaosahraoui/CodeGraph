// A definition's signature, read from the start of its source snippet.

const TYPE_ALIAS_PREFIX = /^(?:export\s+(?:default\s+)?)?(?:declare\s+)?type\s+/;

/**
 * The text before the body (`{`) or the end of a bodiless declaration (`;`),
 * on one line. Tracks `()`, `[]`, `<>` (skipping `=>`), string literals, and
 * object type literals `{ ... }` in return types, generic constraints, and
 * `type` aliases so `{` inside a type annotation does not end the signature.
 */
export function signatureOf(snippet: string): string {
  const isTypeAlias = TYPE_ALIAS_PREFIX.test(snippet.trimStart());
  let parenDepth = 0;
  let bracketDepth = 0;
  let angleDepth = 0;
  let braceDepth = 0;
  let inReturnType = false;
  let expectTypeBrace = false;
  let quote: string | null = null;
  let end = snippet.length;

  for (let i = 0; i < snippet.length; i++) {
    const ch = snippet[i];
    const next = snippet[i + 1];

    if (quote !== null) {
      if (ch === "\\") {
        i++;
      } else if (ch === quote) {
        quote = null;
      }
      continue;
    }

    if (ch === "'" || ch === '"' || ch === "`") {
      quote = ch;
      continue;
    }

    if (ch === "(") {
      parenDepth++;
      continue;
    }
    if (ch === ")") {
      if (parenDepth > 0) parenDepth--;
      if (parenDepth === 0 && braceDepth === 0 && angleDepth === 0 && bracketDepth === 0) {
        expectTypeBrace = false;
      }
      continue;
    }
    if (ch === "[") {
      bracketDepth++;
      continue;
    }
    if (ch === "]") {
      if (bracketDepth > 0) bracketDepth--;
      continue;
    }
    if (ch === "<") {
      angleDepth++;
      continue;
    }
    if (ch === ">") {
      const prev = snippet[i - 1];
      if (prev === "=") {
        // Arrow `=>`: inside `type` aliases, a following `{` is a return type literal.
        if (parenDepth === 0 && bracketDepth === 0 && angleDepth === 0 && braceDepth === 0) {
          if (isTypeAlias) {
            inReturnType = true;
            expectTypeBrace = true;
          } else {
            inReturnType = false;
            expectTypeBrace = false;
          }
        }
        continue;
      }
      if (angleDepth > 0) angleDepth--;
      continue;
    }

    const atTop = parenDepth === 0 && bracketDepth === 0 && angleDepth === 0;
    if (!atTop) continue;

    if (braceDepth > 0) {
      if (ch === "{") braceDepth++;
      else if (ch === "}") braceDepth--;
      continue;
    }

    if (ch === "{") {
      if (expectTypeBrace) {
        braceDepth = 1;
        expectTypeBrace = false;
        continue;
      }
      end = i;
      break;
    }
    if (ch === ";") {
      end = i;
      break;
    }
    if (ch === ":") {
      inReturnType = true;
      expectTypeBrace = true;
    } else if (ch === "=" && next !== ">") {
      if (isTypeAlias) {
        inReturnType = true;
        expectTypeBrace = true;
      } else {
        expectTypeBrace = false;
      }
    } else if ((ch === "|" || ch === "&") && inReturnType) {
      expectTypeBrace = true;
    } else if (!/\s/.test(ch)) {
      expectTypeBrace = false;
    }
  }

  return snippet
    .slice(0, end)
    .replace(/\s+/g, " ")
    .replace(/([([<]) /g, "$1")
    .replace(/,? ([)\]>])/g, "$1")
    .replace(/,?\s*$/, "")
    .trim();
}
