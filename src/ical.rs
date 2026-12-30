//! Minimaler iCalendar-Parser (VEVENT) inkl. Wiederholungsregeln, plus Schreiben von Events.

use chrono::{
    Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc, Weekday,
};
use chrono_tz::Tz;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zone {
    Floating,
    Utc,
    Named(Tz),
}

/// Zeitwert aus einem iCal-Property (Datum, UTC, Zeitzone oder "floating").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DtVal {
    pub naive: NaiveDateTime,
    pub zone: Zone,
    pub date_only: bool,
}

impl DtVal {
    /// Wandzeit in der lokalen Zeitzone des Rechners.
    pub fn to_local(&self) -> NaiveDateTime {
        match self.zone {
            Zone::Floating => self.naive,
            Zone::Utc => Utc
                .from_utc_datetime(&self.naive)
                .with_timezone(&Local)
                .naive_local(),
            Zone::Named(tz) => match tz.from_local_datetime(&self.naive).earliest() {
                Some(dt) => dt.with_timezone(&Local).naive_local(),
                None => self.naive,
            },
        }
    }
    fn with_naive(&self, naive: NaiveDateTime) -> DtVal {
        DtVal { naive, ..*self }
    }
}

#[derive(Clone, Debug)]
pub struct Prop {
    pub name: String,
    pub params: Vec<(String, String)>,
    pub value: String,
}

impl Prop {
    fn param(&self, key: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Clone, Debug)]
pub struct RRule {
    pub freq: Freq,
    pub interval: u32,
    pub count: Option<u32>,
    pub until: Option<DtVal>,
    pub byday: Vec<(i32, Weekday)>,
    pub bymonthday: Vec<i32>,
    pub bymonth: Vec<u32>,
    /// n-ter Treffer je Periode, z. B. -1 = letzter Werktag im Monat
    pub bysetpos: Vec<i32>,
    /// Wochenbeginn (zählt nur bei "alle n Wochen")
    pub wkst: Weekday,
}

#[derive(Clone, Debug)]
pub struct VEvent {
    pub uid: String,
    pub summary: String,
    pub location: String,
    pub description: String,
    pub start: DtVal,
    pub duration: Duration,
    pub rrule: Option<RRule>,
    pub exdates: Vec<DtVal>,
    pub recurrence_id: Option<DtVal>,
    pub cancelled: bool,
    pub url: String,
    /// Wegzeit in Minuten (X-APPLE-TRAVEL-DURATION)
    pub travel_min: u32,
    /// Erinnerung: Minuten vor Beginn (negativ = nach Beginn), nur relative Trigger
    pub alarm_min: Option<i64>,
    /// Erinnerung (VTODO) statt Termin
    pub todo: bool,
    pub done: bool,
}

impl VEvent {
    pub fn all_day(&self) -> bool {
        self.start.date_only
    }
}

// ---------------------------------------------------------------- Parser

pub fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let line = raw.trim_end_matches('\r');
        if (line.starts_with(' ') || line.starts_with('\t')) && !out.is_empty() {
            out.last_mut().unwrap().push_str(&line[1..]);
        } else {
            out.push(line.to_string());
        }
    }
    out
}

fn split_outside_quotes(s: &str, sep: char) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut in_q = false;
    for c in s.chars() {
        if c == '"' {
            in_q = !in_q;
            parts.last_mut().unwrap().push(c);
        } else if c == sep && !in_q {
            parts.push(String::new());
        } else {
            parts.last_mut().unwrap().push(c);
        }
    }
    parts
}

pub fn parse_prop(line: &str) -> Option<Prop> {
    let mut in_q = false;
    let mut colon = None;
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_q = !in_q,
            ':' if !in_q => {
                colon = Some(i);
                break;
            }
            _ => {}
        }
    }
    let colon = colon?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let mut parts = split_outside_quotes(head, ';');
    let name = parts.remove(0).to_ascii_uppercase();
    let params = parts
        .into_iter()
        .filter_map(|p| {
            let (k, v) = p.split_once('=')?;
            Some((k.to_ascii_uppercase(), v.trim_matches('"').to_string()))
        })
        .collect();
    Some(Prop {
        name,
        params,
        value: value.to_string(),
    })
}

pub fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn parse_datetime_str(v: &str) -> Option<(NaiveDateTime, bool, bool)> {
    // (naive, is_utc, date_only)
    let v = v.trim();
    if v.len() == 8 {
        let d = NaiveDate::parse_from_str(v, "%Y%m%d").ok()?;
        return Some((d.and_time(NaiveTime::MIN), false, true));
    }
    let utc = v.ends_with('Z');
    let v = v.trim_end_matches('Z');
    let dt = NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S").ok()?;
    Some((dt, utc, false))
}

/// Zeitzonen-ID: IANA-Name, auch mit Präfix ("/mozilla.org/…/Europe/Vienna"), oder
/// einer der gängigen Windows-Namen aus Outlook-Einladungen.
fn parse_tzid(id: &str) -> Option<Tz> {
    let id = id.trim();
    if let Ok(tz) = id.parse::<Tz>() {
        return Some(tz);
    }
    let parts: Vec<&str> = id.split('/').collect();
    for n in [3, 2] {
        if parts.len() > n {
            if let Ok(tz) = parts[parts.len() - n..].join("/").parse::<Tz>() {
                return Some(tz);
            }
        }
    }
    Some(match id {
        "W. Europe Standard Time" => Tz::Europe__Berlin,
        "Central Europe Standard Time" => Tz::Europe__Budapest,
        "Central European Standard Time" => Tz::Europe__Warsaw,
        "Romance Standard Time" => Tz::Europe__Paris,
        "GMT Standard Time" => Tz::Europe__London,
        "GTB Standard Time" => Tz::Europe__Bucharest,
        "FLE Standard Time" => Tz::Europe__Kiev,
        "Turkey Standard Time" => Tz::Europe__Istanbul,
        "Eastern Standard Time" => Tz::America__New_York,
        "Central Standard Time" => Tz::America__Chicago,
        "Mountain Standard Time" => Tz::America__Denver,
        "Pacific Standard Time" => Tz::America__Los_Angeles,
        "India Standard Time" => Tz::Asia__Kolkata,
        "China Standard Time" => Tz::Asia__Shanghai,
        "Tokyo Standard Time" => Tz::Asia__Tokyo,
        _ => return None,
    })
}

fn parse_dt(p: &Prop) -> Option<DtVal> {
    let (naive, utc, mut date_only) = parse_datetime_str(&p.value)?;
    if p.param("VALUE") == Some("DATE") {
        date_only = true;
    }
    let zone = if date_only {
        Zone::Floating
    } else if utc {
        Zone::Utc
    } else if let Some(tz) = p.param("TZID").and_then(parse_tzid) {
        Zone::Named(tz)
    } else {
        Zone::Floating
    };
    Some(DtVal {
        naive,
        zone,
        date_only,
    })
}

fn parse_duration(s: &str) -> Option<Duration> {
    let s = s.trim();
    let (neg, s) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let s = s.strip_prefix('P')?;
    let mut total = Duration::zero();
    let mut num = String::new();
    let mut in_time = false;
    for c in s.chars() {
        match c {
            'T' => in_time = true,
            '0'..='9' => num.push(c),
            _ => {
                let n: i64 = num.parse().ok()?;
                num.clear();
                total += match (c, in_time) {
                    ('W', _) => Duration::weeks(n),
                    ('D', _) => Duration::days(n),
                    ('H', true) => Duration::hours(n),
                    ('M', true) => Duration::minutes(n),
                    ('S', true) => Duration::seconds(n),
                    _ => return None,
                };
            }
        }
    }
    Some(if neg { -total } else { total })
}

fn parse_weekday(s: &str) -> Option<Weekday> {
    Some(match s {
        "MO" => Weekday::Mon,
        "TU" => Weekday::Tue,
        "WE" => Weekday::Wed,
        "TH" => Weekday::Thu,
        "FR" => Weekday::Fri,
        "SA" => Weekday::Sat,
        "SU" => Weekday::Sun,
        _ => return None,
    })
}

