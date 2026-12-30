//! Zeichnen der Seitenleiste, Werkzeugleiste und der vier Ansichten.

use crate::theme::{self, MONTHS, MONTHS_SHORT, WD_LONG, WD_SHORT, bold, font};
use crate::{App, Occ, View};
use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use egui::{
    Align, Color32, CornerRadius, Layout, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind,
    Ui, Vec2, pos2, vec2,
};

const HOUR_H: f32 = 48.0;

pub fn monday(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}

fn last_of_month(first: NaiveDate) -> NaiveDate {
    first.checked_add_months(chrono::Months::new(1)).unwrap() - Duration::days(1)
}

// ------------------------------------------------------------ Seitenleiste

fn cal_checkbox(
    ui: &mut Ui,
    color: Color32,
    checked: bool,
    label: &str,
    dim: Color32,
    text: Color32,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
    let p = ui.painter();
    let b = Rect::from_min_size(
        pos2(rect.left() + 4.0, rect.center().y - 7.0),
        Vec2::splat(14.0),
    );
    if checked {
        p.rect_filled(b, CornerRadius::same(4), color);
        let c = b.center();
        p.line_segment(
            [pos2(c.x - 3.5, c.y), pos2(c.x - 1.0, c.y + 3.0)],
            Stroke::new(1.8, Color32::WHITE),
        );
        p.line_segment(
            [pos2(c.x - 1.0, c.y + 3.0), pos2(c.x + 3.5, c.y - 3.0)],
            Stroke::new(1.8, Color32::WHITE),
        );
    } else {
        p.rect_stroke(
            b,
            CornerRadius::same(4),
            Stroke::new(1.5, color),
            StrokeKind::Inside,
        );
    }
    theme::text_left(
        p,
        pos2(b.right() + 10.0, rect.center().y),
        label,
        font(13.5),
        if checked { text } else { dim },
        rect.width() - 36.0,
    );
    resp.clicked()
}

pub fn sidebar(app: &mut App, ui: &mut Ui) {
    let p = app.pal;
    let mut open = app.cfg.sidebar_open;
    egui::Panel::left("sidebar")
        .exact_size(236.0)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(p.sidebar)
                .inner_margin(egui::Margin::same(12)),
        )
        .show_collapsible(ui, &mut open, |ui| {
            ui.add_space(6.0);
            let all_cals = app.all_calendars();
            let (own, subs): (Vec<_>, Vec<_>) = all_cals
                .iter()
                .filter(|c| !c.todo)
                .map(|c| (c.id.clone(), c.name.clone(), c.color, c.subscribed))
                .partition(|c| !c.3);
            let mut toggled: Option<String> = None;
            ScrollArea::vertical()
                .max_height((ui.available_height() - 250.0).max(80.0))
                .show(ui, |ui| {
                    for (title, list) in [("iCloud", &own), ("Andere", &subs)] {
                        if list.is_empty() {
                            continue;
                        }
                        ui.label(RichText::new(title).font(font(12.0)).color(p.dim));
                        for (id, name, color, _) in list.iter() {
                            let visible = !app.cfg.hidden.contains(id);
                            if cal_checkbox(ui, theme::rgb(*color), visible, name, p.dim, p.text) {
                                toggled = Some(id.clone());
                            }
                        }
                        ui.add_space(10.0);
                    }
                    if own.is_empty() && subs.is_empty() {
                        ui.label(
                            RichText::new("Noch keine Kalender.\nUnter ⚙ Einstellungen anmelden.")
                                .color(p.dim),
                        );
                    }
                });
            if let Some(id) = toggled {
                if let Some(i) = app.cfg.hidden.iter().position(|h| *h == id) {
                    app.cfg.hidden.remove(i);
                } else {
                    app.cfg.hidden.push(id);
                }
                crate::store::save_config(&app.cfg);
                app.invalidate();
            }

            let rem = ui.available_height() - 232.0;
            if rem > 0.0 {
                ui.add_space(rem);
            }
            // Mini-Monat
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} {}",
                        MONTHS[app.mini.month0() as usize],
                        app.mini.year()
                    ))
                    .font(bold(13.0)),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let sz = vec2(26.0, 22.0);
                    if tb_button(ui, &p, sz, "", |pt, r, c| chevron(pt, r.center(), 1.0, c)) {
                        app.mini = app.mini.checked_add_months(chrono::Months::new(1)).unwrap();
                    }
                    if tb_button(ui, &p, sz, "", |pt, r, c| chevron(pt, r.center(), -1.0, c)) {
                        app.mini = app.mini.checked_sub_months(chrono::Months::new(1)).unwrap();
                    }
                });
            });
            let (rect, mini_resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), 170.0), Sense::hover());
            let step = wheel_step(app, ui, mini_resp.hovered(), false);
            if step != 0 {
                let m = chrono::Months::new(1);
                app.mini = if step > 0 {
                    app.mini.checked_add_months(m)
                } else {
                    app.mini.checked_sub_months(m)
                }
                .unwrap_or(app.mini);
            }
            let focus = app.focus;
            if let Some(d) = month_grid(
                ui,
                rect,
                app.mini.year(),
                app.mini.month(),
                &p,
                Some(focus),
                true,
                true,
            ) {
                app.goto(d);
                if app.view == View::Year {
                    app.view = View::Month;
                }
            }
            ui.add_space(4.0);
            let col = if app.status_is_error { p.red } else { p.dim };
            ui.label(
                RichText::new(if app.syncing {
                    "Synchronisiere …"
                } else {
                    app.status.as_str()
                })
                .font(font(11.0))
                .color(col),
            );
        });
    if open != app.cfg.sidebar_open {
        app.cfg.sidebar_open = open;
        crate::store::save_config(&app.cfg);
    }
}

