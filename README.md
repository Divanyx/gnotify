# Gnotify

Spotify on a diet, with [Spicetify](https://spicetify.app) built in and the colors of your
GNOME desktop. A small Rust program around Spotify's own Linux client. Not affiliated with
Spotify or Spicetify.

> **Early version.** Built and tested on CachyOS with GNOME 51 and Spotify 1.3.4, up to the
> login page. The look of the signed-in client has not been verified yet. Reports are welcome.

- **Set up by itself.** The first start fetches Spotify from Spotify's repository, checks its
  signature, and patches it. No root, and no Spotify files in this repository.
- **Plugins with a click.** The [Marketplace](https://github.com/spicetify/marketplace) for
  extensions, themes and snippets is there from the start.
- **Your colors.** Light/dark, accent, `gtk.css` and the UI font. Changes show up as soon as
  the Spotify window gets attention.
- **Less memory.** Two processes fewer. Measured on the login page after 36 s: 434 MiB
  instead of 554 MiB, and about a third less CPU time. Expect more in use, as with any Spotify.
- **Nothing in the way.** What stays running next to Spotify takes about 1 MiB and ends with it.
- **Updates** install after Spotify is closed, at most once a day. If patching fails, the
  working version stays. Versions Spicetify does not know yet are skipped.
- `spotify:` links open in it.

## Install

x86-64 only. Needs `curl gnupg libarchive gtk3 gtk4 libadwaita nss alsa-lib libdbusmenu-glib`
and a Rust toolchain.

    ./install.sh                # for the current user, no root
    ./uninstall.sh [--purge]    # --purge also removes the Spicetify settings

## Use

    gnotify [LINK]       open Spotify, or a spotify: or open.spotify.com link
    gnotify --status     versions and memory
    gnotify --update     install the current Spotify now
    gnotify --quit       close Spotify

All of Spicetify is there, with its files in `~/.config/gnotify/spicetify`:

    gnotify --quit
    gnotify spicetify config extensions shuffle+.js
    gnotify spicetify apply

A trailing minus switches something off again, for good:
`gnotify spicetify config custom_apps marketplace-`, then `apply`. Extensions are other people's
code and run inside your signed-in Spotify.

Pick another theme with `gnotify spicetify config current_theme NAME` and Gnotify leaves its
colors alone. More options for Spotify itself go into `~/.config/gnotify/flags.conf`, one per line.

## Good to know

- Changing the client is not something Spotify supports, and its terms may forbid it. Your call.
- No ad blocker is included.
- Spotify's sign-in and settings are the usual ones in `~/.config/spotify`. If there are none
  yet, the cache is limited to 1 GB.
- Spotify's signing key is built in and expires on 14-02-2027. Once Spotify signs with a new
  one, updates need a new version of Gnotify.
- Spotify still contains a full Chromium. Below that, only a different client would help.

## Development

`cargo test`. `src/bin/gnotify.rs` runs next to Spotify, `src/bin/gnotify-ui.rs` has the parts
that need GTK and ends right away, `src/install.rs` fetches and patches, `src/palette.rs` maps
the colors, `src/theme/` is what runs inside Spotify, `src/tray.rs` replaces the tray libraries
where they are missing.
