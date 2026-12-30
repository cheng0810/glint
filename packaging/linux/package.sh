#!/bin/sh
# Builds dist/<version>/glint-<version>-linux-x64-beta.tar.gz with its checksum.
set -eu
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
name=glint-$version-linux-x64-beta
target=${CARGO_TARGET_DIR:-target}
# No folder of the computer that builds the package may end up in it.
# Cargo separates these by a control character, so that folders can have spaces.
next=$(printf '\037')
flags=$(printf %s "${RUSTFLAGS:-}" | tr -s ' ' "$next")
export CARGO_ENCODED_RUSTFLAGS="${flags:+$flags$next}--remap-path-prefix=$PWD=glint$next--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo"
cargo build --release --locked
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
folder=$work/$name
mkdir "$folder"
python3 third_party_notices.py --linux "$folder/THIRD-PARTY-NOTICES.txt"
install -m 755 "$target/release/glint" packaging/linux/install.sh "$folder"
install -m 644 packaging/linux/glint.desktop packaging/linux/READ-ME.txt "$folder"
install -m 644 assets/icons/app-512.png "$folder/glint.png"
install -m 644 LICENSE "$folder/LICENSE.txt"
mkdir -p "dist/$version"
tar -C "$work" --owner=0 --group=0 --numeric-owner -czf "dist/$version/$name.tar.gz" "$name"
cd "dist/$version"
sha256sum "$name.tar.gz" > "$name.tar.gz.sha256"
echo "dist/$version/$name.tar.gz"