/// Mausrad → -1/0/+1 (ein Schritt pro Rastung, entprellt). Runter/rechts = später.
fn wheel_step(app: &mut App, ui: &Ui, active: bool, horizontal: bool) -> i32 {
    if !active {
        app.wheel_acc = 0.0;
        return 0;
    }
    if app.wheel_last.elapsed() < std::time::Duration::from_millis(220) {
        app.wheel_acc = 0.0;
        return 0;
    }
    let d = wheel_delta(ui, horizontal);
    if d == 0.0 {
        return 0;
    }
    app.wheel_acc += d;
    if app.wheel_acc.abs() >= 20.0 {
        let dir = if app.wheel_acc < 0.0 { 1 } else { -1 };
        app.wheel_acc = 0.0;
        app.wheel_last = std::time::Instant::now();
        return dir;
    }
    0
}

/// Rohes Mausrad-/Touchpad-Delta in Pixeln (Rastung = 60 px).
fn wheel_delta(ui: &Ui, horizontal: bool) -> f32 {
    ui.input(|i| {
        i.raw
            .events
            .iter()
            .filter_map(|e| match e {
                egui::Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                    ..
                } if !modifiers.command => {
                    let v = if horizontal && !modifiers.shift {
                        delta.x
                    } else {
                        delta.y
                    };
                    Some(match unit {
                        egui::MouseWheelUnit::Line => v * 60.0,
                        egui::MouseWheelUnit::Page => v * 500.0,
                        egui::MouseWheelUnit::Point => v,
                    })
                }
                _ => None,
            })
            .sum()
    })
}

// ------------------------------------------------------------ Werkzeugleiste

fn segmented(ui: &mut Ui, p: &theme::Palette, labels: &[&str], sel: usize) -> Option<usize> {
    let seg_w = 58.0;
    let (rect, _) = ui.allocate_exact_size(
        vec2(seg_w * labels.len() as f32 + 4.0, 30.0),
        Sense::hover(),
    );
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(8),
        if p.dark {
            Color32::from_rgb(58, 58, 60)
        } else {
            Color32::from_rgb(232, 232, 236)
        },
    );
    let mut clicked = None;
    for (i, l) in labels.iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(rect.left() + 2.0 + i as f32 * seg_w, rect.top() + 2.0),
            vec2(seg_w, 26.0),
        );
        let resp = ui.interact(r, ui.scope_id().with(("seg", i)), Sense::click());
        if i == sel {
            painter.rect_filled(
                r,
                CornerRadius::same(6),
                if p.dark {
                    Color32::from_rgb(99, 99, 102)
                } else {
                    Color32::WHITE
                },
            );
        } else if resp.hovered() {
            painter.rect_filled(r, CornerRadius::same(6), p.grid);
        }
        theme::text_center(painter, r.center(), l, font(13.5), p.text);
        if resp.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// Graue Toolbar-Schaltfläche; `paint` zeichnet das Symbol mittig in `rect`.
pub(crate) fn tb_button(
    ui: &mut Ui,
    p: &theme::Palette,
    size: egui::Vec2,
    tip: &str,
    paint: impl FnOnce(&egui::Painter, Rect, Color32),
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let w = &ui.visuals().widgets;
    let fill = if resp.is_pointer_button_down_on() {
        w.active.weak_bg_fill
    } else if resp.hovered() {
        w.hovered.weak_bg_fill
    } else {
        w.inactive.weak_bg_fill
    };
    ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    paint(ui.painter(), rect, p.text);
    let r = resp.clone();
    if !tip.is_empty() {
        resp.on_hover_text(tip);
    }
    r.clicked()
}

/// Kräftiger Pfeil ‹ / › (dir = -1 / +1).
pub(crate) fn chevron(pt: &egui::Painter, c: egui::Pos2, dir: f32, col: Color32) {
    let tip = c + vec2(dir * 3.0, 0.0);
    let a = c + vec2(-dir * 2.5, -5.5);
    let b = c + vec2(-dir * 2.5, 5.5);
    let s = Stroke::new(2.0, col);
    pt.line_segment([a, tip], s);
    pt.line_segment([tip, b], s);
    pt.circle_filled(a, 1.0, col);
    pt.circle_filled(b, 1.0, col);
    pt.circle_filled(tip, 1.0, col);
}

