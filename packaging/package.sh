#!/bin/sh
# Builds the release tarball: dist/pakt-<version>-x86_64-linux.tar.gz
set -e
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
name="pakt-$version-x86_64-linux"
cargo build --release
rm -rf "dist/$name"
mkdir -p "dist/$name"
cp target/release/pakt "dist/$name/"
strip "dist/$name/pakt" 2>/dev/null || true
cp assets/logo/logo.svg "dist/$name/pakt.svg"
cp assets/pakt.desktop packaging/install.sh README.md "dist/$name/"
tar -C dist -czf "dist/$name.tar.gz" "$name"
echo "dist/$name.tar.gz"
