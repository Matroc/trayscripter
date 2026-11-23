// A symbol check for the settings page.
//
// The page is one script plus a few modules, and a typo in a name is invisible
// to `node --check` (it parses) and to a test that only loads the file (the
// line may never run). Three times now a renamed or unimported function left
// the page blank in the browser with `ReferenceError: Can't find variable`.
//
// This walks the calls in each file and asks whether every name called is
// declared there, imported, or a browser global. It is a heuristic — a
// hand-written scope analysis, not a compiler — but it catches exactly that
// class at `node --test` time.

import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";
import assert from "node:assert/strict";

const PAGE = new URL("../../assets/settings/", import.meta.url);

const BROWSER = new Set([
  "document", "window", "location", "navigator", "console", "history",
  "setTimeout", "clearTimeout", "setInterval", "clearInterval",
  "requestAnimationFrame", "cancelAnimationFrame", "queueMicrotask",
  "fetch", "URL", "URLSearchParams", "Blob", "File", "FormData",
  "JSON", "Math", "Date", "Intl", "Number", "String", "Boolean", "Array",
  "Object", "Promise", "Error", "TypeError", "RangeError", "Set", "Map",
  "WeakMap", "WeakSet", "RegExp", "Symbol", "BigInt", "Proxy", "Reflect",
  "isNaN", "isFinite", "parseInt", "parseFloat",
  "encodeURIComponent", "decodeURIComponent", "encodeURI", "decodeURI",
  "structuredClone", "performance", "crypto", "globalThis", "undefined",
  "NaN", "Infinity", "alert", "confirm", "prompt", "Notification",
  "CSS", "MutationObserver", "ResizeObserver", "IntersectionObserver",
  "Uint8Array", "Int8Array", "Uint16Array", "Int32Array", "Float32Array",
  "ArrayBuffer", "TextEncoder", "TextDecoder", "atob", "btoa",
]);

const KEYWORDS = new Set([
  "if", "for", "while", "switch", "catch", "function", "return", "typeof",
  "new", "await", "do", "else", "case", "void", "delete", "in", "of",
  "instanceof", "throw", "yield", "super", "this", "async", "class",
]);

function source(name) {
  return readFileSync(new URL(name, PAGE), "utf8");
}

/** Declarations and parameters in one file, as names it may call. */
function declaredIn(code) {
  const names = new Set();
  const add = (text) => {
    for (const word of text.split(/[^\w$]+/)) {
      if (word && !KEYWORDS.has(word)) names.add(word);
    }
  };
  for (const match of code.matchAll(/\bfunction\s*[\w$]*\s*\(([^)]*)\)/g)) add(match[1]);
  for (const match of code.matchAll(/\bfunction\s+([\w$]+)/g)) names.add(match[1]);
  for (const match of code.matchAll(/\b(?:const|let|var)\s+([^=;]+)=/g)) add(match[1]);
  for (const match of code.matchAll(/\b(?:const|let|var)\s+([\w$]+)\s*(?:\n|;|of|in)/g)) {
    names.add(match[1]);
  }
  // Arrow and callback parameters: `(a, b) =>`, `x =>`, `function (a, b)`.
  for (const match of code.matchAll(/\(([^()]*)\)\s*=>/g)) add(match[1]);
  for (const match of code.matchAll(/(?:^|[^\w$.])([\w$]+)\s*=>/g)) names.add(match[1]);
  for (const match of code.matchAll(/\bcatch\s*\(([^)]*)\)/g)) add(match[1]);
  for (const match of code.matchAll(/\bfor\s*\(\s*(?:const|let|var)?\s*([^;)]+?)\s+(?:of|in)\b/g)) {
    add(match[1]);
  }
  // Class declarations and method parameters.
  for (const match of code.matchAll(/\bclass\s+([\w$]+)/g)) names.add(match[1]);
  for (const match of code.matchAll(/[\w$]+\s*\(([^)]*)\)\s*\{/g)) add(match[1]);
  return names;
}

/** Names this file imports, from every `import { … } from "…"` it has. */
function importedIn(code) {
  const names = new Set();
  for (const match of code.matchAll(/import\s*\{([^}]*)\}\s*from/g)) {
    for (const entry of match[1].split(",")) {
      const parts = entry.trim().split(/\s+as\s+/);
      const name = parts[1] ?? parts[0];
      if (name) names.add(name.trim());
    }
  }
  for (const match of code.matchAll(/import\s+\*\s+as\s+([\w$]+)\s+from/g)) {
    names.add(match[1]);
  }
  return names;
}

/**
 * The source with strings and comments blanked, walked in one pass.
 *
 * A regular expression cannot do this: pairing quotes by regex lets a closing
 * quote of one string consume the opening quote of the next, so a CSS string
 * like `"…calc(13 * var(--u))"` survives as if it were code.
 */
function stripLiterals(code) {
  let out = "";
  let index = 0;
  const skipString = (quote) => {
    index += 1;
    while (index < code.length) {
      const character = code[index];
      if (character === "\\") {
        index += 2;
        continue;
      }
      if (character === quote) {
        index += 1;
        return;
      }
      if (quote === "`" && character === "$" && code[index + 1] === "{") {
        index += 2;
        let depth = 1;
        while (index < code.length && depth > 0) {
          const inner = code[index];
          if (inner === "{") depth += 1;
          else if (inner === "}") depth -= 1;
          else if (inner === '"' || inner === "'" || inner === "`") {
            skipString(inner);
            continue;
          }
          index += 1;
        }
        continue;
      }
      index += 1;
    }
  };
  while (index < code.length) {
    const character = code[index];
    const next = code[index + 1];
    if (character === '"' || character === "'" || character === "`") {
      skipString(character);
      out += '""';
      continue;
    }
    if (character === "/" && next === "/") {
      while (index < code.length && code[index] !== "\n") index += 1;
      continue;
    }
    if (character === "/" && next === "*") {
      index += 2;
      while (index < code.length && !(code[index] === "*" && code[index + 1] === "/")) index += 1;
      index += 2;
      continue;
    }
    out += character;
    index += 1;
  }
  return out;
}

/** Every free identifier used in call position. */
function calledIn(code) {
  const calls = new Set();
  const stripped = stripLiterals(code);
  for (const match of stripped.matchAll(/(^|[^.\w$])([\w$]+)\s*\(/g)) {
    const name = match[2];
    if (!KEYWORDS.has(name)) calls.add(name);
  }
  return calls;
}

function undefinedCalls(file) {
  const code = source(file);
  const known = new Set([...declaredIn(code), ...importedIn(code), ...BROWSER]);
  return [...calledIn(code)].filter((name) => !known.has(name)).sort();
}

test("every function the page calls is declared, imported or a browser global", () => {
  const files = ["app.js"];
  for (const entry of readdirSync(new URL("page/", PAGE))) {
    if (entry.endsWith(".mjs")) files.push(`page/${entry}`);
  }
  const problems = [];
  for (const file of files) {
    const missing = undefinedCalls(file);
    if (missing.length) problems.push(`${file}: ${missing.join(", ")}`);
  }
  assert.deepEqual(problems, [], problems.join("\n"));
});
