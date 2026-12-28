//! The parts that need GTK. Runs for a moment and ends, so its memory does not
//! stay around: `theme` writes the desktop's colours, `setup` shows the first
//! installation.

#[path = "../palette.rs"]
mod palette;
#[path = "../paths.rs"]
mod paths;

use adw::prelude::*;
use gio::glib;
use paths::tr;
use std::cell::Cell;
use std::rc::Rc;

fn theme() -> Result<(), String> {
    adw::init().map_err(|e| e.to_string())?;
    let dark = adw::StyleManager::default().is_dark();
    let scheme = palette::scheme(&palette::read(), dark);
    let font = gtk::Settings::default().and_then(|s| s.gtk_font_name())
        .and_then(|n| gtk::pango::FontDescription::from_string(&n).family()).unwrap_or_else(|| "sans-serif".into());
    paths::write(&paths::theme().join("color.ini"), palette::color_ini(&scheme)).map_err(|e| e.to_string())?;
    // Someone who picked another Spicetify theme keeps it.
    let config = std::fs::read_to_string(paths::spicetify().join("config-xpui.ini")).unwrap_or_default();
    let ours = config.lines().filter_map(|l| l.split_once('=')).any(|(k, v)| k.trim() == "current_theme" && v.trim() == paths::THEME);
    match paths::current() {
        Some(v) if ours => paths::write(&paths::xpui(&v).join("colors.css"), palette::colors_css(&scheme, dark, &font)).map_err(|e| e.to_string()),
        _ => Ok(()),
    }
}

fn setup() -> glib::ExitCode {
    let done = Rc::new(Cell::new(false));
    let app = adw::Application::builder().application_id(format!("{}.Setup", paths::ID)).build();
    let ok = done.clone();
    app.connect_activate(move |app| {
        if let Some(w) = app.active_window() {
            return w.present();
        }
        window(app, ok.clone());
    });
    app.run_with_args::<&str>(&[]);
    if done.get() { glib::ExitCode::SUCCESS } else { glib::ExitCode::FAILURE }
}

fn window(app: &adw::Application, done: Rc<Cell<bool>>) {
    let page = adw::StatusPage::builder()
        .icon_name(paths::ID)
        .title(tr("Set Up Spotify", "Spotify einrichten"))
        .description(tr(
            "Gnotify downloads Spotify (180 MB) from Spotify's own servers and patches it with Spicetify. \
             Spotify's terms apply; changing the client is not something Spotify supports.",
            "Gnotify lädt Spotify (180 MB) direkt von Spotifys Servern und passt es mit Spicetify an. \
             Es gelten Spotifys Bedingungen; Änderungen am Client unterstützt Spotify nicht.",
        ))
        .build();
    let button = gtk::Button::builder().label(tr("Install", "Installieren")).halign(gtk::Align::Center).css_classes(["pill", "suggested-action"]).build();
    let bar = gtk::ProgressBar::builder().show_text(true).text("").width_request(320).halign(gtk::Align::Center).visible(false).build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.append(&button);
    content.append(&bar);
    page.set_child(Some(&content));
    let view = adw::ToolbarView::builder().content(&page).build();
    view.add_top_bar(&adw::HeaderBar::builder().show_title(false).build());
    let window = adw::ApplicationWindow::builder().application(app).title("Gnotify").icon_name(paths::ID)
        .content(&view).default_width(520).default_height(480).build();

    let child: Rc<std::cell::RefCell<Option<gio::Subprocess>>> = Rc::default();
    let running = child.clone();
    button.connect_clicked(glib::clone!(#[weak] window, #[weak] bar, #[weak] page, move |button| {
        let flags = gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_PIPE;
        let Ok(process) = gio::Subprocess::newv(&[paths::beside("gnotify").as_os_str(), "--update".as_ref()], flags) else { return };
        *running.borrow_mut() = Some(process.clone());
        button.set_visible(false);
        bar.set_visible(true);
        let (button, done, running) = (button.clone(), done.clone(), running.clone());
        glib::spawn_future_local(async move {
            if let Some(out) = process.stdout_pipe() {
                let lines = gio::DataInputStream::new(&out);
                while let Ok(Some(line)) = lines.read_line_utf8_future(glib::Priority::DEFAULT).await {
                    if let Some((part, text)) = line.split_once(' ') {
                        bar.set_fraction(part.parse().unwrap_or(0.0));
                        bar.set_text(Some(text));
                    }
                }
            }
            let ok = process.wait_check_future().await.is_ok();
            running.borrow_mut().take();
            if ok {
                done.set(true);
                return window.close();
            }
            let mut why = String::new();
            if let Some(e) = process.stderr_pipe() {
                let lines = gio::DataInputStream::new(&e);
                while let Ok(Some(l)) = lines.read_line_utf8_future(glib::Priority::DEFAULT).await {
                    why = l.into();
                }
            }
            page.set_title(tr("Installation Failed", "Installation fehlgeschlagen"));
            page.set_description(Some(&glib::markup_escape_text(&why)));
            bar.set_visible(false);
            button.set_label(tr("Try Again", "Erneut versuchen"));
            button.set_visible(true);
        });
    }));
    window.connect_close_request(move |_| {
        if let Some(p) = child.borrow_mut().take() {
            p.send_signal(15);
        }
        glib::Propagation::Proceed
    });
    window.present();
}

fn main() -> glib::ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("theme") => match theme() {
            Ok(()) => glib::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("gnotify-ui: {e}");
                glib::ExitCode::FAILURE
            }
        },
        Some("setup") => setup(),
        _ => glib::ExitCode::FAILURE,
    }
}
