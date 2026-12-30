#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod caldav;
mod editor;
mod holidays;
mod ical;
mod reminder;
mod search;
mod store;
mod sun;
mod theme;
mod views;

use caldav::SyncOutput;
use chrono::{
    Datelike, Duration, Local, Months, NaiveDate, NaiveDateTime, NaiveTime, Timelike, Utc,
};
use egui::{Color32, RichText};
use ical::VEvent;
use std::collections::HashSet;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration as StdDuration, Instant};
use store::{Appearance, Cache, CalendarInfo, Config};
use theme::Palette;

pub struct Src {
    pub cal_id: String,
    /// Index in `cache.resources` (None bei den eingebauten Feiertagen)
    pub res: Option<usize>,
    pub ev: VEvent,
    pub overrides: Vec<VEvent>,
}

#[derive(Clone)]
pub struct Occ {
    pub src: usize,
    pub ov: Option<usize>,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub all_day: bool,
    pub title: String,
    pub color: Color32,
    pub subscribed: bool,
    pub travel_min: u32,
    pub todo: bool,
    pub done: bool,
}

impl Occ {
    /// Letzter Tag, den der Termin berührt (Ende ist exklusiv).
    pub fn last_day(&self) -> NaiveDate {
        if self.end > self.start {
            (self.end - Duration::seconds(1)).date()
        } else {
            self.start.date()
        }
    }
    pub fn touches(&self, d: NaiveDate) -> bool {
        self.start.date() <= d && self.last_day() >= d
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Day,
    Week,
    Month,
    Year,
}

enum Msg {
    Synced {
        user: String,
        res: Result<SyncOutput, String>,
    },
    Saved(Result<(), String>),
    Login {
        user: String,
        pass: String,
        res: Result<(), String>,
    },
}

#[derive(Default)]
struct SettingsState {
    open: bool,
    user: String,
    pass: String,
    error: String,
    busy: bool,
}

pub struct App {
    pub cfg: Config,
    pub cache: Cache,
    pub srcs: Vec<Src>,
    pub builtin: CalendarInfo,
    pub pal: Palette,
    applied_dark: Option<bool>,
    pub view: View,
    pub focus: NaiveDate,
    pub mini: NaiveDate,
    pub scrolled: bool,
    pub editor: Option<editor::Editor>,
    pub search: search::Search,
    pub reminder: Option<reminder::RemEditor>,
    occ: Vec<Occ>,
    occ_key: Option<(NaiveDateTime, NaiveDateTime, u64)>,
    version: u64,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    pub syncing: bool,
    /// Während eines laufenden Syncs angefordert: danach gleich nochmal
    sync_again: bool,
    pub status: String,
    pub status_is_error: bool,
    last_sync: Instant,
    settings: SettingsState,
    pub wheel_acc: f32,
    pub wheel_last: Instant,
    pub ms_cur: f32,
    pub ms_target: f32,
    pub ms_frame: u64,
    pub ms_jump: bool,
    pub ms_title: NaiveDate,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::setup(&cc.egui_ctx);
        cc.egui_ctx.set_theme(egui::ThemePreference::Dark);
        let cfg = store::load_config();
        let cache = store::load_cache();
        let (tx, rx) = channel();
        let today = Local::now().date_naive();
        let mut app = App {
            settings: SettingsState {
                user: cfg.username.clone(),
                ..Default::default()
            },
            cfg,
            cache,
            srcs: vec![],
            builtin: CalendarInfo {
                id: holidays::BUILTIN_ID.into(),
                name: "Österreichische Feiertage".into(),
                color: [175, 82, 222],
                url: String::new(),
                writable: false,
                subscribed: true,
                todo: false,
            },
            pal: Palette::dark(),
            applied_dark: None,
            view: View::Month,
            focus: today,
            mini: today.with_day(1).unwrap(),
            scrolled: false,
            editor: None,
            search: Default::default(),
            reminder: None,
            occ: vec![],
            occ_key: None,
            version: 0,
            tx,
            rx,
            syncing: false,
            sync_again: false,
            status: String::new(),
            status_is_error: false,
            last_sync: Instant::now(),
            wheel_acc: 0.0,
            wheel_last: Instant::now(),
            ms_cur: 0.0,
            ms_target: 0.0,
            ms_frame: 0,
            ms_jump: false,
            ms_title: today.with_day(1).unwrap(),
        };
        #[cfg(debug_assertions)]
        {
            // nur für Screenshot-Tests in Debug-Builds
            if let Ok(v) = std::env::var("APFEL_VIEW") {
                app.view = match v.as_str() {
                    "day" => View::Day,
                    "week" => View::Week,
                    "year" => View::Year,
                    _ => View::Month,
                };
            }
            if let Ok(d) = std::env::var("APFEL_DATE") {
                if let Ok(d) = NaiveDate::parse_from_str(&d, "%Y-%m-%d") {
                    app.goto(d);
                }
            }
        }
        app.rebuild();
        #[cfg(debug_assertions)]
        if let Ok(q) = std::env::var("APFEL_SEARCH") {
            app.search.q = q;
            app.search.start();
        }
        #[cfg(debug_assertions)]
        if let Ok(v) = std::env::var("APFEL_EDITOR") {
            // Screenshot-Test: "new" öffnet einen neuen Termin, "first" den ersten Termin des Fokustags
            let ctx = cc.egui_ctx.clone();
            let _ = ctx;
            let day = app.focus;
            if v == "new" {
                app.new_event(
                    day.and_hms_opt(10, 0, 0).unwrap(),
                    day.and_hms_opt(11, 0, 0).unwrap(),
                    false,
                    egui::Rect::from_min_size(egui::pos2(500.0, 200.0), egui::vec2(10.0, 10.0)),
                );
            } else {
                let occs = app.occs_for(
                    day.and_time(NaiveTime::MIN),
                    (day + Duration::days(1)).and_time(NaiveTime::MIN),
                );
                if let Some(o) = occs.into_iter().find(|o| !o.subscribed) {
                    app.open_event(
                        &o,
                        egui::Rect::from_min_size(egui::pos2(500.0, 200.0), egui::vec2(10.0, 10.0)),
                    );
                }
            }
        }
        if let Some(t) = &app.cache.synced_at {
            app.status = format!("Zuletzt synchronisiert: {t}");
        }
        if app.credentials().is_some() {
            app.start_sync(&cc.egui_ctx);
        } else {
            app.settings.open = true;
        }
        app
    }

