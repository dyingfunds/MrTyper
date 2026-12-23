#!/usr/bin/env bash
# For a release that skips macOS or Linux (bump-version.mjs --windows-only):
# an app whose own version isn't the one being released has nothing new, so its
# fresh build is dropped and the installers of its last release are published
# again. They carry no signature, which keeps the app out of latest.json, so
# nobody there is offered an update. Used by the release job in CI:
#
#   bash scripts/keep-older-installers.sh <installers-dir> <version>
set -euo pipefail

dir=$1
release=$2

keep() {
  local app=$1 version download=() pattern
  shift
  version=$(node -p "require('./$app/package.json').version")
  [ "$version" = "$release" ] && return
  echo "$app stays on $version"
  for pattern in "$@"; do
    find "$dir" -type f \( -name "$pattern" -o -name "$pattern.sig" \) -delete
    # The .app.tar.gz is only for the updater.
    [ "$pattern" = "*.app.tar.gz" ] || download+=(--pattern "$pattern")
  done
  gh release download "v$version" --repo "$GITHUB_REPOSITORY" --dir "$dir" "${download[@]}"
}

keep MrTyper-macOS "*.dmg" "*.app.tar.gz"
keep MrTyper-ArchLinux "*.AppImage" "*.deb" "*.rpm" "*.pkg.tar.zst"
