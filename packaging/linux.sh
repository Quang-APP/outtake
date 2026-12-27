#!/bin/sh
# Builds the Linux package: dist/outtake-VERSION-linux-x86_64.tar.gz
set -eu
cd "$(dirname "$0")/.."
cargo build --release
v=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
n="outtake-$v-linux-x86_64"
rm -rf "dist/$n"; mkdir -p "dist/$n/lib"
cp target/release/outtake packaging/install.sh packaging/outtake.desktop packaging/outtake.xml LICENSES.txt "dist/$n/"
cp assets/icon.svg "dist/$n/outtake.svg"
# Each library once, under the name that programs ask for.
for l in vendor/ffmpeg/linux/lib/lib*.so.[0-9]*; do s=$(objdump -p "$l" | awk '/SONAME/{print $2}'); [ -e "dist/$n/lib/$s" ] || cp -L "$l" "dist/$n/lib/$s"; done
strip --strip-unneeded "dist/$n"/lib/*
tar -C dist -czf "dist/$n.tar.gz" "$n"
ls -l "dist/$n.tar.gz"