    fn credentials(&self) -> Option<(String, String)> {
        if self.cfg.username.is_empty() {
            return None;
        }
        store::get_password(&self.cfg.username).map(|p| (self.cfg.username.clone(), p))
    }

    fn rebuild(&mut self) {
        self.srcs.clear();
        let mut sources: Vec<(String, Option<usize>, String)> = self
            .cache
            .resources
            .iter()
            .enumerate()
            .map(|(i, r)| (r.calendar_id.clone(), Some(i), r.ics.clone()))
            .collect();
        if self.cfg.holidays {
            let y = Local::now().year();
            sources.push((
                holidays::BUILTIN_ID.into(),
                None,
                holidays::austria_ics(y - 2, y + 4),
            ));
        }
        for (cal_id, res, ics) in sources {
            let mut bases = vec![];
            let mut ovs = vec![];
            for ev in ical::parse_events(&ics) {
                if ev.recurrence_id.is_some() {
                    ovs.push(ev)
                } else {
                    bases.push(ev)
                }
            }
            let mut used = vec![false; ovs.len()];
            for b in bases {
                let mine: Vec<VEvent> = ovs
                    .iter()
                    .enumerate()
                    .filter(|(_, o)| o.uid == b.uid)
                    .map(|(i, o)| {
                        used[i] = true;
                        o.clone()
                    })
                    .collect();
                self.srcs.push(Src {
                    cal_id: cal_id.clone(),
                    res,
                    ev: b,
                    overrides: mine,
                });
            }
            for (i, o) in ovs.into_iter().enumerate() {
                if !used[i] {
                    self.srcs.push(Src {
                        cal_id: cal_id.clone(),
                        res,
                        ev: o,
                        overrides: vec![],
                    });
                }
            }
        }
        self.version += 1;
    }

    pub fn cal(&self, id: &str) -> Option<&CalendarInfo> {
        if id == holidays::BUILTIN_ID {
            return Some(&self.builtin);
        }
        self.cache.calendars.iter().find(|c| c.id == id)
    }

