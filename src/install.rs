//! Fetches Spotify from Spotify's own repository and patches it with Spicetify.
//!
//! Trust: the key in data/spotify.gpg signs the release file, which holds the
//! checksum of the package list, which holds the one of the package. Spicetify
//! and its Marketplace are pinned by checksum.

use crate::paths::{self, THEME};
use gio::glib;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

type Result<T> = std::result::Result<T, String>;

const REPO: &str = "https://repository.spotify.com";
const LIST: &str = "non-free/binary-amd64/Packages";
const KEY: &[u8] = include_bytes!("../data/spotify.gpg");

pub const SPICETIFY: &str = "2.46.7";
const SPICETIFY_SHA: &str = "be73b8c82c445f0d5425ef6044d5d46330fb7a3413d81031225c71bba55bb3e2";
pub const MARKETPLACE: &str = "1.0.12";
const MARKETPLACE_SHA: &str = "43c8ccff189636cf2a8e8b5ca77e87487d22599ff8dc53b692170f92cbbb4e16";
/// The newest Spotify this Spicetify knows; a later one waits for an update.
const NEWEST: [u32; 3] = [1, 3, 8];

#[derive(Debug, PartialEq)]
pub struct Package {
    pub version: String,
    file: String,
    size: u64,
    sha: String,
}

/// Progress for whoever started the installation, one line per step.
fn say(part: f64, text: &str) {
    println!("{part:.3} {text}");
    let _ = std::io::stdout().flush();
}

fn run(c: &mut Command) -> Result<String> {
    let name = c.get_program().to_string_lossy().to_string();
    let out = c.stdin(Stdio::null()).output().map_err(|e| format!("{name}: {e}"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    Err(format!("{name}: {}", err.trim().lines().last().unwrap_or("failed")))
}

fn curl(url: &str, to: &Path) -> Command {
    let mut c = Command::new("curl");
    c.args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--retry", "3", "--connect-timeout", "20",
        // A transfer that stands still for this long counts as failed.
        "--speed-limit", "1", "--speed-time", "20", "-o"]).arg(to).arg(url);
    c
}

fn sha256(path: &Path) -> Result<String> {
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    let mut sum = glib::Checksum::new(glib::ChecksumType::Sha256).ok_or("no SHA-256")?;
    let mut buf = vec![0; 1 << 20];
    loop {
        match f.read(&mut buf).map_err(|e| e.to_string())? {
            0 => return sum.string().map(|s| s.to_string()).ok_or("no checksum".into()),
            n => sum.update(&buf[..n]),
        }
    }
}

fn check(path: &Path, want: &str) -> Result<()> {
    if sha256(path)? == want { Ok(()) } else { Err(format!("wrong checksum: {}", path.file_name().unwrap_or_default().to_string_lossy())) }
}

/// The checksum of `name` in the SHA256 section of a release file.
fn listed<'a>(release: &'a str, name: &str) -> Option<&'a str> {
    release.lines().skip_while(|l| *l != "SHA256:").skip(1).take_while(|l| l.starts_with(' ')).find_map(|l| {
        let mut f = l.split_whitespace();
        let sha = f.next()?;
        (f.nth(1)? == name && f.next().is_none()).then_some(sha)
    })
}

fn package(list: &str) -> Option<Package> {
    let block = list.split("\n\n").find(|b| b.lines().any(|l| l == "Package: spotify-client"))?;
    let field = |k: &str| block.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(": ")).map(str::to_string);
    let p = Package { version: field("Version")?, file: field("Filename")?, size: field("Size")?.parse().ok()?, sha: field("SHA256")? };
    let version = p.version.split_once(':').map_or(p.version.as_str(), |(_, v)| v).to_string();
    // The version names a folder.
    let plain = |s: &str, more: &str| !s.contains("..") && s.chars().all(|c| c.is_ascii_alphanumeric() || more.contains(c));
    (!version.is_empty() && plain(&version, ".-_") && plain(&p.file, "./-_")).then_some(Package { version, ..p })
}

fn supported(version: &str) -> bool {
    let mut v = version.split('.').map(|n| n.parse().unwrap_or(0));
    [v.next(), v.next(), v.next()].map(|n| n.unwrap_or(0)) <= NEWEST
}

