//! Erinnerungen (VTODO) im Kalender: Popover zum Ansehen/Bearbeiten wie in Apples Kalender.

use crate::editor::{date_button, fmt_t, time_field};
use crate::ical::{self, TodoDraft};
use crate::theme::{self, Palette, bold, font};
use crate::{App, Occ};
use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use egui::{Align, Color32, CornerRadius, Layout, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};

pub struct RemEditor {
    pub href: String,
    pub etag: String,
    pub ics: String,
    pub list_name: String,
    pub list_color: Color32,
    pub d: TodoDraft,
    orig: TodoDraft,
    time_text: String,
    date_off: i32,
    anchor: Rect,
    pub error: String,
    pub busy: bool,
    confirm_delete: bool,
    repeating: bool,
    focus_title: bool,
}

#[derive(PartialEq)]
enum Action {
    None,
    Close,
    Save,
    Delete,
}

impl RemEditor {
    pub fn from_occ(app: &App, o: &Occ, anchor: Rect) -> Option<Self> {
        let src = app.srcs.get(o.src)?;
        let res = app.cache.resources.get(src.res?)?;
        let ev = app.event_of(o);
        let mut d = ical::todo_draft(ev);
        // Bei Serien zeigt der Editor das angeklickte Vorkommen, gespeichert wird aber der Serienbeginn
        let repeating = ev.rrule.is_some();
        if !repeating {
            d.due = Some((o.start.date(), (!o.all_day).then(|| o.start.time())));
        }
        let cal = app.cal(&src.cal_id);
        Some(Self {
            href: res.href.clone(),
            etag: res.etag.clone(),
            ics: res.ics.clone(),
            list_name: cal.map(|c| c.name.clone()).unwrap_or_default(),
            list_color: o.color,
            time_text: d
                .due
                .and_then(|(_, t)| t)
                .map(|t| t.format("%H:%M").to_string())
                .unwrap_or_else(|| "09:00".into()),
            orig: d.clone(),
            d,
            date_off: 0,
            anchor,
            error: String::new(),
            busy: false,
            confirm_delete: false,
            repeating,
            focus_title: false,
        })
    }

    pub fn ics_for_save(&self) -> String {
        ical::update_todo_ics(&self.ics, &self.d)
    }
}

/// Apple-artiger Ein/Aus-Schalter.
fn switch(ui: &mut Ui, on: &mut bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(38.0, 22.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
    }
    let col = if *on {
        Color32::from_rgb(52, 199, 89)
    } else {
        Color32::from_gray(120)
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(11), col);
    let x = if *on {
        rect.right() - 11.0
    } else {
        rect.left() + 11.0
    };
    p.circle_filled(pos2(x, rect.center().y), 9.0, Color32::WHITE);
    resp.clicked()
}

fn section(ui: &mut Ui, p: &Palette, t: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(t).font(bold(11.5)).color(p.dim));
    ui.add_space(2.0);
}

fn row<R>(ui: &mut Ui, h: f32, f: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), h),
        Layout::left_to_right(Align::Center),
        f,
    )
    .inner
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(mut ed) = app.reminder.take() else {
        return;
    };
    let p = app.pal;
    let screen = ctx.content_rect();
    let (w, est_h) = (344.0, 440.0);
    let mut x = ed.anchor.right() + 12.0;
    if x + w > screen.right() - 8.0 {
        x = ed.anchor.left() - w - 12.0;
    }
    if x < 8.0 {
        x = (screen.center().x - w / 2.0).max(8.0);
    }
    let y = (ed.anchor.top() - 30.0).clamp(8.0, (screen.bottom() - est_h - 8.0).max(8.0));
    let frame = egui::Frame::new()
        .fill(p.panel)
        .corner_radius(CornerRadius::same(14))
        .stroke(Stroke::new(1.0, p.grid))
        .inner_margin(egui::Margin::symmetric(16, 12))
        .shadow(egui::Shadow {
            offset: [0, 10],
            blur: 30,
            spread: 0,
            color: Color32::from_black_alpha(if p.dark { 150 } else { 70 }),
        });
    let mut action = Action::None;
    egui::Window::new("reminder_editor")
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .fixed_pos(pos2(x, y))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(w - 32.0);
            action = body(&mut ed, ui, &p);
        });
    if action == Action::None && !ed.busy && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        action = Action::Close;
    }
    if action == Action::None && !ed.busy && !egui::Popup::is_any_open(ctx) {
        let pressed = ctx.input(|i| i.pointer.primary_pressed());
        if pressed && let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
            let outside = match ctx.layer_id_at(pos) {
                None => true,
                Some(l) => l.order == egui::Order::Background,
            };
            if outside {
                action = Action::Close;
            }
        }
    }
    app.reminder = Some(ed);
    match action {
        Action::None => {}
        Action::Close => app.reminder = None,
        Action::Save => app.save_reminder(ctx),
        Action::Delete => app.delete_reminder(ctx),
    }
}

