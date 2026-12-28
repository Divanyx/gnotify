#!/bin/sh
# Removes Gnotify and the Spotify it installed. --purge also removes Gnotify's
# Spicetify settings. Spotify's own sign-in in ~/.config/spotify always stays.
set -eu
data="${XDG_DATA_HOME:-$HOME/.local/share}"
id=io.github.divanyx.Gnotify
"$HOME/.local/bin/gnotify" --quit 2>/dev/null || true
rm -f "$HOME/.local/bin/gnotify" "$HOME/.local/bin/gnotify-ui" "$data/applications/$id.desktop" \
  "$data/icons/hicolor/scalable/apps/$id.svg"
rm -rf "$HOME/.local/lib/gnotify" "$data/gnotify"
if [ "${1:-}" = --purge ]; then
  rm -rf "${XDG_CONFIG_HOME:-$HOME/.config}/gnotify"
fi
update-desktop-database "$data/applications" 2>/dev/null || true