pub fn parse_rrule(value: &str) -> Option<RRule> {
    let mut rr = RRule {
        freq: Freq::Daily,
        interval: 1,
        count: None,
        until: None,
        byday: vec![],
        bymonthday: vec![],
        bymonth: vec![],
        bysetpos: vec![],
        wkst: Weekday::Mon,
    };
    let mut have_freq = false;
    for part in value.split(';') {
        let Some((k, v)) = part.split_once('=') else {
            continue;
        };
        match k.to_ascii_uppercase().as_str() {
            "FREQ" => {
                rr.freq = match v {
                    "DAILY" => Freq::Daily,
                    "WEEKLY" => Freq::Weekly,
                    "MONTHLY" => Freq::Monthly,
                    "YEARLY" => Freq::Yearly,
                    _ => return None,
                };
                have_freq = true;
            }
            "INTERVAL" => rr.interval = v.parse().ok().filter(|i| *i > 0).unwrap_or(1),
            "COUNT" => rr.count = v.parse().ok(),
            "UNTIL" => {
                let (naive, utc, date_only) = parse_datetime_str(v)?;
                rr.until = Some(DtVal {
                    naive,
                    zone: if utc { Zone::Utc } else { Zone::Floating },
                    date_only,
                });
            }
            "BYDAY" => {
                for d in v.split(',') {
                    let d = d.trim();
                    if d.len() < 2 || !d.is_ascii() {
                        continue;
                    }
                    let (n, wd) = d.split_at(d.len() - 2);
                    let n = if n.is_empty() { 0 } else { n.parse().ok()? };
                    rr.byday.push((n, parse_weekday(wd)?));
                }
            }
            "BYMONTHDAY" => rr.bymonthday = v.split(',').filter_map(|x| x.parse().ok()).collect(),
            "BYSETPOS" => rr.bysetpos = v.split(',').filter_map(|x| x.parse().ok()).collect(),
            "WKST" => rr.wkst = parse_weekday(v).unwrap_or(Weekday::Mon),
            "BYMONTH" => rr.bymonth = v.split(',').filter_map(|x| x.parse().ok()).collect(),
            _ => {}
        }
    }
    have_freq.then_some(rr)
}

/// Liest alle VEVENTs einer iCalendar-Datei. Events ohne gültiges DTSTART werden übersprungen.
pub fn parse_events(ics: &str) -> Vec<VEvent> {
    let mut events = Vec::new();
    let mut cur: Option<Vec<Prop>> = None;
    let mut nested = 0usize;
    let mut in_alarm = false;
    let mut cur_todo = false;
    let mut trigger: Option<Prop> = None;
    for line in unfold(ics) {
        let Some(p) = parse_prop(&line) else { continue };
        if p.name == "BEGIN" {
            if cur.is_some() {
                nested += 1;
                if p.value.eq_ignore_ascii_case("VALARM") {
                    in_alarm = true;
                }
            } else if p.value.eq_ignore_ascii_case("VEVENT")
                || p.value.eq_ignore_ascii_case("VTODO")
            {
                cur_todo = p.value.eq_ignore_ascii_case("VTODO");
                cur = Some(Vec::new());
                nested = 0;
                trigger = None;
            }
        } else if p.name == "END" {
            if nested > 0 {
                nested -= 1;
                if p.value.eq_ignore_ascii_case("VALARM") {
                    in_alarm = false;
                }
            } else if p.value.eq_ignore_ascii_case("VEVENT")
                || p.value.eq_ignore_ascii_case("VTODO")
            {
                if let Some(props) = cur.take() {
                    if let Some(ev) = build_event(&props, trigger.take(), cur_todo) {
                        events.push(ev);
                    }
                }
            }
        } else if nested == 0 {
            if let Some(c) = cur.as_mut() {
                c.push(p);
            }
        } else if in_alarm && p.name == "TRIGGER" && trigger.is_none() {
            trigger = Some(p);
        }
    }
    events
}

fn build_event(props: &[Prop], trigger: Option<Prop>, todo: bool) -> Option<VEvent> {
    let get = |n: &str| props.iter().find(|p| p.name == n);
    let start = if todo {
        // Erinnerungen ohne Fälligkeit/Beginn erscheinen nicht im Kalender
        parse_dt(get("DUE").or_else(|| get("DTSTART"))?)?
    } else {
        parse_dt(get("DTSTART")?)?
    };
    let duration = if todo {
        if start.date_only {
            Duration::days(1)
        } else {
            Duration::zero()
        }
    } else if let Some(end) = get("DTEND").and_then(parse_dt) {
        if start.date_only {
            end.naive - start.naive
        } else {
            end.to_local() - start.to_local()
        }
    } else if let Some(d) = get("DURATION").and_then(|p| parse_duration(&p.value)) {
        d
    } else if start.date_only {
        Duration::days(1)
    } else {
        Duration::zero()
    };
    let duration = if duration < Duration::zero() {
        Duration::zero()
    } else {
        duration
    };
    let text = |n: &str| get(n).map(|p| unescape(&p.value)).unwrap_or_default();
    Some(VEvent {
        uid: text("UID"),
        summary: text("SUMMARY"),
        location: text("LOCATION"),
        description: text("DESCRIPTION"),
        start,
        duration,
        rrule: get("RRULE").and_then(|p| parse_rrule(&p.value)),
        exdates: props
            .iter()
            .filter(|p| p.name == "EXDATE")
            .flat_map(|p| {
                p.value.split(',').filter_map(move |v| {
                    parse_dt(&Prop {
                        name: p.name.clone(),
                        params: p.params.clone(),
                        value: v.to_string(),
                    })
                })
            })
            .collect(),
        recurrence_id: get("RECURRENCE-ID").and_then(parse_dt),
        cancelled: get("STATUS").is_some_and(|p| p.value.eq_ignore_ascii_case("CANCELLED")),
        url: text("URL"),
        travel_min: get("X-APPLE-TRAVEL-DURATION")
            .and_then(|p| parse_duration(&p.value))
            .map(|d| d.num_minutes().max(0) as u32)
            .unwrap_or(0),
        todo,
        done: todo
            && (get("COMPLETED").is_some()
                || get("STATUS").is_some_and(|p| p.value.eq_ignore_ascii_case("COMPLETED"))),
        alarm_min: trigger.and_then(|t| {
            if t.param("VALUE") == Some("DATE-TIME") || t.param("RELATED") == Some("END") {
                None
            } else {
                parse_duration(&t.value).map(|d| -d.num_minutes())
            }
        }),
    })
}

// ---------------------------------------------------------------- Wiederholungen

fn days_in_month(y: i32, m: u32) -> u32 {
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    (NaiveDate::from_ymd_opt(ny, nm, 1).unwrap() - NaiveDate::from_ymd_opt(y, m, 1).unwrap())
        .num_days() as u32
}

/// Wochentage laut BYDAY aus einer Liste aller Tage der Periode; n = n-ter bzw. n-t-letzter.
fn pick_weekdays(days: &[NaiveDate], byday: &[(i32, Weekday)]) -> Vec<NaiveDate> {
    let mut out = Vec::new();
    for &(n, wd) in byday {
        let all: Vec<NaiveDate> = days.iter().copied().filter(|d| d.weekday() == wd).collect();
        match n {
            0 => out.extend(all),
            n if n > 0 => out.extend(all.get(n as usize - 1)),
            n => out.extend(all.iter().rev().nth(n.unsigned_abs() as usize - 1)),
        }
    }
    out
}

fn is_month_day(d: NaiveDate, list: &[i32]) -> bool {
    let dim = days_in_month(d.year(), d.month()) as i32;
    let day = d.day() as i32;
    list.iter()
        .any(|&md| md == day || (md < 0 && dim + md + 1 == day))
}

fn month_days(y: i32, m: u32, rr: &RRule, d0: NaiveDate) -> Vec<NaiveDate> {
    let all: Vec<NaiveDate> = (1..=days_in_month(y, m))
        .filter_map(|d| NaiveDate::from_ymd_opt(y, m, d))
        .collect();
    let mut out = if !rr.byday.is_empty() {
        pick_weekdays(&all, &rr.byday)
    } else if !rr.bymonthday.is_empty() {
        all
    } else {
        NaiveDate::from_ymd_opt(y, m, d0.day())
            .into_iter()
            .collect()
    };
    if !rr.bymonthday.is_empty() {
        out.retain(|d| is_month_day(*d, &rr.bymonthday));
    }
    out
}

