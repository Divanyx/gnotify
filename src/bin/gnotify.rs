//! Starts Spotify and stays beside it: hands links over, keeps the colours in
//! step with the desktop, installs updates once Spotify is closed. No GTK here,
//! so what stays in memory is small; windows and colours are gnotify-ui's job.

#[path = "../install.rs"]
mod install;
#[path = "../paths.rs"]
mod paths;

use gio::{glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::process::Command;
use std::rc::Rc;
use std::time::Duration;

/// Measured on 1.3.4 with the login page open, sampled for 36 s: 489 to 559 MiB
/// without these, 470 to 507 with the first, 434 to 466 with both.
/// - The address-bar popup of the Chromium inside Spotify gets a page and a
///   process of its own, though Spotify has no address bar.
/// - The network code runs in the main process instead of one more.
const LEAN: [&str; 2] = [
    "--disable-features=WebUIOmniboxPopup,WebUIOmniboxAimPopup",
    "--enable-features=NetworkServiceInProcess2",
];

#[derive(Default)]
struct State {
    child: RefCell<Option<gio::Subprocess>>,
    theming: Cell<bool>,
    watch: RefCell<Vec<gio::FileMonitor>>,
}

/// Spotify's libraries, plus stand-ins for the tray ones where they are missing.
fn library_path() -> Option<std::ffi::OsString> {
    let real = ["/usr/lib", "/usr/lib64", "/usr/lib/x86_64-linux-gnu"].iter()
        .any(|d| std::path::Path::new(d).join("libayatana-appindicator3.so.1").exists());
    if real {
        return std::env::var_os("LD_LIBRARY_PATH");
    }
    let mut dirs: Vec<_> = std::env::var_os("LD_LIBRARY_PATH").iter().flat_map(std::env::split_paths).collect();
    dirs.push(paths::beside("../lib/gnotify"));
    std::env::join_paths(dirs).ok()
}

/// Extra options from ~/.config/gnotify/flags.conf, one per line.
fn extra_flags() -> Vec<String> {
    let text = std::fs::read_to_string(paths::config().join("flags.conf")).unwrap_or_default();
    text.lines().map(str::trim).filter(|l| l.starts_with('-')).map(String::from).collect()
}

fn launcher(version: &str) -> (gio::SubprocessLauncher, Vec<std::ffi::OsString>) {
    let l = gio::SubprocessLauncher::new(gio::SubprocessFlags::empty());
    if let Some(p) = library_path() {
        l.setenv("LD_LIBRARY_PATH", p, true);
    }
    let mut args = vec![paths::versions().join(version).join("spotify").into_os_string()];
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        args.push("--ozone-platform=wayland".into());
    }
    args.extend(LEAN.iter().map(Into::into));
    args.extend(extra_flags().into_iter().map(Into::into));
    (l, args)
}

fn spawn(version: &str, link: Option<&str>) -> Result<gio::Subprocess, glib::Error> {
    let (l, mut args) = launcher(version);
    if let Some(u) = link {
        args.push(format!("--uri={u}").into());
    }
    let args: Vec<&std::ffi::OsStr> = args.iter().map(|a| a.as_os_str()).collect();
    l.spawn(&args)
}

/// open.spotify.com links work like spotify: ones; nothing else is passed on.
fn link(arg: &str) -> Option<String> {
    if arg.starts_with("spotify:") {
        return Some(arg.into());
    }
    let path = arg.strip_prefix("https://open.spotify.com/")?.split(['?', '#']).next()?;
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty() && !p.starts_with("intl-")).collect();
    (parts.len() >= 2).then(|| format!("spotify:{}", parts.join(":")))
}

/// Has gnotify-ui write the desktop's colours to where Spotify reads them.
fn write_theme(state: &Rc<State>) {
    if state.theming.replace(true) {
        return;
    }
    let state = state.clone();
    // Changing the appearance sends several signals; one run covers them.
    glib::timeout_add_local_once(Duration::from_millis(400), move || {
        state.theming.set(false);
        let _ = gio::Subprocess::newv(&[paths::beside("gnotify-ui").as_os_str(), "theme".as_ref()], gio::SubprocessFlags::empty());
    });
}

