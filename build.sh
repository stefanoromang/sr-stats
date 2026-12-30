#!/bin/zsh
# Builds build.noindex/SR Stats.app (release, ad-hoc signed). The .noindex folder keeps the build out of Spotlight.
set -euo pipefail
cd "${0:A:h}"
CARGO="${CARGO:-$HOME/.cargo/bin/cargo}"
"$CARGO" test --release --workspace --quiet
"$CARGO" build --release --quiet
APP="build.noindex/SR Stats.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/Fonts"
cp target/release/sr-stats "$APP/Contents/MacOS/"
cp Info.plist "$APP/Contents/"
cp brand/fonts/*.ttf "$APP/Contents/Resources/Fonts/"
[[ -f brand/AppIcon.icns ]] && cp brand/AppIcon.icns "$APP/Contents/Resources/"
codesign --force --sign - --options runtime "$APP"
codesign --verify --strict "$APP"
echo "Built $APP ($(du -sh "$APP" | cut -f1))"