pub fn toolbar(app: &mut App, ui: &mut Ui) {
    let p = app.pal;
    let ctx = ui.ctx().clone();
    let f = app.focus;
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    let cy = row.center().y;
    let narrow = row.width() < 700.0;
    let rtl = Layout::right_to_left(Align::Center);
    let ltr = Layout::left_to_right(Align::Center);

    // Rechte Seite zuerst: so ist bekannt, wie viel Platz der Titel noch hat.
    let right_edge = ui
        .scope_builder(egui::UiBuilder::new().max_rect(row).layout(rtl), |ui| {
            crate::search::toolbar_item(app, ui);
            ui.add_space(2.0);
            if ui.button("⚙").on_hover_text("Einstellungen").clicked() {
                app.open_settings();
            }
            if !narrow {
                let dark = p.dark;
                if ui
                    .button(if dark { "☀" } else { "☾" })
                    .on_hover_text("Hell/Dunkel umschalten")
                    .clicked()
                {
                    app.toggle_theme(&ctx);
                }
                if ui
                    .add_enabled(!app.syncing, egui::Button::new("⟳"))
                    .on_hover_text("Jetzt synchronisieren")
                    .clicked()
                {
                    app.trigger_sync(&ctx);
                }
            }
            ui.add_space(10.0);
            let sz = vec2(30.0, 26.0);
            if tb_button(ui, &p, sz, "Weiter", |pt, r, c| {
                chevron(pt, r.center(), 1.0, c)
            }) {
                app.navigate(1);
            }
            if ui
                .add_sized(vec2(56.0, 26.0), egui::Button::new("Heute"))
                .clicked()
            {
                app.goto(Local::now().date_naive());
            }
            if tb_button(ui, &p, sz, "Zurück", |pt, r, c| {
                chevron(pt, r.center(), -1.0, c)
            }) {
                app.navigate(-1);
            }
            ui.add_space(10.0);
            let sel = match app.view {
                View::Day => 0,
                View::Week => 1,
                View::Month => 2,
                View::Year => 3,
            };
            if let Some(i) = segmented(ui, &p, &["Tag", "Woche", "Monat", "Jahr"], sel) {
                app.view = [View::Day, View::Week, View::Month, View::Year][i];
                app.scrolled = false;
            }
            ui.min_rect().left()
        })
        .inner;

    // Links: Seitenleiste, Neuer Termin, Titel – alle auf einer Mittellinie
    let left_edge = ui
        .scope_builder(egui::UiBuilder::new().max_rect(row).layout(ltr), |ui| {
            let sz = vec2(32.0, 28.0);
            let (r, resp) = ui.allocate_exact_size(sz, Sense::click());
            let col = if resp.hovered() { p.text } else { p.dim };
            let icon = Rect::from_center_size(r.center(), vec2(18.0, 14.0));
            let pt = ui.painter();
            pt.rect_stroke(
                icon,
                CornerRadius::same(3),
                Stroke::new(1.5, col),
                StrokeKind::Inside,
            );
            pt.line_segment(
                [
                    pos2(icon.left() + 6.5, icon.top()),
                    pos2(icon.left() + 6.5, icon.bottom()),
                ],
                Stroke::new(1.5, col),
            );
            if app.cfg.sidebar_open {
                pt.rect_filled(
                    Rect::from_min_max(
                        icon.min + vec2(1.5, 1.5),
                        pos2(icon.left() + 6.0, icon.bottom() - 1.5),
                    ),
                    1.0,
                    col.gamma_multiply(0.5),
                );
            }
            if resp
                .on_hover_text("Seitenleiste ein-/ausblenden (Strg+Alt+S)")
                .clicked()
            {
                app.cfg.sidebar_open = !app.cfg.sidebar_open;
                crate::store::save_config(&app.cfg);
            }
            // Neuer Termin: Plus als gezeichnetes Kreuz exakt in der Mitte
            let mut plus_rect = Rect::NOTHING;
            if tb_button(ui, &p, sz, "Neuer Termin (Strg+N)", |pt, r, c| {
                plus_rect = r;
                let m = r.center();
                let s = Stroke::new(2.0, c);
                pt.line_segment([m - vec2(6.0, 0.0), m + vec2(6.0, 0.0)], s);
                pt.line_segment([m - vec2(0.0, 6.0), m + vec2(0.0, 6.0)], s);
            }) {
                let now = Local::now().naive_local();
                let h = (now.hour() + 1).min(23);
                let start = app
                    .focus
                    .and_time(NaiveTime::from_hms_opt(h, 0, 0).unwrap());
                let anchor = Rect::from_min_size(plus_rect.left_bottom(), vec2(10.0, 10.0));
                app.new_event(start, start + Duration::hours(1), false, anchor);
            }
            ui.min_rect().right()
        })
        .inner;

    // Titel (wird gekürzt, wenn das Fenster schmal wird)
    let tf = if app.view == View::Month {
        app.ms_title
    } else {
        f
    };
    let (bold_txt, year_txt) = match app.view {
        View::Year => (f.year().to_string(), String::new()),
        View::Day => (
            format!(
                "{}, {}. {}",
                WD_LONG[f.weekday().num_days_from_monday() as usize],
                f.day(),
                MONTHS[f.month0() as usize]
            ),
            f.year().to_string(),
        ),
        _ => (
            MONTHS[tf.month0() as usize].to_string(),
            tf.year().to_string(),
        ),
    };
    let x0 = left_edge + 12.0;
    let max_w = (right_edge - 14.0 - x0).max(0.0);
    if max_w > 50.0 {
        let pt = ui.painter().with_clip_rect(Rect::from_min_max(
            pos2(x0, row.top()),
            pos2(x0 + max_w, row.bottom()),
        ));
        let g = theme::fit(&pt, &bold_txt, bold(26.0), p.text, max_w);
        let gw = g.size().x;
        let gy = cy - g.size().y / 2.0 + 1.0;
        pt.galley(pos2(x0, gy), g, p.text);
        if !year_txt.is_empty() && max_w - gw > 70.0 {
            let g2 = theme::fit(&pt, &year_txt, font(26.0), p.dim, max_w - gw - 10.0);
            pt.galley(pos2(x0 + gw + 8.0, gy), g2, p.dim);
        }
    }
    ui.add_space(6.0);
}

// ------------------------------------------------------------ Monatsraster (Mini + Jahr)