/// Tage der k-ten Periode ab `d0` samt frühestmöglichem Tag dieser Periode.
/// `None`, sobald der Kalenderbereich verlassen wird.
fn period_dates(rr: &RRule, d0: NaiveDate, k: u32) -> Option<(NaiveDate, Vec<NaiveDate>)> {
    let step = k as i64 * rr.interval as i64;
    let month_ok = |m: u32| rr.bymonth.is_empty() || rr.bymonth.contains(&m);
    let (first, mut v) = match rr.freq {
        Freq::Daily => {
            let d = d0.checked_add_signed(Duration::try_days(step)?)?;
            let ok = month_ok(d.month())
                && (rr.bymonthday.is_empty() || is_month_day(d, &rr.bymonthday))
                && (rr.byday.is_empty() || rr.byday.iter().any(|(_, w)| *w == d.weekday()));
            (d, if ok { vec![d] } else { vec![] })
        }
        Freq::Weekly => {
            let ws = d0 - Duration::days(d0.weekday().days_since(rr.wkst) as i64);
            let base = ws.checked_add_signed(Duration::try_weeks(step)?)?;
            let v = (0..7)
                .filter_map(|i| base.checked_add_signed(Duration::days(i)))
                .filter(|d| {
                    month_ok(d.month())
                        && if rr.byday.is_empty() {
                            d.weekday() == d0.weekday()
                        } else {
                            rr.byday.iter().any(|(_, w)| *w == d.weekday())
                        }
                })
                .collect();
            (base, v)
        }
        Freq::Monthly => {
            let total = d0.year() as i64 * 12 + d0.month0() as i64 + step;
            let y = i32::try_from(total.div_euclid(12))
                .ok()
                .filter(|y| *y < 9999)?;
            let m = total.rem_euclid(12) as u32 + 1;
            let v = if month_ok(m) {
                month_days(y, m, rr, d0)
            } else {
                vec![]
            };
            (NaiveDate::from_ymd_opt(y, m, 1)?, v)
        }
        Freq::Yearly => {
            let y = i32::try_from(d0.year() as i64 + step)
                .ok()
                .filter(|y| *y < 9999)?;
            let first = NaiveDate::from_ymd_opt(y, 1, 1)?;
            let v = if !rr.bymonth.is_empty() || !rr.bymonthday.is_empty() {
                (1..=12)
                    .filter(|m| month_ok(*m))
                    .flat_map(|m| month_days(y, m, rr, d0))
                    .collect()
            } else if !rr.byday.is_empty() {
                let days: Vec<NaiveDate> =
                    first.iter_days().take_while(|d| d.year() == y).collect();
                pick_weekdays(&days, &rr.byday)
            } else {
                month_days(y, d0.month(), rr, d0)
            };
            (first, v)
        }
    };
    v.sort();
    v.dedup();
    if !rr.bysetpos.is_empty() {
        let n = v.len() as i32;
        let mut i = 0;
        v.retain(|_| {
            i += 1;
            rr.bysetpos.contains(&i) || rr.bysetpos.contains(&(i - n - 1))
        });
    }
    v.retain(|d| *d >= d0);
    Some((first, v))
}

/// Alle Vorkommen (lokaler Start, lokales Ende), die [from, to) berühren.
/// Überschriebene Einzeltermine (RECURRENCE-ID) behandelt der Aufrufer.
pub fn occurrences(
    ev: &VEvent,
    from: NaiveDateTime,
    to: NaiveDateTime,
) -> Vec<(NaiveDateTime, NaiveDateTime)> {
    let overlaps = |s: NaiveDateTime, e: NaiveDateTime| {
        if e > s {
            s < to && e > from
        } else {
            s >= from && s < to
        }
    };
    let Some(rr) = &ev.rrule else {
        let s = ev.start.to_local();
        let e = s + ev.duration;
        return if overlaps(s, e) { vec![(s, e)] } else { vec![] };
    };
    let until_local = rr.until.map(|u| {
        if u.date_only {
            u.naive.date().and_hms_opt(23, 59, 59).unwrap()
        } else {
            u.to_local()
        }
    });
    let d0 = ev.start.naive.date();
    let t0 = ev.start.naive.time();
    let mut out = Vec::new();
    let mut produced = 0u32;
    // Etwas Reserve, weil Serie und Anzeige in verschiedenen Zeitzonen liegen können
    let last = to.date() + Duration::days(2);
    for k in 0..u32::MAX {
        let Some((first, dates)) = period_dates(rr, d0, k) else {
            break;
        };
        if first > last {
            break;
        }
        for d in dates {
            produced += 1;
            if rr.count.is_some_and(|c| produced > c) {
                return out;
            }
            let dv = ev.start.with_naive(d.and_time(t0));
            let s = dv.to_local();
            if until_local.is_some_and(|u| s > u) || s >= to {
                return out;
            }
            let e = s + ev.duration;
            let excluded = ev
                .exdates
                .iter()
                .any(|x| x.to_local() == s || (x.date_only && x.naive.date() == s.date()));
            if !excluded && overlaps(s, e) {
                out.push((s, e));
            }
        }
    }
    out
}

// ---------------------------------------------------------------- Schreiben

