//! Termin-Editor im Stil von Apples Kalender-Popover.

use crate::ical::{self, EventDraft, Freq, Repeat, RepeatEnd};
use crate::theme::{self, Palette, bold, font};
use crate::views::month_grid;
use crate::{App, Occ};
use chrono::{Datelike, Duration, Months, NaiveDate, NaiveDateTime, NaiveTime};
use egui::{Align, Color32, CornerRadius, Layout, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};

pub struct Existing {
    pub href: String,
    pub etag: String,
    pub ics: String,
}

pub struct Editor {
    pub existing: Option<Existing>,
    pub read_only: Option<String>,
    pub d: EventDraft,
    /// Zustand beim Öffnen (Serie: Zustand des ersten Termins) für den Vergleich beim Speichern
    pub orig: EventDraft,
    /// Bei Serien: Abstand zwischen angezeigtem Vorkommen und Serienbeginn
    shift: Duration,
    pub cal_id: String,
    start_t: String,
    end_t: String,
    anchor: Rect,
    pub error: String,
    pub busy: bool,
    confirm_delete: bool,
    pick_off: [i32; 3],
    focus_title: bool,
}

#[derive(PartialEq)]
enum Action {
    None,
    Close,
    Save,
    Delete,
}

pub(crate) fn fmt_t(n: NaiveDateTime) -> String {
    n.format("%H:%M").to_string()
}

impl Editor {
    pub fn new_event(
        cal_id: String,
        start: NaiveDateTime,
        end: NaiveDateTime,
        all_day: bool,
        anchor: Rect,
    ) -> Self {
        let d = EventDraft::new(start, end, all_day);
        Editor {
            existing: None,
            read_only: None,
            start_t: fmt_t(d.start),
            end_t: fmt_t(d.end),
            orig: d.clone(),
            d,
            shift: Duration::zero(),
            cal_id,
            anchor,
            error: String::new(),
            busy: false,
            confirm_delete: false,
            pick_off: [0; 3],
            focus_title: true,
        }
    }

    pub fn from_occ(app: &App, o: &Occ, anchor: Rect) -> Self {
        let src = &app.srcs[o.src];
        let cal = app.cal(&src.cal_id);
        let series = ical::draft_from(&src.ev);
        let mut d = ical::draft_from(app.event_of(o));
        let mut shift = Duration::zero();
        let mut read_only = None;
        let mut existing = None;
        if o.ov.is_some() {
            read_only = Some(
                "Einzeln geänderter Termin einer Serie. Bitte am iPhone bearbeiten.".to_string(),
            );
        } else {
            // Anzeige = angeklicktes Vorkommen; gespeichert wird relativ zum Serienbeginn
            shift = o.start - series.start;
            d.start = o.start;
            d.end = if o.all_day {
                (o.last_day()).and_time(NaiveTime::MIN)
            } else {
                o.end
            };
        }
        match (cal, src.res) {
            (Some(c), Some(ri)) if c.writable && !c.subscribed && read_only.is_none() => {
                if let Some(r) = app.cache.resources.get(ri) {
                    existing = Some(Existing {
                        href: r.href.clone(),
                        etag: r.etag.clone(),
                        ics: r.ics.clone(),
                    });
                }
            }
            _ if read_only.is_none() => {
                read_only = Some("Dieser Kalender ist schreibgeschützt.".to_string())
            }
            _ => {}
        }
        Editor {
            existing,
            read_only,
            start_t: fmt_t(d.start),
            end_t: fmt_t(d.end),
            orig: series,
            d,
            shift,
            cal_id: src.cal_id.clone(),
            anchor,
            error: String::new(),
            busy: false,
            confirm_delete: false,
            pick_off: [0; 3],
            focus_title: false,
        }
    }

    /// Formularwerte, zurückgerechnet auf den Serienbeginn.
    pub fn draft_for_save(&self) -> EventDraft {
        let mut d = self.d.clone();
        d.start -= self.shift;
        d.end -= self.shift;
        d
    }
}

// ------------------------------------------------------------ Bausteine

fn label_col(ui: &mut Ui, p: &Palette, text: &str) {
    ui.allocate_ui_with_layout(
        vec2(96.0, 24.0),
        Layout::right_to_left(Align::Center),
        |ui| {
            ui.label(RichText::new(text).color(p.dim).font(font(13.5)));
        },
    );
}

