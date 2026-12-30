//! Suche im Apple-Stil: Lupe in der Toolbar, Ergebnisliste als schwebendes Panel.

use crate::theme::{self, Palette, bold, font};
use crate::{App, Occ, View};
use chrono::{Datelike, Duration, Local, NaiveDateTime, Timelike};
use egui::{Align2, Color32, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};
use std::collections::HashMap;

const MAX_PER_SERIES: usize = 3;
const MAX_TOTAL: usize = 60;
const PANEL_W: f32 = 360.0;

#[derive(Default)]
pub struct Search {
    pub open: bool,
    pub q: String,
    focus: bool,
    field: Option<Rect>,
    key: Option<(u64, String)>,
    results: Vec<Occ>,
    split: usize,
}

impl Search {
    pub fn start(&mut self) {
        self.open = true;
        self.focus = true;
    }
    fn close(&mut self) {
        self.open = false;
        self.q.clear();
        self.key = None;
        self.results.clear();
        self.field = None;
    }
}

/// Lupe bzw. Suchfeld; wird im right-to-left-Layout der Toolbar als erstes Element eingefügt.
pub fn toolbar_item(app: &mut App, ui: &mut Ui) {
    let p = app.pal;
    if !app.search.open {
        let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 26.0), Sense::click());
        if resp.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), p.selected);
        }
        let c = rect.center() + vec2(-1.5, -1.5);
        let col = if resp.hovered() { p.text } else { p.dim };
        ui.painter().circle_stroke(c, 5.5, Stroke::new(1.6, col));
        ui.painter().line_segment(
            [c + vec2(4.0, 4.0), c + vec2(9.0, 9.0)],
            Stroke::new(1.8, col),
        );
        if resp.on_hover_text("Suchen (Strg+F)").clicked() {
            app.search.start();
        }
        return;
    }
    let s = &mut app.search;
    let te = egui::TextEdit::singleline(&mut s.q)
        .hint_text("Suchen")
        .desired_width(210.0)
        .font(font(13.5))
        .background_color(p.selected)
        .margin(egui::Margin::symmetric(8, 4));
    let out = te.show(ui);
    ui.painter().rect_stroke(
        out.response.rect,
        CornerRadius::same(7),
        Stroke::new(
            1.0,
            if out.response.has_focus() {
                p.blue
            } else {
                p.grid
            },
        ),
        egui::StrokeKind::Inside,
    );
    if s.focus {
        out.response.request_focus();
        s.focus = false;
    }
    s.field = Some(out.response.rect);
}

fn matches(app: &App, o: &Occ, needle: &str) -> bool {
    let ev = app.event_of(o);
    o.title.to_lowercase().contains(needle)
        || ev.location.to_lowercase().contains(needle)
        || ev.description.to_lowercase().contains(needle)
}

fn refresh(app: &mut App) {
    let key = (app.version, app.search.q.trim().to_lowercase());
    if app.search.key.as_ref() == Some(&key) {
        return;
    }
    let needle = key.1.clone();
    let now = Local::now().naive_local();
    let from = now.date().and_hms_opt(0, 0, 0).unwrap() - Duration::days(365);
    let to = from + Duration::days(365 + 730);
    let all = if needle.is_empty() {
        vec![]
    } else {
        app.compute(from, to)
    };
    let dist = |o: &Occ| (o.start - now).num_seconds().abs();
    let mut hits: Vec<Occ> = all
        .into_iter()
        .filter(|o| matches(app, o, &needle))
        .collect();
    hits.sort_by_key(|o| dist(o));
    let mut per: HashMap<(usize, Option<usize>), usize> = HashMap::new();
    hits.retain(|o| {
        let n = per.entry((o.src, o.ov)).or_insert(0);
        *n += 1;
        *n <= MAX_PER_SERIES
    });
    hits.truncate(MAX_TOTAL);
    let (mut upcoming, mut past): (Vec<Occ>, Vec<Occ>) =
        hits.into_iter().partition(|o| o.end >= now);
    upcoming.sort_by_key(|o| o.start);
    past.sort_by_key(|o| std::cmp::Reverse(o.start));
    app.search.split = upcoming.len();
    upcoming.extend(past);
    app.search.results = upcoming;
    app.search.key = Some(key);
}

