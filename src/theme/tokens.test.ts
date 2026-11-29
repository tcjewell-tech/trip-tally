import { expect, test } from "vitest";
import design from "../../DESIGN.md?raw";
import tokens from "./tokens.css?raw";

const [light, dark] = tokens.split("@media (prefers-color-scheme: dark)");

// DESIGN.md §1 rows look like: | `surfaceSubtle` | `#F1F5F9` (Slate-100) | `#1A243B` | ... |
const colorRows = [
  ...design.matchAll(/^\| `(\w+)` \| `(#\w+)`[^|]*\| `(#\w+)`/gm),
];

test("tokens.css carries every DESIGN.md color token, light and dark", () => {
  expect(colorRows).toHaveLength(15);
  for (const [, name, lightHex, darkHex] of colorRows) {
    const token = `--color-${name.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`)}`;
    expect(light, `${token} light`).toContain(`${token}: ${lightHex};`);
    expect(dark, `${token} dark`).toContain(`${token}: ${darkHex};`);
  }
});

test("no hardcoded colors outside tokens.css", () => {
  const sources = import.meta.glob<string>(
    ["../**/*.{css,tsx}", "!./tokens.css"],
    { query: "?raw", import: "default", eager: true },
  );
  expect(Object.keys(sources).length).toBeGreaterThan(0);
  // shortcut: only catches hex and rgb()/hsl() in .css and .tsx; swap for a real
  // style linter if colors start showing up in other file types.
  const rawColor = /(?<!&)#[0-9a-f]{3,8}\b|\b(?:rgb|hsl)a?\(/i;
  for (const [file, text] of Object.entries(sources)) {
    expect(text, file).not.toMatch(rawColor);
  }
});