pub(crate) fn date_button(ui: &mut Ui, p: &Palette, date: &mut NaiveDate, off: &mut i32) -> bool {
    let mut changed = false;
    ui.menu_button(date.format("%d.%m.%Y").to_string(), |ui| {
        let base = date.with_day(1).unwrap();
        let base = if *off >= 0 {
            base.checked_add_months(Months::new(*off as u32))
        } else {
            base.checked_sub_months(Months::new((-*off) as u32))
        }
        .unwrap_or(base);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "{} {}",
                    theme::MONTHS[base.month0() as usize],
                    base.year()
                ))
                .font(bold(13.0)),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let sz = vec2(26.0, 22.0);
                if crate::views::tb_button(ui, p, sz, "", |pt, r, c| {
                    crate::views::chevron(pt, r.center(), 1.0, c)
                }) {
                    *off += 1;
                }
                if crate::views::tb_button(ui, p, sz, "", |pt, r, c| {
                    crate::views::chevron(pt, r.center(), -1.0, c)
                }) {
                    *off -= 1;
                }
            });
        });
        let (rect, _) = ui.allocate_exact_size(vec2(224.0, 176.0), Sense::hover());
        if let Some(d) = month_grid(
            ui,
            rect,
            base.year(),
            base.month(),
            p,
            Some(*date),
            true,
            true,
        ) {
            *date = d;
            *off = 0;
            changed = true;
            ui.close();
        }
    });
    changed
}

/// Zeitfeld "HH:MM"; Pfeil hoch/runter ändert um 15 Minuten. Liefert true bei Änderung.
pub(crate) fn time_field(ui: &mut Ui, text: &mut String, dt: &mut NaiveDateTime) -> bool {
    let r = ui.add(
        egui::TextEdit::singleline(text)
            .desired_width(56.0)
            .font(font(14.0)),
    );
    let mut changed = false;
    if r.has_focus() {
        let (up, down) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
            )
        });
        if up || down {
            *dt += Duration::minutes(if up { 15 } else { -15 });
            *text = fmt_t(*dt);
            changed = true;
        }
    }
    if r.changed() {
        if let Ok(t) = NaiveTime::parse_from_str(text.trim(), "%H:%M") {
            *dt = dt.date().and_time(t);
            changed = true;
        }
    }
    if r.lost_focus() {
        *text = fmt_t(*dt);
    }
    changed
}

fn alert_label(m: i64, all_day: bool) -> String {
    let n = |v: i64, one: &str, many: &str| {
        if v == 1 {
            format!("1 {one} vorher")
        } else {
            format!("{v} {many} vorher")
        }
    };
    if all_day {
        return match m {
            -540 => "Am Tag des Ereignisses (9:00)".into(),
            900 => "1 Tag vorher (9:00)".into(),
            2340 => "2 Tage vorher (9:00)".into(),
            9540 => "1 Woche vorher (9:00)".into(),
            _ => format!("{m} Minuten vor Beginn"),
        };
    }
    match m {
        0 => "Zum Zeitpunkt des Ereignisses".into(),
        m if m < 0 => format!("{} Minuten nach Beginn", -m),
        m if m % 10080 == 0 => n(m / 10080, "Woche", "Wochen"),
        m if m % 1440 == 0 => n(m / 1440, "Tag", "Tage"),
        m if m % 60 == 0 => n(m / 60, "Stunde", "Stunden"),
        m => n(m, "Minute", "Minuten"),
    }
}

fn alert_options(all_day: bool, current: Option<i64>) -> Vec<(Option<i64>, String)> {
    let base: &[i64] = if all_day {
        &[-540, 900, 2340, 9540]
    } else {
        &[0, 5, 10, 15, 30, 60, 120, 1440, 2880, 10080]
    };
    let mut v: Vec<(Option<i64>, String)> = vec![(None, "Keine".into())];
    v.extend(base.iter().map(|&m| (Some(m), alert_label(m, all_day))));
    if let Some(c) = current {
        if !base.contains(&c) {
            v.push((Some(c), alert_label(c, all_day)));
        }
    }
    v
}

fn travel_label(m: u32) -> String {
    match m {
        0 => "Keine".into(),
        60 => "1 Stunde".into(),
        90 => "1,5 Stunden".into(),
        120 => "2 Stunden".into(),
        m if m % 60 == 0 => format!("{} Stunden", m / 60),
        m => format!("{m} Minuten"),
    }
}

fn repeat_label(r: &Repeat) -> &'static str {
    match r {
        Repeat::None => "Nie",
        Repeat::Daily => "Täglich",
        Repeat::Weekly => "Wöchentlich",
        Repeat::Biweekly => "Alle 2 Wochen",
        Repeat::Monthly => "Monatlich",
        Repeat::Yearly => "Jährlich",
        Repeat::Custom(..) => "Benutzerdefiniert …",
        Repeat::Unchanged => "Eigene Regel (behalten)",
    }
}

