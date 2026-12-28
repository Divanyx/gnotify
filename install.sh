#!/bin/sh
# Builds Gnotify and installs it for the current user. No root needed.
set -eu
cd "$(dirname "$0")"
command -v cargo >/dev/null 2>&1 || PATH="$HOME/.cargo/bin:$PATH"
for tool in curl gpgv bsdtar; do
  command -v "$tool" >/dev/null 2>&1 || { echo "Missing: $tool" >&2; exit 1; }
done
cargo build --release --locked
data="${XDG_DATA_HOME:-$HOME/.local/share}"
bin="$HOME/.local/bin"
lib="$HOME/.local/lib/gnotify"
id=io.github.divanyx.Gnotify
install -Dm755 target/release/gnotify "$bin/gnotify"
install -Dm755 target/release/gnotify-ui "$bin/gnotify-ui"
for so in libayatana-appindicator3.so.1 libayatana-indicator3.so.7 libayatana-ido3-0.4.so.0; do
  install -Dm755 target/release/libgnotify_tray.so "$lib/$so"
done
install -Dm644 "data/$id.svg" "$data/icons/hicolor/scalable/apps/$id.svg"
sed "s|^Exec=gnotify|Exec=$bin/gnotify|" "data/$id.desktop" > "target/$id.desktop"
install -Dm644 "target/$id.desktop" "$data/applications/$id.desktop"
update-desktop-database "$data/applications" 2>/dev/null || true
gtk4-update-icon-cache -qtf "$data/icons/hicolor" 2>/dev/null || true
echo "Installed. Start Gnotify from the app grid; the first start fetches Spotify."
