#!/bin/sh
# Package native MSVC Windows binaries and the pinned media payload on Linux.
# The cross-compiled GNU Rust executables failed to start on Windows; do not
# rebuild or substitute them here. Usage: windows.sh <MSVC binaries> <media payload>.
set -eu
cd "$(dirname "$0")/.."
[ "$#" -eq 2 ] || { echo "Usage: $0 <native-MSVC-binaries> <audited-Windows-media>" >&2; exit 2; }
rust=$(cd "$1" && pwd)
media=$(cd "$2" && pwd)
v=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
mkdir -p dist
(cd "$rust"; sha256sum -c native-rust-sha256.txt)
(cd "$media"; sha256sum -c native-media-sha256.txt)
# The release is complete or it fails; never silently omit transcription.
for n in outtake.exe outtake-mcp.exe outtake-mcp-media.exe; do test -s "$rust/$n"; done
test -s "$media/hear/outtake-hear.exe"
for dll in avcodec-62 avfilter-11 avformat-62 avutil-60 swresample-6 swscale-9; do
    test -s "$media/$dll.dll"
done
stage=$(mktemp -d "$PWD/dist/.outtake-stage.XXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/payload"
# Preserve the first audit's runtime licenses; final audit recomputes imports
# for the exact MSVC binaries alongside all shipped DLLs and the helper.
cp -a "$media/." "$stage/payload/"
test -s "$stage/payload/runtime-licenses.txt"
mv "$stage/payload/runtime-licenses.txt" "$stage/payload/media-runtime-licenses.txt"
rm -f "$stage/payload/runtime-imports.tsv"
cp "$rust/outtake.exe" "$rust/outtake-mcp.exe" "$rust/outtake-mcp-media.exe" "$rust/native-rust-sha256.txt" "$stage/payload/"
cp MCP.md LICENSES.txt "$stage/payload/"
python3 packaging/windows-runtime.py "$stage/payload" "$stage/payload-files.nsh"
# Keep the installed GUI, worker and helper in the exact payload audited above.
makensis -V2 "-DPAYLOAD=$stage/payload" "-DPAYLOAD_FILES=$stage/payload-files.nsh" "-DOUT=$PWD/dist/outtake-$v-windows-x64-setup.exe" "-DVERSION=$v" packaging/windows/outtake.nsi
test -s "dist/outtake-$v-windows-x64-setup.exe"
ls -l "dist/outtake-$v-windows-x64-setup.exe"