fn latest(tmp: &Path) -> Result<Package> {
    let (signed, key, release, list) = (tmp.join("InRelease"), tmp.join("key.gpg"), tmp.join("Release"), tmp.join("Packages"));
    std::fs::write(&key, KEY).map_err(|e| e.to_string())?;
    run(&mut curl(&format!("{REPO}/dists/stable/InRelease"), &signed))?;
    // --output holds exactly the text that was signed, nothing around it.
    run(Command::new("gpgv").arg("--keyring").arg(&key).arg("--output").arg(&release).arg(&signed))?;
    let release = std::fs::read_to_string(&release).map_err(|e| e.to_string())?;
    let sha = listed(&release, LIST).ok_or("package list missing in release file")?;
    // By checksum: never a list that is newer or older than the release file.
    run(&mut curl(&format!("{REPO}/dists/stable/{LIST}"), &list))?;
    check(&list, sha)?;
    package(&std::fs::read_to_string(&list).map_err(|e| e.to_string())?).ok_or("no Spotify package found".into())
}

fn download(p: &Package, to: &Path) -> Result<()> {
    let mut child = curl(&format!("{REPO}/{}", p.file), to).spawn().map_err(|e| format!("curl: {e}"))?;
    let text = paths::tr("Downloading Spotify", "Spotify wird geladen");
    loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            return if s.success() { check(to, &p.sha) } else { Err(paths::tr("The download failed", "Das Laden ist fehlgeschlagen").into()) };
        }
        let have = std::fs::metadata(to).map_or(0, |m| m.len());
        say(0.05 + 0.75 * have as f64 / p.size.max(1) as f64, text);
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}

fn unpack(deb: &Path, tmp: &Path, to: &Path) -> Result<()> {
    let out = tmp.join("root");
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let mut outer = Command::new("bsdtar").arg("-xOf").arg(deb).arg("data.tar*").stdout(Stdio::piped()).spawn().map_err(|e| format!("bsdtar: {e}"))?;
    let data = outer.stdout.take().ok_or("bsdtar: no output")?;
    let inner = Command::new("bsdtar").args(["-xf", "-", "-C"]).arg(&out).stdin(data).status().map_err(|e| format!("bsdtar: {e}"))?;
    if !outer.wait().is_ok_and(|s| s.success()) || !inner.success() {
        return Err("bsdtar: could not unpack Spotify".into());
    }
    std::fs::rename(out.join("usr/share/spotify"), to).map_err(|e| e.to_string())
}

pub fn spicetify_dir() -> std::path::PathBuf {
    paths::data().join(format!("spicetify-{SPICETIFY}"))
}

fn fetch_spicetify(tmp: &Path) -> Result<()> {
    let dir = spicetify_dir();
    if dir.join("spicetify").is_file() {
        return Ok(());
    }
    let (file, out) = (tmp.join("spicetify.tar.gz"), tmp.join("spicetify"));
    run(&mut curl(&format!("https://github.com/spicetify/cli/releases/download/v{SPICETIFY}/spicetify-{SPICETIFY}-linux-amd64.tar.gz"), &file))?;
    check(&file, SPICETIFY_SHA)?;
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    run(Command::new("bsdtar").arg("-xf").arg(&file).arg("-C").arg(&out))?;
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::rename(&out, &dir).map_err(|e| e.to_string())
}

fn marketplace_dir() -> std::path::PathBuf {
    paths::spicetify().join("CustomApps/marketplace")
}

/// The note of which version Gnotify put there. A Marketplace without one is
/// the user's own and stays as it is.
fn marketplace_due(dir: &Path) -> bool {
    !dir.exists() || std::fs::read_to_string(dir.join(".gnotify")).is_ok_and(|v| v.trim() != MARKETPLACE)
}

fn fetch_marketplace(tmp: &Path) -> Result<()> {
    let (file, out) = (tmp.join("marketplace.zip"), tmp.join("marketplace"));
    run(&mut curl(&format!("https://github.com/spicetify/marketplace/releases/download/v{MARKETPLACE}/marketplace.zip"), &file))?;
    check(&file, MARKETPLACE_SHA)?;
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    run(Command::new("bsdtar").arg("-xf").arg(&file).arg("-C").arg(&out))?;
    std::fs::write(out.join("marketplace-dist/.gnotify"), MARKETPLACE).map_err(|e| e.to_string())
}

/// Puts the fetched Marketplace in place. Says whether it is new, and so has to
/// be switched on: whoever switched it off later does not get it back.
fn place_marketplace(tmp: &Path) -> Result<bool> {
    let dir = marketplace_dir();
    let new = !dir.exists();
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(paths::spicetify().join("CustomApps")).map_err(|e| e.to_string())?;
    // Not a rename: settings and data may be on different disks.
    run(Command::new("cp").arg("-r").arg(tmp.join("marketplace/marketplace-dist")).arg(&dir))?;
    Ok(new)
}

/// Spotify works without the Marketplace, so a failure here only gets a note;
/// the next update tries again.
fn marketplace(tmp: &Path) -> bool {
    if !marketplace_due(&marketplace_dir()) {
        return false;
    }
    fetch_marketplace(tmp).and_then(|_| place_marketplace(tmp)).unwrap_or_else(|e| {
        eprintln!("Marketplace: {e}");
        false
    })
}

