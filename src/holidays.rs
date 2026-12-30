//! Österreichische Feiertage und Gedenktage, offline berechnet (kein Online-Dienst nötig).
//! Gesetzliche Feiertage plus die üblichen Brauchtumstage, die auch Apples Kalender zeigt.

use chrono::{Datelike, Duration, NaiveDate, Weekday};

pub const BUILTIN_ID: &str = "builtin:at-holidays";

/// Ostersonntag (Gregorianischer Kalender, "Anonymous Gregorian algorithm").
pub fn easter(y: i32) -> NaiveDate {
    let (a, b, c) = (y % 19, y / 100, y % 100);
    let (d, e) = (b / 4, b % 4);
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let (i, k) = (c / 4, c % 4);
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = (h + l - 7 * m + 114) % 31 + 1;
    NaiveDate::from_ymd_opt(y, month as u32, day as u32).unwrap()
}

fn nth_sunday(y: i32, m: u32, n: u32) -> NaiveDate {
    NaiveDate::from_weekday_of_month_opt(y, m, Weekday::Sun, n as u8).unwrap()
}

pub fn austria(y: i32) -> Vec<(NaiveDate, &'static str)> {
    let d = |m: u32, day: u32| NaiveDate::from_ymd_opt(y, m, day).unwrap();
    let e = easter(y);
    let eo = |n: i64| e + Duration::days(n);
    let dec24 = d(12, 24);
    let advent4 = dec24 - Duration::days(dec24.weekday().num_days_from_sunday() as i64);
    let mut v = vec![
        (d(1, 1), "Neujahr"),
        (d(1, 6), "Heilige Drei Könige"),
        (d(2, 14), "Valentinstag"),
        (eo(-47), "Faschingsdienstag"),
        (eo(-46), "Aschermittwoch"),
        (eo(-7), "Palmsonntag"),
        (eo(-3), "Gründonnerstag"),
        (eo(-2), "Karfreitag"),
        (e, "Ostersonntag"),
        (eo(1), "Ostermontag"),
        (d(5, 1), "Staatsfeiertag"),
        (nth_sunday(y, 5, 2), "Muttertag"),
        (eo(39), "Christi Himmelfahrt"),
        (eo(49), "Pfingstsonntag"),
        (eo(50), "Pfingstmontag"),
        (eo(60), "Fronleichnam"),
        (nth_sunday(y, 6, 2), "Vatertag"),
        (d(8, 15), "Mariä Himmelfahrt"),
        (d(10, 26), "Nationalfeiertag"),
        (d(10, 31), "Halloween"),
        (d(11, 1), "Allerheiligen"),
        (d(11, 2), "Allerseelen"),
        (d(11, 11), "Martinstag"),
        (advent4 - Duration::days(21), "1. Advent"),
        (advent4 - Duration::days(14), "2. Advent"),
        (advent4 - Duration::days(7), "3. Advent"),
        (advent4, "4. Advent"),
        (d(12, 6), "Nikolo"),
        (d(12, 8), "Mariä Empfängnis"),
        (d(12, 24), "Heiliger Abend"),
        (d(12, 25), "Christtag"),
        (d(12, 26), "Stefanitag"),
        (d(12, 31), "Silvester"),
    ];
    v.sort_by_key(|(date, _)| *date);
    v
}

/// iCalendar-Text mit allen Tagen der Jahre `from..=to`.
pub fn austria_ics(from: i32, to: i32) -> String {
    let mut s =
        String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Apfel Kalender//Feiertage\r\n");
    for y in from..=to {
        for (i, (date, name)) in austria(y).into_iter().enumerate() {
            s.push_str(&format!(
                "BEGIN:VEVENT\r\nUID:at-{y}-{i}@apfel-kalender\r\nSUMMARY:{name}\r\nDTSTART;VALUE=DATE:{}\r\nDTEND;VALUE=DATE:{}\r\nEND:VEVENT\r\n",
                date.format("%Y%m%d"),
                (date + Duration::days(1)).format("%Y%m%d"),
            ));
        }
    }
    s.push_str("END:VCALENDAR\r\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(y: i32, name: &str) -> String {
        austria(y)
            .into_iter()
            .find(|(_, n)| *n == name)
            .unwrap()
            .0
            .format("%Y-%m-%d")
            .to_string()
    }

    #[test]
    fn ostern_stimmt_fuer_bekannte_jahre() {
        for (y, m, d) in [
            (2024, 3, 31),
            (2025, 4, 20),
            (2026, 4, 5),
            (2027, 3, 28),
            (2028, 4, 16),
            (2038, 4, 25),
        ] {
            assert_eq!(easter(y), NaiveDate::from_ymd_opt(y, m, d).unwrap(), "{y}");
        }
    }

    #[test]
    fn bewegliche_feiertage_2026() {
        assert_eq!(find(2026, "Karfreitag"), "2026-04-03");
        assert_eq!(find(2026, "Ostermontag"), "2026-04-06");
        assert_eq!(find(2026, "Christi Himmelfahrt"), "2026-05-14");
        assert_eq!(find(2026, "Pfingstmontag"), "2026-05-25");
        assert_eq!(find(2026, "Fronleichnam"), "2026-06-04");
        assert_eq!(find(2026, "Muttertag"), "2026-05-10");
    }

    #[test]
    fn advent_wie_im_dezember_2026_screenshot() {
        assert_eq!(find(2026, "1. Advent"), "2026-11-29");
        assert_eq!(find(2026, "2. Advent"), "2026-12-06");
        assert_eq!(find(2026, "3. Advent"), "2026-12-13");
        assert_eq!(find(2026, "4. Advent"), "2026-12-20");
        // 24.12. ist Sonntag → dann ist der 4. Advent der 24.12.
        assert_eq!(find(2023, "4. Advent"), "2023-12-24");
    }

    #[test]
    fn ics_ist_lesbar() {
        let ev = crate::ical::parse_events(&austria_ics(2026, 2027));
        assert_eq!(ev.len(), 2 * austria(2026).len());
        assert!(ev.iter().all(|e| e.all_day()));
    }
}