#[allow(clippy::too_many_arguments)]
pub fn month_grid(
    ui: &mut Ui,
    rect: Rect,
    year: i32,
    month: u32,
    p: &theme::Palette,
    focus: Option<NaiveDate>,
    small: bool,
    show_other: bool,
) -> Option<NaiveDate> {
    let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap();
    let start = monday(first);
    let weeks = ((last_of_month(first) - start).num_days() / 7 + 1) as usize;
    let hdr = if small { 18.0 } else { 20.0 };
    let (cw, ch) = (rect.width() / 7.0, (rect.height() - hdr) / 6.0);
    let today = Local::now().date_naive();
    let painter = ui.painter().clone();
    let fs = if small { 12.0 } else { 12.5 };
    for (i, wd) in WD_SHORT.iter().enumerate() {
        theme::text_center(
            &painter,
            pos2(rect.left() + cw * (i as f32 + 0.5), rect.top() + hdr / 2.0),
            wd,
            bold(fs - 1.0),
            p.dim,
        );
    }
    let mut clicked = None;
    for w in 0..weeks {
        for d in 0..7 {
            let date = start + Duration::days((w * 7 + d) as i64);
            let other = date.month() != month;
            if other && !show_other {
                continue;
            }
            let c = pos2(
                rect.left() + cw * (d as f32 + 0.5),
                rect.top() + hdr + ch * (w as f32 + 0.5),
            );
            let r = (cw.min(ch) * 0.46).min(13.0);
            let is_today = date == today;
            if is_today {
                painter.circle_filled(c, r, p.red);
            } else if focus == Some(date) {
                painter.circle_filled(c, r, p.grid);
            }
            let col = if is_today {
                Color32::WHITE
            } else if other {
                p.dim.gamma_multiply(0.55)
            } else {
                p.text
            };
            theme::text_center(
                &painter,
                c,
                &date.day().to_string(),
                if is_today { bold(fs) } else { font(fs) },
                col,
            );
            let cell = Rect::from_center_size(c, vec2(cw, ch));
            if ui
                .interact(
                    cell,
                    ui.scope_id()
                        .with((year, month, date.ordinal(), date.year())),
                    Sense::click(),
                )
                .clicked()
            {
                clicked = Some(date);
            }
        }
    }
    clicked
}

pub fn year_view(app: &mut App, ui: &mut Ui) {
    let p = app.pal;
    let year = app.focus.year();
    let mut goto: Option<(NaiveDate, bool)> = None;
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let w = ui.available_width();
            let cols = if w > 900.0 { 4 } else { 3 };
            let (cw, chh) = (w / cols as f32, 210.0);
            let rows = 12usize.div_ceil(cols);
            let (rect, _) = ui.allocate_exact_size(vec2(w, chh * rows as f32), Sense::hover());
            for m in 0..12usize {
                let (cx, cy) = (m % cols, m / cols);
                let r = Rect::from_min_size(
                    pos2(rect.left() + cw * cx as f32, rect.top() + chh * cy as f32),
                    vec2(cw, chh),
                )
                .shrink2(vec2(14.0, 8.0));
                let title = Rect::from_min_size(r.min, vec2(r.width(), 24.0));
                let today = Local::now().date_naive();
                let cur = today.year() == year && today.month0() as usize == m;
                theme::text_left(
                    ui.painter(),
                    pos2(r.left() + 4.0, title.center().y),
                    MONTHS[m],
                    bold(16.0),
                    if cur { p.red } else { p.text },
                    r.width(),
                );
                if ui
                    .interact(title, ui.scope_id().with(("ymt", m)), Sense::click())
                    .clicked()
                {
                    goto = Some((
                        NaiveDate::from_ymd_opt(year, m as u32 + 1, 1).unwrap(),
                        true,
                    ));
                }
                let grid = Rect::from_min_max(pos2(r.left(), r.top() + 26.0), r.max);
                if let Some(d) = month_grid(ui, grid, year, m as u32 + 1, &p, None, true, false) {
                    goto = Some((d, false));
                }
            }
        });
    if let Some((d, to_month)) = goto {
        app.goto(d);
        app.view = if to_month { View::Month } else { View::Day };
        app.scrolled = false;
    }
}

// ------------------------------------------------------------ Monatsansicht

