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
[ -e vendor/hear/windows/outtake-hear.exe ] && hear="-DHEAR=$PWD/vendor/hear/windows" || { hear=-DNOHEAR; echo "Without subtitles: run tools/hear.sh windows first to have them"; }
makensis -V2 "$hear" "-DEXE=$PWD/target/$t/release/outtake.exe" "-DMCP=$PWD/target/$t/release/outtake-mcp.exe" "-DMCPMEDIA=$PWD/target/$t/release/outtake-mcp-media.exe" "-DMCPDOC=$PWD/MCP.md" "-DDLLS=$PWD/vendor/ffmpeg/windows/bin" "-DLICENSES=$PWD/LICENSES.txt" "-DOUT=$PWD/dist/outtake-$v-windows-x64-setup.exe" "-DVERSION=$v" packaging/windows/outtake.nsi
ls -l "dist/outtake-$v-windows-x64-setup.exe"
