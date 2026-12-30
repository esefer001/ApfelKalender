//! Einstellungen, Offline-Cache und Passwort-Ablage.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone)]
pub struct Subscription {
    pub name: String,
    pub url: String,
    pub color: [u8; 3],
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
pub enum Appearance {
    /// folgt der Windows-Einstellung (Standard)
    #[default]
    System,
    /// hell am Tag, dunkel zwischen Sonnenuntergang und Sonnenaufgang
    Auto,
    Light,
    Dark,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub appearance: Appearance,
    /// Standort für Sonnenauf-/untergang (Standard: Wien)
    pub lat: f64,
    pub lon: f64,
    pub username: String,
    /// IDs ausgeblendeter Kalender
    pub hidden: Vec<String>,
    pub subscriptions: Vec<Subscription>,
    /// Eingebaute österreichische Feiertage anzeigen
    pub holidays: bool,
    pub sidebar_open: bool,
    /// zuletzt gewählter Kalender für neue Termine
    pub last_cal: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            appearance: Appearance::System,
            lat: 48.2082,
            lon: 16.3738,
            username: String::new(),
            hidden: vec![],
            subscriptions: vec![],
            holidays: true,
            sidebar_open: true,
            last_cal: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct CalendarInfo {
    pub id: String,
    pub name: String,
    pub color: [u8; 3],
    pub url: String,
    pub writable: bool,
    pub subscribed: bool,
    /// Erinnerungsliste (VTODO)
    #[serde(default)]
    pub todo: bool,
}

/// Sammel-Eintrag in der Seitenleiste für alle Erinnerungslisten.
pub const REMINDERS_ID: &str = "reminders:all";

#[derive(Serialize, Deserialize, Clone)]
pub struct Resource {
    pub calendar_id: String,
    pub href: String,
    pub etag: String,
    pub ics: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Cache {
    pub calendars: Vec<CalendarInfo>,
    pub resources: Vec<Resource>,
    pub synced_at: Option<String>,
}

fn dir() -> PathBuf {
    let d = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ApfelKalender");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn read_json<T: for<'a> Deserialize<'a>>(name: &str) -> Option<T> {
    serde_json::from_slice(&std::fs::read(dir().join(name)).ok()?).ok()
}

fn write_json<T: Serialize>(name: &str, v: &T) {
    if let Ok(bytes) = serde_json::to_vec(v) {
        let tmp = dir().join(format!("{name}.tmp"));
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, dir().join(name));
        }
    }
}

pub fn load_config() -> Config {
    let mut c: Config = read_json("config.json").unwrap_or_default();
    // Frühere Version: Feiertage per Apple-Feed → jetzt eingebaut
    c.subscriptions
        .retain(|s| !s.url.contains("holidays/at_de.ics"));
    c.hidden.retain(|h| !h.contains("holidays/at_de.ics"));
    c
}
pub fn save_config(c: &Config) {
    write_json("config.json", c)
}
pub fn load_cache() -> Cache {
    read_json("cache.json").unwrap_or_default()
}
pub fn save_cache(c: &Cache) {
    write_json("cache.json", c)
}

// ------------------------------------------------------------- Passwort

#[cfg(windows)]
mod secret {
    const SERVICE: &str = "ApfelKalender";
    pub fn get(user: &str) -> Option<String> {
        keyring::Entry::new(SERVICE, user).ok()?.get_password().ok()
    }
    pub fn set(user: &str, pw: &str) -> Result<(), String> {
        keyring::Entry::new(SERVICE, user)
            .and_then(|e| e.set_password(pw))
            .map_err(|e| e.to_string())
    }
    pub fn delete(user: &str) {
        if let Ok(e) = keyring::Entry::new(SERVICE, user) {
            let _ = e.delete_credential();
        }
    }
}

// Nur für Entwicklung unter Linux/macOS: Klartextdatei. Unter Windows kommt der Credential Manager zum Einsatz.
#[cfg(not(windows))]
mod secret {
    use super::dir;
    pub fn get(_user: &str) -> Option<String> {
        std::fs::read_to_string(dir().join("dev-password.txt")).ok()
    }
    pub fn set(_user: &str, pw: &str) -> Result<(), String> {
        std::fs::write(dir().join("dev-password.txt"), pw).map_err(|e| e.to_string())
    }
    pub fn delete(_user: &str) {
        let _ = std::fs::remove_file(dir().join("dev-password.txt"));
    }
}

pub fn get_password(user: &str) -> Option<String> {
    secret::get(user)
}
pub fn set_password(user: &str, pw: &str) -> Result<(), String> {
    secret::set(user, pw)
}
pub fn delete_password(user: &str) {
    secret::delete(user)
}
