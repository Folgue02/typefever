#!/usr/bin/env bash
# Build a release and zip it for friends: dist/typefever-<os>.zip holds the
# game, the Steam API library it needs, and steam_appid.txt.
# Friends unzip it, start Steam, and run typefever. No Steam purchase needed
# while we use Valve's test app 480.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release
os=$(uname -s | tr '[:upper:]' '[:lower:]')
stage=dist/typefever
rm -rf "$stage" && mkdir -p "$stage"
cp target/release/typefever "$stage/"
cp target/release/libsteam_api.so "$stage/" 2>/dev/null || cp target/release/libsteam_api.dylib "$stage/"
echo 480 > "$stage/steam_appid.txt"
cp LICENSE THIRD_PARTY_NOTICES.md "$stage/"
(cd dist && rm -f "typefever-$os.zip" && zip -qr "typefever-$os.zip" typefever)
echo "dist/typefever-$os.zip"
