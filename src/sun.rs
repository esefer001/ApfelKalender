//! Sonnenauf-/-untergang (NOAA-Näherung) für den automatischen Dark Mode.

use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Utc};

/// (Aufgang, Untergang) in UTC. `None` bei Polartag/-nacht.
pub fn sun_times(date: NaiveDate, lat: f64, lon: f64) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    let n = date.ordinal() as f64;
    let g = 2.0 * std::f64::consts::PI / 365.0 * (n - 1.0);
    let eqtime = 229.18
        * (0.000075 + 0.001868 * g.cos()
            - 0.032077 * g.sin()
            - 0.014615 * (2.0 * g).cos()
            - 0.040849 * (2.0 * g).sin());
    let decl = 0.006918 - 0.399912 * g.cos() + 0.070257 * g.sin() - 0.006758 * (2.0 * g).cos()
        + 0.000907 * (2.0 * g).sin()
        - 0.002697 * (3.0 * g).cos()
        + 0.00148 * (3.0 * g).sin();
    let lat_r = lat.to_radians();
    let cos_ha =
        (90.833f64.to_radians().cos() / (lat_r.cos() * decl.cos())) - lat_r.tan() * decl.tan();
    if !(-1.0..=1.0).contains(&cos_ha) {
        return None;
    }
    let ha = cos_ha.acos().to_degrees();
    let rise_min = 720.0 - 4.0 * (lon + ha) - eqtime;
    let set_min = 720.0 - 4.0 * (lon - ha) - eqtime;
    let midnight = Utc.from_utc_datetime(&date.and_hms_opt(0, 0, 0)?);
    Some((
        midnight + Duration::seconds((rise_min * 60.0) as i64),
        midnight + Duration::seconds((set_min * 60.0) as i64),
    ))
}

/// Ist es gerade hell? Prüft Aufgang/Untergang des UTC-Tages sowie des Vor- und Folgetages,
/// damit Orte weit von UTC nicht um Mitternacht falsch liegen.
pub fn is_daytime(now: DateTime<Utc>, lat: f64, lon: f64) -> bool {
    for off in [-1i64, 0, 1] {
        let d = (now + Duration::days(off)).date_naive();
        match sun_times(d, lat, lon) {
            Some((r, s)) => {
                if now >= r && now < s {
                    return true;
                }
            }
            None => {
                // Polartag, wenn die Sonne im Sommer nicht untergeht, sonst Polarnacht
                let summer = (lat >= 0.0) == (4..=9).contains(&d.month());
                return summer;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIENNA: (f64, f64) = (48.2082, 16.3738);

    fn utc(s: &str) -> DateTime<Utc> {
        Utc.from_utc_datetime(&chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap())
    }

    #[test]
    fn wien_dezember() {
        // Realwerte 19.12.: ca. 07:36 / 16:04 MEZ = 06:36 / 15:04 UTC
        let (r, s) = sun_times(
            NaiveDate::from_ymd_opt(2026, 12, 19).unwrap(),
            VIENNA.0,
            VIENNA.1,
        )
        .unwrap();
        assert!(
            (r - utc("2026-12-19 06:36")).num_minutes().abs() <= 6,
            "{r}"
        );
        assert!(
            (s - utc("2026-12-19 15:04")).num_minutes().abs() <= 6,
            "{s}"
        );
    }

    #[test]
    fn wien_sommer() {
        // 21.06.: ca. 05:00 / 20:53 MESZ = 03:00 / 18:53 UTC
        let (r, s) = sun_times(
            NaiveDate::from_ymd_opt(2026, 6, 21).unwrap(),
            VIENNA.0,
            VIENNA.1,
        )
        .unwrap();
        assert!(
            (r - utc("2026-06-21 03:00")).num_minutes().abs() <= 8,
            "{r}"
        );
        assert!(
            (s - utc("2026-06-21 18:53")).num_minutes().abs() <= 8,
            "{s}"
        );
    }

    #[test]
    fn tag_und_nacht() {
        assert!(is_daytime(utc("2026-12-19 10:00"), VIENNA.0, VIENNA.1));
        assert!(!is_daytime(utc("2026-12-19 17:00"), VIENNA.0, VIENNA.1));
        assert!(!is_daytime(utc("2026-12-19 05:00"), VIENNA.0, VIENNA.1));
        assert!(is_daytime(utc("2026-06-21 17:00"), VIENNA.0, VIENNA.1));
    }

    #[test]
    fn polarnacht_und_polartag() {
        assert!(!is_daytime(utc("2026-12-19 12:00"), 78.2, 15.6)); // Spitzbergen
        assert!(is_daytime(utc("2026-06-21 00:00"), 78.2, 15.6));
    }
}
