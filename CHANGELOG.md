# Changelog

All notable changes to MrTyper. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [3.0.0] - 2026-12-23

Typing in the background, on Windows.

### Added

- **Type into a browser window while you use other apps** (Windows, with Brave). Choose **Browser window** on the Type page and MrTyper opens its own browser, with its own profile, and types into it even when it's covered, on another monitor or minimized. It locks onto one tab and pauses with a reason if that tab closes, reloads, changes page or loses its text cursor. After a lost connection it pauses instead of sending the last key again.
- The PC stays awake during a browser run.
- Without Brave, Browser window shows a **Get Brave** button, and MrTyper notices by itself once Brave is installed.

### Changed

- **New colour palettes:** Navy & Blue, Charcoal & Green, Midnight & Purple, Navy & Orange, and Black & Red replace Bougainvillea, Cocoa & Sky and Sage & Tomato. Graphite & Yellow is still the default, and anyone using a removed palette goes back to it. Your own palettes are kept.
- **Esc and "Stop when focus leaves" don't apply to browser runs,** since you're expected to be in another app. The start and pause shortcuts and the mini window work as before. Typing into the active window hasn't changed.
- **Windows only.** The macOS and Linux apps stay on 2.8.0 and aren't offered this update; their 2.8.0 installers are published again with the release. `scripts/check-platform-sync.mjs` lists the files held back there, and `bump-version.mjs --windows-only` makes a release like this one.

## [2.8.0] - 2026-12-11

A short tour for new users.

### Added

- **A first-run tour.** The first time MrTyper opens after installing, a short walkthrough spotlights each part of the app in turn: the script and its tools, tempo, humanize, starting and stopping a run, presets, shortcuts and the safety settings. Skip it with Esc, move with the arrow keys, and take it again any time with the new ? button at the bottom of the side rail, or from Setup → About. People updating from an earlier version aren't shown it.

## [2.7.0] - 2026-12-01

A new signing key for updates. **Install this version by hand once**; updates work automatically again from here.

### Changed

- **Updates are signed with a new key.** Copies of 2.6.1 and earlier only accept updates signed with the old key, so they can't update to 2.7.0 by themselves. Download and install 2.7.0 from the release page once; later versions update in the app as before.
- **The repository was recreated.** Releases before 2.7.0 are no longer on GitHub.

## [2.6.1] - 2026-11-28

A fix for the window staying hidden at launch.

### Fixed

- **MrTyper could open only in the tray**, with its window hidden until opened from the tray menu. The window starts hidden and waited for an animation frame before showing itself, which a hidden webview may never run. It is now shown directly, on every platform. Reproduced on Linux (WebKitGTK); also reported on Windows and macOS, where the cause is not yet confirmed.

## [2.6.0] - 2026-11-28

Low detail while typing, a quieter engine, and a Graphite & Yellow installer.

### Added

- **Low detail while typing** (**Setup → Appearance**, on by default). During a run, the dial holds still, the cadence scope is hidden, glows and animations on the Type page are switched off, and progress redraws four times a second instead of every frame. In WebKitGTK this cut the interface's CPU during a run by about 80%. The typing itself is unchanged.

### Changed

- **The typing engine sleeps between keys** instead of waking every 8 ms to check for Pause and Stop. Pause, Resume and Stop wake it at once, so Esc is still instant.
- **The Windows installer's artwork** (welcome sidebar and header) is Graphite & Yellow with the new icon, in the app's own fonts. Its script now uses those fonts from `node_modules`, so it can be rebuilt on any OS.

## [2.5.0] - 2026-11-27

More custom palettes, time left in the mini window, and a Graphite & Yellow icon.

### Added

- **Several custom palettes.** **New palette** in **Setup → Appearance → Colours** adds one, starting from the colours on screen. Each has its own name, three colours and a **Delete** button, up to 12 in all. A custom palette from 2.4.0 carries over as "Custom".
- **Time and words left in the mini window.** While a run types or is paused, the floating bar shows, for example, "2m 14s left · 312 words" under its status.

### Changed

- **The app icon is Graphite & Yellow**, matching the default palette, in the taskbar, dock and installers' app icons.
- **The title bar no longer shows "Ready"** or the run status; the script stage and the transport already show it.

### Fixed

- **Command highlights drifted out of place on Linux.** The soft boxes behind `{{pause}}` and other commands slid further left the further down a long script went, because WebKitGTK ignores `scrollbar-gutter` and the highlight layer wrapped lines at a different width from the editor. It now takes the editor's measured text width, in every webview.
- **The palette cards in Setup** now line up with the rows around them.

