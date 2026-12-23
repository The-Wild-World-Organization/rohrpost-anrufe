#!/usr/bin/env bash
# Erzeugt lizenzen/rust.md, webrtc.md und rust-std.html neu. Nötig nach jeder Änderung an Cargo.lock oder rust-toolchain.toml.
# Braucht cargo-about 0.9 (cargo install --locked cargo-about --version 0.9.3 --features cli), python3, curl, tar.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo about generate -c lizenzen/about.toml -m native/Cargo.toml lizenzen/vorlage.md.hbs -o lizenzen/rust.md

# Standardbibliothek von Rust, wird fest eingebaut. Die Hinweise liegen der Toolchain bei.
cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" lizenzen/rust-std.html

ordner() {
    cargo metadata --format-version 1 --locked | python3 -I -c '
import json, os, sys
for p in json.load(sys.stdin)["packages"]:
    if p["name"] == sys.argv[1]: print(os.path.dirname(p["manifest_path"]))' "$1"
}

# Hinweise zum vorgebauten WebRTC: Sie liegen im Archiv von Signal. Fassung und Prüfsumme stehen in RingRTC selbst.
wurzel=$(git -C "$(ordner ringrtc)" rev-parse --show-toplevel)
fassung=$(sed -n 's/^webrtc.version=//p' "$wurzel/config/version.properties")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
for ziel in windows-x64 linux-x64; do
    summe=$(python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))[sys.argv[2]])' "$wurzel/config/webrtc_artifact_checksums.json" "$ziel")
    curl -fsSL -o "$tmp/$ziel.tar.bz2" "https://build-artifacts.signal.org/libraries/webrtc-$fassung-$ziel-release.tar.bz2"
    echo "$summe  $tmp/$ziel.tar.bz2" | sha256sum -c --quiet
    mkdir "$tmp/$ziel"
    tar xjf "$tmp/$ziel.tar.bz2" -C "$tmp/$ziel" release/LICENSE.md
done

# Opus steckt im WebRTC von Signal, fehlt aber in dessen LICENSE.md.
curl -fsSL -o "$tmp/opus" https://raw.githubusercontent.com/xiph/opus/v1.6.1/COPYING
echo "01e1167d54a096d123cf6dfbbeb19587278845c6481d2d66d545669846079551  $tmp/opus" | sha256sum -c --quiet

python3 -I lizenzen/ergaenzen.py "$(ordner mozjpeg-sys)" "$(ordner cubeb-sys)" \
    "$tmp/windows-x64/release/LICENSE.md" "$tmp/linux-x64/release/LICENSE.md" "$tmp/opus"
echo "fertig: rust.md, rust-std.html, webrtc.md (WebRTC $fassung)"