    /// Alle Kalender in Anzeigereihenfolge (iCloud, dann eingebaute).
    pub fn all_calendars(&self) -> Vec<CalendarInfo> {
        let mut v = self.cache.calendars.clone();
        if self.cfg.holidays {
            v.push(self.builtin.clone());
        }
        v
    }

    pub fn event_of(&self, o: &Occ) -> &VEvent {
        let s = &self.srcs[o.src];
        match o.ov {
            Some(i) => &s.overrides[i],
            None => &s.ev,
        }
    }

    pub fn occs_for(&mut self, from: NaiveDateTime, to: NaiveDateTime) -> Vec<Occ> {
        let key = (from, to, self.version);
        if self.occ_key != Some(key) {
            self.occ = self.compute(from, to);
            self.occ_key = Some(key);
        }
        self.occ.clone()
    }

    pub(crate) fn compute(&self, from: NaiveDateTime, to: NaiveDateTime) -> Vec<Occ> {
        let hidden: HashSet<&str> = self.cfg.hidden.iter().map(|s| s.as_str()).collect();
        let mut out = vec![];
        for (si, src) in self.srcs.iter().enumerate() {
            if hidden.contains(src.cal_id.as_str()) {
                continue;
            }
            let Some(cal) = self.cal(&src.cal_id) else {
                continue;
            };
            if cal.todo && hidden.contains(store::REMINDERS_ID) {
                continue;
            }
            let color = theme::rgb(cal.color);
            let mk = |ev: &VEvent, ov: Option<usize>, s, e| Occ {
                src: si,
                ov,
                start: s,
                end: e,
                all_day: ev.all_day(),
                title: if ev.summary.trim().is_empty() {
                    "(Ohne Titel)".into()
                } else {
                    ev.summary.clone()
                },
                color,
                subscribed: cal.subscribed,
                travel_min: ev.travel_min,
                todo: ev.todo,
                done: ev.done,
            };
            if !src.ev.cancelled {
                for (s, e) in ical::occurrences(&src.ev, from, to) {
                    let replaced = src.overrides.iter().any(|o| {
                        o.recurrence_id.is_some_and(|r| {
                            r.to_local() == s || (r.date_only && r.naive.date() == s.date())
                        })
                    });
                    if !replaced {
                        out.push(mk(&src.ev, None, s, e));
                    }
                }
            }
            for (oi, o) in src.overrides.iter().enumerate() {
                if o.cancelled {
                    continue;
                }
                for (s, e) in ical::occurrences(o, from, to) {
                    out.push(mk(o, Some(oi), s, e));
                }
            }
        }
        out.sort_by(|a, b| (!a.all_day, a.start, &a.title).cmp(&(!b.all_day, b.start, &b.title)));
        out
    }

    pub fn invalidate(&mut self) {
        self.version += 1;
    }

