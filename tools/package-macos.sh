#!/usr/bin/env bash
# Build a macOS release and zip it: dist/typefever-macos.zip holds
# typefever.app (one binary for both Intel and Apple Silicon, with
# libsteam_api.dylib inside), steam_appid.txt and the license files.
#
# Run it on a Mac with Xcode's command line tools:
#   rustup target add x86_64-apple-darwin aarch64-apple-darwin
#
# Signing (optional): set MAC_SIGN_ID to a "Developer ID Application: ..."
# identity to sign the app. Notarising is a separate step (xcrun notarytool);
# without both, macOS warns players the app is from an unidentified developer.
set -euo pipefail
cd "$(dirname "$0")/.."
[ "$(uname -s)" = Darwin ] || { echo "Run this on macOS." >&2; exit 1; }

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
for t in x86_64-apple-darwin aarch64-apple-darwin; do
    cargo build --release --target "$t"
done

stage=dist/typefever
app=$stage/typefever.app
rm -rf "$stage" && mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/typefever" \
    target/x86_64-apple-darwin/release/typefever \
    target/aarch64-apple-darwin/release/typefever
# The binary looks for the dylib next to itself (rpath @executable_path).
cp target/aarch64-apple-darwin/release/libsteam_api.dylib "$app/Contents/MacOS/"
echo 480 > "$app/Contents/MacOS/steam_appid.txt"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>typefever</string>
    <key>CFBundleDisplayName</key><string>typefever</string>
    <key>CFBundleIdentifier</key><string>com.folgue02.typefever</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleExecutable</key><string>typefever</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

echo 480 > "$stage/steam_appid.txt"
cp LICENSE THIRD_PARTY_NOTICES.md "$stage/"

if [ -n "${MAC_SIGN_ID:-}" ]; then
    codesign --force --options runtime --timestamp --sign "$MAC_SIGN_ID" "$app/Contents/MacOS/libsteam_api.dylib"
    codesign --force --options runtime --timestamp --sign "$MAC_SIGN_ID" "$app"
fi

rm -f dist/typefever-macos.zip
# ditto keeps the bundle's permissions and signature intact.
(cd dist && ditto -c -k --keepParent typefever typefever-macos.zip)
echo "dist/typefever-macos.zip"