fn watch_theme(app: &gio::Application, state: &Rc<State>) {
    if let Some(bus) = app.dbus_connection() {
        let s = state.clone();
        // Lives as long as the process does.
        #[allow(deprecated)]
        bus.signal_subscribe(None, Some("org.freedesktop.portal.Settings"), Some("SettingChanged"),
            Some("/org/freedesktop/portal/desktop"), None, gio::DBusSignalFlags::NONE, move |_, _, _, _, _, v| {
                let space = v.try_child_value(0).and_then(|v| v.str().map(String::from)).unwrap_or_default();
                if space == "org.freedesktop.appearance" || space == "org.gnome.desktop.interface" {
                    write_theme(&s);
                }
            });
    }
    let css = gio::File::for_path(glib::user_config_dir().join("gtk-4.0/gtk.css"));
    if let Ok(m) = css.monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE) {
        let s = state.clone();
        m.connect_changed(move |_, _, _, _| write_theme(&s));
        state.watch.borrow_mut().push(m);
    }
}

/// Once a day, after Spotify was closed.
fn update_due() -> bool {
    let stamp = paths::data().join("checked");
    let fresh = std::fs::metadata(&stamp).and_then(|m| m.modified()).ok()
        .and_then(|t| t.elapsed().ok()).is_some_and(|d| d < Duration::from_secs(24 * 3600));
    if !fresh {
        let _ = paths::write(&stamp, "");
    }
    !fresh
}

fn start(app: &gio::Application, state: &Rc<State>, arg: Option<String>) {
    let link = arg.as_deref().and_then(link);
    let Some(version) = paths::current() else {
        eprintln!("gnotify: Spotify is not installed");
        return;
    };
    if state.child.borrow().is_some() {
        // A second Spotify hands over to the first and ends.
        let _ = spawn(&version, link.as_deref());
        return;
    }
    // Waits while an update changes the files in place, a few seconds at most.
    let in_use = install::in_use().inspect(|l| drop(l.lock_shared()));
    install::tidy();
    let _ = Command::new(paths::beside("gnotify-ui")).arg("theme").status();
    let child = match spawn(&version, link.as_deref()) {
        Ok(c) => c,
        Err(e) => return eprintln!("gnotify: {e}"),
    };
    *state.child.borrow_mut() = Some(child.clone());
    let (hold, state) = (app.hold(), state.clone());
    child.wait_async(gio::Cancellable::NONE, move |_| {
        state.child.borrow_mut().take();
        drop(in_use);
        if update_due() {
            // A process of its own: opening Spotify again need not wait.
            let _ = Command::new(paths::beside("gnotify")).arg("--auto-update").stdout(std::process::Stdio::null()).spawn();
        }
        drop(hold);
    });
}

/// Spotify ignores SIGTERM, but listens to the media controls.
fn quit(app: &gio::Application, child: gio::Subprocess) {
    if let Some(bus) = app.dbus_connection() {
        bus.call(Some("org.mpris.MediaPlayer2.spotify"), "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2", "Quit",
            None, None, gio::DBusCallFlags::NO_AUTO_START, 3000, gio::Cancellable::NONE, |_| {});
    }
    // Does nothing if it has ended by then.
    glib::timeout_add_local_once(Duration::from_secs(6), move || child.force_exit());
}

/// Memory of a process and everything below it, shared parts counted once.
fn memory(root: &str) -> (u64, u32) {
    let mut total = (0, 0);
    let mut todo = vec![root.to_string()];
    let parents: Vec<(String, String)> = std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|e| {
        let stat = std::fs::read_to_string(e.path().join("stat")).ok()?;
        Some((stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.into(), e.file_name().into_string().ok()?))
    }).collect();
    while let Some(p) = todo.pop() {
        todo.extend(parents.iter().filter(|(q, _)| *q == p).map(|(_, c)| c.clone()));
        let kb = std::fs::read_to_string(format!("/proc/{p}/smaps_rollup")).ok()
            .and_then(|s| s.lines().find_map(|l| l.strip_prefix("Pss:")?.trim().split(' ').next()?.parse::<u64>().ok()));
        if let Some(kb) = kb {
            total = (total.0 + kb, total.1 + 1);
        }
    }
    (total.0 / 1024, total.1)
}

