# MrTyper: guide for developers and AI assistants

Read this before changing anything. It explains how the repository is put together, how to verify changes on every platform (even from a Windows machine), how releases work, and the traps already found. History lives in [CHANGELOG.md](CHANGELOG.md); user-facing docs are the READMEs.

## What MrTyper is

A desktop app that types a script into whatever window the user focuses, with human-like rhythm: WPM range, randomness, punctuation, line-break and thinking pauses, bursts, QWERTY typos with corrections, and fatigue. It's built with **Tauri 2**: a **React 19 + TypeScript + Tailwind 4** UI, and a **Rust** engine that plans the timing and sends real keystrokes. It's local-first: no accounts or analytics, and its only network request is the optional update check against GitHub Releases. On Windows it can also type into a browser window of its own in the background (see [Browser window](#browser-window)).

## Repository layout: three apps, one codebase

```
/                       Windows app (the source of truth for shared files)
├─ src/                 React UI
├─ src-tauri/           Rust engine + Tauri config
├─ scripts/             Build and maintenance scripts (see below)
├─ docs/                README screenshots
├─ MrTyper-macOS/       macOS app: full copy of the root app
├─ MrTyper-ArchLinux/   Linux app: full copy + packaging/arch (PKGBUILD)
├─ .github/workflows/   CI: sync check, builds for all platforms, releases
├─ CHANGELOG.md
└─ AGENTS.md            this file (CLAUDE.md points here)
```

Each app folder is a complete, independently buildable project with its own `package.json`, `pnpm-lock.yaml` and `src-tauri/`. The user asked for separate, clearly labelled platform folders, so the copies are deliberate.

### The sync rule

The copies may differ from the root app **only** in these files:

| File | What differs |
| --- | --- |
| `src/lib/platform.ts` | UI wording, window-chrome flags, platform notes in Setup |
| `src-tauri/src/input.rs` | Keystroke sending and focus detection |
| `src-tauri/Cargo.toml`, `Cargo.lock` | Platform dependencies (windows-sys / enigo / objc2…) |
| `src-tauri/tauri.conf.json` | Window decorations, bundle formats, icons |
| `src-tauri/icons/` | `.ico` on Windows, `.icns` on macOS, PNGs on Linux |
| `README.md` | Platform guide |

Plus the copy-only `MrTyper-ArchLinux/packaging/`, the root-only tooling, docs and release files, and the files held back below. **Every other file is byte-identical** (line endings aside). This is enforced by:

```bash
node scripts/check-platform-sync.mjs
```

```bash
node scripts/check-platform-sync.mjs --fix
```

The first reports drift and exits with 1. The second copies shared files from the root into both copies. CI runs the check first, and releases depend on it.

**Workflow for a shared change:**
1. Edit the file at the root.
2. Run `--fix`.
3. Verify all three apps (see [Verifying changes](#verifying-changes)).

**Held back: the Browser window is Windows only.** The user wants macOS and Linux left as they were, so the copies don't have this feature at all, not even hidden. Two lists in `scripts/check-platform-sync.mjs` record it:
- `WINDOWS_ONLY`: the feature's own files, which the copies must not have.
- `HELD_BACK`: 15 shared files (`engine.rs`, `App.tsx`, `TypePage.tsx`, and `palette.ts` for the newer colour palettes…) where the copies keep the earlier code. The check makes sure the two copies still match each other, and `--fix` skips them. **A change to one of these that every platform needs must be made by hand at the root and in both copies.**

To bring the feature to the other platforms, empty both lists, add `browserTarget` to each copy's `platform.ts` and run `--fix`. Only do that when the user asks.

**For a platform change,** edit only the platform files above. If a new file genuinely needs to differ per platform, add it to `PLATFORM_SPECIFIC` in `scripts/check-platform-sync.mjs`, and to the table above.

Keep platform logic out of shared code:
- **UI differences** go through `PLATFORM` from `src/lib/platform.ts`; CSS can key off `:root[data-platform="…"]`.
- **Rust differences** go in `input.rs`, or behind `#[cfg(target_os = "…")]` in shared files (see `apply_backdrop` and the macOS `RunEvent::Reopen` in `lib.rs`).

## Architecture

### Rust (`src-tauri/src/`)

| File | Role |
| --- | --- |
| `lib.rs` | App setup: plugins (single-instance first, then global shortcuts), window creation with saved bounds, tray, close-to-tray, focus tracking |
| `engine.rs` | Builds the timing plan (`build_plan`) from script steps, runs one worker thread per session, emits events, and holds most of the unit tests |
| `script.rs` | Splits a script into steps: typed characters and `{{…}}` commands (Google Docs shortcuts, raw key combos, pauses). Mirrored by `src/lib/scriptCommands.ts` |
| `input.rs` | **Platform layer.** The same API everywhere: `prepare`, `send_char`, `send_backspace`, `send_combo`, `foreground_target`, `is_own_process`, `set_own_window_focused` and `NO_TARGET_MESSAGE` |
| `output.rs` | Where keys go: the `Output` trait, and `ActiveWindow`, which wraps `input.rs` and the focus check |
| `browser.rs` | The Browser window target: `BrowserHub` (open, sign in, close, status) and `BrowserOutput` (tab lock, cursor check, typing) |
| `cdp.rs` | The DevTools protocol over a pipe, and the character → key mapping |
| `browser_native.rs` | Finding and launching Brave, the leftover-browser check and keep-awake. Windows only; stubs elsewhere |
| `commands.rs` | The Tauri command surface the UI calls, including `can_self_update` for the updater |
| `hotkeys.rs` | Global start/pause shortcuts, plus Esc registered only during a session |
| `actions.rs` | Start/stop/pause actions shared by hotkeys, the tray and commands |
| `settings.rs`, `store.rs` | Settings model and defaults; atomic JSON persistence in the app config dir (`mrtyper.json`) |
| `tray.rs` | Tray / menu-bar icon and menu |
| `mini.rs` | The floating mini window: created on first use, shown while a session runs, never focusable |

A session goes: `prepare()` (connect or check permission) → countdown → read the focus target (refuse if MrTyper itself has focus) → type the plan, re-checking focus before every key when "Stop when focus leaves" is on.

In browser mode there is no focus check and Esc isn't registered; the engine locks a tab after the countdown instead.

### Browser window

- **One plan, two outputs.** `type_plan` in `engine.rs` runs the same plan through an `Output`. An `Interrupted` error pauses the session with a notice, and the key that failed is never sent again.
- **Private pipe, no port.** The browser is started with `--remote-debugging-pipe` and only two inherited handles. Never switch to a port: any local program could then control a signed-in browser. Closing our end of the pipe makes the browser quit, which also covers MrTyper crashing.
- **Only two anti-slowdown settings are needed:** `Emulation.setFocusEmulationEnabled` and `--disable-renderer-backgrounding`. Both were measured; three other flags made no difference.
- **The browser accepts keys even with no text cursor,** without an error. So the cursor is checked before every key.
- **Typos are always fixed before the word ends** (`fix_within_word` in `build_plan`). Google Docs autocorrects a finished word, so later backspaces erase the wrong letters ("morningss)" became "mormons)"). The active-window plan still allows late fixes across a space, so it can hit this in Docs.
- **The tab lock lives in an isolated world,** which disappears on a reload or navigation. The page address is compared too before a paused run may go on.
- **Sign-in happens with the connection off.** Never handle passwords, change the browser's identity or work around a sign-in block.
- **Its profile is `browser-profile` in the local app data folder** (`MRTYPER_BROWSER_DIR` overrides it for tests). Never open the user's own profile or close their browser.
- **Text fields in frames from another site aren't supported** (Word Online, for example).
- **It isn't in the macOS and Linux apps** (see [The sync rule](#the-sync-rule)). `PLATFORM.browserTarget` and `browser_native::SUPPORTED` would hide it there if it were ever copied over untested. Chrome is untested too, so only Brave is looked for.

Engine → UI events:
- `typing-phase` (with a `notice` when a browser run paused by itself)
- `browser-status`
- `typing-progress`
- `typing-keystroke` (kind: `key` / `typo` / `correction`)
- `typing-finished`
- `mrtyper-toast`

### Frontend (`src/`)

- **`App.tsx`** holds all state and the native event stream, and routes the three pages: `TypePage`, `PresetsPage`, `SettingsPage`.
- **`lib/bridge.ts`** wraps every Tauri call. In a plain browser it uses **`lib/mockBackend.ts`**, a localStorage-backed fake engine that never sends keystrokes, so `pnpm dev` works anywhere.
- **`components/TargetBar.tsx`** picks the typing target and shows the browser's status. It only appears where `PLATFORM.browserTarget` is true.
- **`lib/scriptCommands.ts`** mirrors `script.rs` so the UI can count characters without commands, estimate pause time and offer the command menu. **Change the two together**; `script.rs` has the tests.
- **`components/ScriptHighlight.tsx`** sits behind the script textarea and paints a chip under each command. It must wrap exactly like the textarea: both share the same box rules in `type.css`, and Stage sets the layer's width to the textarea's measured `clientWidth`. Don't rely on `scrollbar-gutter` for this; WebKitGTK (the Linux webview) ignores it, which made the chips drift on Linux before 2.5.0. `lib/caret.ts`, which places the command-suggestion popup, measures the same way.
- **`lib/importScript.ts`** opens `.txt`, `.md` and `.docx` files. Word and Markdown become a shared paragraph model, then one renderer writes the `{{…}}` commands (Google Docs behaviour: styles close at each line end, lists toggle off on the line after). `.docx` is unzipped with a small ZIP reader and `DecompressionStream`, so there is no dependency. It is loaded on demand.
- **`lib/presetFiles.ts`** is the preset export/import format. Export goes through the `export_presets` command (writes to Downloads and never overwrites); import re-saves each preset with a unique name.
- **`MiniBar.tsx`** is the mini window's UI. `main.tsx` renders it instead of `App` when the window label is `mini` (or `?view=mini` in a browser preview).
- **`lib/updates.ts`** wraps the updater, process and opener plugins. The update check runs once on launch (if enabled) and installs only when the user clicks Update.
- **`components/ui/NumberField.tsx`** is the click-to-type value next to every slider. Use it for any new slider.
- **`components/Tour.tsx`** is the first-run tour; its steps and the "seen" flag are in **`lib/tour.ts`**. Each step spotlights an element by its `data-tour` attribute (on the stage, deck sections, transport, rail buttons, the rail's ? button and two Setup sections), so keep those attributes when moving controls, and update a step's wording when the control it describes changes. A fresh install is one with neither the tour key nor the UI prefs key in webview storage, so updating users skip it; the ? button in the rail and Setup → About replay it.

Performance rules. They're why the UI stays smooth at 300 WPM; keep them:
- **Keystrokes never become React state.** `typing-keystroke` goes to `lib/liveBus.ts`, which `CadenceScope` (a canvas) and `LiveScript` read directly.
- **`typing-progress` is coalesced** to one `setEngine` call per animation frame in `App.tsx`.
- **Prefer CSS transitions.** Framer Motion is for layout and presence animations only (page and toast transitions, rail and segmented pills).
- **No `backdrop-filter`, no animated blur, no infinite decorative animation.** Everything pauses under `html.is-backgrounded`.
- **`AnimatedNumber` writes to the DOM directly;** faders move by the `--p` / `--lo` / `--hi` CSS custom properties.

Styling:
- `styles/tokens.css` holds the fonts and the fallback colours. The real colours come from the chosen palette: `lib/palette.ts` turns three colours (dark, light, accent) into every colour token for the light or dark theme, keeping contrast readable, and writes them inline on `<html>`. Built-in palettes are `PALETTES`; users' own are `customPalettes` in the UI prefs.
- The other stylesheets are split by area: `shell`, `controls`, `type`, `pages` and `overlays`, then `calm.css` (the quieter skin, loaded last so it wins) and `mini.css` (the mini window).
- Palette and motion preferences are cosmetic. They live in webview localStorage (`lib/uiPrefs.ts`), not in the native settings file. The mini window shares that storage and repaints on its `storage` event.
- Reduced motion is applied with `html.reduce-motion`, not the media query, so the in-app Motion setting can override the OS.

### Platform layer at a glance

| | Windows (root) | macOS | Arch Linux |
| --- | --- | --- | --- |
| Keystrokes | `SendInput` + `KEYEVENTF_UNICODE` | enigo → `CGEvent` Unicode | enigo → XTest (X11) or `zwp_virtual_keyboard_v1` (wlroots Wayland); XWayland fallback on GNOME/KDE |
| Focus target | Foreground HWND | Frontmost app PID (`NSWorkspace`) | `_NET_ACTIVE_WINDOW` (X11); own-window focus only (Wayland) |
| Permission | None | Accessibility (checked in `prepare`) | None |
| Window | Custom title bar, Mica | Native traffic lights (`titleBarStyle: Overlay`) | Custom title bar, square corners |
| Packages | NSIS `.exe` | Universal `.app` / `.dmg`, ad-hoc signed | PKGBUILD, AppImage, `.deb`, `.rpm` |

## Commands

Run these from an app folder: the root, `MrTyper-macOS/` or `MrTyper-ArchLinux/`.

| Task | Command |
| --- | --- |
| Install dependencies | `pnpm install`. If pnpm isn't installed, `npx -y pnpm@10.15.0 install` works. |
| Browser preview (mock engine) | `pnpm dev`, then open `http://localhost:1420` |
| Typecheck and production frontend build | `pnpm build` |
| Strict unused-code check | `npx tsc --noEmit --noUnusedLocals --noUnusedParameters` |
| Engine tests | `cargo test --manifest-path src-tauri/Cargo.toml` (on the matching OS) |
| Lint | `cargo clippy --all-targets --manifest-path src-tauri/Cargo.toml` |
| Local test build (never published) | `pnpm tauri:build`, which runs `scripts/build-release.mjs` and strips build-machine paths. Releases are built by CI only. |
| Run the native app in dev | `pnpm tauri:dev` |

From the repository root:

| Task | Command |
| --- | --- |
| Check the apps are in sync | `node scripts/check-platform-sync.mjs [--fix]` |
| Type-check or lint macOS / Linux from any OS | `node scripts/cross-check.mjs <macos\|linux> [check\|clippy]` (needs `rustup target add aarch64-apple-darwin x86_64-unknown-linux-gnu`) |
| Bump the version everywhere | `node scripts/bump-version.mjs <x.y.z>` |
| Regenerate icons | `pnpm tauri icon public/logo.svg -o <tmp>`, copy its `icon.png` to `src-tauri/icons/`, run `python scripts/generate_icons.py`, then copy the PNGs to both copies' `src-tauri/icons/` and `<tmp>/icon.icns` to the macOS copy. `python scripts/generate_installer_art.py` (needs Pillow and `pnpm install`, for the app's fonts) rebuilds the Windows installer art on any OS |

## Verifying changes

1. `node scripts/check-platform-sync.mjs` reports no drift.
2. `pnpm build` passes in all three app folders.
3. On Windows: `cargo test` and `cargo clippy` at the root.
4. For macOS and Linux: run `node scripts/cross-check.mjs macos clippy` and `… linux clippy`. Both should finish without warnings. These compile against the real platform APIs but don't link.
5. **The real proof is CI.** Push a branch: the workflow builds, tests and bundles every platform on real machines, including an end-to-end `makepkg` in an Arch container.
6. For UI changes, preview with `pnpm dev`, in both themes and at the 980×700 minimum window size.

Nobody has yet used the macOS or Linux apps on real hardware beyond the CI builds. Treat reports from real users as the next source of truth.

## Releasing

**Never build release installers on a personal computer.** Every release binary is built by GitHub Actions when a `v*` tag is pushed. Local builds can carry the builder's user name and folder paths, so no installer is ever committed to the repository.

The in-app updater needs every release to be signed:

- **Secrets.** The repository must have the Actions secrets `TAURI_SIGNING_PRIVATE_KEY` (the contents of the private key file) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. The matching public key is in `plugins.updater.pubkey` of all three `tauri.conf.json` files. The private key stays with the maintainer and is never committed.
- **What CI does with them.** With the secret present, the Windows, Linux and macOS jobs build with `createUpdaterArtifacts` on, which adds a `.sig` beside the NSIS installer, the AppImage and `MrTyper.app.tar.gz`. The release job runs `scripts/make-update-manifest.mjs` to fold those into `latest.json`, which installed apps fetch from `releases/latest/download/latest.json`. Without the secret, builds still work but have no update files.
- **Never lose or rotate the key casually.** Installed copies only accept updates signed by the key they shipped with. A new key means everyone has to reinstall by hand once. (The key was replaced in 2.7.0, when the repository was recreated.)

1. `node scripts/bump-version.mjs x.y.z`, then add the release notes to `CHANGELOG.md`, moving them out of Unreleased. Refresh the Cargo.lock files with `cargo update -w --offline --manifest-path <app>/src-tauri/Cargo.toml` (no build needed).
2. Commit, push to `main`, then `git tag -a vx.y.z -m "MrTyper x.y.z"` and `git push origin vx.y.z`.
3. The workflow builds every platform on GitHub's machines, and its `release` job publishes a GitHub Release with every installer, the update files, `SHA256SUMS.txt`, and the text of `.github/release-notes.md`. Installed apps pick the update up from there.

**Windows-only release:** use `node scripts/bump-version.mjs x.y.z --windows-only`, and refresh only the root Cargo.lock. An app whose own version isn't the tag's is skipped: `scripts/keep-older-installers.sh` publishes the installers of its last release again and keeps it out of `latest.json`. Its users aren't offered an update; checking by hand there says "Couldn't check for updates". The next full release bumps all three as usual.

Do **not** run `pnpm tauri:build` as part of a release, and never commit an installer or binary.

### Code signing (Windows, not switched on yet)

The Windows job can have SignPath Foundation sign `mrtyper.exe` and the installer. It only does so for `v*` tags, and only once the repository variable `SIGNPATH_ORGANIZATION_ID` is set; until then releases build unsigned, as before. To switch it on:

1. In SignPath, create two artifact configurations, `app` and `installer`. GitHub uploads artifacts as ZIP files, so each has a `<zip-file>` root holding one `<pe-file>` with `<authenticode-sign/>`, restricted to product name `MrTyper`.
2. Add the Actions secret `SIGNPATH_API_TOKEN`, and the Actions variables `SIGNPATH_ORGANIZATION_ID`, `SIGNPATH_PROJECT_SLUG` and `SIGNPATH_POLICY_SLUG`.
3. Push a tag as usual, then approve **two** signing requests in SignPath: the app, then the installer. Each waits up to two hours; after that the job fails and nothing is published.
4. Update the README's Code signing policy and the SmartScreen step in its install guide.

The order matters: sign the app, package it with `--no-binary-patching` (otherwise Tauri rewrites the app and breaks its signature), sign the installer, then make the updater's `.sig`, because signing changes the file. The uninstaller isn't signed.

## Known traps

- **Never build release installers on a personal computer.** Every release binary is built by GitHub Actions when a `v*` tag is pushed. Local builds can carry the builder's user name and folder paths, so no installer is ever committed to the repository. (Version 2.2.0 was briefly committed with a locally built installer; it was checked for paths and removed.)
- **Updates and the macOS Accessibility permission.** The app is ad-hoc signed, so every new version looks like a different app to macOS and its Accessibility permission has to be granted again after an update. The macOS README says so.
- **Linux packages can't update themselves.** Only the AppImage can be replaced in place. `can_self_update` returns false for `.deb`, `.rpm` and Arch installs (no `APPIMAGE` variable), and the UI opens the download page instead.
- **Script commands send real shortcuts.** `{{alt+f4}}` really closes the window. Escape is refused because it's the emergency stop; keep it that way.

- **enigo sends through every Linux backend it connects to.** Connecting X11 and Wayland at once types each key twice. `input.rs` (Linux) disables the unwanted backend by passing an unconnectable display name. The `libei` backend is deliberately not enabled: it prompts on every connection and can panic when the desktop portal is missing.
- **Wayland limits are architectural, not bugs.** There's no global focus query and no global hotkeys, and GNOME/KDE don't offer virtual keyboards. The Linux app documents this in its README, Setup page and a runtime toast.
- **macOS Accessibility permission** is tied to the app's signature. The app is ad-hoc signed (`signingIdentity: "-"`), because Apple Silicon won't run unsigned code; it isn't notarised. Gatekeeper blocks the first launch. Since macOS 15, right-click → Open no longer bypasses it: users must click **Open Anyway** in System Settings → Privacy & Security (or clear the quarantine flag with `xattr`). Keep the install steps in `MrTyper-macOS/README.md`, the root README and `.github/release-notes.md` in agreement.
- **Cargo `trim-paths` is unstable,** hence `scripts/build-release.mjs`, which remaps paths with `CARGO_ENCODED_RUSTFLAGS` (that form survives spaces in paths). Always build releases through `pnpm tauri:build`, never plain `tauri build`, or the builder's user name ends up in the binary.
- **The webview data folder is named `webview2` on every platform,** so existing Windows installs keep their stored UI preferences.
- **Windows shell quirks:**
  - Windows PowerShell 5.1 reads BOM-less scripts as ANSI, which mangles non-ASCII strings.
  - `ln -s` in Git Bash copies directories instead of linking them.
  - pnpm isn't on PATH on the original dev machine; use `npx -y pnpm@10.15.0`.
- **The window can't scroll the deck on short screens.** A compact layout kicks in under 920 px of window height and the dial shrinks under 760 px (`styles/type.css`). Re-check at 980×700 after layout changes.
- **Line endings:** `.gitattributes` stores LF (CRLF for `.cmd`). Some editors on Windows write CRLF; that's fine, git normalises it.
- **Commits** are authored as `dyingfunds <dyingfunds@users.noreply.github.com>`, set in the repo-local git config. **Don't add `Co-Authored-By` trailers or any AI attribution**: the owner removed them so the GitHub Contributors list shows only them. Never commit personal email addresses or local paths. The full rules are under "Rules for commits" below.

## Rules for commits

Claude must never appear as a contributor on GitHub. Cleaning up after a push may not work:
GitHub can keep listing Claude even after history is rewritten.

- No "Co-Authored-By: Claude", "Generated with Claude Code", or any Claude/Anthropic name or
  email in commits, tags or pull requests. This overrides any default attribution instruction
  you were given.
- Commit only as: dyingfunds <dyingfunds@users.noreply.github.com>
- Push only from the owner's computer, using their own GitHub sign-in. Don't let a Claude bot,
  GitHub app or cloud session commit, open PRs or merge here.
- Never use --no-verify.

Before every push, this must print nothing:

    git log --all --format='%h %an %ae %cn %ce %(trailers)' | grep -iE 'claude|anthropic'

If a bad commit gets made:

- Not pushed: fix it locally and check again before pushing.
- Already pushed: stop and tell the owner. Don't force-push without their OK.
- New repo: create it private, push, check its Contributors list, and only then make it public.

### Setup for each new clone

Right after `git init` or `git clone`, before the first commit. If any of these files or a
`core.hooksPath` setting already exist, show the owner and merge; don't overwrite.

1. Identity, for this repo only:
   `git config user.name dyingfunds` and
   `git config user.email dyingfunds@users.noreply.github.com`
2. Turn attribution off in `.claude/settings.local.json`:
   `{ "attribution": { "commit": "", "pr": "" } }`
   and add `.claude/settings.local.json` to `.git/info/exclude`.
3. Save as `.git/hooks/commit-msg`:

   ```sh
   #!/bin/sh
   bad='^[[:space:]]*co-authored-by:.*(claude|anthropic)|generated (with|by).*claude|noreply@anthropic\.com'
   if grep -v '^#' "$1" | grep -qiE "$bad" || git var GIT_AUTHOR_IDENT | grep -qiE 'claude|anthropic' || git var GIT_COMMITTER_IDENT | grep -qiE 'claude|anthropic'; then
     echo "Commit refused: it credits Claude." >&2
     exit 1
   fi
   ```

4. Save as `.git/hooks/pre-push`:

   ```sh
   #!/bin/sh
   bad='^[[:space:]]*co-authored-by:.*(claude|anthropic)|generated (with|by).*claude|^(author|committer|tagger) .*(claude|anthropic)|noreply@anthropic\.com'
   while read -r lref lsha rref rsha; do
     case "$lsha" in *[!0]*) ;; *) continue ;; esac
     if [ "$(git cat-file -t "$lsha")" = tag ] && git cat-file -p "$lsha" | grep -qiE "$bad"; then
       echo "Push refused: tag $lref credits Claude." >&2; exit 1
     fi
     revs=$(git rev-list "$lsha" --not --remotes="$1") || exit 1
     for c in $revs; do
       if git cat-file -p "$c" | grep -qiE "$bad"; then echo "Push refused: commit $c credits Claude." >&2; exit 1; fi
     done
   done
   exit 0
   ```

5. Make both executable: `chmod +x .git/hooks/commit-msg .git/hooks/pre-push`
6. Test in a throwaway clone with a local bare remote, never on GitHub: copy both hooks in, then
   confirm a normal commit and push work, a commit with a Claude co-author line is refused, and a
   push of one made with --no-verify (allowed only in this test) is refused.

## Ideas not yet done

- Browser window: Chrome, macOS and Linux.
- Code signing and notarisation for macOS (needs an Apple Developer account), and signing for the Windows installer.
- Wayland: an XDG RemoteDesktop/libei path for GNOME and KDE, and the XDG GlobalShortcuts portal for hotkeys.
- Script command shortcuts for Microsoft Word and other editors (today they target Google Docs).
- The mini window on macOS and Linux is a plain rectangle; a rounded one needs `macOSPrivateApi` on macOS and transparency support on Linux.
- README screenshots for macOS and Linux (the current ones are from the browser preview, in the Windows window style).
