//! Where everything lives. Shared by both programs.
#![allow(dead_code)]

use gio::glib;
use std::path::{Path, PathBuf};

pub const ID: &str = "io.github.divanyx.Gnotify";
pub const THEME: &str = "Gnotify";

pub fn data() -> PathBuf {
    glib::user_data_dir().join("gnotify")
}
pub fn config() -> PathBuf {
    glib::user_config_dir().join("gnotify")
}
/// Spicetify's own folder: config-xpui.ini, Themes, Extensions, CustomApps.
pub fn spicetify() -> PathBuf {
    config().join("spicetify")
}
pub fn theme() -> PathBuf {
    spicetify().join("Themes").join(THEME)
}
/// Spotify's own settings, shared with any other installation of it.
pub fn prefs() -> PathBuf {
    glib::user_config_dir().join("spotify/prefs")
}
pub fn versions() -> PathBuf {
    data().join("versions")
}
/// The installed version. Only written once it is complete and patched.
pub fn current() -> Option<String> {
    let v = std::fs::read_to_string(data().join("current")).ok()?.trim().to_string();
    versions().join(&v).join("spotify").is_file().then_some(v)
}
pub fn xpui(version: &str) -> PathBuf {
    versions().join(version).join("Apps/xpui")
}
/// A program next to this one.
pub fn beside(name: &str) -> PathBuf {
    std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(name))).unwrap_or_else(|| name.into())
}

/// Replaces a file in one step, so nobody reads half of it.
pub fn write(path: &Path, text: impl AsRef<[u8]>) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("tmp~");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// Whether the desktop's language is German.
pub fn german() -> bool {
    glib::language_names().first().is_some_and(|l| l.starts_with("de"))
}
pub fn tr(en: &'static str, de: &'static str) -> &'static str {
    if german() { de } else { en }
}
