// @vitest-environment node
import { expect, test } from "vitest";
import { fenceFor, matchesAny, renderTree, scanSecrets } from "./bundle-review.mjs";

test("scanSecrets flags real-looking secrets and personal data, by location only", () => {
  // Built at runtime so this file does not trip the scanner when it is bundled.
  const key = `sk-ant-${"a".repeat(40)}`;
  const home = ["C:", "Users", "someone", "receipts"].join("\\");
  const email = ["someone", "mail.test"].join("@");

  expect(scanSecrets("a.rs", `let k = "${key}";`)).toEqual([
    "Anthropic API key (a.rs:1)",
  ]);
  expect(scanSecrets("a.md", `ok\nsee ${home}`)).toEqual(["user home path (a.md:2)"]);
  expect(scanSecrets("a.md", `mail ${email}`)).toEqual(["email address (a.md:1)"]);
});

test("scanSecrets leaves placeholders and package versions alone", () => {
  const harmless = [
    "ANTHROPIC_API_KEY=your_key_here",
    "npm create tauri-app@latest",
    "uses: actions/checkout@v7.0.1",
    '"icons/128x128@2x.png"',
    "const token = readToken();",
  ].join("\n");
  expect(scanSecrets("x", harmless)).toEqual([]);
});

test("matchesAny treats a bare name as any-folder, a path as anchored", () => {
  expect(matchesAny("src-tauri/Cargo.lock", ["Cargo.lock"])).toBe(true);
  expect(matchesAny("Cargo.lock", ["Cargo.lock"])).toBe(true);
  expect(matchesAny("src/theme/tokens.css", ["src/**/*.css"])).toBe(true);
  expect(matchesAny("src/App.tsx", ["src-tauri/**"])).toBe(false);
  expect(matchesAny(".github/workflows/ci.yml", ["**/*.yml"])).toBe(true);
  expect(matchesAny("src/App.tsx", ["App.ts"])).toBe(false);
});

test("renderTree draws nested folders in ASCII", () => {
  expect(renderTree(["a/b.ts", "a/c.ts", "d.md"])).toBe(
    ["|-- a", "|   |-- b.ts", "|   `-- c.ts", "`-- d.md"].join("\n"),
  );
});

test("fenceFor never returns a fence the content could close", () => {
  expect(fenceFor("plain")).toBe("````");
  expect(fenceFor("has ````` inside")).toBe("``````");
});
