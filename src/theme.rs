//! Farben, Schriften und kleine Zeichenhelfer im Apple-Dark-Look.

use egui::{
    Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Galley, Painter, Pos2, Stroke,
};
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub sidebar: Color32,
    pub panel: Color32,
    pub grid: Color32,
    pub selected: Color32,
    pub weekend: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub red: Color32,
    pub blue: Color32,
}

impl Palette {
    pub fn dark() -> Self {
        Palette {
            dark: true,
            bg: Color32::from_rgb(30, 30, 30),
            sidebar: Color32::from_rgb(40, 40, 42),
            panel: Color32::from_rgb(44, 44, 46),
            grid: Color32::from_rgb(62, 62, 64),
            selected: Color32::from_rgb(44, 44, 47),
            weekend: Color32::from_rgb(23, 23, 24),
            text: Color32::from_rgb(245, 245, 247),
            dim: Color32::from_rgb(130, 130, 135),
            red: Color32::from_rgb(255, 69, 58),
            blue: Color32::from_rgb(10, 132, 255),
        }
    }
    pub fn light() -> Self {
        Palette {
            dark: false,
            bg: Color32::from_rgb(255, 255, 255),
            sidebar: Color32::from_rgb(242, 242, 244),
            panel: Color32::from_rgb(255, 255, 255),
            grid: Color32::from_rgb(226, 226, 230),
            selected: Color32::from_rgb(230, 230, 236),
            weekend: Color32::from_rgb(246, 246, 248),
            text: Color32::from_rgb(28, 28, 30),
            dim: Color32::from_rgb(142, 142, 147),
            red: Color32::from_rgb(255, 59, 48),
            blue: Color32::from_rgb(0, 122, 255),
        }
    }
    /// Füllung für Ganztagstermine ("Pille")
    pub fn pill_fill(&self, c: Color32) -> Color32 {
        mix(self.bg, c, if self.dark { 0.35 } else { 0.18 })
    }
    pub fn pill_text(&self, c: Color32) -> Color32 {
        if self.dark {
            mix(c, Color32::WHITE, 0.4)
        } else {
            mix(c, Color32::BLACK, 0.35)
        }
    }
}

pub const MONTHS: [&str; 12] = [
    "Jänner",
    "Februar",
    "März",
    "April",
    "Mai",
    "Juni",
    "Juli",
    "August",
    "September",
    "Oktober",
    "November",
    "Dezember",
];
pub const MONTHS_SHORT: [&str; 12] = [
    "Jän.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sep.", "Okt.", "Nov.", "Dez.",
];
pub const WD_SHORT: [&str; 7] = ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"];
pub const WD_LONG: [&str; 7] = [
    "Montag",
    "Dienstag",
    "Mittwoch",
    "Donnerstag",
    "Freitag",
    "Samstag",
    "Sonntag",
];

static HAS_BOLD: OnceLock<bool> = OnceLock::new();

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn bold(size: f32) -> FontId {
    if *HAS_BOLD.get().unwrap_or(&false) {
        FontId::new(size, FontFamily::Name("bold".into()))
    } else {
        FontId::new(size, FontFamily::Proportional)
    }
}

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

fn read_first(paths: &[&str]) -> Option<Vec<u8>> {
    paths.iter().find_map(|p| std::fs::read(p).ok())
}

pub fn setup(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    // Segoe UI ist die Systemschrift unter Windows und kommt Apples SF am nächsten.
    if let Some(bytes) = read_first(&[
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
    ]) {
        fonts
            .font_data
            .insert("sys".into(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "sys".into());
    }
    if let Some(bytes) = read_first(&[
        "C:\\Windows\\Fonts\\segoeuib.ttf",
        "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
    ]) {
        fonts
            .font_data
            .insert("sys-bold".into(), Arc::new(FontData::from_owned(bytes)));
        fonts.families.insert(
            FontFamily::Name("bold".into()),
            vec!["sys-bold".into(), "sys".into()],
        );
        let _ = HAS_BOLD.set(true);
    }
    if let Some(bytes) = read_first(&["C:\\Windows\\Fonts\\seguisym.ttf"]) {
        fonts
            .font_data
            .insert("sym".into(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .push("sym".into());
    }
    ctx.set_fonts(fonts);
}

pub fn apply_visuals(ctx: &egui::Context, p: &Palette) {
    let mut v = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = p.bg;
    v.window_fill = p.panel;
    v.window_stroke = Stroke::new(1.0, p.grid);
    v.override_text_color = Some(p.text);
    v.selection.bg_fill = p.blue;
    let r = egui::CornerRadius::same(6);
    v.widgets.noninteractive.corner_radius = r;
    v.widgets.inactive.corner_radius = r;
    v.widgets.hovered.corner_radius = r;
    v.widgets.active.corner_radius = r;
    if p.dark {
        v.extreme_bg_color = Color32::from_rgb(28, 28, 30);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(72, 72, 74);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(90, 90, 92);
    } else {
        v.extreme_bg_color = Color32::WHITE;
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(232, 232, 236);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(220, 220, 225);
    }
    ctx.set_visuals(v);
}

/// Text auf eine Maximalbreite kürzen (mit …).
pub fn fit(painter: &Painter, text: &str, font: FontId, color: Color32, max_w: f32) -> Arc<Galley> {
    let g = painter.layout_no_wrap(text.to_string(), font.clone(), color);
    if g.size().x <= max_w || text.chars().count() <= 1 {
        return g;
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let s: String = chars[..mid].iter().collect::<String>() + "…";
        if painter.layout_no_wrap(s, font.clone(), color).size().x <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let s: String = chars[..lo].iter().collect::<String>() + "…";
    painter.layout_no_wrap(s, font, color)
}

/// Linksbündig, vertikal zentriert in einer Zeile, gekürzt auf `max_w`.
pub fn text_left(
    painter: &Painter,
    pos: Pos2,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
) {
    let g = fit(painter, text, font, color, max_w);
    let p = Pos2::new(pos.x, pos.y - g.size().y / 2.0);
    painter.galley(p, g, color);
}

pub fn text_center(painter: &Painter, pos: Pos2, text: &str, font: FontId, color: Color32) {
    painter.text(pos, Align2::CENTER_CENTER, text, font, color);
}

pub fn text_right(painter: &Painter, pos: Pos2, text: &str, font: FontId, color: Color32) {
    painter.text(pos, Align2::RIGHT_CENTER, text, font, color);
}

/// Kleiner Stern (für Feiertage/Abos wie in Apples Kalender).
pub fn star(painter: &Painter, c: Pos2, r: f32, fill: Color32) {
    let pts: Vec<Pos2> = (0..10)
        .map(|i| {
            let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            let rad = if i % 2 == 0 { r } else { r * 0.45 };
            Pos2::new(c.x + rad * ang.cos(), c.y + rad * ang.sin())
        })
        .collect();
    painter.add(egui::Shape::convex_polygon(pts, fill, Stroke::NONE));
}
