//! CalDAV-Client für iCloud (Basic Auth mit app-spezifischem Passwort).

use crate::store::{Cache, CalendarInfo, Resource, Subscription};
use chrono::{Duration, Local, NaiveDate};
use reqwest::blocking::Client as Http;
use reqwest::{Method, Url};
use roxmltree::{Document, Node};

const ICLOUD: &str = "https://caldav.icloud.com/";

/// Startadresse; in Debug-Builds für Tests gegen einen lokalen Server umlenkbar.
fn base_url() -> String {
    #[cfg(debug_assertions)]
    if let Ok(u) = std::env::var("APFEL_CALDAV") {
        return u;
    }
    ICLOUD.into()
}

pub struct Client {
    http: Http,
    user: String,
    pass: String,
}

struct Resp {
    body: String,
}

fn child<'a>(n: Node<'a, 'a>, name: &str) -> Option<Node<'a, 'a>> {
    n.children()
        .find(|c| c.is_element() && c.tag_name().name() == name)
}
fn desc<'a>(n: Node<'a, 'a>, name: &str) -> Option<Node<'a, 'a>> {
    n.descendants()
        .find(|c| c.is_element() && c.tag_name().name() == name)
}
fn text(n: Option<Node>) -> String {
    n.and_then(|n| n.text()).unwrap_or("").trim().to_string()
}

fn parse_color(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() < 6 || !s.is_ascii() {
        return None;
    }
    let p = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
    Some([p(0)?, p(2)?, p(4)?])
}

fn http_client() -> Result<Http, String> {
    Http::builder()
        .user_agent("ApfelKalender/0.1")
        .timeout(std::time::Duration::from_secs(45))
        .build()
        .map_err(|e| e.to_string())
}

impl Client {
    #[cfg(test)]
    fn for_test(user: &str, pass: &str) -> Self {
        Client {
            http: Http::builder().no_proxy().build().unwrap(),
            user: user.into(),
            pass: pass.into(),
        }
    }

    pub fn new(user: &str, pass: &str) -> Result<Self, String> {
        Ok(Client {
            http: http_client()?,
            user: user.trim().to_string(),
            pass: pass.trim().to_string(),
        })
    }

    fn request(
        &self,
        method: &str,
        url: &str,
        depth: Option<&str>,
        body: Option<String>,
        headers: &[(&str, &str)],
    ) -> Result<Resp, String> {
        let m = Method::from_bytes(method.as_bytes()).map_err(|e| e.to_string())?;
        let mut rb = self
            .http
            .request(m, url)
            .basic_auth(&self.user, Some(&self.pass));
        if let Some(d) = depth {
            rb = rb.header("Depth", d);
        }
        for (k, v) in headers {
            rb = rb.header(*k, *v);
        }
        if let Some(b) = body {
            rb = rb
                .header("Content-Type", "application/xml; charset=utf-8")
                .body(b);
        }
        let r = rb.send().map_err(|e| format!("Netzwerkfehler: {e}"))?;
        let status = r.status().as_u16();
        let body = r.text().unwrap_or_default();
        match status {
            401 | 403 => Err(
                "Anmeldung fehlgeschlagen. Bitte Apple-ID und app-spezifisches Passwort prüfen (nicht das normale Apple-ID-Passwort)."
                    .into(),
            ),
            s if s >= 400 => Err(format!("Server antwortete mit HTTP {s}")),
            _ => Ok(Resp { body }),
        }
    }

    /// Findet die Kalender-Wurzel (calendar-home-set) des Accounts.
    pub fn discover(&self) -> Result<String, String> {
        let body = r#"<?xml version="1.0"?><d:propfind xmlns:d="DAV:"><d:prop><d:current-user-principal/></d:prop></d:propfind>"#;
        let base = base_url();
        let r = self.request("PROPFIND", &base, Some("0"), Some(body.into()), &[])?;
        let principal = parse_principal(&r.body, &base)?;

        let body = r#"<?xml version="1.0"?><d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><c:calendar-home-set/></d:prop></d:propfind>"#;
        let r = self.request("PROPFIND", &principal, Some("0"), Some(body.into()), &[])?;
        parse_home(&r.body, &principal)
    }

