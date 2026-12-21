#!/bin/bash
# Fabrique dist/Mosaik-<version>-x86_64.AppImage.
# Requis : cargo, cargo-zigbuild et ziglang (pip install cargo-zigbuild ziglang), curl, ar.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cache=target/appimage; mkdir -p "$cache" dist
get() { [ -s "$cache/$1" ] || { curl -fsSL -o "$cache/$1.part" "$2"; mv "$cache/$1.part" "$cache/$1"; }; }
get appimagetool https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage
get runtime https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
deb=https://deb.debian.org/debian/pool/main/libx
get xkb.deb "$deb/libxkbcommon/libxkbcommon0_1.0.3-2_amd64.deb"
get xkbx11.deb "$deb/libxkbcommon/libxkbcommon-x11-0_1.0.3-2_amd64.deb"
get xcbxkb.deb "$deb/libxcb/libxcb-xkb1_1.14-3_amd64.deb"
sha256sum -c packaging/SHA256SUMS

# glibc 2.31 : fonctionne dès Ubuntu 20.04 et Debian 11.
cargo zigbuild --locked --release --target x86_64-unknown-linux-gnu.2.31
app=$cache/AppDir; rm -rf "$app"; mkdir -p "$app/usr/bin" "$app/usr/lib/secours" "$app/usr/share/licenses"
install -m755 target/x86_64-unknown-linux-gnu/release/mosaik "$app/usr/bin/"
install -m755 packaging/AppRun "$app/AppRun"
cp packaging/mosaik.desktop assets/mosaik.png "$app/"
cp LICENSE "$app/usr/share/licenses/Mosaik-GPL-3.0.txt"
python3 packaging/licences.py > "$app/usr/share/licenses/bibliotheques-rust.txt"
cp assets/OFL.txt "$app/usr/share/licenses/Atkinson-OFL.txt"
for d in xkb xkbx11 xcbxkb; do
    x=$cache/$d; rm -rf "$x"; mkdir "$x"
    (cd "$x" && ar x "../$d.deb" && tar xf data.tar.*)
    cp -P "$x"/usr/lib/x86_64-linux-gnu/*.so.* "$app/usr/lib/secours/"
    for c in "$x"/usr/share/doc/*/copyright; do cp "$c" "$app/usr/share/licenses/$(basename "$(dirname "$c")")"; done
done
chmod +x "$cache/appimagetool"
ARCH=x86_64 "$cache/appimagetool" --appimage-extract-and-run --no-appstream --runtime-file "$cache/runtime" "$app" "dist/Mosaik-$version-x86_64.AppImage"
