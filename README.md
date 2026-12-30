<div align="center">

<img src="assets/icon256.png" width="128" alt="ApfelKalender Icon">

# ApfelKalender

**Ein Kalender im Apple-Look für Windows – mit deinen iCloud-Kalendern.**

Geschrieben in Rust mit [egui](https://github.com/emilk/egui) · Sync per CalDAV · eine einzige `.exe`, keine Installation nötig

![Rust](https://img.shields.io/badge/Rust-2024-orange?logo=rust)
![Plattform](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows)
![Sync](https://img.shields.io/badge/Sync-iCloud%20CalDAV-lightgrey)

</div>

---

## Wozu das Ganze?

Wer seine Termine am iPhone oder Mac pflegt, hat unter Windows keinen vernünftigen Kalender dafür. ApfelKalender holt deine iCloud-Kalender auf den PC und zeigt sie so an, wie man es von Apple Kalender kennt. Termine kannst du auch direkt am PC anlegen und ändern, sie landen per CalDAV wieder in iCloud und erscheinen kurz darauf am iPhone.

> Die App ist ein unabhängiges Hobbyprojekt und steht in keiner Verbindung zu Apple. „Apple“, „iCloud“, „iPhone“ und „Mac“ sind Marken von Apple Inc.

<div align="center">
<img src="docs/screenshots/suche-hell.png" width="49%" alt="Monatsansicht hell + Suche">
<img src="docs/screenshots/monat-dunkel.png" width="49%" alt="Monatsansicht dunkel">
<img src="docs/screenshots/woche-hell.png" width="49%" alt="Wochenansicht">
<img src="docs/screenshots/popover-hell.png" width="49%" alt="Termin bearbeiten">
</div>

<sub>Die Screenshots zeigen Beispieldaten, keinen echten Kalender.</sub>

## Funktionen

### Ansichten
- **Tag, Woche, Monat, Jahr**, dazu ein Mini-Monat in der Seitenleiste
- **Stufenloses Scrollen im Monat**, Woche für Woche mit weichem Nachlauf wie bei Apple. Der Monatsname oben folgt der Scrollposition
- **Sa/So leicht abgesetzt**, Tage außerhalb des aktuellen Monats gedimmt
- **Hell, Dunkel oder automatisch**: wie Windows, nach Sonnenauf-/untergang (Standort einstellbar, Standard Wien), immer hell oder immer dunkel
- **Einklappbare Seitenleiste** mit Kalenderliste zum Ein- und Ausblenden einzelner iCloud-Kalender

### Termine
- **Anlegen und Bearbeiten im Apple-Popover**: Titel, Kalender, Ort, ganztägig, Beginn/Ende, Wiederholen, Wegzeit, Erinnerung, Notizen, URL, Löschen
- **Wiederholungstermine** (täglich, wöchentlich, monatlich, jährlich, Ausnahmen, geänderte Einzeltermine) werden korrekt dargestellt
- **Suche** über Titel, Ort und Notizen mit Liste „Bevorstehend“ / „Vergangen“. Ein Klick springt zum Tag und öffnet den Termin
- **Österreichische Feiertage und Brauchtumstage** sind eingebaut und werden offline berechnet, es gibt dafür keinen Online-Dienst
- **Offline-Cache**: Die App startet sofort, auch ohne Netz

### Tastatur und Maus

| Aktion | Bedienung |
|---|---|
| Neuer Termin | `+` oben links, `Strg`+`N`, Doppelklick auf einen Tag, Doppelklick oder Ziehen im Zeitraster (Woche/Tag) |
| Termin bearbeiten | Klick auf den Termin |
| Popover schließen / abbrechen | `Esc`, „Abbrechen“ oder Klick daneben |
| Suche | Lupe rechts oben oder `Strg`+`F` |
| Seitenleiste ein-/ausklappen | Symbol links oben oder `Strg`+`Alt`+`S` |
| Blättern | Mausrad (Monat: stufenlos), `←` / `→`, in Woche/Tag Umschalt+Rad oder horizontales Scrollen |

## Installation

Es gibt keinen Installer. Du brauchst die fertige `apfel-kalender.exe`:

- **Herunterladen** unter [Releases](https://github.com/esefer001/ApfelKalender/releases). Die Datei ist nicht signiert, Windows SmartScreen kann deshalb beim ersten Start warnen, oder
- **Selbst bauen** (siehe unten), oder
- **GitHub Actions**: *Actions → Windows-Build → Run workflow*, danach das Artifact herunterladen

Lege die `.exe` in einen Ordner deiner Wahl, zum Beispiel `C:\Program Files\ApfelKalender`, und erstelle bei Bedarf eine Verknüpfung auf dem Desktop oder im Startmenü. Das Icon liegt unter `assets/ApfelKalender.ico`.

## Anmelden

ApfelKalender verwendet **kein** Apple-ID-Passwort, sondern ein app-spezifisches Passwort:

1. Auf <https://account.apple.com> unter *Anmeldung und Sicherheit → App-spezifische Passwörter* ein Passwort erzeugen.
2. In der App das Zahnrad ⚙ öffnen, Apple-ID und dieses Passwort eintragen, *Anmelden*.

Das Passwort liegt im **Windows-Anmeldeinformationsspeicher** (Dienst `ApfelKalender`), niemals im Klartext auf der Platte. Einstellungen und Cache liegen unter `%APPDATA%\ApfelKalender`.

## Bauen

Voraussetzung ist [rustup](https://rustup.rs) mit der MSVC-Toolchain.

```
git clone https://github.com/esefer001/ApfelKalender.git
cd ApfelKalender
cargo build --release
```

Danach liegen in `target\release\`:

- `apfel-kalender.exe` – die App
- `uninstall_apfelkal.exe` – der Deinstaller

Für Windows nutzt die App SChannel und den Windows-Zertifikatsspeicher, es werden weder OpenSSL noch CMake gebraucht. Tests laufen mit `cargo test`.

## Deinstallieren

`uninstall_apfelkal.exe` neben `apfel-kalender.exe` legen und starten. Nach einer Rückfrage (`--yes` überspringt sie) entfernt er:

- den laufenden Prozess
- das App-Passwort aus dem Anmeldeinformationsspeicher
- `%APPDATA%\ApfelKalender` (Einstellungen und Cache)
- Verknüpfungen auf Desktop und im Startmenü
- den Programmordner selbst

Deine Kalender in iCloud bleiben unberührt.

## Grenzen

- Geladen werden Termine von **1 Jahr zurück bis 2 Jahre voraus**.
- **Erinnerungen** (Apple Erinnerungen) und **Geburtstage** sind nicht dabei: Apple stellt sie nicht verlässlich per CalDAV bereit.
- Einladungen (Teilnehmer), Anhänge und das Verschieben eines Termins in einen anderen Kalender werden nicht unterstützt.
- Einzeln geänderte Termine einer Serie sind schreibgeschützt, dafür bitte das iPhone oder den Mac verwenden. Bei Serien gelten Änderungen für die ganze Serie.
- Hier angelegte Serien mit Uhrzeit werden ohne Zeitzone („floating“) gespeichert, damit die Uhrzeit über Sommer-/Winterzeit stabil bleibt. Bestehende Serien behalten ihre Zeitzone.
- Bei Serien mit eigener Regel (zum Beispiel „jeden Mo und Mi“) lässt sich die Uhrzeit ändern, aber nicht der Tag.
- Die App schreibt Termine in iCloud. Probiere sie zuerst mit einem Testkalender aus und sichere wichtige Daten.

## Technik

- **UI:** eframe / egui 0.38
- **Zeit:** chrono, chrono-tz
- **Kalenderformat:** eigener iCal-Parser und RRULE-Expander
- **Netz:** reqwest (blocking), CalDAV mit PROPFIND, REPORT, PUT und DELETE (`If-Match` / `If-None-Match`)
- **Secrets:** keyring (Windows-Anmeldeinformationsspeicher)

```
src/
├── main.rs        App-Zustand, Ereignisse, Sync-Steuerung
├── views.rs       Toolbar, Seitenleiste, Tag/Woche/Monat/Jahr
├── editor.rs      Termin-Popover
├── search.rs      Suche
├── caldav.rs      iCloud-Anbindung
├── ical.rs        iCal lesen/schreiben, Wiederholungen
├── store.rs       Cache und Einstellungen
├── theme.rs       Farben, hell/dunkel
└── bin/uninstall_apfelkal.rs
```

## Lizenz

[MIT](LICENSE)