### Docs

- New README screenshots in Graphite & Yellow, including the colour palettes, and the README covers command suggestions, carrying on after a stop, the seven starter presets, palettes and the mini window's time left.

## [2.4.0] - 2026-11-27

Colour palettes, and your own.

### Added

- **Four colour palettes**, each three colours that set the whole look in both the light and dark theme: **Graphite & Yellow** (Gray, Silver, Yellow), **Bougainvillea** (Olive Green, Whitewash, Bougainvillea Pink), **Cocoa & Sky** (Brown, Cream, Baby Blue) and **Sage & Tomato** (Sage, Off-White, Tomato Red). Choose one in **Setup → Appearance → Colours**.
- **Custom palette.** Pick your own dark, light and accent colours with the colour picker or by typing a hex code. MrTyper builds the rest of the theme from them and keeps text and accents readable.

### Changed

- The four accent colours (Volt, Ember, Ice and Orchid) are replaced by the palettes. Graphite & Yellow is the new default.

## [2.3.0] - 2026-11-25

Command suggestions as you type, carrying on after a stop, and four new presets.

### Added

- **Command suggestions.** Type `/` at the start of a word, or `{{`, and a list of matching commands appears at the cursor: `/bo` offers Bold, `{{he` offers the headings. Use ↑ and ↓ to choose, Enter or Tab to insert it as `{{command}}`, and Esc to close the list. `/pause 7` or `{{wait 1.5s` offers exactly that pause. A `/` inside a word, such as "and/or", is left alone.
- **Carry on after a stop.** When a session stops part way (Stop, Esc, focus lost or an error), a strip above the script shows where it got to. Start carries on from there, or choose **From cursor** (click in the script first) or **From the top**. A start point inside a `{{command}}` moves back to the start of that command. Editing the text before the start point clears it.
- **Four new presets:** **Slow & realistic** (30–48 WPM, thinking pauses, warm-up and fatigue), **Hunt & peck** (16–30 WPM with long pauses between words), **Typo storm** (a typo chance of 15%, often noticed late) and **Tired, late night** (34–64 WPM, slowing down a lot, with frequent typos). Existing installs get them once on the next launch; deleting them afterwards keeps them deleted.

## [2.2.1] - 2026-11-23

A fix for the mini window on Linux.

### Fixed

- **Linux: the mini window is the right size and sits at the top of the screen.** It was about 200 px tall and placed in the middle, because GTK grew it to the webview's natural size and the window manager ignored the position set before it was shown.

## [2.2.0] - 2026-11-16

Open Word and Markdown files, a hold command, a mini window, preset sharing and a calmer look.

### Added

- **Open Word and Markdown files.** The new folder button above the script (or dropping a file on it) opens `.txt`, `.md` and `.docx` files. Word and Markdown formatting (headings, bold, italic, underline, strikethrough, lists, alignment, line and page breaks) is turned into script commands, so it comes back in Google Docs as MrTyper types.
- **Commands stand out in the editor.** `{{bold}}`, `{{h1}}` and the other commands get a soft highlight, and pauses a warmer one, so the text that gets typed is easy to tell apart. Braces that aren't a command stay plain.
- **`{{hold}}`** pauses the session at that point until you press the pause key (F9), for example to wait for a page to load or to look something up.
- **More pause lengths in the { } menu:** 1, 3, 5, 10, 15 and 20 seconds, plus Hold.
- **Finish in.** Under the tempo dial, enter how many minutes the script should take and press Fit; MrTyper sets the WPM range to match, keeping your current spread. It says so when the length is out of reach.
- **Mini window.** While a session runs, a small bar at the top of the screen shows progress with Pause and Stop buttons. It never takes focus from the window being typed into. Turn it off in **Setup → Appearance**.
- **Export and import presets.** Export one preset or all of them to a file (saved in Downloads) and import preset files on any computer. Names that already exist get a number added.

### Changed

- **A calmer look.** The big "Paste a script. Pick a rhythm." empty state is gone, and the dot grid, glows and capitalised mono labels made way for quieter sentence-case labels and plainer surfaces. The accent colour is kept for the things you act on.

## [2.1.2] - 2026-11-15

### Fixed

- **macOS: script commands such as `{{bold}}` no longer crash MrTyper.** To find a shortcut letter's key code, enigo uses the Text Input Source API, which recent macOS versions only allow on the main thread. Shortcuts are now sent from the main thread.

## [2.1.1] - 2026-11-11

The first version delivered by the in-app updater.

