//! Deinstallation von ApfelKalender: entfernt Programmordner, Einstellungen/Cache,
//! das iCloud-App-Passwort aus dem Windows-Credential-Manager und Verknüpfungen.

use std::io::{Write, stdin, stdout};
use std::path::{Path, PathBuf};
use std::process::Command;

const APP_EXE: &str = "apfel-kalender.exe";
const SERVICE: &str = "ApfelKalender";

fn ask(q: &str) -> bool {
    print!("{q} [j/N] ");
    let _ = stdout().flush();
    let mut s = String::new();
    let _ = stdin().read_line(&mut s);
    matches!(s.trim().to_lowercase().as_str(), "j" | "ja" | "y" | "yes")
}

#[cfg(windows)]
fn hidden(cmd: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
}
#[cfg(not(windows))]
fn hidden(cmd: &mut Command) -> &mut Command {
    cmd
}

fn username(data_dir: &Path) -> Option<String> {
    let s = std::fs::read_to_string(data_dir.join("config.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&s).ok()?;
    let u = v.get("username")?.as_str()?.to_string();
    (!u.is_empty()).then_some(u)
}

#[cfg(windows)]
fn delete_credential(user: &str) -> bool {
    match keyring::Entry::new(SERVICE, user).and_then(|e| e.delete_credential()) {
        Ok(()) => true,
        Err(keyring::Error::NoEntry) => true,
        Err(_) => false,
    }
}
#[cfg(not(windows))]
fn delete_credential(_user: &str) -> bool {
    let _ = SERVICE;
    true
}

fn remove_dir(p: &Path) -> String {
    if !p.exists() {
        return "nicht vorhanden".into();
    }
    match std::fs::remove_dir_all(p) {
        Ok(()) => "entfernt".into(),
        Err(e) => format!("FEHLER: {e}"),
    }
}

fn main() {
    let exe = std::env::current_exe().expect("Programmpfad unbekannt");
    let install: PathBuf = exe.parent().expect("kein Ordner").to_path_buf();
    let data_dir = dirs::config_dir().map(|d| d.join("ApfelKalender"));
    let yes = std::env::args().any(|a| a == "--yes");

    // Sicherheitsnetz: nur löschen, wenn hier wirklich das Programm liegt
    let is_install = install.join(APP_EXE).exists() && install.components().count() >= 3;

    println!("ApfelKalender deinstallieren\n");
    if is_install {
        println!("  Programmordner:    {}", install.display());
    } else {
        println!(
            "  Programmordner:    wird NICHT gelöscht ({APP_EXE} liegt nicht neben diesem Programm)"
        );
    }
    if let Some(d) = &data_dir {
        println!("  Einstellungen/Cache: {}", d.display());
    }
    println!("  iCloud-App-Passwort im Windows-Credential-Manager");
    println!("  Verknüpfungen (Desktop, Startmenü)\n");
    println!("Deine Kalender in iCloud bleiben unberührt.\n");
    if !yes && !ask("Wirklich alles entfernen?") {
        println!("Abgebrochen.");
        return;
    }

    // 1) Laufende App beenden
    let _ = hidden(Command::new("taskkill").args(["/F", "/IM", APP_EXE])).output();
    std::thread::sleep(std::time::Duration::from_millis(600));

    // 2) App-Passwort
    let user = data_dir.as_deref().and_then(username);
    match &user {
        Some(u) => println!(
            "App-Passwort:        {}",
            if delete_credential(u) {
                "entfernt"
            } else {
                "FEHLER (Eintrag bitte manuell löschen)"
            }
        ),
        None => println!("App-Passwort:        kein Benutzer gespeichert"),
    }

    // 3) Einstellungen + Cache
    if let Some(d) = &data_dir {
        println!("Einstellungen/Cache: {}", remove_dir(d));
    }

    // 4) Verknüpfungen
    let mut lnk_dirs: Vec<PathBuf> = vec![];
    if let Some(d) = dirs::desktop_dir() {
        lnk_dirs.push(d);
    }
    if let Some(d) = dirs::config_dir() {
        lnk_dirs.push(d.join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Some(pd) = std::env::var_os("PUBLIC") {
        lnk_dirs.push(PathBuf::from(pd).join("Desktop"));
    }
    if let Some(pd) = std::env::var_os("ProgramData") {
        lnk_dirs.push(PathBuf::from(pd).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    let mut n = 0;
    for d in lnk_dirs {
        for name in ["ApfelCal", "ApfelKalender", "Apfel Kalender"] {
            let f = d.join(format!("{name}.lnk"));
            if f.exists() && std::fs::remove_file(&f).is_ok() {
                n += 1;
            }
        }
    }
    println!("Verknüpfungen:       {n} entfernt");

    // 5) Programmordner samt diesem Programm: erst nach dem Beenden löschbar
    if is_install {
        let tmp = std::env::temp_dir();
        let cmd = format!(
            "ping 127.0.0.1 -n 4 >nul & rmdir /s /q \"{}\"",
            install.display()
        );
        let _ = hidden(Command::new("cmd").args(["/C", &cmd]).current_dir(tmp)).spawn();
        println!("Programmordner:      wird in wenigen Sekunden entfernt");
    }
    println!("\nFertig. Dieses Fenster schließt sich gleich.");
    std::thread::sleep(std::time::Duration::from_secs(3));
}
