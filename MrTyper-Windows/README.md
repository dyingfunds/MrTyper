# MrTyper for Windows

The Windows build of [MrTyper](../README.md). To install it, [download it from the main page](../README.md#windows).

This folder is the main copy of the app. The macOS and Linux folders share most of its files, and `node scripts/check-platform-sync.mjs`, run from the repository root, checks that they still match.

## Build from source

Requirements: Windows 10/11 x64, Node.js 20.19+ and pnpm 10+, Rust 1.90+ (MSVC toolchain), and Visual Studio 2022 Build Tools with **Desktop development with C++**. See the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/#windows).

Run these from this folder:

```powershell
pnpm install
pnpm tauri:dev      # run the app
pnpm tauri:build    # local build (official installers come only from GitHub Actions)
cargo test --manifest-path src-tauri/Cargo.toml
```