    fn start_sync(&mut self, ctx: &egui::Context) {
        let Some((user, pass)) = self.credentials() else {
            return;
        };
        if self.syncing {
            return;
        }
        self.syncing = true;
        self.sync_again = false;
        self.last_sync = Instant::now();
        let subs = self.cfg.subscriptions.clone();
        let old = self.cache.clone();
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Synced {
                res: caldav::sync_all(&user, &pass, &subs, &old),
                user,
            });
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Synced { user, res } => {
                    self.syncing = false;
                    if user != self.cfg.username {
                        // inzwischen ab- oder umgemeldet: Ergebnis gehört zum alten Konto
                        self.start_sync(ctx);
                        continue;
                    }
                    match res {
                        Ok(out) => {
                            self.cache = out.cache;
                            store::save_cache(&self.cache);
                            self.rebuild();
                            self.status_is_error = !out.warnings.is_empty();
                            self.status = if out.warnings.is_empty() {
                                format!(
                                    "Synchronisiert: {}",
                                    self.cache.synced_at.clone().unwrap_or_default()
                                )
                            } else {
                                out.warnings.join(" · ")
                            };
                        }
                        Err(e) => {
                            self.status_is_error = true;
                            self.status = e;
                        }
                    }
                    if self.sync_again {
                        self.start_sync(ctx);
                    }
                }
                Msg::Saved(res) => match res {
                    Ok(()) => {
                        self.editor = None;
                        self.reminder = None;
                        self.status = "Gespeichert, synchronisiere …".into();
                        self.status_is_error = false;
                        // Ein schon laufender Sync kennt die Änderung evtl. noch nicht
                        self.sync_again = self.syncing;
                        self.start_sync(ctx);
                    }
                    Err(e) => {
                        if let Some(ed) = self.reminder.as_mut() {
                            ed.busy = false;
                            ed.error = e.clone();
                        }
                        if let Some(ed) = self.editor.as_mut() {
                            ed.busy = false;
                            ed.error = e;
                        }
                    }
                },
                Msg::Login { user, pass, res } => {
                    self.settings.busy = false;
                    match res {
                        Ok(()) => match store::set_password(&user, &pass) {
                            Ok(()) => {
                                self.cfg.username = user;
                                store::save_config(&self.cfg);
                                self.settings.pass.clear();
                                self.settings.error.clear();
                                self.settings.open = false;
                                self.start_sync(ctx);
                            }
                            Err(e) => {
                                self.settings.error =
                                    format!("Passwort konnte nicht gespeichert werden: {e}")
                            }
                        },
                        Err(e) => self.settings.error = e,
                    }
                }
            }
        }
    }

    fn effective_dark(&self, ctx: &egui::Context) -> bool {
        match self.cfg.appearance {
            Appearance::Dark => true,
            Appearance::Light => false,
            Appearance::System => ctx
                .system_theme()
                .map(|t| t == egui::Theme::Dark)
                .unwrap_or(true),
            Appearance::Auto => !sun::is_daytime(Utc::now(), self.cfg.lat, self.cfg.lon),
        }
    }

    pub fn navigate(&mut self, dir: i32) {
        let f = self.focus;
        let step = |d: NaiveDate, n: i32| {
            if n >= 0 {
                d.checked_add_months(Months::new(n as u32))
            } else {
                d.checked_sub_months(Months::new((-n) as u32))
            }
            .unwrap_or(d)
        };
        self.focus = match self.view {
            View::Day => f + Duration::days(dir as i64),
            View::Week => f + Duration::days(7 * dir as i64),
            View::Month => step(f, dir),
            View::Year => step(f, 12 * dir),
        };
        self.mini = self.focus.with_day(1).unwrap();
        self.ms_jump = true;
    }

    pub fn goto(&mut self, d: NaiveDate) {
        self.ms_jump = true;
        self.focus = d;
        self.mini = d.with_day(1).unwrap();
    }

    pub fn open_settings(&mut self) {
        self.settings.user = self.cfg.username.clone();
        self.settings.open = true;
    }

    pub fn trigger_sync(&mut self, ctx: &egui::Context) {
        self.start_sync(ctx);
    }

    pub fn toggle_theme(&mut self, ctx: &egui::Context) {
        let dark = self.effective_dark(ctx);
        self.cfg.appearance = if dark {
            Appearance::Light
        } else {
            Appearance::Dark
        };
        store::save_config(&self.cfg);
    }

    // ------------------------------------------------------------ Editor

    /// Kalender, in die man schreiben kann (iCloud, nicht schreibgeschützt).
    pub fn writable_calendars(&self) -> Vec<CalendarInfo> {
        self.cache
            .calendars
            .iter()
            .filter(|c| c.writable && !c.subscribed && !c.todo)
            .cloned()
            .collect()
    }

    pub fn new_event(
        &mut self,
        start: NaiveDateTime,
        end: NaiveDateTime,
        all_day: bool,
        anchor: egui::Rect,
    ) {
        if self.editor_busy() {
            return;
        }
        let cals = self.writable_calendars();
        let Some(cal) = cals
            .iter()
            .find(|c| c.id == self.cfg.last_cal)
            .or(cals.first())
        else {
            self.status_is_error = true;
            self.status = "Kein beschreibbarer Kalender. Bitte unter ⚙ bei iCloud anmelden.".into();
            if self.cfg.username.is_empty() {
                self.open_settings();
            }
            return;
        };
        self.reminder = None;
        self.editor = Some(editor::Editor::new_event(
            cal.id.clone(),
            start,
            end,
            all_day,
            anchor,
        ));
    }

    /// Solange gespeichert wird, bleibt das Popover stehen: das Ergebnis gehört dorthin.
    fn editor_busy(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.busy)
    }

    pub fn open_event(&mut self, o: &Occ, anchor: egui::Rect) {
        if self.editor_busy() {
            return;
        }
        if o.todo {
            self.open_reminder(o, anchor);
            return;
        }
        self.reminder = None;
        self.editor = Some(editor::Editor::from_occ(self, o, anchor));
    }

    pub fn open_reminder(&mut self, o: &Occ, anchor: egui::Rect) {
        if let Some(r) = reminder::RemEditor::from_occ(self, o, anchor) {
            self.editor = None;
            self.reminder = Some(r);
        }
    }

    fn put_async(&mut self, ctx: &egui::Context, url: String, ics: String, etag: String) {
        let Some((user, pass)) = self.credentials() else {
            return;
        };
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let res = caldav::Client::new(&user, &pass)
                .and_then(|c| c.put_event(&url, &ics, Some(&etag)));
            let _ = tx.send(Msg::Saved(res));
            ctx.request_repaint();
        });
    }

    /// Popover „Fertig“.
    pub fn save_reminder(&mut self, ctx: &egui::Context) {
        let Some(ed) = self.reminder.as_mut() else {
            return;
        };
        if ed.d.title.trim().is_empty() {
            ed.d.title = "Erinnerung".into();
        }
        ed.busy = true;
        ed.error.clear();
        let (url, ics, etag) = (ed.href.clone(), ed.ics_for_save(), ed.etag.clone());
        self.put_async(ctx, url, ics, etag);
    }

    pub fn delete_reminder(&mut self, ctx: &egui::Context) {
        let Some(ed) = self.reminder.as_mut() else {
            return;
        };
        ed.busy = true;
        let (url, etag) = (ed.href.clone(), ed.etag.clone());
        self.delete_async(ctx, url, etag);
    }

    fn delete_async(&mut self, ctx: &egui::Context, url: String, etag: String) {
        let Some((user, pass)) = self.credentials() else {
            return;
        };
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let res = caldav::Client::new(&user, &pass).and_then(|c| c.delete_event(&url, &etag));
            let _ = tx.send(Msg::Saved(res));
            ctx.request_repaint();
        });
    }

    fn todo_res(&self, o: &Occ) -> Option<(String, String, String)> {
        let res = self.cache.resources.get(self.srcs.get(o.src)?.res?)?;
        Some((res.href.clone(), res.etag.clone(), res.ics.clone()))
    }

    /// Kontextmenü: Erledigt-Status umschalten (nicht bei Serien).
    pub fn todo_toggle_done(&mut self, o: &Occ, ctx: &egui::Context) {
        let ev = self.event_of(o);
        if ev.rrule.is_some() {
            self.status_is_error = true;
            self.status = "Wiederkehrende Erinnerungen bitte am iPhone abhaken.".into();
            return;
        }
        let mut d = ical::todo_draft(ev);
        d.done = !d.done;
        let Some((href, etag, ics)) = self.todo_res(o) else {
            return;
        };
        self.status = "Speichere …".into();
        self.status_is_error = false;
        self.put_async(ctx, href, ical::update_todo_ics(&ics, &d), etag);
    }

    pub fn todo_delete(&mut self, o: &Occ, ctx: &egui::Context) {
        let Some((href, etag, _)) = self.todo_res(o) else {
            return;
        };
        self.status = "Lösche …".into();
        self.status_is_error = false;
        self.delete_async(ctx, href, etag);
    }

    pub fn save_editor(&mut self, ctx: &egui::Context) {
        let Some((user, pass)) = self.credentials() else {
            if let Some(ed) = self.editor.as_mut() {
                ed.error = "Nicht angemeldet.".into();
            }
            return;
        };
        let cal_url = self
            .cal(
                self.editor
                    .as_ref()
                    .map(|e| e.cal_id.as_str())
                    .unwrap_or(""),
            )
            .map(|c| c.url.clone());
        let Some(ed) = self.editor.as_mut() else {
            return;
        };
        let mut d = ed.draft_for_save();
        if d.summary.trim().is_empty() {
            d.summary = "Neuer Termin".into();
        }
        if !d.all_day && d.end < d.start {
            ed.error = "Das Ende liegt vor dem Beginn.".into();
            return;
        }
        if d.repeat == ical::Repeat::Unchanged && d.start.date() != ed.orig.start.date() {
            ed.error = "Bei dieser Wiederholungsregel lässt sich der Tag hier nicht verschieben. Bitte am iPhone ändern oder eine andere Wiederholung wählen.".into();
            return;
        }
        let (url, ics, etag) = match &ed.existing {
            Some(ex) => (
                ex.href.clone(),
                ical::update_event_ics(&ex.ics, &d, &ed.orig),
                Some(ex.etag.clone()),
            ),
            None => {
                let Some(mut base) = cal_url else {
                    ed.error = "Kalender nicht gefunden.".into();
                    return;
                };
                if !base.ends_with('/') {
                    base.push('/');
                }
                let uid = uuid::Uuid::new_v4().to_string().to_uppercase();
                (
                    format!("{base}{uid}.ics"),
                    ical::new_event_ics(&uid, &d),
                    None,
                )
            }
        };
        ed.busy = true;
        ed.error.clear();
        if ed.existing.is_none() {
            self.cfg.last_cal = ed.cal_id.clone();
            store::save_config(&self.cfg);
        }
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let res = caldav::Client::new(&user, &pass)
                .and_then(|c| c.put_event(&url, &ics, etag.as_deref()));
            let _ = tx.send(Msg::Saved(res));
            ctx.request_repaint();
        });
    }

    pub fn delete_editor(&mut self, ctx: &egui::Context) {
        let Some((user, pass)) = self.credentials() else {
            return;
        };
        let Some(ed) = self.editor.as_mut() else {
            return;
        };
        let Some(ex) = &ed.existing else { return };
        let (url, etag) = (ex.href.clone(), ex.etag.clone());
        ed.busy = true;
        ed.error.clear();
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let res = caldav::Client::new(&user, &pass).and_then(|c| c.delete_event(&url, &etag));
            let _ = tx.send(Msg::Saved(res));
            ctx.request_repaint();
        });
    }

    // ------------------------------------------------------------ Einstellungen

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings.open {
            return;
        }
        let mut open = true;
        let mut do_login = false;
        let mut do_logout = false;
        let mut changed_cfg = false;
        let mut holidays_changed = false;
        egui::Window::new("Einstellungen")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.label(RichText::new("iCloud-Konto").font(theme::bold(15.0)));
                ui.add_space(4.0);
                ui.label("Apple-ID (E-Mail)");
                ui.text_edit_singleline(&mut self.settings.user);
                ui.label("App-spezifisches Passwort");
                ui.add(egui::TextEdit::singleline(&mut self.settings.pass).password(true).hint_text("xxxx-xxxx-xxxx-xxxx"));
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Erstellen unter").color(self.pal.dim));
                    ui.hyperlink_to("account.apple.com", "https://account.apple.com");
                    ui.label(RichText::new("→ Anmeldung und Sicherheit → App-spezifische Passwörter. Dein normales Apple-ID-Passwort funktioniert hier nicht.").color(self.pal.dim));
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let can = !self.settings.busy && !self.settings.user.trim().is_empty() && !self.settings.pass.trim().is_empty();
                    if ui.add_enabled(can, egui::Button::new(if self.settings.busy { "Prüfe …" } else { "Anmelden" })).clicked() {
                        do_login = true;
                    }
                    if !self.cfg.username.is_empty() && ui.button("Abmelden").clicked() {
                        do_logout = true;
                    }
                });
                if !self.settings.error.is_empty() {
                    ui.colored_label(self.pal.red, &self.settings.error);
                }
                ui.separator();
                ui.label(RichText::new("Erscheinungsbild").font(theme::bold(15.0)));
                for (a, t) in [
                    (Appearance::System, "Wie Windows (Standard)"),
                    (Appearance::Auto, "Automatisch: dunkel von Sonnenuntergang bis Sonnenaufgang"),
                    (Appearance::Light, "Immer hell"),
                    (Appearance::Dark, "Immer dunkel"),
                ] {
                    changed_cfg |= ui.radio_value(&mut self.cfg.appearance, a, t).changed();
                }
                ui.horizontal(|ui| {
                    ui.label("Standort für Sonnenzeiten:");
                    changed_cfg |= ui.add(egui::DragValue::new(&mut self.cfg.lat).speed(0.01).range(-90.0..=90.0).suffix("° N")).changed();
                    changed_cfg |= ui.add(egui::DragValue::new(&mut self.cfg.lon).speed(0.01).range(-180.0..=180.0).suffix("° O")).changed();
                    if ui.small_button("Wien").clicked() {
                        self.cfg.lat = 48.2082;
                        self.cfg.lon = 16.3738;
                        changed_cfg = true;
                    }
                });
                ui.separator();
                if ui.checkbox(&mut self.cfg.holidays, "Österreichische Feiertage anzeigen").changed() {
                    changed_cfg = true;
                    holidays_changed = true;
                }
            });
        if !open {
            self.settings.open = false;
        }
        if changed_cfg {
            store::save_config(&self.cfg);
        }
        if holidays_changed {
            self.rebuild();
        }
        if do_logout {
            store::delete_password(&self.cfg.username);
            self.cfg.username.clear();
            self.cache = Cache::default();
            store::save_cache(&self.cache);
            store::save_config(&self.cfg);
            self.rebuild();
            self.status = "Abgemeldet".into();
            self.status_is_error = false;
        }
        if do_login {
            self.settings.busy = true;
            self.settings.error.clear();
            let (user, pass) = (
                self.settings.user.trim().to_string(),
                self.settings.pass.trim().to_string(),
            );
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                let res = caldav::Client::new(&user, &pass)
                    .and_then(|c| c.discover())
                    .map(|_| ());
                let _ = tx.send(Msg::Login { user, pass, res });
                ctx.request_repaint();
            });
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);

        let dark = self.effective_dark(&ctx);
        if self.applied_dark != Some(dark) {
            self.pal = if dark {
                Palette::dark()
            } else {
                Palette::light()
            };
            theme::apply_visuals(&ctx, &self.pal);
            self.applied_dark = Some(dark);
        }
        if self.last_sync.elapsed() > StdDuration::from_secs(600) {
            self.start_sync(&ctx);
        }
        // Sonnenzeiten und Auto-Sync gelegentlich neu prüfen, ohne Dauer-Repaint
        ctx.request_repaint_after(StdDuration::from_secs(30));

        if !ctx.egui_wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                self.navigate(-1);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                self.navigate(1);
            }
        }
        // Ctrl+Alt+S: Seitenleiste (wie Cmd+Option+S am Mac); Ctrl+N: neuer Termin
        if ctx.input(|i| i.modifiers.command && i.modifiers.alt && i.key_pressed(egui::Key::S)) {
            self.cfg.sidebar_open = !self.cfg.sidebar_open;
            store::save_config(&self.cfg);
        }
        if ctx.input(|i| i.modifiers.command && !i.modifiers.alt && i.key_pressed(egui::Key::N))
            && self.editor.is_none()
        {
            let now = Local::now().naive_local();
            let start = self
                .focus
                .and_time(NaiveTime::from_hms_opt((now.hour() + 1).min(23), 0, 0).unwrap());
            self.new_event(
                start,
                start + Duration::hours(1),
                false,
                egui::Rect::from_min_size(egui::pos2(420.0, 80.0), egui::vec2(10.0, 10.0)),
            );
        }

        views::sidebar(self, ui);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(self.pal.bg)
                    .inner_margin(egui::Margin {
                        left: 16,
                        right: 16,
                        top: 12,
                        bottom: 8,
                    }),
            )
            .show(ui, |ui| {
                views::toolbar(self, ui);
                match self.view {
                    View::Month => views::month_view(self, ui),
                    View::Week => views::time_view(self, ui, 7),
                    View::Day => views::time_view(self, ui, 1),
                    View::Year => views::year_view(self, ui),
                }
            });

        self.settings_window(&ctx);
        search::show(self, &ctx);
        editor::show(self, &ctx);
        reminder::show(self, &ctx);
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Kalender")
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon256.png"))
                    .expect("Icon"),
            )
            .with_inner_size([1180.0, 780.0])
            .with_min_inner_size([880.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Kalender",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
