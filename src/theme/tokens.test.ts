import { expect, test } from "vitest";
import design from "../../DESIGN.md?raw";
import tokens from "./tokens.css?raw";

const [light, dark] = tokens.split("@media (prefers-color-scheme: dark)");

// DESIGN.md §1 rows look like: | `surfaceSubtle` | `#F1F5F9` (Slate-100) | `#1A243B` | ... |
const colorRows = [
  ...design.matchAll(/^\| `(\w+)` \| `(#\w+)`[^|]*\| `(#\w+)`/gm),
];

/** WCAG relative luminance of a #RRGGBB color. */
function luminance(hex: string) {
  const channel = (at: number) => {
    const value = parseInt(hex.slice(at, at + 2), 16) / 255;
    return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5);
}

function contrast(one: string, other: string) {
  const [lighter, darker] = [luminance(one), luminance(other)].sort((a, b) => b - a);
  return (lighter + 0.05) / (darker + 0.05);
}

// Each text color with every ground the app sets it on. A new pairing in the CSS goes here too.
const TEXT_ON_GROUNDS: [text: string, grounds: string[]][] = [
  ["textPrimary", ["background", "surface", "surfaceSubtle", "accentSubtle", "manila", "copyCanary", "copyPink"]],
  ["textSecondary", ["background", "surface", "surfaceSubtle", "manila"]],
  // Quiet text in the folder; a chosen row is paper, and a hovered ghost button surfaceSubtle.
  ["manilaTextMuted", ["manila", "surface", "surfaceSubtle"]],
  ["accent", ["surface", "manila"]],
  ["success", ["surface", "manila", "successBg"]],
  ["warning", ["surface", "manila", "warningBg"]],
  ["danger", ["surface", "dangerBg"]],
  ["bandText", ["band"]],
  ["bandTextMuted", ["band"]],
  // The primary button: the surface color as text on the ink.
  ["surface", ["textPrimary"]],
];

test.each([
  ["light", 2],
  ["dark", 3],
] as const)("every text color meets 4.5:1 on its grounds in %s mode (DESIGN.md §6)", (_mode, column) => {
  const colors = new Map(colorRows.map((row) => [row[1], row[column]]));
  for (const [text, grounds] of TEXT_ON_GROUNDS) {
    for (const ground of grounds) {
      const pair = `${text} on ${ground}`;
      expect(colors.get(text), pair).toBeDefined();
      expect(colors.get(ground), pair).toBeDefined();
      expect(contrast(colors.get(text)!, colors.get(ground)!), pair).toBeGreaterThanOrEqual(4.5);
    }
  }
});

test("tokens.css carries every DESIGN.md color token, light and dark", () => {
  expect(colorRows).toHaveLength(23);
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