fn body(ed: &mut RemEditor, ui: &mut Ui, p: &Palette) -> Action {
    let mut action = Action::None;
    let busy = ed.busy;
    ui.add_enabled_ui(!busy, |ui| {
        // Titel mit Erledigt-Kreis
        ui.horizontal(|ui| {
            let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
            let c = r.center();
            if ed.d.done {
                ui.painter().circle_filled(c, 9.0, ed.list_color);
                theme::text_center(ui.painter(), c, "✓", bold(12.0), Color32::WHITE);
            } else {
                ui.painter()
                    .circle_stroke(c, 8.5, Stroke::new(1.8, ed.list_color));
            }
            if resp.on_hover_text("Als erledigt markieren").clicked() {
                ed.d.done = !ed.d.done;
            }
            let te = egui::TextEdit::singleline(&mut ed.d.title)
                .font(bold(18.0))
                .hint_text(RichText::new("Titel").color(p.dim))
                .frame(egui::Frame::NONE)
                .desired_width(ui.available_width());
            let r = ui.add(te);
            if !ed.focus_title {
                r.request_focus();
                ed.focus_title = true;
            }
        });
        ui.add_space(2.0);
        ui.add(
            egui::TextEdit::multiline(&mut ed.d.notes)
                .hint_text(RichText::new("Notizen & URL").color(p.dim))
                .frame(egui::Frame::NONE)
                .desired_rows(1)
                .desired_width(ui.available_width())
                .font(font(13.5)),
        );

        section(ui, p, "Datum & Uhrzeit");
        let mut has_date = ed.d.due.is_some();
        row(ui, 28.0, |ui| {
            ui.label(RichText::new("Datum").font(font(14.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if switch(ui, &mut has_date) {
                    ed.d.due = if has_date {
                        Some((chrono::Local::now().date_naive(), None))
                    } else {
                        None
                    };
                }
            });
        });
        if let Some((mut date, time)) = ed.d.due {
            let mut changed = false;
            row(ui, 28.0, |ui| {
                ui.label(RichText::new("Fällig am").font(font(13.0)).color(p.dim));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    changed |= date_button(ui, p, &mut date, &mut ed.date_off);
                });
            });
            let mut has_time = time.is_some();
            row(ui, 28.0, |ui| {
                ui.label(RichText::new("Uhrzeit").font(font(14.0)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if switch(ui, &mut has_time) {
                        changed = true;
                    }
                });
            });
            let mut t = time;
            if has_time {
                let base = t.unwrap_or_else(|| {
                    NaiveTime::parse_from_str(&ed.time_text, "%H:%M")
                        .unwrap_or(NaiveTime::from_hms_opt(9, 0, 0).unwrap())
                });
                let mut dt: NaiveDateTime = date.and_time(base);
                row(ui, 28.0, |ui| {
                    ui.label(RichText::new("Zeit").font(font(13.0)).color(p.dim));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if time_field(ui, &mut ed.time_text, &mut dt) {
                            changed = true;
                        }
                    });
                });
                t = Some(dt.time());
                ed.time_text = fmt_t(dt);
            } else {
                t = None;
            }
            if changed || t != time {
                ed.d.due = Some((date, t));
            }
        }

        section(ui, p, "Wiederholen");
        row(ui, 26.0, |ui| {
            ui.label(RichText::new("Wiederholen").font(font(14.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let t = if ed.repeating {
                    "Wiederkehrend (am iPhone ändern)"
                } else {
                    "Nie"
                };
                ui.label(RichText::new(t).font(font(13.5)).color(p.dim));
            });
        });
        section(ui, p, "Organisation");
        row(ui, 26.0, |ui| {
            ui.label(RichText::new("Liste").font(font(14.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(&ed.list_name).font(font(13.5)));
                let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 5.0, ed.list_color);
            });
        });
        if ed.repeating && ed.d.done != ed.orig.done {
            ui.label(
                RichText::new("Wiederkehrende Erinnerungen bitte am iPhone abhaken.")
                    .font(font(12.0))
                    .color(p.red),
            );
        }
        if !ed.error.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new(&ed.error).font(font(12.5)).color(p.red));
        }
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ed.busy {
            ui.spinner();
            ui.label(RichText::new("Speichere …").color(p.dim));
            return;
        }
        if ed.confirm_delete {
            if ui
                .add(
                    egui::Button::new(RichText::new("Wirklich löschen").color(Color32::WHITE))
                        .fill(p.red),
                )
                .clicked()
            {
                action = Action::Delete;
            }
            if ui.button("Nein").clicked() {
                ed.confirm_delete = false;
            }
        } else if ui.button(RichText::new("Löschen").color(p.red)).clicked() {
            ed.confirm_delete = true;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let blocked = ed.repeating && ed.d.done != ed.orig.done;
            if ui
                .add_enabled(
                    !blocked,
                    egui::Button::new(RichText::new("Fertig").color(Color32::WHITE)).fill(p.blue),
                )
                .clicked()
            {
                action = Action::Save;
            }
            if ui.button("Abbrechen").clicked() {
                action = Action::Close;
            }
        });
    });
    action
}

#[allow(dead_code)]
fn _unused(_: NaiveDate) {}
