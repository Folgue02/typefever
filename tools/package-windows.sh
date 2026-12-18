#!/usr/bin/env bash
# Build a Windows release and zip it: dist/typefever-windows.zip holds
# typefever.exe, steam_api64.dll and steam_appid.txt.
#
# From Linux it cross-compiles with cargo-xwin (downloads Microsoft's SDK on
# first use, and asks you to accept its license):
#   rustup target add x86_64-pc-windows-msvc
#   cargo install cargo-xwin
# On Windows (Git Bash) it builds natively with the MSVC toolchain.
set -euo pipefail
cd "$(dirname "$0")/.."
target=x86_64-pc-windows-msvc

case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*) cargo build --release --target "$target" ;;
    *)
        command -v cargo-xwin >/dev/null || {
            echo "cargo-xwin not found: rustup target add $target && cargo install cargo-xwin" >&2
            exit 1
        }
        cargo xwin build --release --target "$target"
        ;;
esac

out=target/$target/release
stage=dist/typefever
rm -rf "$stage" && mkdir -p "$stage"
cp "$out/typefever.exe" "$out/steam_api64.dll" "$stage/"
echo 480 > "$stage/steam_appid.txt"
cp LICENSE THIRD_PARTY_NOTICES.md "$stage/"

zipfile=typefever-windows.zip
rm -f "dist/$zipfile"
if command -v zip >/dev/null; then
    (cd dist && zip -qr "$zipfile" typefever)
else
    powershell -NoProfile -Command "Compress-Archive -Path dist/typefever -DestinationPath dist/$zipfile"
fi
echo "dist/$zipfile"