pub fn month_view(app: &mut App, ui: &mut Ui) {
    let p = app.pal;
    let avail = ui.available_rect_before_wrap();
    let (resp, painter) = ui.allocate_painter(avail.size(), Sense::hover());
    let rect = resp.rect;
    let hdr = 26.0;
    let body = Rect::from_min_max(pos2(rect.left(), rect.top() + hdr), rect.max);
    let rows_vis: f32 = if body.height() / 6.0 >= 112.0 {
        6.0
    } else {
        5.0
    };
    let (cw, chh) = (rect.width() / 7.0, body.height() / rows_vis);
    let today = Local::now().date_naive();

    // --- stufenloses Scrollen (Position in Wochen, mit weichem Nachlauf)
    let frame_nr = ui.ctx().cumulative_frame_nr();
    let first_of = |d: NaiveDate| week_idx(d.with_day(1).unwrap());
    if app.ms_frame + 1 < frame_nr || app.ms_frame == 0 {
        app.ms_cur = first_of(app.focus);
        app.ms_target = app.ms_cur;
        app.ms_jump = false;
    }
    app.ms_frame = frame_nr;
    if app.ms_jump {
        app.ms_jump = false;
        app.ms_target = first_of(app.focus);
        // weite Sprünge: nur die letzten Wochen animieren
        if (app.ms_target - app.ms_cur).abs() > 10.0 {
            app.ms_cur = app.ms_target - 8.0 * (app.ms_target - app.ms_cur).signum();
        }
    }
    let dy = wheel_delta(ui, false);
    if dy != 0.0 && ui.rect_contains_pointer(rect) {
        app.ms_target -= dy / chh;
    }
    let diff = app.ms_target - app.ms_cur;
    if diff.abs() > 0.0005 {
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        app.ms_cur += diff * (1.0 - (-dt * 16.0).exp());
        if (app.ms_target - app.ms_cur).abs() <= 0.0005 {
            app.ms_cur = app.ms_target;
        }
        ui.ctx().request_repaint();
    }
    let cur = app.ms_cur;
    // Titelmonat = Donnerstag der mittleren sichtbaren Woche
    let title = week_start(cur.round() as i64 + (rows_vis as i64) / 2) + Duration::days(3);
    app.ms_title = title.with_day(1).unwrap();
    let first_w = cur.floor() as i64;
    let last_w = first_w + rows_vis as i64 + 1;
    let occs = app.occs_for(
        week_start(first_w).and_time(NaiveTime::MIN),
        week_start(last_w + 1).and_time(NaiveTime::MIN),
    );
    let mut open: Option<(Occ, Rect)> = None;
    let mut select: Option<NaiveDate> = None;
    let mut create_day: Option<(NaiveDate, Rect)> = None;
    let mut todo_act: TodoPending = None;

    for (i, wd) in WD_SHORT.iter().enumerate() {
        theme::text_right(
            &painter,
            pos2(
                rect.left() + cw * (i as f32 + 1.0) - 10.0,
                rect.top() + hdr / 2.0,
            ),
            wd,
            font(13.0),
            p.dim,
        );
    }
    painter.line_segment(
        [
            pos2(rect.left(), rect.top() + hdr),
            pos2(rect.right(), rect.top() + hdr),
        ],
        Stroke::new(1.0, p.grid),
    );

    let painter = painter.with_clip_rect(body);
    for wi in first_w..=last_w {
        let y = (body.top() + (wi as f32 - cur) * chh).round();
        for d in 0..7 {
            let date = week_start(wi) + Duration::days(d as i64);
            let cell = Rect::from_min_size(pos2(rect.left() + cw * d as f32, y), vec2(cw, chh));
            let weekend = d >= 5;
            if date == app.focus {
                painter.rect_filled(cell, 0.0, p.selected);
            } else if weekend {
                painter.rect_filled(cell, 0.0, p.weekend);
            }
            painter.rect_stroke(cell, 0.0, Stroke::new(0.5, p.grid), StrokeKind::Inside);
            let cell_resp = ui.interact(
                cell.intersect(body),
                ui.scope_id().with(("cell", date.num_days_from_ce())),
                Sense::click(),
            );
            if cell_resp.clicked() || cell_resp.double_clicked() {
                select = Some(date);
            }
            if cell_resp.double_clicked() {
                create_day = Some((date, cell));
            }
            // Tageszahl
            let other = (date.year(), date.month()) != (title.year(), title.month());
            let numpos = pos2(cell.right() - 14.0, cell.top() + 15.0);
            if date == today {
                painter.circle_filled(numpos, 11.0, p.red);
                theme::text_center(
                    &painter,
                    numpos,
                    &date.day().to_string(),
                    bold(13.5),
                    Color32::WHITE,
                );
            } else {
                let label = if date.day() == 1 {
                    format!("{}. {}", date.day(), MONTHS_SHORT[date.month0() as usize])
                } else {
                    date.day().to_string()
                };
                let col = if other {
                    p.dim.gamma_multiply(0.6)
                } else if weekend {
                    p.dim
                } else {
                    p.text
                };
                theme::text_right(
                    &painter,
                    pos2(cell.right() - 8.0, numpos.y),
                    &label,
                    font(13.5),
                    col,
                );
            }
            // Termine
            let day_occs: Vec<&Occ> = occs.iter().filter(|o| o.touches(date)).collect();
            let row_h = 19.0;
            let top = cell.top() + 32.0;
            let max_rows = (((cell.bottom() - top - 2.0) / row_h).floor() as usize).max(1);
            let overflow = day_occs.len() > max_rows;
            let shown = if overflow {
                max_rows - 1
            } else {
                day_occs.len()
            };
            let cp = painter.with_clip_rect(cell.shrink(1.0).intersect(body));
            for (i, o) in day_occs.iter().take(shown).enumerate() {
                let r = Rect::from_min_size(
                    pos2(cell.left() + 4.0, top + i as f32 * row_h),
                    vec2(cw - 8.0, row_h - 2.0),
                );
                draw_chip(&cp, r, o, &p, 13.0);
                occ_click(
                    ui,
                    r.intersect(body),
                    ui.scope_id().with(("ev", date.num_days_from_ce(), i)),
                    o,
                    &mut open,
                    &mut todo_act,
                );
            }
            if overflow {
                let n = day_occs.len() - shown;
                let r = Rect::from_min_size(
                    pos2(cell.left() + 8.0, top + shown as f32 * row_h),
                    vec2(cw - 12.0, row_h - 2.0),
                );
                theme::text_left(
                    &cp,
                    pos2(r.left() + 2.0, r.center().y),
                    &format!("+ {n} weitere"),
                    font(12.5),
                    p.dim,
                    r.width(),
                );
                if ui
                    .interact(
                        r.intersect(body),
                        ui.scope_id().with(("more", date.num_days_from_ce())),
                        Sense::click(),
                    )
                    .clicked()
                {
                    select = Some(date);
                    app.view = View::Day;
                    app.scrolled = false;
                }
            }
        }
    }
    if let Some(d) = select {
        // Tag anklicken: auswählen, aber die Ansicht nicht verschieben
        app.focus = d;
        app.mini = d.with_day(1).unwrap();
    }
    if let Some((d, cell)) = create_day {
        let anchor = Rect::from_min_size(cell.center(), vec2(10.0, 10.0));
        app.new_event(
            d.and_time(NaiveTime::MIN),
            d.and_time(NaiveTime::MIN),
            true,
            anchor,
        );
    } else if let Some((o, r)) = open {
        app.open_event(&o, r);
    }
    apply_todo(app, ui.ctx(), todo_act);
}

/// Montag der Woche mit Index `i` (Wochen seit 2000-01-03).
fn week_start(i: i64) -> NaiveDate {
    NaiveDate::from_ymd_opt(2000, 1, 3).unwrap() + Duration::days(i * 7)
}

fn week_idx(d: NaiveDate) -> f32 {
    ((monday(d) - NaiveDate::from_ymd_opt(2000, 1, 3).unwrap()).num_days() / 7) as f32
}

#[derive(Clone, Copy)]
enum TodoAct {
    Info,
    Toggle,
    Delete,
}

type TodoPending = Option<(TodoAct, Occ, Rect)>;