    pub fn list_calendars(&self, home: &str) -> Result<Vec<CalendarInfo>, String> {
        let body = r#"<?xml version="1.0"?>
<d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav" xmlns:a="http://apple.com/ns/ical/">
<d:prop><d:resourcetype/><d:displayname/><a:calendar-color/><c:supported-calendar-component-set/><d:current-user-privilege-set/></d:prop>
</d:propfind>"#;
        let r = self.request("PROPFIND", home, Some("1"), Some(body.into()), &[])?;
        parse_calendar_list(&r.body, home)
    }

    pub fn fetch_events(
        &self,
        cal: &CalendarInfo,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<Resource>, String> {
        let body = format!(
            r#"<?xml version="1.0"?>
<c:calendar-query xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
<d:prop><d:getetag/><c:calendar-data/></d:prop>
<c:filter><c:comp-filter name="VCALENDAR"><c:comp-filter name="VEVENT">
<c:time-range start="{}T000000Z" end="{}T000000Z"/>
</c:comp-filter></c:comp-filter></c:filter></c:calendar-query>"#,
            from.format("%Y%m%d"),
            to.format("%Y%m%d")
        );
        let r = self.request("REPORT", &cal.url, Some("1"), Some(body), &[])?;
        parse_report(&r.body, cal)
    }

    /// Lädt alle Erinnerungen (VTODO) einer Liste.
    pub fn fetch_todos(&self, cal: &CalendarInfo) -> Result<Vec<Resource>, String> {
        let body = r#"<?xml version="1.0"?>
<c:calendar-query xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
<d:prop><d:getetag/><c:calendar-data/></d:prop>
<c:filter><c:comp-filter name="VCALENDAR"><c:comp-filter name="VTODO"/></c:comp-filter></c:filter></c:calendar-query>"#;
        let r = self.request("REPORT", &cal.url, Some("1"), Some(body.into()), &[])?;
        parse_report(&r.body, cal)
    }

    /// Legt einen Termin an (`etag = None`) oder überschreibt einen bestehenden (`If-Match`).
    pub fn put_event(&self, url: &str, ics: &str, etag: Option<&str>) -> Result<(), String> {
        let rb = self
            .http
            .put(url)
            .basic_auth(&self.user, Some(&self.pass))
            .header("Content-Type", "text/calendar; charset=utf-8");
        let rb = match etag {
            Some(e) if !e.is_empty() => rb.header("If-Match", e),
            _ => rb.header("If-None-Match", "*"),
        };
        let r = rb
            .body(ics.to_string())
            .send()
            .map_err(|e| format!("Netzwerkfehler: {e}"))?;
        match r.status().as_u16() {
            200 | 201 | 204 => Ok(()),
            412 => Err("Der Termin wurde zwischenzeitlich woanders geändert. Bitte synchronisieren und nochmal versuchen.".into()),
            401 | 403 => Err("Keine Schreibrechte oder Anmeldung ungültig.".into()),
            s => Err(format!("Speichern fehlgeschlagen (HTTP {s})")),
        }
    }

    pub fn delete_event(&self, url: &str, etag: &str) -> Result<(), String> {
        let mut rb = self
            .http
            .delete(url)
            .basic_auth(&self.user, Some(&self.pass));
        if !etag.is_empty() {
            rb = rb.header("If-Match", etag);
        }
        let r = rb.send().map_err(|e| format!("Netzwerkfehler: {e}"))?;
        match r.status().as_u16() {
            200 | 204 | 404 => Ok(()),
            412 => Err("Der Termin wurde zwischenzeitlich woanders geändert. Bitte synchronisieren und nochmal versuchen.".into()),
            s => Err(format!("Löschen fehlgeschlagen (HTTP {s})")),
        }
    }
}

// ------------------------------------------------------------ Antworten auswerten (rein, testbar)

fn parse_principal(body: &str, base: &str) -> Result<String, String> {
    let doc = Document::parse(body).map_err(|e| format!("Ungültige Serverantwort: {e}"))?;
    let href = text(desc(doc.root(), "current-user-principal").and_then(|n| desc(n, "href")));
    if href.is_empty() {
        return Err("iCloud lieferte keinen Principal (Anmeldung ok?).".into());
    }
    let u = Url::parse(base)
        .and_then(|b| b.join(&href))
        .map_err(|e| e.to_string())?;
    Ok(u.to_string())
}

fn parse_home(body: &str, principal: &str) -> Result<String, String> {
    let doc = Document::parse(body).map_err(|e| e.to_string())?;
    let home = text(desc(doc.root(), "calendar-home-set").and_then(|n| desc(n, "href")));
    if home.is_empty() {
        return Err("Kein calendar-home-set gefunden.".into());
    }
    let u = Url::parse(principal)
        .and_then(|b| b.join(&home))
        .map_err(|e| e.to_string())?;
    Ok(u.to_string())
}

fn parse_calendar_list(body: &str, home: &str) -> Result<Vec<CalendarInfo>, String> {
    let doc = Document::parse(body).map_err(|e| e.to_string())?;
    let base = Url::parse(home).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for resp in doc
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "response")
    {
        let Some(rt) = desc(resp, "resourcetype") else {
            continue;
        };
        if child(rt, "calendar").is_none() {
            continue;
        }
        let comps: Vec<&str> = resp
            .descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == "comp")
            .filter_map(|n| n.attribute("name"))
            .collect();
        // Erinnerungslisten (VTODO) werden nicht geladen: Apple liefert die Erinnerungen
        // mit Datum nicht über CalDAV aus (nur der Mac-Kalender sieht sie).
        if !comps.is_empty() && !comps.contains(&"VEVENT") {
            continue;
        }
        let todo = false;
        let href = text(child(resp, "href"));
        let Ok(url) = base.join(&href) else { continue };
        let name = text(desc(resp, "displayname"));
        let color = parse_color(&text(desc(resp, "calendar-color"))).unwrap_or([10, 132, 255]);
        let writable = match desc(resp, "current-user-privilege-set") {
            Some(ps) => ps.descendants().any(|n| {
                n.is_element() && matches!(n.tag_name().name(), "write" | "write-content" | "all")
            }),
            None => true,
        };
        out.push(CalendarInfo {
            id: url.to_string(),
            name: if name.is_empty() {
                "Kalender".into()
            } else {
                name
            },
            color,
            url: url.to_string(),
            writable,
            subscribed: false,
            todo,
        });
    }
    Ok(out)
}

