# MrTyper

**A human-paced typing companion for Windows, macOS and Linux.** Paste a script, set a tempo, and MrTyper types it into whatever window you click, with natural pauses, occasional typos and corrections, and a live view of every keystroke.

![MrTyper Type screen in dark mode](docs/preview-type-dark.png)

## Install

**[⬇ Download the latest release](https://github.com/dyingfunds/MrTyper/releases/latest)** and pick the file for your system:

| System | File |
| --- | --- |
| **Windows** 10/11 | `MrTyper_…_x64-setup.exe` |
| **macOS** 11+ (Apple Silicon and Intel) | `MrTyper_…_universal.dmg` |
| **Arch Linux** | `mrtyper-…-x86_64.pkg.tar.zst` |
| **Ubuntu / Debian** | `.deb` |
| **Fedora** | `.rpm` |
| **Any other Linux** | `.AppImage` |

### Windows

1. Run `MrTyper_…_x64-setup.exe`. No administrator rights are needed.
2. If Windows SmartScreen says "Windows protected your PC", click **More info**, then **Run anyway**. This appears because MrTyper isn't code-signed yet.
3. Open **MrTyper** from the Start menu.

If setup shows "Error opening file for writing", see [Troubleshooting](#troubleshooting). If Windows Defender removes MrTyper, see [Known issue: Windows Defender](#known-issue-windows-defender).

### macOS

MrTyper isn't notarised by Apple, so macOS blocks the first launch. Open the `.dmg`, drag MrTyper into Applications and try to open it once. Then go to **System Settings → Privacy & Security** and click **Open Anyway**. (On macOS 15 Sequoia and later, right-click → Open no longer works.)

Full steps, including the permissions MrTyper needs to type: [macOS guide](MrTyper-macOS/README.md#install).

### Linux

Install the package for your distro, or make the AppImage executable and run it. See the [Linux guide](MrTyper-ArchLinux/README.md) for details.

> **Optional:** check your download against `SHA256SUMS.txt` from the same release.

## Quick start

1. Paste or write a script on the **Type** tab.
2. Set a WPM range and a head start (the countdown before typing begins).
3. Press **Start typing**, or <kbd>F8</kbd> from anywhere.
4. During the countdown, click into the window where the text should go.
5. <kbd>F9</kbd> pauses and resumes, <kbd>F8</kbd> stops, and <kbd>Esc</kbd> is an instant emergency stop.

Fine-tune pauses, typos and other behaviour on the **Settings** tab, or start from one of the presets.

## Features

- **Types into any app.** Real keystrokes, including accents, emoji, CJK and right-to-left text.
- **Types in the background (Windows).** Pick **Browser window** and MrTyper types into a browser window of its own while you use other apps. See [Typing into a browser window](#typing-into-a-browser-window).
- **Human rhythm.** A WPM range (10 to 300), random timing, pauses at punctuation, line breaks and paragraphs, thinking pauses, bursts, a slow warm-up and optional fatigue.
- **Realistic mistakes.** Neighbouring-key typos, swapped, doubled or skipped letters, some noticed a few keys later and fixed with backspaces.
- **Google Docs formatting.** Commands like `{{bold}}` and `{{h1}}` press the shortcuts as it types. See [Script commands](#script-commands).
- **Open Word and Markdown files.** Drop in a `.txt`, `.md` or `.docx` file and its formatting becomes script commands.
- **Finish in.** Enter how long the script should take, press **Fit**, and MrTyper sets the speed.
- **Resume after a stop.** Carry on from where it stopped, from the cursor, or from the top.
- **Mini window.** A small always-on-top bar with progress and Pause/Stop that never steals focus.
- **Live view.** Watch the script ink in, with a speed dial and a scope that previews your settings before you run them.
- **Presets.** Seven built in (*Fast & clean*, *Careful*, *Sloppy*, *Slow & realistic*, *Hunt & peck*, *Typo storm*, *Tired, late night*). Save, share and import your own.
- **Safety.** Esc stops instantly, and MrTyper can stop automatically if you switch windows.
- **Themes.** Four colour palettes in dark and light, plus up to 12 of your own.
- **Private.** No accounts, no analytics. Everything stays on your computer.

<details>
<summary>Light theme and colour palettes</summary>

![MrTyper Type screen in light mode](docs/preview-type-light.png)

![The colour palettes in Setup](docs/preview-colours.png)

</details>

## Typing into a browser window

*Windows only for now, and it needs the [Brave](https://brave.com) browser.* MrTyper opens its own Brave window and keeps typing into it while you work in other apps, even if that window is covered, on another monitor or minimized.

1. On the **Type** tab, choose **Browser window**.
2. The first time, press **Sign in**, sign in to Google yourself, then close that browser window. It reopens connected.
3. Otherwise press **Open browser**.
4. Open your document in that window and click where the text should go.
5. Press **Start typing**, then go back to whatever you were doing.

MrTyper stays with that one tab. If the tab closes, the page reloads or changes, or the text cursor leaves the field, typing pauses and says why. <kbd>Esc</kbd> doesn't stop a browser run, because you may need it in other apps; use <kbd>F8</kbd>, <kbd>F9</kbd> or the mini window.

The PC stays awake while it types. Quitting MrTyper closes its browser window, never your own.

## Script commands

Put a command in double braces and MrTyper presses the Google Docs shortcut instead of typing it:

```text
{{h1}}Weekly notes{{normal}}
This week was {{bold}}busy{{bold}}, so {{italic}}everything{{italic}} slipped.{{pause 2}}
{{bullets}}First item
Second item
```

| Command | Does |
| --- | --- |
| `{{bold}}` `{{italic}}` `{{underline}}` `{{strike}}` | Turn a style on, or off the second time |
| `{{bigger}}` `{{smaller}}` | Font size up or down |
| `{{h1}}` … `{{h6}}`, `{{normal}}` | Heading level, or back to normal text |
| `{{bullets}}` `{{numbers}}` `{{checklist}}` | Lists |
| `{{center}}` `{{alignleft}}` `{{alignright}}` `{{justify}}` | Alignment |
| `{{indent}}` `{{outdent}}` `{{pagebreak}}` `{{clear}}` | Indent, page break, clear formatting |
| `{{sup}}` `{{sub}}` `{{undo}}` `{{redo}}` | Superscript, subscript, undo, redo |
| `{{pause 2}}` `{{wait 400ms}}` | Hold still (up to 60 s) |
| `{{hold}}` | Wait until you press the pause key (F9) |

Any other shortcut works too, like `{{ctrl+shift+k}}` or `{{enter}}`. Type `/` or `{{` in the script to get suggestions, or use the **{ }** button. Commands can be turned off in **Setup → Script commands**.

## Shortcuts

| Action | Default |
| --- | --- |
| Start / stop | <kbd>F8</kbd> |
| Pause / resume | <kbd>F9</kbd> |
| Emergency stop (not in a browser run) | <kbd>Esc</kbd> |

F8 and F9 can be changed in **Settings → Global controls**.

Closing the window hides MrTyper to the system tray so the shortcuts keep working. Use **Quit** in the tray menu to close it fully.

## Updates

MrTyper checks for a new version when it opens and shows a banner if one is available. Nothing installs until you click **Update**. You can turn the check off in **Setup → Updates**. Versions 2.0.0 and earlier have no updater, so install a newer version by hand once.

## Known issue: Windows Defender

In December 2026, Windows Defender removed MrTyper 2.8.0 and 3.0.0 on some PCs, calling it `Trojan:Win32/Bearfoos.A!ml`. **This is a false alarm.** The `!ml` ending means a machine-learning guess, not a match to known malware. MrTyper isn't code-signed yet and it types into other apps, which can look suspicious. Microsoft's own scanners found nothing in either version, and every release is built by GitHub from the code in this repository.

**To fix it, add MrTyper's folder as an exclusion:**

1. Download the setup file from the [releases page](https://github.com/dyingfunds/MrTyper/releases/latest), and only from there. To make sure it's the real one, run `Get-FileHash` on it in PowerShell and compare the result with `SHA256SUMS.txt` from the same release.
2. Open **Windows Security → Virus & threat protection → Manage settings**. Scroll to **Exclusions** and click **Add or remove exclusions**.
3. Click **Add an exclusion → Folder** and choose `%LOCALAPPDATA%\MrTyper`. You can paste that into the folder box. If the folder doesn't exist, create it first.
4. Run the setup file again. Your settings and presets are kept.

Defender won't scan anything in an excluded folder, so exclude only that one, and leave Defender itself on. Remove the exclusion if you uninstall MrTyper.

**If you'd rather not add an exclusion,** click **Check for updates** under **Virus & threat protection → Protection updates**, then install MrTyper again. In our own test, both versions stopped being flagged by security intelligence version 1.467.188.0.

If Defender shows a different detection name, don't add an exclusion. [Open an issue](https://github.com/dyingfunds/MrTyper/issues) with the exact name and your MrTyper version.

## Troubleshooting

**"Error opening file for writing" during setup.** Click **Abort**, then right-click the setup file and choose **Run as administrator**. This happens when setup is opened from a restricted program. Make sure no earlier copy of the setup is still running in Task Manager.

**It won't type into a certain app.** If that app is running as administrator, run MrTyper as administrator too. Windows blocks typing into elevated apps from normal ones.

**"MrTyper's browser is still open from before."** Another window is using MrTyper's browser profile. Close that browser window, then press **Open browser** again.

**It stopped on its own.** *Stop when focus leaves* is on, so switching windows ends the session. You can turn it off in Settings.

## Privacy

MrTyper has no accounts or analytics. Your script, settings and presets are saved in one file on your computer (`%APPDATA%\com.mrtyper.desktop\mrtyper.json` on Windows). The only internet connection MrTyper itself makes is the optional update check.

**Browser window** uses a separate Brave profile, kept in `%LOCALAPPDATA%\com.mrtyper.desktop\browser-profile`. Your normal browser profile is never touched. MrTyper controls that window over a private pipe between the two programs, so no network port is opened for other programs to connect to. MrTyper never sees your password: you sign in with the connection off. The profile stays signed in until you sign out or delete that folder, so anyone who can use your Windows account could open it. The websites you open there connect to the internet as they would in any browser.

<details>
<summary>Building from source (developers)</summary>

Requirements: Windows 10/11 x64, Node.js 20.19+ and pnpm 10+, Rust 1.90+ (MSVC toolchain), and Visual Studio 2022 Build Tools with **Desktop development with C++**. See the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/#windows).

```powershell
pnpm install
pnpm tauri:dev      # run the app
pnpm tauri:build    # local build (official installers come only from GitHub Actions)
cargo test --manifest-path src-tauri/Cargo.toml
```

The macOS and Linux apps live in [MrTyper-macOS/](MrTyper-macOS/) and [MrTyper-ArchLinux/](MrTyper-ArchLinux/). See [AGENTS.md](AGENTS.md) for project layout, releasing and contributing.

</details>

## License

MIT. See [LICENSE](LICENSE).
