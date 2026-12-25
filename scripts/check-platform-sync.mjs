// Keeps the three MrTyper apps in sync.
//
// The Windows app at the repository root is the source of truth. The macOS
// and Arch Linux apps are full copies that may differ ONLY in the
// files listed below; every other file must be identical.
//
//   node scripts/check-platform-sync.mjs         report drift (exit 1 if any)
//   node scripts/check-platform-sync.mjs --fix   copy shared files from the root
//
// Workflow for a shared change: edit it at the root, run with --fix, then
// build or type-check each app (see AGENTS.md).

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const COPIES = ["MrTyper-macOS", "MrTyper-ArchLinux"];

/** Files that are allowed (and expected) to differ between the apps. */
const PLATFORM_SPECIFIC = [
  "src/lib/platform.ts", // UI wording and window-chrome flags
  "src-tauri/src/input.rs", // keystrokes and focus detection
  "src-tauri/Cargo.toml", // platform dependencies
  "src-tauri/Cargo.lock",
  "src-tauri/tauri.conf.json", // window chrome and bundle formats
  "src-tauri/icons/", // .ico / .icns / PNG sets differ
  "README.md",
];

/**
 * Shared files held back while the Browser window feature and the 3.0.0 colour
 * palettes are Windows only: the root app has them, the copies keep the code
 * from before. They still have to
 * match each other, and --fix leaves them alone. A change to one of these that
 * every platform needs must be made by hand at the root and in both copies.
 * Empty this list, WINDOWS_ONLY included, and run --fix to bring both to the
 * other platforms.
 */
const HELD_BACK = [
  "src-tauri/src/commands.rs",
  "src-tauri/src/engine.rs",
  "src-tauri/src/lib.rs",
  "src-tauri/src/settings.rs",
  "src/App.tsx",
  "src/MiniBar.tsx",
  "src/components/CountdownOverlay.tsx",
  "src/lib/bridge.ts",
  "src/lib/defaults.ts",
  "src/lib/mockBackend.ts",
  "src/lib/palette.ts",
  "src/pages/SettingsPage.tsx",
  "src/pages/TypePage.tsx",
  "src/styles/type.css",
  "src/types.ts",
];

/** Files of the Browser window feature that the copies must not have. */
const WINDOWS_ONLY = [
  "src-tauri/src/browser.rs",
  "src-tauri/src/browser_native.rs",
  "src-tauri/src/cdp.rs",
  "src-tauri/src/output.rs",
  "src/components/TargetBar.tsx",
];

/** Root-only material that is not part of an app. */
const ROOT_ONLY = [
  ...WINDOWS_ONLY,
  ".git/",
  ".github/",
  ".gitignore",
  ".gitattributes",
  ".editorconfig",
  ".claude/",
  "AGENTS.md",
  "CLAUDE.md",
  "CHANGELOG.md",
  "docs/",
  "scripts/check-platform-sync.mjs",
  "scripts/cross-check.mjs",
  "scripts/bump-version.mjs",
  "scripts/keep-older-installers.sh", // used by the release job only
  "scripts/make-update-manifest.mjs", // used by the release job only
  "scripts/generate_installer_art.py", // NSIS (Windows installer) artwork
  "src-tauri/installer-hooks.nsh", // NSIS (Windows installer) file details
  ...COPIES.map((copy) => `${copy}/`),
];

/** Copy-only material. */
const COPY_ONLY = ["packaging/"];

/** Build output and dependencies are never compared. */
const IGNORED_DIRS = new Set(["node_modules", "dist", "target", "gen"]);

const matches = (file, list) =>
  list.some((entry) => (entry.endsWith("/") ? file.startsWith(entry) : file === entry));

function walk(base, dir = "") {
  const files = [];
  for (const entry of fs.readdirSync(path.join(base, dir), { withFileTypes: true })) {
    const relative = dir ? `${dir}/${entry.name}` : entry.name;
    if (entry.isDirectory()) {
      if (IGNORED_DIRS.has(entry.name)) continue;
      files.push(...walk(base, relative));
    } else {
      files.push(relative);
    }
  }
  return files;
}

// Line endings are normalised by .gitattributes, so compare without them.
const read = (file) => fs.readFileSync(file).toString("latin1").split("\r\n").join("\n");

// A copy may stay on an older version after a Windows-only release, so the
// version in package.json isn't compared, and --fix keeps it.
const VERSION = /"version": "[^"]+"/;
const content = (file) =>
  path.basename(file) === "package.json" ? read(file).replace(VERSION, "") : read(file);

const fix = process.argv.includes("--fix");
const shared = walk(ROOT).filter((file) => !matches(file, [...ROOT_ONLY, ...PLATFORM_SPECIFIC, ...HELD_BACK]));
let problems = 0;

for (const copy of COPIES) {
  const copyRoot = path.join(ROOT, copy);
  const copyFiles = new Set(walk(copyRoot));

  for (const file of shared) {
    const source = path.join(ROOT, file);
    const target = path.join(copyRoot, file);
    const state = !copyFiles.has(file) ? "missing" : content(source) === content(target) ? "ok" : "differs";
    if (state === "ok") continue;
    if (fix) {
      fs.mkdirSync(path.dirname(target), { recursive: true });
      const version = file === "package.json" && state === "differs" ? read(target).match(VERSION)?.[0] : null;
      fs.copyFileSync(source, target);
      if (version) fs.writeFileSync(target, fs.readFileSync(target, "utf8").replace(VERSION, version));
      console.log(`fixed    ${copy}/${file} (${state})`);
    } else {
      console.log(`${state.padEnd(8)} ${copy}/${file}`);
      problems += 1;
    }
  }

  for (const file of copyFiles) {
    if (shared.includes(file) || matches(file, [...PLATFORM_SPECIFIC, ...HELD_BACK, ...COPY_ONLY])) continue;
    console.log(`extra    ${copy}/${file}  (not in the root app; delete it or list it as platform-specific)`);
    problems += 1;
  }
}

for (const file of HELD_BACK) {
  const [first, ...others] = COPIES.map((copy) => path.join(ROOT, copy, file));
  const same = fs.existsSync(first) && others.every((other) => fs.existsSync(other) && read(other) === read(first));
  if (same) continue;
  console.log(`differs  ${file}  (held back, but not the same in ${COPIES.join(" and ")}; fix it by hand)`);
  problems += 1;
}

if (problems > 0) {
  console.log(`\n${problems} file(s) out of sync. Run with --fix to copy shared files from the root app.`);
  process.exit(1);
}
console.log(`All shared files are in sync (${shared.length} files, ${COPIES.length} copies).`);
if (HELD_BACK.length > 0) {
  console.log(`${HELD_BACK.length} more are held back: Windows only for now.`);
}
