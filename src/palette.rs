//! The desktop's colours as Spicetify's. They are read from libadwaita, so
//! light/dark, the accent colour and a user's gtk.css all count.

use gtk::prelude::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Color([f32; 3]);

const BLACK: Color = Color([0.0; 3]);
const WHITE: Color = Color([1.0; 3]);

impl Color {
    fn bytes(self) -> [u8; 3] {
        self.0.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
    }
    fn hex(self) -> String {
        self.bytes().map(|b| format!("{b:02x}")).concat()
    }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color(std::array::from_fn(|i| a.0[i] + (b.0[i] - a.0[i]) * t))
}

/// A possibly translucent colour as it looks on `under`.
fn on(c: gtk::gdk::RGBA, under: Color) -> Color {
    mix(under, Color([c.red(), c.green(), c.blue()]), c.alpha())
}

pub fn contrast(a: Color, b: Color) -> f32 {
    let lum = |c: Color| {
        let [r, g, b] = c.0.map(|x| if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// `c`, moved towards `to` until it reads on all of `surfaces`.
fn readable(c: Color, surfaces: &[Color], to: Color, min: f32) -> Color {
    (0..=20).map(|i| mix(c, to, i as f32 * 0.05)).find(|v| surfaces.iter().all(|s| contrast(*v, *s) >= min)).unwrap_or(to)
}

pub const VARS: [&str; 8] = ["window-bg-color", "view-bg-color", "view-fg-color", "sidebar-bg-color", "popover-bg-color",
    "accent-color", "error-color", "accent-blue"];

/// Spicetify's names for the colours, in the order it writes them.
pub fn scheme(v: &[gtk::gdk::RGBA; 8], dark: bool) -> Vec<(&'static str, Color)> {
    let window = on(v[0], if dark { BLACK } else { WHITE });
    let main = on(v[1], window);
    let text = on(v[2], main);
    let sidebar = on(v[3], window);
    let popover = on(v[4], window);
    // Spotify writes on filled buttons in the sidebar's colour, and uses the
    // same accent for text. One shade has to do for both.
    let accent = readable(on(v[5], main), &[main, sidebar], text, 4.5);
    let step = |t| mix(main, text, t);
    vec![
        ("text", text),
        ("subtext", mix(text, main, 0.3)),
        ("main", main),
        ("main-elevated", popover),
        ("highlight", step(0.06)),
        ("highlight-elevated", step(0.1)),
        ("sidebar", sidebar),
        ("player", sidebar),
        ("card", popover),
        ("shadow", BLACK),
        ("selected-row", text),
        ("button", accent),
        ("button-active", mix(accent, text, 0.12)),
        ("button-disabled", step(0.35)),
        ("tab-active", step(0.14)),
        ("notification", on(v[7], main)),
        ("notification-error", on(v[6], main)),
        ("misc", step(0.5)),
    ]
}

pub fn color_ini(s: &[(&str, Color)]) -> String {
    s.iter().fold("[Base]\n".into(), |o, (k, c)| o + &format!("{k} = {}\n", c.hex()))
}

pub fn colors_css(s: &[(&str, Color)], dark: bool, font: &str) -> String {
    let font: String = font.chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).collect();
    let mut o = format!(":root {{\n    color-scheme: {};\n    --gnotify-font: \"{font}\";\n", if dark { "dark" } else { "light" });
    for (k, c) in s {
        let [r, g, b] = c.bytes();
        o += &format!("    --spice-{k}: #{};\n    --spice-rgb-{k}: {r},{g},{b};\n", c.hex());
    }
    o + "}\n"
}

/// Reads the variables through labels that use them as their colour, the one
/// way that also honours gtk.css.
pub fn read() -> [gtk::gdk::RGBA; 8] {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&VARS.map(|n| format!(".g-{n}{{color:var(--{n});}}")).concat());
    if let Some(d) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&d, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
    let window = gtk::Window::new();
    let all = gtk::Box::default();
    window.set_child(Some(&all));
    VARS.map(|n| {
        let w = gtk::Label::builder().css_classes([format!("g-{n}")]).build();
        all.append(&w);
        w.color()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(s: [&str; 8]) -> [gtk::gdk::RGBA; 8] {
        s.map(|c| gtk::gdk::RGBA::parse(c).unwrap())
    }

    #[test]
    fn readable_in_both_styles() {
        for (v, dark) in [
            (vars(["#222226", "#1d1d20", "#fff", "#2e2e32", "#36363a", "#dc8add", "#ff938c", "#3584e4"]), true),
            (vars(["#fafafb", "#fff", "rgba(0,0,6,0.8)", "#ebebed", "#fff", "#905300", "#c30000", "#3584e4"]), false),
            (vars(["#fafafb", "#fff", "rgba(0,0,6,0.8)", "#ebebed", "#fff", "#ffe680", "#c30000", "#3584e4"]), false),
        ] {
            let s = scheme(&v, dark);
            let get = |k: &str| s.iter().find(|(n, _)| *n == k).unwrap().1;
            for bg in ["main", "sidebar", "player", "card", "main-elevated", "highlight"] {
                assert!(contrast(get("text"), get(bg)) >= 7.0, "text on {bg}");
                assert!(contrast(get("subtext"), get(bg)) >= 4.0, "subtext on {bg}: {}", contrast(get("subtext"), get(bg)));
            }
            for k in ["button", "button-active"] {
                assert!(contrast(get(k), get("main")) >= 4.5, "{k}");
                assert!(contrast(get("sidebar"), get(k)) >= 4.5, "label on {k}");
            }
        }
    }

    #[test]
    fn files() {
        let s = [("text", WHITE), ("main", BLACK)];
        assert_eq!(color_ini(&s), "[Base]\ntext = ffffff\nmain = 000000\n");
        let css = colors_css(&s, true, "Evil\"};x{");
        assert!(css.contains("--spice-rgb-text: 255,255,255;") && css.contains("\"Evilx\""));
        assert_eq!(css.matches('{').count(), 1);
    }
}