fn when(o: &Occ) -> String {
    let d = o.start.date();
    let wd = theme::WD_SHORT[d.weekday().num_days_from_monday() as usize];
    let date = format!(
        "{}, {}. {} {}",
        wd,
        d.day(),
        theme::MONTHS_SHORT[d.month0() as usize],
        d.year()
    );
    if o.all_day {
        date
    } else {
        let t = |x: NaiveDateTime| format!("{:02}:{:02}", x.hour(), x.minute());
        format!("{date}, {}", t(o.start))
    }
}

fn row(ui: &mut Ui, p: &Palette, o: &Occ, loc: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(
            rect.shrink2(vec2(-6.0, 0.0)),
            CornerRadius::same(8),
            p.selected,
        );
    }
    let pa = ui.painter();
    pa.circle_filled(pos2(rect.left() + 6.0, rect.top() + 17.0), 4.5, o.color);
    let x = rect.left() + 20.0;
    let w = rect.width() - 24.0;
    let g = theme::fit(pa, &o.title, bold(13.5), p.text, w);
    pa.galley(pos2(x, rect.top() + 6.0), g, p.text);
    let mut sub = when(o);
    if !loc.trim().is_empty() {
        sub.push_str(" · ");
        sub.push_str(loc.lines().next().unwrap_or(""));
    }
    let g = theme::fit(pa, &sub, font(12.0), p.dim, w);
    pa.galley(pos2(x, rect.top() + 25.0), g, p.dim);
    resp
}

fn heading(ui: &mut Ui, p: &Palette, t: &str) {
    ui.add_space(4.0);
    ui.label(egui::RichText::new(t).font(bold(11.5)).color(p.dim));
    ui.add_space(2.0);
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    // Strg+F öffnet die Suche
    if ctx.input(|i| i.modifiers.command && !i.modifiers.alt && i.key_pressed(egui::Key::F)) {
        app.search.start();
    }
    if !app.search.open {
        return;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.search.close();
        return;
    }
    let Some(field) = app.search.field else {
        return;
    };
    refresh(app);
    let p = app.pal;
    let has_q = !app.search.q.trim().is_empty();
    let mut panel_rect = Rect::NOTHING;
    let mut picked: Option<(Occ, Rect)> = None;
    if has_q {
        let frame = egui::Frame::new()
            .fill(p.panel)
            .corner_radius(CornerRadius::same(12))
            .stroke(Stroke::new(1.0, p.grid))
            .inner_margin(egui::Margin::symmetric(14, 8))
            .shadow(egui::Shadow {
                offset: [0, 8],
                blur: 24,
                spread: 0,
                color: Color32::from_black_alpha(if p.dark { 150 } else { 70 }),
            });
        let pos = pos2((field.right() - PANEL_W).max(8.0), field.bottom() + 6.0);
        let split = app.search.split;
        let results = std::mem::take(&mut app.search.results);
        let locs: Vec<String> = results
            .iter()
            .map(|o| app.event_of(o).location.clone())
            .collect();
        let r = egui::Area::new(egui::Id::unique("search_panel"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .pivot(Align2::LEFT_TOP)
            .show(ctx, |ui| {
                frame.show(ui, |ui| {
                    ui.set_width(PANEL_W - 28.0);
                    if results.is_empty() {
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("Keine Ergebnisse")
                                .font(font(13.0))
                                .color(p.dim),
                        );
                        ui.add_space(6.0);
                        return;
                    }
                    egui::ScrollArea::vertical()
                        .max_height(440.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for (i, o) in results.iter().enumerate() {
                                if i == 0 && split > 0 {
                                    heading(ui, &p, "Bevorstehend");
                                }
                                if i == split {
                                    heading(ui, &p, "Vergangen");
                                }
                                let resp = row(ui, &p, o, &locs[i]);
                                if resp.clicked() {
                                    picked = Some((o.clone(), resp.rect));
                                }
                            }
                        });
                });
            });
        panel_rect = r.response.rect;
        app.search.results = results;
    }
    if let Some((o, rect)) = picked {
        app.search.close();
        let d = o.start.date();
        if app.view == View::Year {
            app.view = View::Month;
        }
        app.goto(d);
        // Das Popover neben der Fenstermitte verankern, die Liste ist ja zu
        let anchor = Rect::from_center_size(
            pos2(
                ctx.content_rect().center().x - 100.0,
                rect.center().y.min(300.0),
            ),
            vec2(10.0, 10.0),
        );
        app.open_event(&o, anchor);
        return;
    }
    // Klick außerhalb von Feld und Liste schließt die Suche
    if ctx.input(|i| i.pointer.primary_pressed())
        && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
        && !field.expand(2.0).contains(pos)
        && !panel_rect.contains(pos)
    {
        app.search.close();
    }
}