fn freq_label(f: Freq, n: u32) -> &'static str {
    match (f, n == 1) {
        (Freq::Daily, true) => "Tag",
        (Freq::Daily, false) => "Tage",
        (Freq::Weekly, true) => "Woche",
        (Freq::Weekly, false) => "Wochen",
        (Freq::Monthly, true) => "Monat",
        (Freq::Monthly, false) => "Monate",
        (Freq::Yearly, true) => "Jahr",
        (Freq::Yearly, false) => "Jahre",
    }
}

// ------------------------------------------------------------ Fenster

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(mut ed) = app.editor.take() else {
        return;
    };
    let p = app.pal;
    let cals = app.writable_calendars();
    let cal = app.cal(&ed.cal_id).cloned();
    let cal_color = cal.as_ref().map(|c| theme::rgb(c.color)).unwrap_or(p.blue);
    let cal_name = cal.as_ref().map(|c| c.name.clone()).unwrap_or_default();

    let screen = ctx.content_rect();
    let (w, est_h) = (344.0, 470.0);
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
    egui::Window::new("event_editor")
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .fixed_pos(pos2(x, y))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(w - 32.0);
            action = editor_ui(&mut ed, ui, &p, &cals, &cal_name, cal_color);
        });
    if action == Action::None && !ed.busy && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        action = Action::Close;
    }
    // Klick außerhalb des Popovers (auf Kalenderfläche/Seitenleiste/Toolbar) = Abbrechen.
    // Klicks im Fenster selbst (Order::Middle) und in Menüs/Popups (Foreground) zählen nicht.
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
    app.editor = Some(ed);
    match action {
        Action::None => {}
        Action::Close => app.editor = None,
        Action::Save => app.save_editor(ctx),
        Action::Delete => app.delete_editor(ctx),
    }
}

