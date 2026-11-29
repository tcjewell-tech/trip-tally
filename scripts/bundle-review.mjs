#!/usr/bin/env node
// Review bundler: packs this repo's text files into one markdown file that an
// outside reviewer (another AI, a person) can read in a single paste.
// Zero dependencies. Needs Node 24.2+ (import.meta.main).

import { execFileSync } from "node:child_process";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { parseArgs } from "node:util";

const USAGE = `Usage: node scripts/bundle-review.mjs [options]

  --out <file>       Where to write the bundle (default: <root>/review-bundle.md)
  --root <dir>       Folder to bundle (default: current folder)
  --ignore <glob>    Leave out matching files; repeatable
  --only <glob>      Keep only matching files; repeatable
  --diff <ref>       Keep only files changed since <ref> (e.g. main) and append the diff
  --max-bytes <n>    Skip any single file larger than n bytes (default: 200000)
  --help             Show this text

Globs understand *, ** and ?. A glob without "/" matches that name in any
folder, like .gitignore.
Exit code 1 means the secret/PII scan flagged something: read the warnings
before sharing the bundle.`;

const DEFAULT_IGNORE = [
  "package-lock.json",
  "Cargo.lock",
  ".env",
  ".env.*",
  "src-tauri/icons/**",
  "src-tauri/gen/**",
];

const SKIP_DIRS = new Set([".git", "node_modules", "dist", "target", "coverage"]);

const LANG = {
  rs: "rust",
  ts: "ts",
  tsx: "tsx",
  js: "js",
  mjs: "js",
  cjs: "js",
  jsx: "jsx",
  json: "json",
  toml: "toml",
  yml: "yaml",
  yaml: "yaml",
  md: "markdown",
  css: "css",
  html: "html",
  svg: "xml",
  sh: "bash",
  ps1: "powershell",
};