fn status(state: &State) -> String {
    let mut out = format!("spotify: {}\nspicetify: {}, marketplace {}\n", paths::current().as_deref().unwrap_or("not installed"), install::SPICETIFY, install::MARKETPLACE);
    match state.child.borrow().as_ref().and_then(|c| c.identifier()) {
        Some(pid) => {
            let (mib, n) = memory(&pid);
            out += &format!("running: yes\nmemory: {mib} MiB in {n} processes\ngnotify itself: {} MiB\n",
                memory(&std::process::id().to_string()).0.saturating_sub(mib));
        }
        None => out += "running: no\n",
    }
    out
}

const HELP: &str = "gnotify [LINK]            open Spotify, or a spotify: or open.spotify.com link
gnotify --status          versions and memory
gnotify --update          install the current Spotify now
gnotify --quit            close Spotify
gnotify spicetify …       run the built-in Spicetify, e.g. gnotify spicetify config extensions shuffle+.js";

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("-h" | "--help") => {
            println!("{HELP}");
            return glib::ExitCode::SUCCESS;
        }
        Some(a @ ("--update" | "--auto-update")) => {
            return match install::install(a == "--auto-update") {
                Ok(new) => {
                    if !new {
                        println!("1.000 {}", paths::tr("Already up to date", "Schon aktuell"));
                    }
                    glib::ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    glib::ExitCode::FAILURE
                }
            };
        }
        Some("spicetify") => {
            let Some(v) = paths::current() else {
                eprintln!("gnotify: Spotify is not installed");
                return glib::ExitCode::FAILURE;
            };
            // -n: Spicetify would start Spotify itself, without the options and
            // libraries from here.
            let ok = install::spicetify(&v).arg("-n").args(&args[1..]).status().is_ok_and(|s| s.success());
            // "apply" writes colours without the font and the light/dark hint.
            let _ = Command::new(paths::beside("gnotify-ui")).arg("theme").status();
            return if ok { glib::ExitCode::SUCCESS } else { glib::ExitCode::FAILURE };
        }
        Some(a) if a.starts_with('-') && !matches!(a, "--status" | "--quit") => {
            eprintln!("{HELP}");
            return glib::ExitCode::FAILURE;
        }
        _ => {}
    }
    let command = matches!(args.first().map(String::as_str), Some("--status" | "--quit"));
    if !command && paths::current().is_none() {
        // The first start: a window that shows the installation.
        let ok = Command::new(paths::beside("gnotify-ui")).arg("setup").status().is_ok_and(|s| s.success());
        if !ok || paths::current().is_none() {
            return glib::ExitCode::FAILURE;
        }
    }

    let app = gio::Application::new(Some(paths::ID), gio::ApplicationFlags::HANDLES_COMMAND_LINE);
    let state = Rc::new(State::default());
    app.connect_startup(glib::clone!(#[strong] state, move |app| watch_theme(app, &state)));
    app.connect_command_line(move |app, line| {
        let arg = line.arguments().get(1).map(|a| a.to_string_lossy().to_string());
        match arg.as_deref() {
            Some("--status") => line.print_literal(&status(&state)),
            Some("--quit") => {
                if let Some(c) = state.child.borrow().clone() {
                    quit(app, c);
                }
            }
            _ => start(app, &state, arg),
        }
        glib::ExitCode::SUCCESS
    });
    app.run()
}

#[cfg(test)]
mod tests {
    use super::link;

    #[test]
    fn links() {
        assert_eq!(link("spotify:track:1").as_deref(), Some("spotify:track:1"));
        assert_eq!(link("https://open.spotify.com/intl-de/track/1?si=x").as_deref(), Some("spotify:track:1"));
        assert_eq!(link("https://open.spotify.com/"), None);
        assert_eq!(link("https://open.spotify.com.evil.example/track/1"), None);
        assert_eq!(link("--remote-debugging-port=1"), None);
    }
}