#[derive(Clone, Debug, PartialEq)]
pub enum Repeat {
    None,
    Daily,
    Weekly,
    Biweekly,
    Monthly,
    Yearly,
    Custom(Freq, u32),
    /// Bestehende, komplexere Regel (z. B. BYDAY-Listen): wird nicht angefasst.
    Unchanged,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RepeatEnd {
    Never,
    On(NaiveDate),
    After(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct EventDraft {
    pub summary: String,
    pub location: String,
    pub notes: String,
    pub url: String,
    pub all_day: bool,
    /// Lokale Wandzeit. Bei ganztägig zählt nur das Datum; `end` ist dann der letzte Tag (inklusive).
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub repeat: Repeat,
    pub repeat_end: RepeatEnd,
    pub travel_min: u32,
    /// Minuten vor Beginn (negativ = danach), `None` = keine Erinnerung
    pub alert: Option<i64>,
}

impl EventDraft {
    pub fn new(start: NaiveDateTime, end: NaiveDateTime, all_day: bool) -> Self {
        EventDraft {
            summary: String::new(),
            location: String::new(),
            notes: String::new(),
            url: String::new(),
            all_day,
            start,
            end,
            repeat: Repeat::None,
            repeat_end: RepeatEnd::Never,
            travel_min: 0,
            alert: None,
        }
    }

    fn recurring(&self) -> bool {
        self.repeat != Repeat::None
    }
}

fn is_trivial(rr: &RRule, d0: NaiveDate) -> bool {
    let by_ok = match rr.freq {
        Freq::Weekly => {
            rr.byday.is_empty() || (rr.byday.len() == 1 && rr.byday[0] == (0, d0.weekday()))
        }
        Freq::Daily => rr.byday.is_empty(),
        _ => rr.byday.is_empty(),
    };
    let md_ok = rr.bymonthday.is_empty()
        || (rr.freq == Freq::Monthly && rr.bymonthday == [d0.day() as i32]);
    let mo_ok = rr.bymonth.is_empty() || (rr.freq == Freq::Yearly && rr.bymonth == [d0.month()]);
    by_ok && md_ok && mo_ok && rr.bysetpos.is_empty()
}

/// Formularwerte aus einem bestehenden Termin (Serie = erster Termin).
pub fn draft_from(ev: &VEvent) -> EventDraft {
    let start = ev.start.to_local();
    let end = if ev.all_day() {
        let days = (ev.duration.num_days() - 1).max(0);
        (start.date() + Duration::days(days)).and_time(NaiveTime::MIN)
    } else {
        start + ev.duration
    };
    let (repeat, repeat_end) = match &ev.rrule {
        None => (Repeat::None, RepeatEnd::Never),
        Some(rr) => {
            let d0 = ev.start.naive.date();
            let rep = if !is_trivial(rr, d0) {
                Repeat::Unchanged
            } else {
                match (rr.freq, rr.interval) {
                    (Freq::Daily, 1) => Repeat::Daily,
                    (Freq::Weekly, 1) => Repeat::Weekly,
                    (Freq::Weekly, 2) => Repeat::Biweekly,
                    (Freq::Monthly, 1) => Repeat::Monthly,
                    (Freq::Yearly, 1) => Repeat::Yearly,
                    (f, n) => Repeat::Custom(f, n),
                }
            };
            let end = if let Some(c) = rr.count {
                RepeatEnd::After(c)
            } else if let Some(u) = rr.until {
                RepeatEnd::On(if u.date_only {
                    u.naive.date()
                } else {
                    u.to_local().date()
                })
            } else {
                RepeatEnd::Never
            };
            (rep, end)
        }
    };
    EventDraft {
        summary: ev.summary.clone(),
        location: ev.location.clone(),
        notes: ev.description.clone(),
        url: ev.url.clone(),
        all_day: ev.all_day(),
        start,
        end,
        repeat,
        repeat_end,
        travel_min: ev.travel_min,
        alert: ev.alarm_min,
    }
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace("\r\n", "\\n")
        .replace('\n', "\\n")
}

fn utc_str(n: NaiveDateTime) -> String {
    let dt = Local
        .from_local_datetime(&n)
        .earliest()
        .map(|d| d.with_timezone(&Utc).naive_utc())
        .unwrap_or(n);
    dt.format("%Y%m%dT%H%M%SZ").to_string()
}

fn until_str(day: NaiveDate, form: &DtForm) -> String {
    // Ende des Tages; bei fester Zeitzone verlangt iCalendar UTC
    let eod = day.and_hms_opt(23, 59, 59).unwrap();
    match form {
        DtForm::Date => day.format("%Y%m%d").to_string(),
        DtForm::Floating => eod.format("%Y%m%dT%H%M%S").to_string(),
        DtForm::Utc | DtForm::Zone(..) => utc_str(eod),
    }
}

fn rrule_string(d: &EventDraft, form: &DtForm) -> Option<String> {
    let (freq, interval) = match &d.repeat {
        Repeat::None | Repeat::Unchanged => return None,
        Repeat::Daily => ("DAILY", 1),
        Repeat::Weekly => ("WEEKLY", 1),
        Repeat::Biweekly => ("WEEKLY", 2),
        Repeat::Monthly => ("MONTHLY", 1),
        Repeat::Yearly => ("YEARLY", 1),
        Repeat::Custom(f, n) => (
            match f {
                Freq::Daily => "DAILY",
                Freq::Weekly => "WEEKLY",
                Freq::Monthly => "MONTHLY",
                Freq::Yearly => "YEARLY",
            },
            (*n).max(1),
        ),
    };
    let mut s = format!("RRULE:FREQ={freq}");
    if interval > 1 {
        s.push_str(&format!(";INTERVAL={interval}"));
    }
    match d.repeat_end {
        RepeatEnd::Never => {}
        RepeatEnd::After(n) => s.push_str(&format!(";COUNT={}", n.max(1))),
        RepeatEnd::On(day) => {
            s.push_str(&format!(";UNTIL={}", until_str(day, form)));
        }
    }
    Some(s)
}

fn trigger_str(min_before: i64) -> String {
    let sign = if min_before > 0 { "-" } else { "" };
    let m = min_before.abs();
    if m == 0 {
        "PT0S".into()
    } else if m % 1440 == 0 {
        format!("{sign}P{}D", m / 1440)
    } else if m % 60 == 0 {
        format!("{sign}PT{}H", m / 60)
    } else {
        format!("{sign}PT{m}M")
    }
}

/// Form, in der Zeitangaben eines Termins geschrieben werden.
enum DtForm {
    Date,
    Utc,
    Floating,
    Zone(String, Tz),
}

fn dt_prop(name: &str, local: NaiveDateTime, form: &DtForm) -> String {
    match form {
        DtForm::Date => format!("{name};VALUE=DATE:{}", local.format("%Y%m%d")),
        DtForm::Utc => format!("{name}:{}", utc_str(local)),
        // Serien ohne Zonenangabe, damit die Uhrzeit über Sommer-/Winterzeit stabil bleibt
        DtForm::Floating => format!("{name}:{}", local.format("%Y%m%dT%H%M%S")),
        DtForm::Zone(id, tz) => {
            let t = Local
                .from_local_datetime(&local)
                .earliest()
                .map(|d| d.with_timezone(tz).naive_local())
                .unwrap_or(local);
            let q = if id.contains([':', ';', ',']) {
                "\""
            } else {
                ""
            };
            format!("{name};TZID={q}{id}{q}:{}", t.format("%Y%m%dT%H%M%S"))
        }
    }
}

/// `zone`: Zeitzone, die der bestehende Termin schon verwendet (bleibt erhalten).
fn dt_form(d: &EventDraft, zone: Option<(String, Tz)>) -> DtForm {
    match zone {
        _ if d.all_day => DtForm::Date,
        Some((id, tz)) => DtForm::Zone(id, tz),
        None if d.recurring() => DtForm::Floating,
        None => DtForm::Utc,
    }
}

fn dt_lines(d: &EventDraft, form: &DtForm) -> Vec<String> {
    let end = if d.all_day {
        d.end.max(d.start) + Duration::days(1)
    } else {
        d.end.max(d.start)
    };
    vec![
        dt_prop("DTSTART", d.start, form),
        dt_prop("DTEND", end, form),
    ]
}

fn alarm_lines(min: i64) -> Vec<String> {
    vec![
        "BEGIN:VALARM".into(),
        "ACTION:DISPLAY".into(),
        "DESCRIPTION:Erinnerung".into(),
        format!("TRIGGER:{}", trigger_str(min)),
        "END:VALARM".into(),
    ]
}

/// Zeilen nach höchstens 75 Bytes umbrechen (RFC 5545), ohne Zeichen zu zerteilen.
fn fold(line: &str) -> String {
    let mut out = String::new();
    let mut count = 0;
    for c in line.chars() {
        if count + c.len_utf8() > 75 {
            out.push_str("\r\n ");
            count = 1;
        }
        out.push(c);
        count += c.len_utf8();
    }
    out
}

fn finish(lines: &[String]) -> String {
    lines
        .iter()
        .map(|l| fold(l))
        .collect::<Vec<_>>()
        .join("\r\n")
        + "\r\n"
}

pub fn new_event_ics(uid: &str, d: &EventDraft) -> String {
    let mut l: Vec<String> = vec![
        "BEGIN:VCALENDAR".into(),
        "VERSION:2.0".into(),
        "PRODID:-//Apfel Kalender//DE".into(),
        "BEGIN:VEVENT".into(),
        format!("UID:{uid}"),
        format!("DTSTAMP:{}", Utc::now().format("%Y%m%dT%H%M%SZ")),
        format!("SUMMARY:{}", escape(&d.summary)),
    ];
    if !d.location.trim().is_empty() {
        l.push(format!("LOCATION:{}", escape(&d.location)));
    }
    if !d.notes.trim().is_empty() {
        l.push(format!("DESCRIPTION:{}", escape(&d.notes)));
    }
    if !d.url.trim().is_empty() {
        l.push(format!("URL:{}", d.url.trim()));
    }
    let form = dt_form(d, None);
    l.extend(dt_lines(d, &form));
    l.extend(rrule_string(d, &form));
    if d.travel_min > 0 {
        l.push(format!(
            "X-APPLE-TRAVEL-DURATION;VALUE=DURATION:PT{}M",
            d.travel_min
        ));
    }
    if let Some(m) = d.alert {
        l.extend(alarm_lines(m));
    }
    l.push("END:VEVENT".into());
    l.push("END:VCALENDAR".into());
    finish(&l)
}

/// Position des Haupttermins (ohne RECURRENCE-ID) unter den VEVENTs und dessen Zeitzone.
/// Einzeln geänderte Termine einer Serie können in der Datei auch davor stehen.
fn find_master(ics: &str) -> (usize, Option<(String, Tz)>) {
    let mut found: Vec<(bool, Option<(String, Tz)>)> = vec![];
    let mut depth: Option<usize> = None;
    for line in unfold(ics) {
        let Some(p) = parse_prop(&line) else { continue };
        match (p.name.as_str(), depth) {
            ("BEGIN", None) if p.value.eq_ignore_ascii_case("VEVENT") => {
                found.push((false, None));
                depth = Some(0);
            }
            ("BEGIN", Some(n)) => depth = Some(n + 1),
            ("END", Some(0)) => depth = None,
            ("END", Some(n)) => depth = Some(n - 1),
            ("RECURRENCE-ID", Some(0)) => found.last_mut().unwrap().0 = true,
            ("DTSTART", Some(0)) => {
                found.last_mut().unwrap().1 = p
                    .param("TZID")
                    .and_then(|id| Some((id.to_string(), parse_tzid(id)?)));
            }
            _ => {}
        }
    }
    let i = found.iter().position(|(ov, _)| !ov).unwrap_or(0);
    (i, found.into_iter().nth(i).and_then(|f| f.1))
}

/// Ändert im Haupttermin nur die Felder, die sich zwischen `old` und `new` unterscheiden.
/// Alles andere (weitere Erinnerungen, Teilnehmer, Apple-Zusatzfelder …) bleibt unangetastet.
/// Verschiebt sich eine Serie, wandern gelöschte und einzeln geänderte Termine mit.
pub fn update_event_ics(ics: &str, new: &EventDraft, old: &EventDraft) -> String {
    let (master, zone) = find_master(ics);
    let mut remove: Vec<&str> = vec![];
    let mut add: Vec<String> = vec![];
    let mut drop_alarms = false;
    if new.summary != old.summary {
        remove.push("SUMMARY");
        add.push(format!("SUMMARY:{}", escape(&new.summary)));
    }
    if new.location != old.location {
        remove.push("LOCATION");
        if !new.location.trim().is_empty() {
            add.push(format!("LOCATION:{}", escape(&new.location)));
        }
    }
    if new.notes != old.notes {
        remove.push("DESCRIPTION");
        if !new.notes.trim().is_empty() {
            add.push(format!("DESCRIPTION:{}", escape(&new.notes)));
        }
    }
    if new.url != old.url {
        remove.push("URL");
        if !new.url.trim().is_empty() {
            add.push(format!("URL:{}", new.url.trim()));
        }
    }
    let pattern_changed = new.repeat != old.repeat;
    let start_changed = new.start != old.start || new.all_day != old.all_day;
    let times_changed = start_changed || new.end != old.end || new.recurring() != old.recurring();
    let form = dt_form(new, zone);
    if times_changed {
        remove.extend(["DTSTART", "DTEND", "DURATION"]);
        add.extend(dt_lines(new, &form));
    }
    if pattern_changed {
        // Neues Muster: alte Ausnahmen passen nicht mehr
        remove.extend(["EXDATE", "RDATE"]);
    }
    // Auch bei verschobenem Beginn neu schreiben, sonst blieben BYDAY und UNTIL auf dem alten Stand
    if new.repeat != Repeat::Unchanged
        && (pattern_changed || new.repeat_end != old.repeat_end || start_changed)
    {
        remove.push("RRULE");
        add.extend(rrule_string(new, &form));
    }
    // Ausnahmen (EXDATE, RECURRENCE-ID) müssen genau auf den neuen Beginn zeigen
    let move_exception = |name: &str, p: &Prop| -> Option<String> {
        let vals: Vec<String> = p
            .value
            .split(',')
            .filter_map(|v| {
                let l = parse_dt(&Prop {
                    value: v.to_string(),
                    ..p.clone()
                })?
                .to_local();
                let l = if new.all_day == old.all_day {
                    l + (new.start - old.start)
                } else {
                    (l.date() + (new.start.date() - old.start.date())).and_time(new.start.time())
                };
                Some(dt_prop(name, l, &form))
            })
            .collect();
        (!vals.is_empty()).then(|| vals.join("\r\n"))
    };
    if new.travel_min != old.travel_min {
        remove.push("X-APPLE-TRAVEL-DURATION");
        if new.travel_min > 0 {
            add.push(format!(
                "X-APPLE-TRAVEL-DURATION;VALUE=DURATION:PT{}M",
                new.travel_min
            ));
        }
    }
    if new.alert != old.alert {
        drop_alarms = true;
        if let Some(m) = new.alert {
            add.extend(alarm_lines(m));
        }
    }

    let mut out: Vec<String> = Vec::new();
    let mut event: Option<usize> = None;
    let (mut seen, mut nested, mut skipping_alarm) = (0usize, 0usize, false);
    for line in unfold(ics) {
        if line.is_empty() {
            continue;
        }
        let Some(p) = parse_prop(&line) else {
            out.push(line);
            continue;
        };
        let (n, v) = (p.name.as_str(), p.value.as_str());
        if skipping_alarm {
            skipping_alarm = !(n == "END" && v.eq_ignore_ascii_case("VALARM"));
            continue;
        }
        let Some(idx) = event else {
            if n == "BEGIN" && v.eq_ignore_ascii_case("VEVENT") {
                event = Some(seen);
                seen += 1;
                nested = 0;
                if pattern_changed && seen - 1 != master {
                    continue;
                }
            }
            out.push(line);
            continue;
        };
        let is_master = idx == master;
        let ends = n == "END" && nested == 0;
        if n == "BEGIN" {
            if is_master && drop_alarms && v.eq_ignore_ascii_case("VALARM") {
                skipping_alarm = true;
                continue;
            }
            nested += 1;
        } else if n == "END" && !ends {
            nested -= 1;
        }
        if ends {
            event = None;
        }
        if !is_master {
            if pattern_changed {
                continue; // einzeln geänderte Termine gehören zum alten Muster
            }
            if times_changed && nested == 0 && n == "RECURRENCE-ID" {
                out.push(move_exception(n, &p).unwrap_or(line));
                continue;
            }
        } else if ends {
            out.append(&mut add);
        } else if nested == 0 && n != "END" {
            if remove.contains(&n) {
                continue;
            }
            if times_changed && n == "EXDATE" {
                out.extend(
                    move_exception(n, &p)
                        .unwrap_or(line)
                        .split("\r\n")
                        .map(String::from),
                );
                continue;
            }
            if start_changed && n == "RRULE" {
                if let RepeatEnd::On(day) = old.repeat_end {
                    let until = format!("UNTIL={}", until_str(day, &form));
                    let parts: Vec<&str> = v
                        .split(';')
                        .map(|x| if x.starts_with("UNTIL=") { &until } else { x })
                        .collect();
                    out.push(format!("RRULE:{}", parts.join(";")));
                    continue;
                }
            }
        }
        out.push(line);
    }
    finish(&out)
}

/// Felder einer Erinnerung, die der Editor ändern darf.
#[derive(Clone, PartialEq, Debug)]
pub struct TodoDraft {
    pub title: String,
    pub notes: String,
    /// Fälligkeit: Datum und optional Uhrzeit (Wandzeit, "floating" gespeichert)
    pub due: Option<(NaiveDate, Option<NaiveTime>)>,
    pub done: bool,
}

/// Aktuelle Werte einer Erinnerung (zum Vorbelegen des Editors und für den Vergleich).
pub fn todo_draft(ev: &VEvent) -> TodoDraft {
    let due = Some((
        ev.start.to_local().date(),
        (!ev.start.date_only).then(|| ev.start.to_local().time()),
    ));
    TodoDraft {
        title: ev.summary.clone(),
        notes: ev.description.clone(),
        due,
        done: ev.done,
    }
}

/// Ändert im ersten VTODO Titel, Notizen, Fälligkeit und Erledigt-Status.
/// Alles andere (Erinnerungen/VALARM, Wiederholung, Apple-Zusatzfelder) bleibt unangetastet.
pub fn update_todo_ics(ics: &str, d: &TodoDraft) -> String {
    let mut out: Vec<String> = vec![];
    let mut in_todo = false;
    let mut depth = 0usize;
    let mut done_insert = false;
    let managed = [
        "SUMMARY",
        "DESCRIPTION",
        "DUE",
        "DTSTART",
        "STATUS",
        "COMPLETED",
        "PERCENT-COMPLETE",
        "LAST-MODIFIED",
    ];
    let now = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    for line in unfold(ics) {
        let name = line
            .split([':', ';'])
            .next()
            .unwrap_or("")
            .to_ascii_uppercase();
        let val = line.split_once(':').map(|x| x.1).unwrap_or("");
        if !in_todo {
            if name == "BEGIN" && val.eq_ignore_ascii_case("VTODO") {
                in_todo = true;
                depth = 0;
                done_insert = false;
            }
            out.push(line);
            continue;
        }
        if name == "BEGIN" {
            depth += 1;
            out.push(line);
            continue;
        }
        if name == "END" {
            if depth > 0 {
                depth -= 1;
                out.push(line);
                continue;
            }
            // Ende des VTODO: geänderte Felder einsetzen
            if !done_insert {
                done_insert = true;
                out.push(format!("SUMMARY:{}", escape(&d.title)));
                if !d.notes.trim().is_empty() {
                    out.push(format!("DESCRIPTION:{}", escape(&d.notes)));
                }
                if let Some((date, time)) = d.due {
                    let v = match time {
                        Some(t) => format!("{}", date.and_time(t).format("%Y%m%dT%H%M%S")),
                        None => date.format("%Y%m%d").to_string(),
                    };
                    let p = if time.is_some() { "" } else { ";VALUE=DATE" };
                    out.push(format!("DTSTART{p}:{v}"));
                    out.push(format!("DUE{p}:{v}"));
                }
                if d.done {
                    out.push("STATUS:COMPLETED".into());
                    out.push(format!("COMPLETED:{now}"));
                    out.push("PERCENT-COMPLETE:100".into());
                } else {
                    out.push("STATUS:NEEDS-ACTION".into());
                }
                out.push(format!("LAST-MODIFIED:{now}"));
            }
            in_todo = false;
            out.push(line);
            continue;
        }
        if depth == 0 && managed.contains(&name.as_str()) {
            continue;
        }
        out.push(line);
    }
    finish(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dt(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    fn ev(ics: &str) -> VEvent {
        parse_events(ics).remove(0)
    }

    fn wrap(body: &str) -> String {
        format!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:x\r\n{body}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        )
    }

    #[test]
    fn parst_einfachen_termin_mit_folding_und_escapes() {
        let e = ev(&wrap(
            "SUMMARY:Workshop\\, Pro\r\n jektplan\r\nLOCATION:Wien\r\nDTSTART:20261214T090000\r\nDTEND:20261214T103000",
        ));
        assert_eq!(e.summary, "Workshop, Projektplan");
        assert_eq!(e.start.naive, dt("2026-12-14 09:00"));
        assert_eq!(e.duration, Duration::minutes(90));
        assert!(!e.all_day());
    }

    #[test]
    fn ganztaegig_hat_exklusives_ende() {
        let e = ev(&wrap(
            "SUMMARY:Urlaub\r\nDTSTART;VALUE=DATE:20261224\r\nDTEND;VALUE=DATE:20261227",
        ));
        assert!(e.all_day());
        assert_eq!(e.duration, Duration::days(3));
        let occ = occurrences(&e, dt("2026-12-01 00:00"), dt("2027-01-01 00:00"));
        assert_eq!(occ.len(), 1);
        assert_eq!(occ[0].0, dt("2026-12-24 00:00"));
    }

    #[test]
    fn valarm_wird_ignoriert() {
        let e = ev(&wrap(
            "SUMMARY:A\r\nDTSTART:20261214T090000\r\nBEGIN:VALARM\r\nTRIGGER:-PT15M\r\nSUMMARY:Alarm\r\nEND:VALARM",
        ));
        assert_eq!(e.summary, "A");
    }

    #[test]
    fn woechentlich_mo_mi_mit_count() {
        let e = ev(&wrap(
            "SUMMARY:W\r\nDTSTART:20261130T090000\r\nDTEND:20261130T100000\r\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE;COUNT=5",
        ));
        let o = occurrences(&e, dt("2026-11-01 00:00"), dt("2027-03-01 00:00"));
        let days: Vec<_> = o.iter().map(|x| x.0.format("%m-%d").to_string()).collect();
        assert_eq!(days, ["11-30", "12-02", "12-07", "12-09", "12-14"]);
    }

    #[test]
    fn woechentlich_jede_zweite_woche_bis_until() {
        let e = ev(&wrap(
            "SUMMARY:W\r\nDTSTART:20261201T100000\r\nRRULE:FREQ=WEEKLY;INTERVAL=2;UNTIL=20261231T000000",
        ));
        let o = occurrences(&e, dt("2026-12-01 00:00"), dt("2027-02-01 00:00"));
        let days: Vec<_> = o.iter().map(|x| x.0.format("%m-%d").to_string()).collect();
        assert_eq!(days, ["12-01", "12-15", "12-29"]);
    }

    #[test]
    fn monatlich_am_31_ueberspringt_kurze_monate() {
        let e = ev(&wrap(
            "SUMMARY:M\r\nDTSTART:20261031T080000\r\nRRULE:FREQ=MONTHLY;COUNT=4",
        ));
        let o = occurrences(&e, dt("2026-10-01 00:00"), dt("2028-01-01 00:00"));
        let days: Vec<_> = o
            .iter()
            .map(|x| x.0.format("%Y-%m-%d").to_string())
            .collect();
        assert_eq!(
            days,
            ["2026-10-31", "2026-12-31", "2027-01-31", "2027-03-31"]
        );
    }

    #[test]
    fn monatlich_letzter_freitag() {
        let e = ev(&wrap(
            "SUMMARY:M\r\nDTSTART:20261225T080000\r\nRRULE:FREQ=MONTHLY;BYDAY=-1FR;COUNT=3",
        ));
        let o = occurrences(&e, dt("2026-12-01 00:00"), dt("2028-01-01 00:00"));
        let days: Vec<_> = o
            .iter()
            .map(|x| x.0.format("%Y-%m-%d").to_string())
            .collect();
        assert_eq!(days, ["2026-12-25", "2027-01-29", "2027-02-26"]);
    }

    #[test]
    fn taeglich_mit_exdate_und_jaehrlich() {
        let e = ev(&wrap(
            "SUMMARY:D\r\nDTSTART:20261201T080000\r\nRRULE:FREQ=DAILY;INTERVAL=2;COUNT=4\r\nEXDATE:20261203T080000",
        ));
        let o = occurrences(&e, dt("2026-12-01 00:00"), dt("2027-01-01 00:00"));
        let days: Vec<_> = o.iter().map(|x| x.0.format("%d").to_string()).collect();
        assert_eq!(days, ["01", "05", "07"]);

        let y = ev(&wrap(
            "SUMMARY:Geb\r\nDTSTART;VALUE=DATE:20200229\r\nRRULE:FREQ=YEARLY",
        ));
        let o = occurrences(&y, dt("2024-01-01 00:00"), dt("2029-01-01 00:00"));
        let days: Vec<_> = o
            .iter()
            .map(|x| x.0.format("%Y-%m-%d").to_string())
            .collect();
        assert_eq!(days, ["2024-02-29", "2028-02-29"]);
    }

    #[test]
    fn dauer_wird_geparst() {
        assert_eq!(parse_duration("PT1H30M"), Some(Duration::minutes(90)));
        assert_eq!(parse_duration("P1W"), Some(Duration::weeks(1)));
        assert_eq!(parse_duration("P2DT3H"), Some(Duration::hours(51)));
    }

    fn draft(summary: &str, start: &str, end: &str) -> EventDraft {
        let mut d = EventDraft::new(dt(start), dt(end), false);
        d.summary = summary.into();
        d
    }

    #[test]
    fn neuer_termin_roundtrip_mit_allen_feldern() {
        let mut d = draft(
            "Zahnarzt; Dr. Müller, 1. Stock",
            "2026-12-21 10:00",
            "2026-12-21 11:30",
        );
        d.location = "Wien".into();
        d.notes = "Zeile 1\nZeile 2".into();
        d.url = "https://example.com/x".into();
        d.travel_min = 30;
        d.alert = Some(15);
        let ics = new_event_ics("UID-1", &d);
        assert!(ics.contains("X-APPLE-TRAVEL-DURATION;VALUE=DURATION:PT30M"));
        assert!(ics.contains("TRIGGER:-PT15M"));
        let e = parse_events(&ics).remove(0);
        assert_eq!(e.uid, "UID-1");
        assert_eq!(draft_from(&e), d);
    }

    #[test]
    fn ganztaegig_roundtrip_und_erinnerung_am_tag_um_9() {
        let mut d = EventDraft::new(dt("2026-12-24 00:00"), dt("2026-12-26 00:00"), true);
        d.summary = "Urlaub".into();
        d.alert = Some(-540); // am Tag selbst um 9:00
        let ics = new_event_ics("U2", &d);
        assert!(ics.contains("DTEND;VALUE=DATE:20261227"));
        assert!(ics.contains("TRIGGER:PT9H"));
        let e = parse_events(&ics).remove(0);
        assert_eq!(draft_from(&e), d);
    }

    #[test]
    fn serie_wird_floating_gespeichert_und_expandiert() {
        let mut d = draft("Workshop", "2026-12-21 10:00", "2026-12-21 12:00");
        d.repeat = Repeat::Weekly;
        d.repeat_end = RepeatEnd::After(3);
        let ics = new_event_ics("U3", &d);
        assert!(ics.contains("DTSTART:20261221T100000\r\n"), "{ics}");
        assert!(ics.contains("RRULE:FREQ=WEEKLY;COUNT=3"));
        let e = parse_events(&ics).remove(0);
        let o = occurrences(&e, dt("2026-12-01 00:00"), dt("2027-03-01 00:00"));
        assert_eq!(o.len(), 3);
        assert_eq!(draft_from(&e), d);
    }

    #[test]
    fn wiederholung_wird_auf_apple_auswahl_abgebildet() {
        let map = |rule: &str| {
            let e = ev(&wrap(&format!(
                "SUMMARY:x\r\nDTSTART:20261221T100000\r\nRRULE:{rule}"
            )));
            draft_from(&e)
        };
        assert_eq!(map("FREQ=DAILY").repeat, Repeat::Daily);
        assert_eq!(map("FREQ=WEEKLY;INTERVAL=2").repeat, Repeat::Biweekly);
        assert_eq!(map("FREQ=WEEKLY;BYDAY=MO").repeat, Repeat::Weekly);
        assert_eq!(map("FREQ=WEEKLY;BYDAY=MO,WE").repeat, Repeat::Unchanged);
        assert_eq!(
            map("FREQ=MONTHLY;INTERVAL=3").repeat,
            Repeat::Custom(Freq::Monthly, 3)
        );
        let u = map("FREQ=YEARLY;UNTIL=20301231T000000Z");
        assert_eq!(u.repeat, Repeat::Yearly);
        assert!(matches!(u.repeat_end, RepeatEnd::On(_)));
    }

    #[test]
    fn update_aendert_nur_geaenderte_felder() {
        let orig = wrap(
            "SUMMARY:Alt\r\nDESCRIPTION:bleibt\r\nATTENDEE:mailto:a@b.c\r\nDTSTART;TZID=Europe/Vienna:20261214T090000\r\nDTEND;TZID=Europe/Vienna:20261214T100000\r\nBEGIN:VALARM\r\nTRIGGER:-PT15M\r\nEND:VALARM\r\nBEGIN:VALARM\r\nTRIGGER:-P1D\r\nEND:VALARM",
        );
        let old = draft_from(&ev(&orig));
        let mut new = old.clone();
        new.summary = "Neu".into();
        let upd = update_event_ics(&orig, &new, &old);
        assert!(upd.contains("SUMMARY:Neu") && !upd.contains("SUMMARY:Alt"));
        assert!(
            upd.contains("DTSTART;TZID=Europe/Vienna:20261214T090000"),
            "Zeit unverändert"
        );
        assert!(upd.contains("ATTENDEE:mailto:a@b.c"));
        assert!(
            upd.contains("TRIGGER:-PT15M") && upd.contains("TRIGGER:-P1D"),
            "beide Alarme bleiben"
        );

        // Erinnerung ändern ersetzt die Alarme
        let mut n2 = old.clone();
        n2.alert = Some(60);
        let upd = update_event_ics(&orig, &n2, &old);
        assert!(
            upd.contains("TRIGGER:-PT1H")
                && !upd.contains("TRIGGER:-PT15M")
                && !upd.contains("-P1D")
        );
        assert!(upd.contains("DESCRIPTION:bleibt"));

        // Zeit ändern
        let mut n3 = old.clone();
        n3.start = dt("2026-12-15 11:00");
        n3.end = dt("2026-12-15 12:30");
        let e = ev(&update_event_ics(&orig, &n3, &old));
        assert_eq!(draft_from(&e).start, n3.start);
        assert_eq!(e.duration, Duration::minutes(90));
        assert_eq!(e.summary, "Alt");
    }

    #[test]
    fn serie_in_einzeltermin_und_komplexe_regel_bleibt() {
        let orig = wrap(
            "SUMMARY:S\r\nDTSTART:20261214T090000\r\nDTEND:20261214T100000\r\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE\r\nEXDATE:20261216T090000",
        );
        let old = draft_from(&ev(&orig));
        assert_eq!(old.repeat, Repeat::Unchanged);
        let mut new = old.clone();
        new.summary = "T".into();
        let upd = update_event_ics(&orig, &new, &old);
        assert!(upd.contains("RRULE:FREQ=WEEKLY;BYDAY=MO,WE") && upd.contains("EXDATE:"));
        // Wiederholung auf "Nie" setzen entfernt Regel und Ausnahmen
        let mut never = old.clone();
        never.repeat = Repeat::None;
        let upd = update_event_ics(&orig, &never, &old);
        assert!(!upd.contains("RRULE") && !upd.contains("EXDATE"));
    }

    #[test]
    fn wegzeit_wird_geparst_und_geaendert() {
        let orig = wrap(
            "SUMMARY:S\r\nDTSTART:20261214T090000\r\nDTEND:20261214T100000\r\nX-APPLE-TRAVEL-DURATION;VALUE=DURATION:PT45M",
        );
        let old = draft_from(&ev(&orig));
        assert_eq!(old.travel_min, 45);
        let mut n = old.clone();
        n.travel_min = 0;
        assert!(!update_event_ics(&orig, &n, &old).contains("TRAVEL"));
    }

    const TODO: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VTODO\r\nUID:t1\r\nSUMMARY:Paket abholen\r\nDUE;TZID=Europe/Vienna:20261221T160000\r\nDTSTART;TZID=Europe/Vienna:20261221T160000\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT15M\r\nDESCRIPTION:Erinnerung\r\nEND:VALARM\r\nEND:VTODO\r\nEND:VCALENDAR\r\n";

    #[test]
    fn vtodo_wird_als_erinnerung_gelesen() {
        let evs = parse_events(TODO);
        assert_eq!(evs.len(), 1);
        let e = &evs[0];
        assert!(e.todo && !e.done);
        assert_eq!(e.summary, "Paket abholen");
        assert_eq!(
            wien(e.start.to_local()).date(),
            NaiveDate::from_ymd_opt(2026, 12, 21).unwrap()
        );
    }

    #[test]
    fn vtodo_ohne_datum_wird_ignoriert() {
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VTODO\r\nUID:x\r\nSUMMARY:Irgendwann\r\nEND:VTODO\r\nEND:VCALENDAR\r\n";
        assert!(parse_events(ics).is_empty());
    }

    #[test]
    fn erledigt_setzen_laesst_alarm_unangetastet() {
        let ev = &parse_events(TODO)[0];
        let mut d = todo_draft(ev);
        d.done = true;
        d.notes = "Hinweis; wichtig".into();
        let out = update_todo_ics(TODO, &d);
        assert!(out.contains("STATUS:COMPLETED"));
        assert!(out.contains("PERCENT-COMPLETE:100"));
        assert!(out.contains("TRIGGER:-PT15M"));
        assert!(out.contains("DESCRIPTION:Erinnerung")); // Alarm-Text bleibt
        assert!(out.contains("DESCRIPTION:Hinweis\\; wichtig"));
        assert_eq!(out.matches("SUMMARY:").count(), 1);
        let back = &parse_events(&out)[0];
        assert!(back.done && back.todo);
        assert_eq!(back.description, "Hinweis; wichtig");
        assert_eq!(back.start.to_local(), ev.start.to_local());
        // wieder öffnen
        let mut d2 = todo_draft(back);
        d2.done = false;
        let open = update_todo_ics(&out, &d2);
        assert!(open.contains("STATUS:NEEDS-ACTION"));
        assert!(!open.contains("COMPLETED:"));
    }

    #[test]
    fn faelligkeit_ganztaegig_und_mit_uhrzeit() {
        let ev = &parse_events(TODO)[0];
        let mut d = todo_draft(ev);
        d.due = Some((NaiveDate::from_ymd_opt(2026, 12, 24).unwrap(), None));
        let out = update_todo_ics(TODO, &d);
        assert!(out.contains("DUE;VALUE=DATE:20261224"));
        let back = &parse_events(&out)[0];
        assert!(back.start.date_only);
    }

    fn tage(start: &str, rule: &str, bis: &str) -> Vec<String> {
        let e = ev(&wrap(&format!(
            "SUMMARY:x\r\nDTSTART:{start}\r\nRRULE:{rule}"
        )));
        occurrences(&e, dt("2026-01-01 00:00"), dt(bis))
            .iter()
            .map(|x| x.0.format("%Y-%m-%d").to_string())
            .collect()
    }

    #[test]
    fn taeglich_nur_werktags_laesst_wochenende_aus() {
        assert_eq!(
            tage(
                "20261203T090000",
                "FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR",
                "2026-12-09 00:00"
            ),
            ["2026-12-03", "2026-12-04", "2026-12-07", "2026-12-08"]
        );
    }

    #[test]
    fn letzter_werktag_im_monat() {
        assert_eq!(
            tage(
                "20261231T090000",
                "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1;COUNT=3",
                "2028-01-01 00:00"
            ),
            ["2026-12-31", "2027-01-29", "2027-02-26"]
        );
    }

    #[test]
    fn freitag_der_13() {
        assert_eq!(
            tage(
                "20261113T090000",
                "FREQ=MONTHLY;BYDAY=FR;BYMONTHDAY=13",
                "2027-12-31 00:00"
            ),
            ["2026-11-13", "2027-08-13"]
        );
    }

    #[test]
    fn wochenbeginn_sonntag_bei_zweiwoechiger_serie() {
        // Beispiel aus RFC 5545 (WKST), auf 2026 übertragen
        let r = |w: &str| {
            tage(
                "20260804T090000",
                &format!("FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST={w}"),
                "2027-01-01 00:00",
            )
        };
        assert_eq!(
            r("MO"),
            ["2026-08-04", "2026-08-09", "2026-08-18", "2026-08-23"]
        );
        assert_eq!(
            r("SU"),
            ["2026-08-04", "2026-08-16", "2026-08-18", "2026-08-30"]
        );
    }

    #[test]
    fn unmoegliche_oder_kaputte_regeln_stuerzen_nicht_ab() {
        let ende = "2030-01-01 00:00";
        assert!(
            tage(
                "20260101T090000",
                "FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=31",
                ende
            )
            .is_empty()
        );
        for f in ["DAILY", "WEEKLY", "MONTHLY", "YEARLY"] {
            let r = format!("FREQ={f};INTERVAL=4294967295;");
            assert_eq!(tage("20260101T090000", &r, ende).len(), 1, "{r}");
        }
        tage(
            "20260101T090000",
            "FREQ=MONTHLY;BYDAY=0MO,-9FR,ÄÖ;BYSETPOS=0",
            ende,
        );
    }

    #[test]
    fn zeitzonen_aus_outlook_und_mit_praefix() {
        assert_eq!(
            parse_tzid("W. Europe Standard Time"),
            Some(Tz::Europe__Berlin)
        );
        assert_eq!(
            parse_tzid("/x.org/2024/Europe/Vienna"),
            Some(Tz::Europe__Vienna)
        );
        assert_eq!(
            parse_tzid("/x/America/Argentina/Buenos_Aires"),
            Some(Tz::America__Argentina__Buenos_Aires)
        );
        assert_eq!(parse_tzid("Unsinn"), None);
    }

    /// Serie Mo 9:00, am 21.12. gelöscht, am 28.12. einzeln auf 15:00 verlegt.
    /// Der geänderte Einzeltermin steht absichtlich vor dem Haupttermin.
    const SERIE: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:x\r\nSUMMARY:Einzeln\r\nRECURRENCE-ID;TZID=Europe/Vienna:20261228T090000\r\nDTSTART;TZID=Europe/Vienna:20261228T150000\r\nDTEND;TZID=Europe/Vienna:20261228T160000\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:x\r\nSUMMARY:Serie\r\nDTSTART;TZID=Europe/Vienna:20261214T090000\r\nDTEND;TZID=Europe/Vienna:20261214T100000\r\nRRULE:FREQ=WEEKLY;BYDAY=MO;UNTIL=20270104T080000Z\r\nEXDATE;TZID=Europe/Vienna:20261221T090000\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    fn teile(ics: &str) -> (VEvent, Vec<VEvent>) {
        let (o, mut m): (Vec<_>, Vec<_>) = parse_events(ics)
            .into_iter()
            .partition(|e| e.recurrence_id.is_some());
        assert_eq!(m.len(), 1, "{ics}");
        (m.remove(0), o)
    }

    /// Lokale Zeit des Rechners → Wien, damit die Tests in jeder Zeitzone laufen.
    fn wien(l: NaiveDateTime) -> NaiveDateTime {
        Local
            .from_local_datetime(&l)
            .unwrap()
            .with_timezone(&Tz::Europe__Vienna)
            .naive_local()
    }

    fn starts(e: &VEvent) -> Vec<String> {
        occurrences(e, dt("2026-12-01 00:00"), dt("2027-02-01 00:00"))
            .iter()
            .map(|x| if e.all_day() { x.0 } else { wien(x.0) })
            .map(|x| x.format("%m-%d %H:%M").to_string())
            .collect()
    }

    #[test]
    fn aenderung_trifft_die_serie_nicht_den_einzeltermin() {
        let (m, _) = teile(SERIE);
        let old = draft_from(&m);
        let mut new = old.clone();
        new.summary = "Neu".into();
        let (m, o) = teile(&update_event_ics(SERIE, &new, &old));
        assert_eq!(
            (m.summary.as_str(), o[0].summary.as_str()),
            ("Neu", "Einzeln")
        );
    }

    #[test]
    fn verschobene_serie_nimmt_ausnahmen_mit() {
        let (m, _) = teile(SERIE);
        let old = draft_from(&m);
        let mut new = old.clone();
        // Montag 9:00 → Dienstag 14:00
        new.start += Duration::hours(29);
        new.end += Duration::hours(29);
        let ics = update_event_ics(SERIE, &new, &old);
        let (m, o) = teile(&ics);
        // 22.12. bleibt gelöscht; der 29.12. wird vom Einzeltermin ersetzt; Enddatum bleibt
        assert_eq!(starts(&m), ["12-15 14:00", "12-29 14:00"], "{ics}");
        assert_eq!(
            wien(o[0].recurrence_id.unwrap().to_local()),
            dt("2026-12-29 14:00")
        );
        assert_eq!(wien(o[0].start.to_local()), dt("2026-12-28 15:00"));
        assert!(
            ics.contains("DTSTART;TZID=Europe/Vienna:20261215T140000"),
            "{ics}"
        );
    }

    #[test]
    fn spaetere_uhrzeit_verliert_den_letzten_termin_nicht() {
        let (m, _) = teile(SERIE);
        assert_eq!(starts(&m).last().unwrap(), "01-04 09:00");
        let old = draft_from(&m);
        let mut new = old.clone();
        new.start += Duration::hours(5);
        new.end += Duration::hours(5);
        let (m, _) = teile(&update_event_ics(SERIE, &new, &old));
        assert_eq!(starts(&m).last().unwrap(), "01-04 14:00");
    }

    #[test]
    fn neues_enddatum_holt_geloeschte_termine_nicht_zurueck() {
        let (m, _) = teile(SERIE);
        let old = draft_from(&m);
        let mut new = old.clone();
        new.repeat_end = RepeatEnd::On(NaiveDate::from_ymd_opt(2027, 1, 11).unwrap());
        let (m, o) = teile(&update_event_ics(SERIE, &new, &old));
        assert_eq!(
            starts(&m),
            ["12-14 09:00", "12-28 09:00", "01-04 09:00", "01-11 09:00"]
        );
        assert_eq!(o.len(), 1);
    }

    #[test]
    fn serie_auf_nie_entfernt_auch_einzeltermine() {
        let (m, _) = teile(SERIE);
        let old = draft_from(&m);
        let mut new = old.clone();
        new.repeat = Repeat::None;
        let ics = update_event_ics(SERIE, &new, &old);
        let (m, o) = teile(&ics);
        assert!(
            o.is_empty() && m.rrule.is_none() && m.exdates.is_empty(),
            "{ics}"
        );
        assert_eq!(ics.matches("BEGIN:").count(), ics.matches("END:").count());
    }

    #[test]
    fn serie_auf_ganztaegig_behaelt_ausnahmen() {
        let (m, _) = teile(SERIE);
        let old = draft_from(&m);
        let mut new = old.clone();
        new.all_day = true;
        new.start = new.start.date().and_time(NaiveTime::MIN);
        new.end = new.start;
        let ics = update_event_ics(SERIE, &new, &old);
        let (m, o) = teile(&ics);
        assert!(ics.contains("EXDATE;VALUE=DATE:20261221"), "{ics}");
        assert_eq!(starts(&m), ["12-14 00:00", "12-28 00:00", "01-04 00:00"]);
        assert!(o[0].recurrence_id.unwrap().date_only);
    }

    #[test]
    fn umbruch_zaehlt_bytes_und_laesst_umlaute_heil() {
        let text = "Übergrößenträger 🎄 ".repeat(20);
        let f = fold(&format!("SUMMARY:{text}"));
        assert!(f.split("\r\n").all(|l| l.len() <= 75));
        assert_eq!(unfold(&f), [format!("SUMMARY:{text}")]);
    }
}
