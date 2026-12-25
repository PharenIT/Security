#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
python3 scripts/prepare-scanners.py macos
cargo build --locked --release -p pharen-security
dest=${PHAREN_BUNDLE_DIR:-bundles}
app="$dest/Pharen Security.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp packaging/Info.plist "$app/Contents/Info.plist"
cp desktop/icons/icon.icns "$app/Contents/Resources/icon.icns"
cp target/release/pharen-security "$app/Contents/MacOS/Pharen Security"
cp target/release/pharen "$app/Contents/MacOS/pharen"
codesign --force --sign - "$app/Contents/MacOS/pharen"
mkdir -p "$app/Contents/Helpers" "$app/Contents/Resources/Licenses"
cp tools/scanners/macos/*-LICENSE.txt "$app/Contents/Resources/Licenses/"
mkdir -p "$app/Contents/Frameworks"
for lib in tools/scanners/macos/libs/*.dylib; do
  cp "$lib" "$app/Contents/Frameworks/"
  codesign --force --sign - "$app/Contents/Frameworks/$(basename "$lib")"
done
for scanner in ruff gitleaks zizmor osemgrep hadolint actionlint ast-grep; do
  cp "tools/scanners/macos/$scanner" "$app/Contents/Helpers/$scanner"
  if [ "$scanner" = osemgrep ]; then
    install_name_tool -rpath @executable_path/libs @executable_path/../Frameworks "$app/Contents/Helpers/$scanner"
  fi
  codesign --force --sign - "$app/Contents/Helpers/$scanner"
done
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
ditto -c -k --keepParent "$app" "$dest/Pharen-Security-macOS-arm64.zip"