fn parse_report(body: &str, cal: &CalendarInfo) -> Result<Vec<Resource>, String> {
    let doc = Document::parse(body).map_err(|e| e.to_string())?;
    let base = Url::parse(&cal.url).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for resp in doc
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "response")
    {
        let ics = text(desc(resp, "calendar-data"));
        if ics.is_empty() {
            continue;
        }
        let href = base
            .join(&text(child(resp, "href")))
            .map(|u| u.to_string())
            .unwrap_or_default();
        out.push(Resource {
            calendar_id: cal.id.clone(),
            href,
            etag: text(desc(resp, "getetag")),
            ics,
        });
    }
    Ok(out)
}

pub fn fetch_subscription(sub: &Subscription) -> Result<(CalendarInfo, Resource), String> {
    let url = sub.url.replacen("webcal://", "https://", 1);
    let r = http_client()?
        .get(&url)
        .send()
        .map_err(|e| format!("{}: {e}", sub.name))?;
    if !r.status().is_success() {
        return Err(format!("{}: HTTP {}", sub.name, r.status().as_u16()));
    }
    let ics = r.text().map_err(|e| e.to_string())?;
    let id = format!("sub:{}", sub.url);
    Ok((
        CalendarInfo {
            id: id.clone(),
            name: sub.name.clone(),
            color: sub.color,
            url,
            writable: false,
            subscribed: true,
            todo: false,
        },
        Resource {
            calendar_id: id,
            href: sub.url.clone(),
            etag: String::new(),
            ics,
        },
    ))
}

pub struct SyncOutput {
    pub cache: Cache,
    pub warnings: Vec<String>,
}

/// Übernimmt den letzten bekannten Stand eines Kalenders, der gerade nicht geladen werden konnte.
fn keep_old(cache: &mut Cache, old: &Cache, id: &str) {
    cache.resources.extend(
        old.resources
            .iter()
            .filter(|r| r.calendar_id == id)
            .cloned(),
    );
}

