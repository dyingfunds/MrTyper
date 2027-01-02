// Set the version of all three MrTyper apps in one go.
//
//   node scripts/bump-version.mjs 2.1.0
//   node scripts/bump-version.mjs 2.1.0 --windows-only
//
// With --windows-only the macOS and Linux apps keep their version, and the
// release job publishes their existing installers again instead of new ones.
//
// The app UI and each tauri.conf.json read the version from package.json, so
// only these need editing: the three package.json and Cargo.toml files and
// the Arch PKGBUILD. Afterwards: update .github/release-notes.md, commit, and push a
// `v<version>` tag; GitHub Actions builds every installer and publishes the
// GitHub Release. Never build or commit installers locally. Once the release
// is out, point the download links in README.md at it.

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const next = process.argv[2];
const windowsOnly = process.argv[3] === "--windows-only";
if (!/^\d+\.\d+\.\d+$/.test(next ?? "") || (process.argv[3] && !windowsOnly)) {
  console.error("usage: node scripts/bump-version.mjs <major.minor.patch> [--windows-only]");
  process.exit(2);
}

const current = JSON.parse(fs.readFileSync(path.join(ROOT, "MrTyper-Windows", "package.json"), "utf8")).version;
const APPS = windowsOnly ? ["MrTyper-Windows"] : ["MrTyper-Windows", "MrTyper-macOS", "MrTyper-ArchLinux"];

function update(file, pattern, replacement) {
  const full = path.join(ROOT, file);
  const before = fs.readFileSync(full, "utf8");
  // Test a fresh copy of the pattern: global regexes keep state between calls.
  if (!new RegExp(pattern.source, pattern.flags.replace("g", "")).test(before)) {
    throw new Error(`${file}: version pattern not found`);
  }
  const after = before.replace(pattern, replacement);
  if (after === before) {
    console.log(`same     ${file}`);
    return;
  }
  fs.writeFileSync(full, after);
  console.log(`updated  ${file}`);
}

for (const app of APPS) {
  update(path.join(app, "package.json"), /"version": "[^"]+"/, `"version": "${next}"`);
  update(path.join(app, "src-tauri", "Cargo.toml"), /^version = "[^"]+"/m, `version = "${next}"`);
}
if (!windowsOnly) {
  update("MrTyper-ArchLinux/packaging/arch/PKGBUILD", /^pkgver=.*$/m, `pkgver=${next}`);
  update("MrTyper-ArchLinux/packaging/arch/PKGBUILD", /^pkgrel=.*$/m, "pkgrel=1");
}

console.log(
  `\n${current} -> ${next}. Refresh each Cargo.lock with: cargo update -w --offline --manifest-path <app>/src-tauri/Cargo.toml`,
);