/// Klick-Verhalten eines Eintrags: Termine öffnen per Klick, Erinnerungen per Doppelklick
/// oder Rechtsklick-Menü (Informationen / Erledigt / Löschen).
fn occ_click(
    ui: &mut Ui,
    r: Rect,
    id: egui::Id,
    o: &Occ,
    open: &mut Option<(Occ, Rect)>,
    act: &mut TodoPending,
) {
    let resp = ui.interact(r, id, Sense::click());
    if !o.todo {
        if resp.clicked() {
            *open = Some((o.clone(), r));
        }
        return;
    }
    if resp.double_clicked() {
        *act = Some((TodoAct::Info, o.clone(), r));
    }
    resp.context_menu(|ui| {
        ui.set_min_width(210.0);
        if ui.button("Informationen").clicked() {
            *act = Some((TodoAct::Info, o.clone(), r));
            ui.close();
        }
        let label = if o.done {
            "Als „Nicht erledigt“ markieren"
        } else {
            "Als „Erledigt“ markieren"
        };
        if ui.button(label).clicked() {
            *act = Some((TodoAct::Toggle, o.clone(), r));
            ui.close();
        }
        ui.separator();
        if ui.button("Löschen").clicked() {
            *act = Some((TodoAct::Delete, o.clone(), r));
            ui.close();
        }
    });
}

fn apply_todo(app: &mut App, ctx: &egui::Context, act: TodoPending) {
    if let Some((a, o, r)) = act {
        match a {
            TodoAct::Info => app.open_reminder(&o, r),
            TodoAct::Toggle => app.todo_toggle_done(&o, ctx),
            TodoAct::Delete => app.todo_delete(&o, ctx),
        }
    }
}

/// Kreis einer Erinnerung (offen = Ring, erledigt = gefüllt mit Haken).
fn todo_circle(painter: &egui::Painter, c: egui::Pos2, r: f32, o: &Occ, p: &theme::Palette) {
    if o.done {
        painter.circle_filled(c, r, o.color);
        let s = r * 0.45;
        painter.line_segment(
            [c + vec2(-s, 0.0), c + vec2(-s * 0.25, s * 0.75)],
            Stroke::new(1.5, Color32::WHITE),
        );
        painter.line_segment(
            [c + vec2(-s * 0.25, s * 0.75), c + vec2(s, -s * 0.7)],
            Stroke::new(1.5, Color32::WHITE),
        );
    } else {
        painter.circle_stroke(c, r - 0.8, Stroke::new(1.6, o.color));
    }
    let _ = p;
}

/// Eine Terminzeile: Ganztägig = getönte Pille, sonst farbiger Balken + Titel.
fn draw_chip(painter: &egui::Painter, r: Rect, o: &Occ, p: &theme::Palette, fs: f32) {
    if o.todo {
        todo_circle(painter, pos2(r.left() + 9.0, r.center().y), 6.5, o, p);
        theme::text_left(
            painter,
            pos2(r.left() + 21.0, r.center().y),
            &o.title,
            font(fs),
            if o.done { p.dim } else { p.text },
            r.width() - 24.0,
        );
        return;
    }
    if o.all_day {
        painter.rect_filled(r, CornerRadius::same(6), p.pill_fill(o.color));
        let mut x = r.left() + 6.0;
        if o.subscribed {
            painter.circle_filled(pos2(r.left() + 11.0, r.center().y), 7.0, o.color);
            theme::star(
                painter,
                pos2(r.left() + 11.0, r.center().y),
                4.2,
                Color32::WHITE,
            );
            x = r.left() + 23.0;
        }
        theme::text_left(
            painter,
            pos2(x, r.center().y),
            &o.title,
            font(fs),
            p.pill_text(o.color),
            r.right() - x - 4.0,
        );
    } else {
        painter.rect_filled(
            Rect::from_min_size(
                pos2(r.left() + 1.0, r.top() + 1.0),
                vec2(3.0, r.height() - 2.0),
            ),
            CornerRadius::same(2),
            o.color,
        );
        theme::text_left(
            painter,
            pos2(r.left() + 9.0, r.center().y),
            &o.title,
            font(fs),
            p.text,
            r.width() - 12.0,
        );
    }
}

// ------------------------------------------------------------ Tag/Woche

fn layout_cols(items: &[(NaiveDateTime, NaiveDateTime)]) -> Vec<(usize, usize)> {
    let n = items.len();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&i| items[i].0);
    let mut res = vec![(0usize, 1usize); n];
    let mut cluster: Vec<usize> = vec![];
    let mut col_end: Vec<NaiveDateTime> = vec![];
    let mut cluster_end: Option<NaiveDateTime> = None;
    fn flush(
        cluster: &mut Vec<usize>,
        col_end: &mut Vec<NaiveDateTime>,
        res: &mut [(usize, usize)],
    ) {
        for &i in cluster.iter() {
            res[i].1 = col_end.len().max(1);
        }
        cluster.clear();
        col_end.clear();
    }
    for i in order {
        let (s, e) = items[i];
        if cluster_end.is_some_and(|ce| s >= ce) {
            flush(&mut cluster, &mut col_end, &mut res);
            cluster_end = None;
        }
        let c = match col_end.iter().position(|&ce| ce <= s) {
            Some(c) => c,
            None => {
                col_end.push(e);
                col_end.len() - 1
            }
        };
        col_end[c] = e.max(s + Duration::minutes(20));
        res[i].0 = c;
        cluster.push(i);
        cluster_end = Some(cluster_end.map_or(col_end[c], |ce| ce.max(col_end[c])));
    }
    flush(&mut cluster, &mut col_end, &mut res);
    res
}