/// Spicetify with its own settings and, per Spotify version, its own backup.
pub fn spicetify(version: &str) -> Command {
    let mut c = Command::new(spicetify_dir().join("spicetify"));
    c.env("SPICETIFY_CONFIG", paths::spicetify()).env("XDG_STATE_HOME", paths::versions().join(format!("{version}.state")));
    c
}

fn patch(version: &str, marketplace: bool) -> Result<()> {
    let prefs = paths::prefs();
    if !prefs.exists() {
        // Spotify fills a tenth of the disk with its cache unless told otherwise.
        paths::write(&prefs, "storage.size=1024\n").map_err(|e| e.to_string())?;
    }
    paths::write(&paths::theme().join("user.css"), include_str!("theme/user.css")).map_err(|e| e.to_string())?;
    paths::write(&paths::spicetify().join("Extensions/gnotify.js"), include_str!("theme/gnotify.js")).map_err(|e| e.to_string())?;
    let first = !paths::spicetify().join("config-xpui.ini").exists();
    if !paths::theme().join("color.ini").exists() {
        paths::write(&paths::theme().join("color.ini"), "[Base]\ntext = ffffff\n").map_err(|e| e.to_string())?;
    }
    if first {
        // The first call only writes the default settings.
        let _ = run(spicetify(version).arg("config"));
        run(spicetify(version).args(["config", "current_theme", THEME, "color_scheme", "Base", "inject_css", "1", "replace_colors", "1",
            "overwrite_assets", "0", "check_spicetify_update", "0", "extensions", "gnotify.js"]))?;
    }
    if marketplace {
        run(spicetify(version).args(["config", "custom_apps", "marketplace"]))?;
    }
    let dir = paths::versions().join(version);
    run(spicetify(version).args(["config", "spotify_path"]).arg(&dir).arg("prefs_path").arg(&prefs))?;
    run(spicetify(version).args(["-n", "backup", "apply"]))?;
    // Spicetify can fail without saying so in its exit code.
    let index = std::fs::read_to_string(paths::xpui(version).join("index.html")).unwrap_or_default();
    if !index.contains("spicetifyWrapper.js") {
        return Err("Spicetify could not patch this version of Spotify".into());
    }
    let ini = paths::spicetify().join("config-xpui.ini");
    let text = std::fs::read_to_string(&ini).map_err(|e| e.to_string())?;
    paths::write(&ini, with_backup_version(&text, version)).map_err(|e| e.to_string())
}

/// Spicetify notes the version that Spotify wrote down when it last ran: none
/// yet, or the one before the update. It would then refuse every later "apply".
fn with_backup_version(ini: &str, version: &str) -> String {
    let mut section = "";
    let mut out = String::new();
    for l in ini.lines() {
        if l.starts_with('[') {
            section = l.trim();
        }
        let ours = section == "[Backup]" && l.split('=').next().is_some_and(|k| k.trim() == "version");
        out += &if ours { format!("version = {version}\n") } else { format!("{l}\n") };
    }
    out
}

/// Installs the current Spotify, or does nothing if it is there already.
/// `auto` leaves a version alone that Spicetify does not know yet.
pub fn install(auto: bool) -> Result<bool> {
    std::fs::create_dir_all(paths::data()).map_err(|e| e.to_string())?;
    // One at a time: closing Spotify may start one while another is running.
    let lock = File::create(paths::data().join("installing")).map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;
    let tmp = paths::data().join("tmp");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let done = install_in(&tmp, auto);
    let _ = std::fs::remove_dir_all(&tmp);
    done
}

fn install_in(tmp: &Path, auto: bool) -> Result<bool> {
    say(0.01, paths::tr("Looking for the current version", "Aktuelle Version wird gesucht"));
    let p = latest(tmp)?;
    let old = paths::current();
    if old.as_ref() == Some(&p.version) && spicetify_dir().is_dir() || auto && !supported(&p.version) {
        // Installations from before the Marketplace came along get it here.
        return match old.filter(|_| spicetify_dir().is_dir() && marketplace_due(&marketplace_dir())) {
            Some(v) => add_marketplace(tmp, &v, auto),
            None => Ok(false),
        };
    }
    say(0.03, paths::tr("Downloading Spicetify", "Spicetify wird geladen"));
    fetch_spicetify(tmp)?;
    let marketplace = marketplace(tmp);
    let deb = tmp.join("spotify.deb");
    download(&p, &deb)?;
    say(0.82, paths::tr("Unpacking", "Wird entpackt"));
    let dir = paths::versions().join(&p.version);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(paths::versions().join(format!("{}.state", p.version)));
    std::fs::create_dir_all(paths::versions()).map_err(|e| e.to_string())?;
    unpack(&deb, tmp, &dir)?;
    say(0.9, paths::tr("Applying Spicetify", "Spicetify wird angewendet"));
    if let Err(e) = patch(&p.version, marketplace) {
        // Back to the version that works.
        let _ = std::fs::remove_dir_all(&dir);
        if let Some(old) = old {
            let _ = run(spicetify(&old).args(["config", "spotify_path"]).arg(paths::versions().join(&old)));
        }
        return Err(e);
    }
    paths::write(&paths::data().join("current"), &p.version).map_err(|e| e.to_string())?;
    say(1.0, paths::tr("Ready", "Fertig"));
    Ok(true)
}