### Added

- A small easter egg. Try a certain famous cheat code while MrTyper has focus (not in the script editor).

## [2.1.0] - 2026-11-11

Script commands for Google Docs, in-app updates, typed slider values and more ways to sound human. Ready-made installers for every platform are on the [GitHub release](https://github.com/dyingfunds/MrTyper/releases/tag/v2.1.0). 2.0.0 has no updater, so install this version by hand once; later versions arrive through the app.

### Added

- **Script commands for Google Docs.** Write `{{bold}}`, `{{italic}}`, `{{underline}}`, `{{bigger}}`, `{{h1}}`, `{{bullets}}`, `{{center}}` and more in a script, and MrTyper presses the Google Docs shortcut instead of typing the text. Raw shortcuts (`{{ctrl+shift+k}}`, `{{mod+b}}`, `{{enter}}`) and pauses (`{{pause 2}}`) work too. A **{ }** button above the script inserts them, and **Setup → Script commands** lists them or turns them off. On macOS they send the Mac shortcuts.
- **Updates.** MrTyper checks GitHub for a new version when it opens and offers to install it; nothing installs until you click Update. The Windows installer, the macOS app and the Linux AppImage update in place; the `.deb`, `.rpm` and Arch packages open the download page. Updates are signature-checked. The check can be turned off in **Setup → Updates**.
- **Type any slider value.** Click the number next to any slider (tempo, head start, randomness and every Setup fader) and type a value. Enter applies it, Esc cancels, and out-of-range values snap to the limit.
- **Smarter typos:** swapped, doubled and skipped letters as well as neighbouring keys, each switchable; typos sometimes noticed a few keys late and fixed with several backspaces; adjustable pause before fixing and backspace speed.
- **More pauses:** paragraph pauses at blank lines, gaps between words, extra reach time before capitals, and a warm-up that starts slow.
- **Editor look:** script font (mono, sans or serif), text size, and an option to hide the cadence scope.

### Changed

- **Consolidated the platform layer.** The three apps now differ only in their designated platform files:
  - `src/lib/platform.ts` (UI wording and window-chrome flags);
  - `src-tauri/src/input.rs` (keystrokes and focus);
  - `src-tauri/Cargo.toml`, `Cargo.lock` and `tauri.conf.json`;
  - icons and `README.md`.

  Everything else is identical. `lib.rs` uses compile-time switches for the Windows backdrop and the macOS Dock reopen, and every `input.rs` exposes the same API, so `engine.rs` is shared.
- **Windows: launching MrTyper again now brings back the running window**, matching macOS and Linux (single-instance plugin).

### Added

- `scripts/check-platform-sync.mjs`: reports, or with `--fix` repairs, any drift between the root app and the macOS and Linux copies. It runs first in CI and gates releases.
- `scripts/cross-check.mjs`: type-checks or lints the macOS and Linux apps from any machine, Windows included.
- `AGENTS.md`: a hand-over guide to the repository for developers and AI assistants. `CLAUDE.md` points to it.

### Removed

- Dead code left over from 1.0: `smoothstep()` and `pluralize()`, the unused CSS classes `.hairline`, `.tag-danger` and `.sr-only` (Tailwind ships its own `sr-only`), and the unused `ghost` and `danger` button variants.

### Fixed

- Clippy warnings in the settings and store tests.
- **macOS install steps:** since macOS 15 Sequoia, right-click → Open no longer gets past Gatekeeper. The READMEs and release notes now explain **System Settings → Privacy & Security → Open Anyway**, and keep the right-click step for macOS 11–14.

## [2.0.0] - 2026-11-09

The redesign release, and the first with macOS and Linux apps. Ready-made installers for every platform are on the [GitHub release](https://github.com/dyingfunds/MrTyper/releases/tag/v2.0.0).

### Added

- **MrTyper for macOS** (`MrTyper-macOS/`), for macOS 11+ on Apple Silicon and Intel:
  - **Keystrokes:** Quartz `CGEvent` with Unicode strings, via `enigo`.
  - **Permission:** an Accessibility check runs before the countdown and opens the system prompt if access is missing.
  - **Focus guard:** works per app, using the frontmost application.
  - **Window:** native traffic-light buttons; clicking the Dock icon reopens it.
  - **Package:** a universal `.app` and `.dmg`, ad-hoc signed.
- **MrTyper for Arch Linux** (`MrTyper-ArchLinux/`). It uses exactly one keystroke backend per session, because enigo sends through every backend it connects and two would type every key twice:
  - **X11:** XTest, with the focus guard reading `_NET_ACTIVE_WINDOW`.
  - **wlroots Wayland compositors:** `zwp_virtual_keyboard_v1`.
  - **GNOME and KDE on Wayland:** an XWayland fallback, with a "Limited typing mode" warning.

  Packaging: a PKGBUILD with a desktop entry and icons, plus AppImage, `.deb` and `.rpm`.
- **GitHub Actions** (`.github/workflows/build.yml`) builds and tests all three apps on real Windows, macOS and Ubuntu machines, and runs the PKGBUILD in an Arch container. Pushing a `v*` tag publishes a GitHub Release with every installer and a `SHA256SUMS.txt`.
- **Live script stage:** delivered text inks in behind a glowing caret, which flashes red on typos.
- **Tachometer:** shows the WPM range as a lit band; the needle follows the real effective speed while typing.
- **Cadence scope:** previews the rhythm the current settings will produce, then records every keystroke, typo and correction live.
- **Preset cards** are drawn from each preset's own simulated rhythm.
- **Four accent colours** (Volt, Ember, Ice, Orchid), plus light and dark themes.
- **A Motion setting** (System / Full / Reduced). It defaults to the OS reduced-motion preference.
- **Drag and drop** a text file onto the stage to load it.
- **Ctrl+1/2/3** switch tabs.
- **The elapsed clock keeps ticking** through long thinking pauses.
- **`scripts/build-release.mjs`** strips build-machine paths, and so the builder's user name, from release binaries. `pnpm tauri:build` runs it.

### Changed

- **Complete visual redesign.** The glass interface is replaced by a matte graphite "instrument" design:
  - a navigation rail, hardware-style faders and humanize keys;
  - new type (Geist, Geist Mono, Bricolage Grotesque);
  - a new logo (an M whose last stroke is a text cursor), app icons, installer artwork and README screenshots.
- **The Type page layout:** script stage, control deck and transport bar. A compact layout switches on for windows under 920 px tall, and the dial shrinks under 760 px.
- **Version 2.0.0** everywhere: manifests, the app UI, installer names and the README.

### Performance

- Keystroke events bypass React entirely. A tiny event bus feeds a canvas, so a 300 WPM session never re-renders the component tree.
- Progress events are coalesced to one React commit per animation frame.
- Removed every `backdrop-filter`, every blur transition and the always-running ambient animations. Decorative animation pauses while the window is hidden.
- Numbers animate by writing straight to the DOM, and sliders move by a CSS custom property, so neither re-renders its parent.
- Script statistics use a deferred value, so counting a long script never delays typing in the editor.

### Fixed

- A run started from the global hotkey or the tray now resets the readouts. Previously its events were ignored because of a stale run id.
- Light theme contrast: unlit tracks and thin accent marks were nearly invisible.
- The Ember accent made typo marks indistinguishable from normal keys; typos and Stop now use rose on Ember.
- At the minimum window size, the Start button label wrapped and the control deck had to scroll.

### Removed

- The glass components (`AmbientBackground`, `GlassCard`, `Tabs`) and the Inter font.

## [1.0.0]

Initial release: a Windows app with a liquid-glass interface, the human-cadence typing engine, presets, global hotkeys, the tray, and an NSIS installer.

[Unreleased]: https://github.com/dyingfunds/MrTyper/compare/v2.6.1...HEAD
[2.6.1]: https://github.com/dyingfunds/MrTyper/compare/v2.6.0...v2.6.1
[2.6.0]: https://github.com/dyingfunds/MrTyper/compare/v2.5.0...v2.6.0
[2.5.0]: https://github.com/dyingfunds/MrTyper/compare/v2.4.0...v2.5.0
[2.4.0]: https://github.com/dyingfunds/MrTyper/compare/v2.3.0...v2.4.0
[2.3.0]: https://github.com/dyingfunds/MrTyper/compare/v2.2.1...v2.3.0
[2.2.1]: https://github.com/dyingfunds/MrTyper/compare/v2.2.0...v2.2.1
[2.2.0]: https://github.com/dyingfunds/MrTyper/compare/v2.1.2...v2.2.0
[2.1.2]: https://github.com/dyingfunds/MrTyper/compare/v2.1.1...v2.1.2
[2.1.1]: https://github.com/dyingfunds/MrTyper/compare/v2.1.0...v2.1.1
[2.1.0]: https://github.com/dyingfunds/MrTyper/compare/v2.0.0...v2.1.0
[2.0.0]: https://github.com/dyingfunds/MrTyper/releases/tag/v2.0.0