/// Holt alle iCloud-Kalender samt Terminen (−1 Jahr … +2 Jahre) und die Abos.
/// Schlägt ein einzelner Kalender fehl, bleiben dessen Termine aus `old` stehen.
pub fn sync_all(
    user: &str,
    pass: &str,
    subs: &[Subscription],
    old: &Cache,
) -> Result<SyncOutput, String> {
    let client = Client::new(user, pass)?;
    let home = client.discover()?;
    let cals = client.list_calendars(&home)?;
    let today = Local::now().date_naive();
    let (from, to) = (today - Duration::days(365), today + Duration::days(730));
    let mut cache = Cache::default();
    let mut warnings = Vec::new();
    for cal in cals {
        let fetched = if cal.todo {
            client.fetch_todos(&cal)
        } else {
            client.fetch_events(&cal, from, to)
        };
        match fetched {
            Ok(mut res) => cache.resources.append(&mut res),
            Err(e) => {
                warnings.push(format!("{}: {e}", cal.name));
                keep_old(&mut cache, old, &cal.id);
            }
        }
        cache.calendars.push(cal);
    }
    for sub in subs {
        match fetch_subscription(sub) {
            Ok((c, r)) => {
                cache.calendars.push(c);
                cache.resources.push(r);
            }
            Err(e) => {
                warnings.push(e);
                let id = format!("sub:{}", sub.url);
                cache
                    .calendars
                    .extend(old.calendars.iter().filter(|c| c.id == id).cloned());
                keep_old(&mut cache, old, &id);
            }
        }
    }
    cache.synced_at = Some(Local::now().format("%d.%m.%Y %H:%M").to_string());
    Ok(SyncOutput { cache, warnings })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRINCIPAL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<multistatus xmlns="DAV:"><response><href>/</href><propstat><prop>
<current-user-principal><href>/1234567890/principal/</href></current-user-principal>
</prop><status>HTTP/1.1 200 OK</status></propstat></response></multistatus>"#;

    const HOME: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<multistatus xmlns="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav"><response><href>/1234567890/principal/</href><propstat><prop>
<C:calendar-home-set><href>https://p57-caldav.icloud.com:443/1234567890/calendars/</href></C:calendar-home-set>
</prop><status>HTTP/1.1 200 OK</status></propstat></response></multistatus>"#;

    const LIST: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<multistatus xmlns="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav" xmlns:A="http://apple.com/ns/ical/">
<response><href>/1234567890/calendars/</href><propstat><prop><resourcetype><collection/></resourcetype></prop><status>HTTP/1.1 200 OK</status></propstat></response>
<response><href>/1234567890/calendars/home/</href><propstat><prop>
<resourcetype><collection/><C:calendar/></resourcetype><displayname>Privat</displayname>
<A:calendar-color>#0A84FFFF</A:calendar-color>
<C:supported-calendar-component-set><C:comp name="VEVENT"/></C:supported-calendar-component-set>
<current-user-privilege-set><privilege><read/></privilege><privilege><write/></privilege></current-user-privilege-set>
</prop><status>HTTP/1.1 200 OK</status></propstat></response>
<response><href>/1234567890/calendars/work/</href><propstat><prop>
<resourcetype><collection/><C:calendar/></resourcetype><displayname>Arbeit</displayname>
<A:calendar-color>#8E8E93</A:calendar-color>
<C:supported-calendar-component-set><C:comp name="VEVENT"/></C:supported-calendar-component-set>
<current-user-privilege-set><privilege><read/></privilege></current-user-privilege-set>
</prop><status>HTTP/1.1 200 OK</status></propstat></response>
<response><href>/1234567890/calendars/tasks/</href><propstat><prop>
<resourcetype><collection/><C:calendar/></resourcetype><displayname>Erinnerungen</displayname>
<C:supported-calendar-component-set><C:comp name="VTODO"/></C:supported-calendar-component-set>
</prop><status>HTTP/1.1 200 OK</status></propstat></response>
</multistatus>"##;

    const REPORT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<multistatus xmlns="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">
<response><href>/1234567890/calendars/home/abc.ics</href><propstat><prop>
<getetag>"C=12@U=34"</getetag>
<C:calendar-data>BEGIN:VCALENDAR
VERSION:2.0
BEGIN:VEVENT
UID:abc
SUMMARY:Besprechung
DTSTART;TZID=Europe/Vienna:20261218T100000
DTEND;TZID=Europe/Vienna:20261218T110000
END:VEVENT
END:VCALENDAR
</C:calendar-data></prop><status>HTTP/1.1 200 OK</status></propstat></response>
</multistatus>"#;

    #[test]
    fn principal_und_home() {
        let p = parse_principal(PRINCIPAL, ICLOUD).unwrap();
        assert_eq!(p, "https://caldav.icloud.com/1234567890/principal/");
        let h = parse_home(HOME, &p).unwrap();
        assert_eq!(h, "https://p57-caldav.icloud.com/1234567890/calendars/");
    }

    #[test]
    fn kalenderliste_ohne_erinnerungen() {
        let home = "https://p57-caldav.icloud.com/1234567890/calendars/";
        let l = parse_calendar_list(LIST, home).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].name, "Privat");
        assert_eq!(l[0].color, [0x0A, 0x84, 0xFF]);
        assert_eq!(
            l[0].url,
            "https://p57-caldav.icloud.com/1234567890/calendars/home/"
        );
        assert!(l[0].writable);
        assert_eq!(l[1].name, "Arbeit");
        assert!(!l[1].writable);
    }

    #[test]
    fn report_liefert_ics_und_etag() {
        let cal = CalendarInfo {
            id: "c".into(),
            name: "Privat".into(),
            color: [0; 3],
            url: "https://p57-caldav.icloud.com/1234567890/calendars/home/".into(),
            writable: true,
            subscribed: false,
            todo: false,
        };
        let r = parse_report(REPORT, &cal).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].etag, "\"C=12@U=34\"");
        assert_eq!(
            r[0].href,
            "https://p57-caldav.icloud.com/1234567890/calendars/home/abc.ics"
        );
        let ev = crate::ical::parse_events(&r[0].ics);
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].summary, "Besprechung");
    }

    /// Minimaler HTTP-Server: nimmt eine Anfrage entgegen, antwortet mit `status`, liefert die Rohanfrage zurück.
    fn mock(status: &'static str) -> (String, std::thread::JoinHandle<String>) {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/cal/ev.ics", l.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut buf = Vec::new();
            let mut tmp = [0u8; 4096];
            loop {
                let n = s.read(&mut tmp).unwrap();
                buf.extend_from_slice(&tmp[..n]);
                let txt = String::from_utf8_lossy(&buf).to_string();
                if let Some(i) = txt.find("\r\n\r\n") {
                    let len = txt[..i]
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if buf.len() >= i + 4 + len {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            s.write_all(
                format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .unwrap();
            String::from_utf8_lossy(&buf).to_string()
        });
        (url, h)
    }

    #[test]
    fn put_neu_sendet_if_none_match() {
        let (url, h) = mock("201 Created");
        Client::for_test("u", "p")
            .put_event(&url, "BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n", None)
            .unwrap();
        let req = h.join().unwrap().to_ascii_lowercase();
        assert!(req.starts_with("put /cal/ev.ics"));
        assert!(
            req.contains("if-none-match: *")
                && req.contains("text/calendar")
                && req.contains("authorization: basic")
        );
        assert!(req.contains("begin:vcalendar"));
    }

    #[test]
    fn put_update_sendet_if_match_und_meldet_konflikt() {
        let (url, h) = mock("412 Precondition Failed");
        let r = Client::for_test("u", "p").put_event(&url, "x", Some("\"E1\""));
        assert!(r.unwrap_err().contains("zwischenzeitlich"));
        assert!(
            h.join()
                .unwrap()
                .to_ascii_lowercase()
                .contains("if-match: \"e1\"")
        );
    }

    #[test]
    fn delete_sendet_if_match() {
        let (url, h) = mock("204 No Content");
        Client::for_test("u", "p")
            .delete_event(&url, "\"E2\"")
            .unwrap();
        let req = h.join().unwrap().to_ascii_lowercase();
        assert!(req.starts_with("delete /cal/ev.ics") && req.contains("if-match: \"e2\""));
    }
}