pub fn time_view(app: &mut App, ui: &mut Ui, ndays: usize) {
    let p = app.pal;
    let start = if ndays == 7 {
        monday(app.focus)
    } else {
        app.focus
    };
    let end = start + Duration::days(ndays as i64);
    let occs = app.occs_for(start.and_time(NaiveTime::MIN), end.and_time(NaiveTime::MIN));
    let today = Local::now().date_naive();
    let gutter = 54.0;
    let w = ui.available_width();
    let col_w = (w - gutter) / ndays as f32;
    let all_day: Vec<Vec<&Occ>> = (0..ndays)
        .map(|i| {
            occs.iter()
                .filter(|o| o.all_day && o.touches(start + Duration::days(i as i64)))
                .collect()
        })
        .collect();
    let rows = all_day.iter().map(|v| v.len()).max().unwrap_or(0);
    let head_h = 50.0
        + if rows > 0 {
            rows as f32 * 21.0 + 6.0
        } else {
            0.0
        };
    let mut open: Option<(Occ, Rect)> = None;
    let mut todo_act: TodoPending = None;
    let mut create: Option<(NaiveDateTime, NaiveDateTime, Rect)> = None;
    let wheel = wheel_step(app, ui, ui.rect_contains_pointer(ui.max_rect()), true);

    let (resp, painter) = ui.allocate_painter(vec2(w, head_h), Sense::hover());
    let r = resp.rect;
    for i in 0..ndays {
        let date = start + Duration::days(i as i64);
        let x = r.left() + gutter + col_w * i as f32;
        let c = pos2(x + col_w / 2.0, r.top() + 26.0);
        let label = format!(
            "{} ",
            WD_SHORT[date.weekday().num_days_from_monday() as usize]
        );
        if date == today {
            theme::text_center(&painter, pos2(c.x - 18.0, c.y), &label, font(13.0), p.red);
            painter.circle_filled(pos2(c.x + 8.0, c.y), 13.0, p.red);
            theme::text_center(
                &painter,
                pos2(c.x + 8.0, c.y),
                &date.day().to_string(),
                bold(15.0),
                Color32::WHITE,
            );
        } else {
            theme::text_center(&painter, pos2(c.x - 12.0, c.y), &label, font(13.0), p.dim);
            theme::text_center(
                &painter,
                pos2(c.x + 10.0, c.y),
                &date.day().to_string(),
                font(15.0),
                p.text,
            );
        }
        for (k, o) in all_day[i].iter().enumerate() {
            let cr = Rect::from_min_size(
                pos2(x + 3.0, r.top() + 50.0 + k as f32 * 21.0),
                vec2(col_w - 6.0, 19.0),
            );
            draw_chip(&painter, cr, o, &p, 12.5);
            occ_click(
                ui,
                cr,
                ui.scope_id().with(("ad", i, k)),
                o,
                &mut open,
                &mut todo_act,
            );
        }
    }
    painter.line_segment(
        [pos2(r.left(), r.bottom()), pos2(r.right(), r.bottom())],
        Stroke::new(1.0, p.grid),
    );

    let mut sa = ScrollArea::vertical().auto_shrink([false, false]);
    if !app.scrolled {
        sa = sa.vertical_scroll_offset((7.0 * HOUR_H - 12.0).max(0.0));
        app.scrolled = true;
    }
    sa.show(ui, |ui| {
        let (resp, painter) =
            ui.allocate_painter(vec2(w, 24.0 * HOUR_H + 12.0), Sense::click_and_drag());
        let r = Rect::from_min_size(resp.rect.min + vec2(0.0, 6.0), vec2(w, 24.0 * HOUR_H));
        // Position → (Tag, Minuten ab Mitternacht, auf 15 Minuten gerundet)
        let col_of =
            |x: f32| (((x - r.left() - gutter) / col_w).floor() as i64).clamp(0, ndays as i64 - 1);
        let mins_of = |y: f32, up: bool| {
            let m = ((y - r.top()) / HOUR_H * 60.0 / 15.0).clamp(0.0, 96.0);
            (if up { m.ceil() } else { m.floor() } * 15.0) as i64
        };
        let at = |col: i64, mins: i64| {
            (start + Duration::days(col)).and_time(NaiveTime::MIN) + Duration::minutes(mins)
        };
        let y_of = |mins: i64| r.top() + mins as f32 / 60.0 * HOUR_H;
        if resp.double_clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let (c, m) = (col_of(pos.x), mins_of(pos.y, false));
                let (s, e) = (at(c, m), at(c, m) + Duration::hours(1));
                create = Some((s, e, Rect::from_min_size(pos, vec2(10.0, 10.0))));
            }
        }
        if resp.dragged() || resp.drag_stopped() {
            let origin = ui.input(|i| i.pointer.press_origin());
            if let (Some(o), Some(c)) = (
                origin,
                resp.interact_pointer_pos()
                    .or(ui.input(|i| i.pointer.latest_pos())),
            ) {
                let col = col_of(o.x);
                let (a, b) = (mins_of(o.y, false), mins_of(c.y, true));
                let (lo, hi) = (a.min(b), a.max(b).max(a.min(b) + 15));
                let x0 = r.left() + gutter + col_w * col as f32;
                let ghost = Rect::from_min_max(
                    pos2(x0 + 2.0, y_of(lo)),
                    pos2(x0 + col_w - 4.0, y_of(hi.min(1440))),
                );
                if resp.dragged() {
                    painter.rect_filled(ghost, CornerRadius::same(5), p.blue.gamma_multiply(0.35));
                    painter.rect_stroke(
                        ghost,
                        CornerRadius::same(5),
                        Stroke::new(1.0, p.blue),
                        StrokeKind::Inside,
                    );
                    theme::text_left(
                        &painter,
                        pos2(ghost.left() + 8.0, ghost.top() + 10.0),
                        "Neuer Termin",
                        bold(12.5),
                        p.text,
                        ghost.width() - 10.0,
                    );
                } else if (hi - lo) >= 15 {
                    create = Some((at(col, lo), at(col, hi.min(1440)), ghost));
                }
            }
        }
        // Wochenenden leicht abgesetzt (wie bei Apple)
        for i in 0..ndays {
            if (start + Duration::days(i as i64))
                .weekday()
                .num_days_from_monday()
                >= 5
            {
                let x = r.left() + gutter + col_w * i as f32;
                painter.rect_filled(
                    Rect::from_min_max(pos2(x, r.top()), pos2(x + col_w, r.bottom())),
                    0.0,
                    p.weekend,
                );
            }
        }
        for h in 0..=24 {
            let y = r.top() + h as f32 * HOUR_H;
            painter.line_segment(
                [pos2(r.left() + gutter, y), pos2(r.right(), y)],
                Stroke::new(0.5, p.grid),
            );
            if h > 0 && h < 24 {
                theme::text_right(
                    &painter,
                    pos2(r.left() + gutter - 8.0, y),
                    &format!("{h:02}:00"),
                    font(11.5),
                    p.dim,
                );
            }
        }
        for i in 0..=ndays {
            let x = r.left() + gutter + col_w * i as f32;
            painter.line_segment(
                [pos2(x, r.top()), pos2(x, r.bottom())],
                Stroke::new(0.5, p.grid),
            );
        }
        for i in 0..ndays {
            let date = start + Duration::days(i as i64);
            let (d0, d1) = (
                date.and_time(NaiveTime::MIN),
                (date + Duration::days(1)).and_time(NaiveTime::MIN),
            );
            let day: Vec<&Occ> = occs
                .iter()
                .filter(|o| {
                    !o.all_day && o.start < d1 && o.end.max(o.start + Duration::minutes(15)) > d0
                })
                .collect();
            let spans: Vec<(NaiveDateTime, NaiveDateTime)> = day
                .iter()
                .map(|o| {
                    (
                        o.start.max(d0),
                        o.end.max(o.start + Duration::minutes(25)).min(d1),
                    )
                })
                .collect();
            let cols = layout_cols(&spans);
            let x0 = r.left() + gutter + col_w * i as f32;
            for (k, o) in day.iter().enumerate() {
                let (s, e) = spans[k];
                let mins = |t: NaiveDateTime| (t - d0).num_minutes() as f32;
                let (col, n) = cols[k];
                let ew = (col_w - 6.0) / n as f32;
                let er = Rect::from_min_max(
                    pos2(
                        x0 + 2.0 + ew * col as f32,
                        r.top() + mins(s) / 60.0 * HOUR_H + 1.0,
                    ),
                    pos2(
                        x0 + 2.0 + ew * (col + 1) as f32 - 1.0,
                        r.top() + mins(e) / 60.0 * HOUR_H - 1.0,
                    ),
                );
                if o.travel_min > 0 {
                    // Wegzeit-Block direkt vor dem Termin (wie bei Apple)
                    let t0 = (s - Duration::minutes(o.travel_min as i64)).max(d0);
                    if t0 < s {
                        let tr = Rect::from_min_max(
                            pos2(er.left(), r.top() + mins(t0) / 60.0 * HOUR_H + 1.0),
                            pos2(er.right(), er.top() - 1.0),
                        );
                        painter.rect_filled(
                            tr,
                            CornerRadius::same(5),
                            p.pill_fill(o.color).gamma_multiply(0.55),
                        );
                        if tr.height() > 14.0 {
                            theme::text_left(
                                &painter.with_clip_rect(tr),
                                pos2(tr.left() + 9.0, tr.center().y),
                                &format!("{} Min. Wegzeit", o.travel_min),
                                font(11.0),
                                p.pill_text(o.color),
                                tr.width() - 12.0,
                            );
                        }
                    }
                }
                painter.rect_filled(er, CornerRadius::same(5), p.pill_fill(o.color));
                let tx = if o.todo { 22.0 } else { 9.0 };
                if o.todo {
                    todo_circle(&painter, pos2(er.left() + 11.0, er.top() + 9.5), 6.0, o, &p);
                } else {
                    painter.rect_filled(
                        Rect::from_min_size(er.min, vec2(3.5, er.height())),
                        CornerRadius::same(2),
                        o.color,
                    );
                }
                let cp = painter.with_clip_rect(er);
                theme::text_left(
                    &cp,
                    pos2(er.left() + tx, er.top() + 9.0),
                    &o.title,
                    bold(12.5),
                    p.pill_text(o.color),
                    er.width() - tx - 3.0,
                );
                if er.height() > 34.0 && !o.todo {
                    theme::text_left(
                        &cp,
                        pos2(er.left() + 9.0, er.top() + 25.0),
                        &format!("{}–{}", o.start.format("%H:%M"), o.end.format("%H:%M")),
                        font(11.5),
                        p.pill_text(o.color).gamma_multiply(0.85),
                        er.width() - 12.0,
                    );
                }
                occ_click(
                    ui,
                    er,
                    ui.scope_id().with(("tev", i, k)),
                    o,
                    &mut open,
                    &mut todo_act,
                );
            }
            if date == today {
                let now = Local::now().naive_local();
                let y = r.top() + (now.hour() as f32 * 60.0 + now.minute() as f32) / 60.0 * HOUR_H;
                painter.line_segment([pos2(x0, y), pos2(x0 + col_w, y)], Stroke::new(1.5, p.red));
                painter.circle_filled(pos2(x0, y), 4.0, p.red);
            }
        }
    });
    if let Some((s, e, anchor)) = create {
        app.new_event(s, e, false, anchor);
    } else if let Some((o, r)) = open {
        app.open_event(&o, r);
    }
    apply_todo(app, ui.ctx(), todo_act);
    if wheel != 0 {
        app.navigate(wheel);
    }
}