// [label, pattern]. Findings are reported by location only, never by value.
const SECRET_PATTERNS = [
  ["Anthropic API key", /sk-ant-[A-Za-z0-9_-]{20,}/],
  [
    "API key or access token",
    /\b(?:sk|pk|rk)-[A-Za-z0-9]{32,}\b|\bgh[pousr]_[A-Za-z0-9]{36,}\b|\bAKIA[0-9A-Z]{16}\b|\bAIza[0-9A-Za-z_-]{35}\b/,
  ],
  ["private key block", /-----BEGIN [A-Z ]*PRIVATE KEY-----/],
  [
    "hardcoded credential",
    /(?:api[_-]?key|secret|token|passw(?:or)?d)\w*\s*[:=]\s*["']?[A-Za-z0-9+/_-]{20,}/i,
  ],
  // The \dx\. exclusion skips image names such as icon@2x.png.
  ["email address", /[\w.+-]+@(?!example\.|users\.noreply\.|\dx\.)[\w-]+(?:\.[\w-]+)*\.[A-Za-z]{2,}\b/],
  ["user home path", /[A-Za-z]:\\+Users\\+[^\\\s"'<>|]+|\/(?:home|Users)\/[^/\s"'<>|]+/],
];

/** Returns ["label (file:line)", ...] for every suspicious line in `text`. */
export function scanSecrets(file, text) {
  const findings = [];
  text.split("\n").forEach((line, i) => {
    for (const [label, pattern] of SECRET_PATTERNS) {
      if (pattern.test(line)) findings.push(`${label} (${file}:${i + 1})`);
    }
  });
  return findings;
}

// Supports *, ** and ? only. Hand-rolled because path.matchesGlob will not
// look inside dot-folders such as .github.
const anyFolder = (glob) => (glob.includes("/") ? glob : `**/${glob}`);

function globToRegExp(glob) {
  const wildcard = { "**/": "(?:.*/)?", "**": ".*", "*": "[^/]*", "?": "[^/]" };
  const source = anyFolder(glob)
    .replace(/[.+^${}()|[\]\\]/g, "\\$&")
    .replace(/\*\*\/|\*\*|\*|\?/g, (match) => wildcard[match]);
  return new RegExp(`^${source}$`);
}

export function matchesAny(file, globs) {
  return globs.some((glob) => globToRegExp(glob).test(file));
}

export function renderTree(files) {
  const root = {};
  for (const file of files) {
    file.split("/").reduce((node, part) => (node[part] ??= {}), root);
  }
  const lines = [];
  const walk = (node, prefix) => {
    const names = Object.keys(node).sort();
    names.forEach((name, i) => {
      const last = i === names.length - 1;
      lines.push(`${prefix}${last ? "`-- " : "|-- "}${name}`);
      walk(node[name], prefix + (last ? "    " : "|   "));
    });
  };
  walk(root, "");
  return lines.join("\n");
}

/** A fence longer than any backtick run in `text`, and never shorter than four. */
export function fenceFor(text) {
  const longest = (text.match(/`+/g) ?? []).reduce((max, run) => Math.max(max, run.length), 0);
  return "`".repeat(Math.max(4, longest + 1));
}

function git(root, ...args) {
  try {
    return execFileSync("git", args, {
      cwd: root,
      encoding: "utf8",
      maxBuffer: 64 * 1024 * 1024,
      stdio: ["ignore", "pipe", "ignore"],
    });
  } catch {
    return null;
  }
}

function walkDir(dir, base = "") {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const rel = base ? `${base}/${entry.name}` : entry.name;
    if (entry.isDirectory()) {
      return SKIP_DIRS.has(entry.name) ? [] : walkDir(path.join(dir, entry.name), rel);
    }
    return entry.isFile() ? [rel] : [];
  });
}

const splitZ = (output) => output.split("\0").filter(Boolean);

function listFiles(root) {
  // Tracked plus untracked-but-not-ignored, so .gitignore decides what is in scope.
  const listed = git(root, "ls-files", "-z", "--cached", "--others", "--exclude-standard");
  return (listed === null ? walkDir(root) : splitZ(listed)).sort();
}

function fail(message) {
  console.error(`bundle-review: ${message}`);
  process.exit(2);
}

function main() {
  let values;
  try {
    ({ values } = parseArgs({
      options: {
        out: { type: "string" },
        root: { type: "string" },
        ignore: { type: "string", multiple: true },
        only: { type: "string", multiple: true },
        diff: { type: "string" },
        "max-bytes": { type: "string" },
        help: { type: "boolean" },
      },
    }));
  } catch (error) {
    fail(`${error.message}\n\n${USAGE}`);
  }
  if (values.help) {
    console.log(USAGE);
    return;
  }

  const root = path.resolve(values.root ?? ".");
  const out = path.resolve(values.out ?? path.join(root, "review-bundle.md"));
  const maxBytes = Number(values["max-bytes"] ?? 200_000);
  if (!Number.isInteger(maxBytes) || maxBytes <= 0) fail("--max-bytes must be a positive whole number");

  const ignore = [...DEFAULT_IGNORE, ...(values.ignore ?? [])];
  const outRel = path.relative(root, out).split(path.sep).join("/");
  let files = listFiles(root).filter((file) => file !== outRel && !matchesAny(file, ignore));
  if (values.only) files = files.filter((file) => matchesAny(file, values.only));

  let diffText = "";
  if (values.diff !== undefined) {
    const ref = values.diff;
    if (ref.startsWith("-") || git(root, "rev-parse", "--verify", "--quiet", `${ref}^{commit}`) === null) {
      fail(`--diff: "${ref}" is not a commit, branch, or tag in this repo`);
    }
    const changed = new Set([
      ...splitZ(git(root, "diff", "-z", "--name-only", ref) ?? ""),
      ...splitZ(git(root, "ls-files", "-z", "--others", "--exclude-standard") ?? ""),
    ]);
    files = files.filter((file) => changed.has(file));
    // Same filters as the file list, in git's own glob syntax, so an ignored
    // file cannot come back in through the diff.
    const pathspec = [
      ...(values.only?.map((glob) => `:(glob)${anyFolder(glob)}`) ?? ["."]),
      ...ignore.map((glob) => `:(exclude,glob)${anyFolder(glob)}`),
    ];
    diffText = git(root, "diff", ref, "--", ...pathspec) ?? "";
  }

  const included = [];
  const skipped = [];
  const warnings = [];
  for (const file of files) {
    let buffer;
    try {
      buffer = readFileSync(path.join(root, file));
    } catch {
      continue; // listed by git but deleted from disk
    }
    if (buffer.includes(0)) {
      skipped.push(`${file} (binary)`);
    } else if (buffer.length > maxBytes) {
      skipped.push(`${file} (${buffer.length} bytes, over --max-bytes ${maxBytes})`);
    } else {
      const text = buffer.toString("utf8").replaceAll("\r\n", "\n");
      included.push([file, text]);
      warnings.push(...scanSecrets(file, text));
    }
  }
  warnings.push(...scanSecrets("(diff)", diffText));

  const commit = git(root, "log", "-1", "--format=%h %s (%cs)")?.trim();
  const dirty = splitZ(git(root, "status", "-z", "--porcelain") ?? "").length;
  const section = (title, body) => `## ${title}\n\n${body}\n`;
  const fenced = (lang, text) => {
    const fence = fenceFor(text);
    return `${fence}${lang}\n${text.endsWith("\n") ? text : `${text}\n`}${fence}`;
  };

  const parts = [
    `# Review bundle: ${path.basename(root)}\n`,
    [
      `- Generated: ${new Date().toISOString()}`,
      `- Branch: ${git(root, "branch", "--show-current")?.trim() || "(not a git repo)"}`,
      `- Commit: ${commit || "(no commits yet)"}`,
      `- Working tree: ${dirty ? `${dirty} uncommitted change(s)` : "clean"}`,
      `- Scope: ${values.diff === undefined ? "all files" : `files changed since ${values.diff}`}`,
      `- Files: ${included.length} included, ${skipped.length} skipped`,
      `- Secret/PII warnings: ${warnings.length}`,
      "",
    ].join("\n"),
  ];
  if (warnings.length) {
    parts.push(section("Secret/PII warnings", warnings.map((w) => `- ${w}`).join("\n")));
  }
  parts.push(section("File tree", fenced("text", renderTree(included.map(([file]) => file)))));
  if (skipped.length) {
    parts.push(section("Skipped files", skipped.map((s) => `- ${s}`).join("\n")));
  }
  parts.push("## Files\n");
  for (const [file, text] of included) {
    const lang = LANG[path.extname(file).slice(1).toLowerCase()] ?? "";
    parts.push(`### ${file}\n\n${fenced(lang, text)}\n`);
  }
  if (diffText) parts.push(section(`Diff since ${values.diff}`, fenced("diff", diffText)));
  parts.push(REVIEW_STUBS);

  const bundle = parts.join("\n");
  writeFileSync(out, bundle);

  console.log(
    `Wrote ${out}: ${included.length} files, ${Buffer.byteLength(bundle)} bytes, ` +
      `${skipped.length} skipped, ${warnings.length} secret/PII warning(s)`,
  );
  if (warnings.length) {
    for (const warning of warnings) console.error(`WARNING: ${warning}`);
    console.error("Read the warnings above before sharing this bundle.");
    process.exitCode = 1;
  }
}

const REVIEW_STUBS = `## Review request

Reviewer: answer every section below. Point to code as \`path:line\`. Write
"none found" instead of leaving a section empty. The project's own rules are in
CLAUDE.md, DESIGN.md, and DECISIONS.md above; judge the code against them.

### 1. Verdict

<!-- One of: ship it / fix first / rethink. Two sentences on why. -->

### 2. Correctness bugs

| # | File:line | What goes wrong, and with what input | Suggested fix |
|---|-----------|--------------------------------------|---------------|

### 3. Architecture and rule violations

<!-- Anything that breaks a rule in CLAUDE.md or contradicts DECISIONS.md. -->

### 4. Security and privacy

<!-- Secrets, personal data, file access, anything sent off the machine. -->

### 5. Test gaps

<!-- Risky logic with no test, or tests that would pass even if the code were wrong. -->

### 6. Needless complexity

<!-- Code that could be deleted or made smaller without losing behavior. -->

### 7. Top three changes, in order

1.
2.
3.
`;

if (import.meta.main) main();