fn editor_ui(
    ed: &mut Editor,
    ui: &mut Ui,
    p: &Palette,
    cals: &[crate::store::CalendarInfo],
    cal_name: &str,
    cal_color: Color32,
) -> Action {
    let mut action = Action::None;
    let ro = ed.read_only.is_some();
    let busy = ed.busy;
    ui.add_enabled_ui(!busy, |ui| {
        ui.add_enabled_ui(!ro, |ui| {
            // Titel + Kalenderfarbe: beide in einem 30 px hohen Band, vertikal zentriert
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 30.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    let w = ui.available_width() - 56.0;
                    let te = egui::TextEdit::singleline(&mut ed.d.summary)
                        .font(bold(18.0))
                        .hint_text(RichText::new("Neuer Termin").color(p.dim))
                        .frame(egui::Frame::NONE)
                        .align(egui::Align2::LEFT_CENTER)
                        .desired_width(w);
                    let r = ui.add(te);
                    if ed.focus_title {
                        r.request_focus();
                        ed.focus_title = false;
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        action = Action::Save;
                    }
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), 30.0),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            if ed.existing.is_none() && !ro {
                                egui::ComboBox::from_id_salt("calpick")
                                    .width(30.0)
                                    .selected_text(RichText::new("●").color(cal_color).size(17.0))
                                    .show_ui(ui, |ui| {
                                        for c in cals {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new("●").color(theme::rgb(c.color)),
                                                );
                                                if ui
                                                    .selectable_label(ed.cal_id == c.id, &c.name)
                                                    .clicked()
                                                {
                                                    ed.cal_id = c.id.clone();
                                                }
                                            });
                                        }
                                    });
                            } else {
                                ui.label(RichText::new("●").color(cal_color).size(17.0))
                                    .on_hover_text(cal_name);
                            }
                        },
                    );
                },
            );
            ui.add(
                egui::TextEdit::singleline(&mut ed.d.location)
                    .hint_text(RichText::new("Ort oder Videoanruf hinzufügen").color(p.dim))
                    .frame(egui::Frame::NONE)
                    .desired_width(f32::INFINITY),
            );
            ui.separator();

            // Ganztägig
            ui.horizontal(|ui| {
                label_col(ui, p, "Ganztägig");
                let before = ed.d.all_day;
                ui.checkbox(&mut ed.d.all_day, "");
                if ed.d.all_day != before {
                    if ed.d.all_day {
                        ed.d.end = ed.d.end.date().and_time(NaiveTime::MIN);
                        ed.d.start = ed.d.start.date().and_time(NaiveTime::MIN);
                        if !alert_options(true, None)
                            .iter()
                            .any(|(m, _)| *m == ed.d.alert)
                        {
                            ed.d.alert = None;
                        }
                        ed.d.travel_min = 0;
                    } else {
                        let day = ed.d.start.date();
                        ed.d.start = day.and_hms_opt(10, 0, 0).unwrap();
                        ed.d.end =
                            ed.d.end
                                .date()
                                .and_hms_opt(11, 0, 0)
                                .unwrap()
                                .max(ed.d.start + Duration::hours(1));
                        if !alert_options(false, None)
                            .iter()
                            .any(|(m, _)| *m == ed.d.alert)
                        {
                            ed.d.alert = None;
                        }
                    }
                    ed.start_t = fmt_t(ed.d.start);
                    ed.end_t = fmt_t(ed.d.end);
                }
            });

            // Beginnt
            ui.horizontal(|ui| {
                label_col(ui, p, "Beginnt");
                let old = ed.d.start;
                let mut day = old.date();
                if date_button(ui, p, &mut day, &mut ed.pick_off[0]) {
                    ed.d.start = day.and_time(old.time());
                }
                if !ed.d.all_day {
                    let mut s = ed.d.start;
                    if time_field(ui, &mut ed.start_t, &mut s) {
                        ed.d.start = s;
                    }
                }
                if ed.d.start != old {
                    // Dauer beibehalten
                    ed.d.end += ed.d.start - old;
                    ed.end_t = fmt_t(ed.d.end);
                }
            });
            // Endet
            ui.horizontal(|ui| {
                label_col(ui, p, "Endet");
                let old = ed.d.end;
                let mut day = old.date();
                if date_button(ui, p, &mut day, &mut ed.pick_off[1]) {
                    ed.d.end = day.and_time(old.time());
                }
                if !ed.d.all_day {
                    let mut e = ed.d.end;
                    if time_field(ui, &mut ed.end_t, &mut e) {
                        ed.d.end = e;
                    }
                }
                // Nicht während des Tippens korrigieren ("14:4" auf dem Weg zu "14:45")
                if ed.d.end < ed.d.start && !ui.memory(|m| m.focused().is_some()) {
                    ed.d.end = ed.d.start;
                    ed.end_t = fmt_t(ed.d.end);
                }
            });

            // Wiederholen
            ui.horizontal(|ui| {
                label_col(ui, p, "Wiederholen");
                egui::ComboBox::from_id_salt("repeat")
                    .selected_text(repeat_label(&ed.d.repeat))
                    .show_ui(ui, |ui| {
                        let mut opts = vec![
                            Repeat::None,
                            Repeat::Daily,
                            Repeat::Weekly,
                            Repeat::Biweekly,
                            Repeat::Monthly,
                            Repeat::Yearly,
                        ];
                        let custom = match &ed.d.repeat {
                            Repeat::Custom(f, n) => Repeat::Custom(*f, *n),
                            _ => Repeat::Custom(Freq::Daily, 3),
                        };
                        opts.push(custom);
                        if ed.orig.repeat == Repeat::Unchanged {
                            opts.push(Repeat::Unchanged);
                        }
                        for o in opts {
                            let sel = std::mem::discriminant(&ed.d.repeat)
                                == std::mem::discriminant(&o)
                                && ed.d.repeat == o
                                || matches!(
                                    (&ed.d.repeat, &o),
                                    (Repeat::Custom(..), Repeat::Custom(..))
                                );
                            if ui.selectable_label(sel, repeat_label(&o)).clicked() {
                                ed.d.repeat = o;
                            }
                        }
                    });
            });
            if let Repeat::Custom(f, n) = ed.d.repeat.clone() {
                ui.horizontal(|ui| {
                    label_col(ui, p, "Alle");
                    let (mut f2, mut n2) = (f, n);
                    ui.add(egui::DragValue::new(&mut n2).range(1..=99));
                    egui::ComboBox::from_id_salt("freq")
                        .selected_text(freq_label(f2, n2))
                        .show_ui(ui, |ui| {
                            for fr in [Freq::Daily, Freq::Weekly, Freq::Monthly, Freq::Yearly] {
                                ui.selectable_value(&mut f2, fr, freq_label(fr, n2));
                            }
                        });
                    ed.d.repeat = Repeat::Custom(f2, n2);
                });
            }
            if !matches!(ed.d.repeat, Repeat::None | Repeat::Unchanged) {
                ui.horizontal(|ui| {
                    label_col(ui, p, "Wiederholung endet");
                    let label = match ed.d.repeat_end {
                        RepeatEnd::Never => "Nie".to_string(),
                        RepeatEnd::On(_) => "Am Datum".to_string(),
                        RepeatEnd::After(_) => "Nach Anzahl".to_string(),
                    };
                    egui::ComboBox::from_id_salt("rend")
                        .selected_text(label)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(ed.d.repeat_end == RepeatEnd::Never, "Nie")
                                .clicked()
                            {
                                ed.d.repeat_end = RepeatEnd::Never;
                            }
                            if ui
                                .selectable_label(
                                    matches!(ed.d.repeat_end, RepeatEnd::On(_)),
                                    "Am Datum",
                                )
                                .clicked()
                            {
                                ed.d.repeat_end =
                                    RepeatEnd::On(ed.d.start.date() + Duration::days(365));
                            }
                            if ui
                                .selectable_label(
                                    matches!(ed.d.repeat_end, RepeatEnd::After(_)),
                                    "Nach Anzahl",
                                )
                                .clicked()
                            {
                                ed.d.repeat_end = RepeatEnd::After(10);
                            }
                        });
                    match &mut ed.d.repeat_end {
                        RepeatEnd::On(day) => {
                            date_button(ui, p, day, &mut ed.pick_off[2]);
                        }
                        RepeatEnd::After(n) => {
                            ui.add(egui::DragValue::new(n).range(1..=999).suffix(" Mal"));
                        }
                        RepeatEnd::Never => {}
                    }
                });
            }

            // Wegzeit
            if !ed.d.all_day {
                ui.horizontal(|ui| {
                    label_col(ui, p, "Wegzeit");
                    let mut opts = vec![0u32, 5, 15, 30, 60, 90, 120];
                    if !opts.contains(&ed.d.travel_min) {
                        opts.push(ed.d.travel_min);
                    }
                    egui::ComboBox::from_id_salt("travel")
                        .selected_text(travel_label(ed.d.travel_min))
                        .show_ui(ui, |ui| {
                            for m in opts {
                                ui.selectable_value(&mut ed.d.travel_min, m, travel_label(m));
                            }
                        });
                });
            }

            // Hinweis (Erinnerung)
            ui.horizontal(|ui| {
                label_col(ui, p, "Hinweis");
                let opts = alert_options(ed.d.all_day, ed.d.alert);
                let cur = opts
                    .iter()
                    .find(|(m, _)| *m == ed.d.alert)
                    .map(|(_, l)| l.clone())
                    .unwrap_or_default();
                egui::ComboBox::from_id_salt("alert")
                    .selected_text(cur)
                    .show_ui(ui, |ui| {
                        for (m, l) in opts {
                            ui.selectable_value(&mut ed.d.alert, m, l);
                        }
                    });
            });
        });

        ui.separator();
        // Teilnehmer: Einladungen laufen über iTIP und sind noch nicht umgesetzt
        ui.add_enabled(
            false,
            egui::Label::new(RichText::new("Teilnehmer hinzufügen").color(p.dim)),
        )
        .on_disabled_hover_text("Einladungen sind noch nicht unterstützt");
        ui.separator();

        ui.add_enabled_ui(!ro, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut ed.d.notes)
                    .hint_text(RichText::new("Notizen hinzufügen").color(p.dim))
                    .frame(egui::Frame::NONE)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
            ui.add(
                egui::TextEdit::singleline(&mut ed.d.url)
                    .hint_text(RichText::new("URL hinzufügen").color(p.dim))
                    .frame(egui::Frame::NONE)
                    .desired_width(f32::INFINITY),
            );
        });
    });

    if let Some(msg) = &ed.read_only {
        ui.add_space(2.0);
        ui.label(RichText::new(msg).color(p.dim).font(font(12.5)));
    } else if ed.existing.is_some() && ed.d.repeat != Repeat::None {
        ui.add_space(2.0);
        ui.label(
            RichText::new("Änderungen gelten für die ganze Serie.")
                .color(p.dim)
                .font(font(12.5)),
        );
    }
    if !ed.error.is_empty() {
        ui.colored_label(p.red, &ed.error);
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if ed.busy {
            ui.spinner();
            ui.label(RichText::new("Speichere …").color(p.dim));
            return;
        }
        if ed.existing.is_some() && !ro {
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
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ro {
                if ui.button("Schließen").clicked() {
                    action = Action::Close;
                }
            } else {
                let label = if ed.existing.is_some() {
                    "Fertig"
                } else {
                    "Hinzufügen"
                };
                if ui
                    .add(egui::Button::new(RichText::new(label).color(Color32::WHITE)).fill(p.blue))
                    .clicked()
                {
                    action = Action::Save;
                }
                if ui.button("Abbrechen").clicked() {
                    action = Action::Close;
                }
            }
        });
    });
    action
}
