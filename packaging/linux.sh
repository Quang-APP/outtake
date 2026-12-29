#!/bin/sh
# Builds the Linux package: dist/outtake-VERSION-linux-x86_64.tar.xz
set -eu
cd "$(dirname "$0")/.."
cargo build --locked --release -p outtake -p outtake-mcp --features outtake-mcp/media
v=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
n="outtake-$v-linux-x86_64"
rm -rf "dist/$n"; mkdir -p "dist/$n/lib"
cp target/release/outtake target/release/outtake-mcp target/release/outtake-mcp-media MCP.md packaging/install.sh packaging/outtake.desktop packaging/outtake.xml LICENSES.txt "dist/$n/"
cp assets/icon.svg "dist/$n/outtake.svg"
# Each library once, under the name that programs ask for.
for l in vendor/ffmpeg/linux/lib/lib*.so.[0-9]*; do s=$(objdump -p "$l" | awk '/SONAME/{print $2}'); [ -e "dist/$n/lib/$s" ] || cp -L "$l" "dist/$n/lib/$s"; done
strip --strip-unneeded "dist/$n"/lib/*.so*
# The program that writes subtitles, a separate one, so that nothing of it is loaded before it is wanted.
if [ -x vendor/hear/linux/outtake-hear ]; then cp -r vendor/hear/linux "dist/$n/lib/hear"; else echo "Without subtitles: run tools/hear.sh linux first to have them"; fi
XZ_OPT="-9 -T0" tar -C dist -cJf "dist/$n.tar.xz" "$n"
ls -l "dist/$n.tar.xz"
