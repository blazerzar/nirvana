#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/../.."

cargo build --release --locked -p nirvana

pkgid=$(cargo pkgid -p nirvana)
version=${pkgid##*[#@]}
arch=$(uname -m)

target=${CARGO_TARGET_DIR:-target}
package=$target/package
app=$package/Nirvana.app
plist=$app/Contents/Info.plist

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$target/release/nirvana" "$app/Contents/MacOS/"
cp packaging/icons/Assets.car packaging/icons/nirvana.icns "$app/Contents/Resources/"
cp packaging/macos/Info.plist "$plist"
plutil -replace CFBundleShortVersionString -string "${version%%-*}" "$plist"
plutil -replace CFBundleVersion -string "${version%%-*}" "$plist"

codesign --force --sign - "$app"

staging=$(mktemp -d)
trap 'rm -rf "$staging"' EXIT
cp -R "$app" "$staging/"
ln -s /Applications "$staging/Applications"
hdiutil create -volname Nirvana -srcfolder "$staging" -format UDZO -ov \
    "$package/Nirvana-$version-macos-$arch.dmg"
