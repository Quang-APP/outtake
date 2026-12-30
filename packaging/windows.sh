#!/bin/sh
# Builds the Windows program and its installer from Linux: dist/outtake-VERSION-windows-x64-setup.exe
# Needs: mingw-w64, nsis and: rustup target add x86_64-pc-windows-gnu
# Without rustup, OUTTAKE_WIN_RUSTC can name a compiler that has its library's source; the library is then built along.
set -eu
cd "$(dirname "$0")/.."
t=x86_64-pc-windows-gnu
if [ -n "${OUTTAKE_WIN_RUSTC:-}" ]; then
    export RUSTC=$OUTTAKE_WIN_RUSTC RUSTC_BOOTSTRAP=1
    cargo build --locked --release -p outtake -p outtake-mcp --features outtake-mcp/media -Zbuild-std=std,panic_abort -Zbuild-std-features= --target $t
else
    cargo build --locked --release -p outtake -p outtake-mcp --features outtake-mcp/media --target $t
fi
v=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
mkdir -p dist
# The release is complete or it fails; never silently omit transcription.
for n in outtake.exe outtake-mcp.exe outtake-mcp-media.exe; do test -s "target/$t/release/$n"; done
test -s vendor/hear/windows/outtake-hear.exe
for dll in avcodec-62 avfilter-11 avformat-62 avutil-60 swresample-6 swscale-9; do
    test -s "vendor/ffmpeg/windows/bin/$dll.dll"
done
stage=$(mktemp -d "$PWD/dist/.outtake-stage.XXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/payload" "$stage/payload/hear"
cp target/$t/release/outtake.exe target/$t/release/outtake-mcp.exe target/$t/release/outtake-mcp-media.exe "$stage/payload/"
cp vendor/ffmpeg/windows/bin/*.dll "$stage/payload/"
cp vendor/hear/windows/* "$stage/payload/hear/"
cp MCP.md LICENSES.txt "$stage/payload/"
python3 packaging/windows-runtime.py "$stage/payload" "$stage/payload-files.nsh"
# Keep the installed GUI, worker and helper in the exact payload audited above.
makensis -V2 "-DPAYLOAD=$stage/payload" "-DPAYLOAD_FILES=$stage/payload-files.nsh" "-DOUT=$PWD/dist/outtake-$v-windows-x64-setup.exe" "-DVERSION=$v" packaging/windows/outtake.nsi
test -s "dist/outtake-$v-windows-x64-setup.exe"
ls -l "dist/outtake-$v-windows-x64-setup.exe"