/// Held by a running Spotify, and alone by whoever changes its files.
pub fn in_use() -> Option<File> {
    std::fs::create_dir_all(paths::data()).ok()?;
    File::create(paths::data().join("in-use")).ok()
}

fn add_marketplace(tmp: &Path, version: &str, auto: bool) -> Result<bool> {
    say(0.5, paths::tr("Adding the Marketplace", "Marketplace wird hinzugefügt"));
    fetch_marketplace(tmp)?;
    let lock = in_use();
    if auto && !lock.as_ref().is_some_and(|l| l.try_lock().is_ok()) {
        return Ok(false); // Spotify was opened again; next time.
    }
    let new = place_marketplace(tmp)?;
    if new {
        run(spicetify(version).args(["config", "custom_apps", "marketplace"]))?;
    }
    if let Err(e) = run(spicetify(version).args(["-n", "apply"])) {
        if new {
            // As before, so that the next update tries again.
            let _ = run(spicetify(version).args(["config", "custom_apps", "marketplace-"]));
            let _ = std::fs::remove_dir_all(marketplace_dir());
        }
        return Err(format!("Marketplace: {e}"));
    }
    say(1.0, paths::tr("Ready", "Fertig"));
    Ok(true)
}

/// Removes versions other than the current one. Only while Spotify is closed.
pub fn tidy() {
    let Some(now) = paths::current() else { return };
    for e in std::fs::read_dir(paths::versions()).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().trim_end_matches(".state") != now {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "Package: spotify-client\nArchitecture: amd64\nVersion: 1:1.3.4.258.gc60b\nFilename: pool/s/spotify-client_1.3.4_amd64.deb\nSize: 12\nSHA256: ab\n\nPackage: spotify-client-qt\nVersion: 1:0.9\n";

    #[test]
    fn package_list() {
        let p = package(LIST).unwrap();
        assert_eq!((p.version.as_str(), p.size, p.sha.as_str()), ("1.3.4.258.gc60b", 12, "ab"));
        assert_eq!(package(&LIST.replace("1:1.3.4.258.gc60b", "1:../../x")), None);
        assert_eq!(package(&LIST.replace("pool/s", "pool/../s")), None);
        assert_eq!(package("Package: spotify-client-qt\nVersion: 1\n"), None);
    }

    #[test]
    fn release_file() {
        let r = "MD5Sum:\n aa 1 x/Packages\nSHA256:\n bb 1 x/Packages.gz\n cc 1 x/Packages\nSHA512:\n dd 1 x/Packages\n";
        assert_eq!(listed(r, "x/Packages"), Some("cc"));
        assert_eq!(listed(r, "y/Packages"), None);
    }

    #[test]
    fn backup_version() {
        let ini = "[Setting]\nversion = 1\n[Backup]\nversion = \nwith    = 2\n";
        assert_eq!(with_backup_version(ini, "1.3"), "[Setting]\nversion = 1\n[Backup]\nversion = 1.3\nwith    = 2\n");
    }

    #[test]
    fn marketplace_stays_or_goes() {
        let d = std::env::temp_dir().join(format!("gnotify-marketplace-{}", std::process::id()));
        assert!(marketplace_due(&d));
        std::fs::create_dir_all(&d).unwrap();
        assert!(!marketplace_due(&d)); // the user's own
        std::fs::write(d.join(".gnotify"), "0.1").unwrap();
        assert!(marketplace_due(&d));
        std::fs::write(d.join(".gnotify"), MARKETPLACE).unwrap();
        assert!(!marketplace_due(&d));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn versions() {
        assert!(supported("1.3.4.258.gc60b"));
        assert!(supported("1.3.8.1"));
        assert!(!supported("1.3.9.1"));
        assert!(!supported("1.10.0"));
    }

    #[test]
    fn checksum() {
        let f = std::env::temp_dir().join("gnotify-checksum-test");
        std::fs::write(&f, "abc").unwrap();
        assert!(check(&f, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad").is_ok());
        assert!(check(&f, "00").is_err());
        let _ = std::fs::remove_file(f);
    }
}
