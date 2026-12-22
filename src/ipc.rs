//! Befehlszeile, `wandwerk:`-Adressen und Weitergabe an die bereits laufende Instanz.
//! So lässt sich WandWerk aus PowerToys Run, Keyboard Manager, Workspaces oder Skripten steuern.

use std::fs::File;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    Show,
    Profile(String),
    NextProfile,
    NextImage,
    PrevImage,
    Apply,
    /// Nummern auf den Monitoren einblenden
    Identify,
}

#[derive(Debug, Default, PartialEq)]
pub struct Cli {
    pub cmds: Vec<Cmd>,
    pub tray: bool,
}

pub fn help() -> &'static str {
    t!("WandWerk – Hintergrundbilder passend zum Monitor-Setup

Aufruf:
  WandWerk.exe [Optionen]

Optionen:
  --profil \"Name\"      Profil wechseln
  --naechstes-profil   Nächstes Profil für das aktuelle Setup
  --naechstes-bild     Diashow: nächstes Bild
  --anwenden           Hintergrundbilder neu berechnen und setzen
  --identifizieren     Nummern auf den Monitoren einblenden
  --tray               Unsichtbar im Infobereich starten
  --help               Diese Übersicht

Dasselbe als Adresse:
  wandwerk:profil/Name   wandwerk:naechstes-bild   wandwerk:anwenden

Läuft WandWerk schon, führt es den Befehl im Hintergrund aus.",
    "WandWerk – wallpapers that match your monitor setup

Usage:
  WandWerk.exe [options]

Options:
  --profile \"Name\"     Switch profile
  --next-profile       Next profile for the current setup
  --next-image         Slideshow: next picture
  --apply              Recalculate and set the wallpapers
  --identify           Show numbers on the monitors
  --tray               Start hidden in the notification area
  --help               This overview

The same as an address:
  wandwerk:profile/Name   wandwerk:next-image   wandwerk:apply

If WandWerk is already running it executes the command in the background.")
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn simple(word: &str) -> Option<Cmd> {
    Some(match word {
        "naechstes-profil" | "nächstes-profil" | "next-profile" => Cmd::NextProfile,
        "naechstes-bild" | "nächstes-bild" | "next-image" => Cmd::NextImage,
        "vorheriges-bild" | "voriges-bild" | "prev-image" | "previous-image" => Cmd::PrevImage,
        "anwenden" | "apply" => Cmd::Apply,
        "erkennen" | "identifizieren" | "identify" => Cmd::Identify,
        "zeigen" | "show" => Cmd::Show,
        _ => return None,
    })
}

/// Err(None) = Hilfe verlangt, Err(Some) = Fehler
pub fn parse(args: &[String]) -> Result<Cli, Option<String>> {
    let mut c = Cli::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a.get(..9).is_some_and(|p| p.eq_ignore_ascii_case("wandwerk:")) {
            let u = percent_decode(a[9..].trim_matches('/'));
            let cmd = match u.split_once('/') {
                Some(("profil" | "profile", n)) if !n.is_empty() => Some(Cmd::Profile(n.to_string())),
                None if u.is_empty() => Some(Cmd::Show),
                None => simple(&u.to_lowercase()),
                _ => None,
            };
            c.cmds.push(cmd.ok_or_else(|| Some(tf!("Unbekannte Adresse „{a}“", "Unknown address “{a}”")))?);
            continue;
        }
        let word = a.trim_start_matches(['-', '/']);
        let (key, inline) = word.split_once('=').map_or((word, None), |(k, v)| (k, Some(v.to_string())));
        match key.to_lowercase().as_str() {
            "help" | "hilfe" | "h" | "?" => return Err(None),
            "tray" => c.tray = true,
            "profil" | "profile" => {
                let v = inline.or_else(|| it.next().cloned()).filter(|v| !v.trim().is_empty());
                c.cmds.push(Cmd::Profile(v.ok_or_else(|| Some(t!("--profil braucht einen Namen", "--profile needs a name").to_string()))?));
            }
            k => c.cmds.push(simple(k).ok_or_else(|| Some(tf!("Unbekannte Option „{a}“", "Unknown option “{a}”")))?),
        }
    }
    Ok(c)
}

fn encode(c: &Cmd) -> String {
    match c {
        Cmd::Show => "show".into(),
        Cmd::Profile(n) => format!("profile={n}"),
        Cmd::NextProfile => "next-profile".into(),
        Cmd::NextImage => "next-image".into(),
        Cmd::PrevImage => "prev-image".into(),
        Cmd::Apply => "apply".into(),
        Cmd::Identify => "identify".into(),
    }
}

/// Einzige Instanz? Die Sperre gilt, solange der Rückgabewert lebt.
/// Beim Neustart wartet die neue Instanz kurz, bis die alte beendet ist
pub fn announce_restart(dir: &Path) {
    let _ = std::fs::write(dir.join("neustart"), "");
}
pub fn cancel_restart(dir: &Path) {
    let _ = std::fs::remove_file(dir.join("neustart"));
}

pub fn single_instance_or_wait(dir: &Path) -> Option<File> {
    let announced = std::fs::metadata(dir.join("neustart")).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() < 60));
    cancel_restart(dir);
    for _ in 0..if announced { 100 } else { 0 } {
        if let Some(f) = single_instance(dir) {
            return Some(f);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    single_instance(dir)
}

pub fn single_instance(dir: &Path) -> Option<File> {
    let f = File::options().create(true).truncate(false).write(true).open(dir.join("instanz.lock")).ok()?;
    f.try_lock().ok().map(|_| f)
}

/// Befehle für die laufende Instanz hinterlegen und sie wecken
pub fn send(dir: &Path, cmds: &[Cmd]) -> std::io::Result<()> {
    let d = dir.join("befehle");
    std::fs::create_dir_all(&d)?;
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let text: Vec<String> = cmds.iter().map(encode).collect();
    let tmp = d.join(format!("{t:030}-{}.tmp", std::process::id()));
    std::fs::write(&tmp, text.join("\n"))?;
    std::fs::rename(&tmp, tmp.with_extension("cmd"))?;
    wake::signal();
    Ok(())
}

pub fn receive(dir: &Path) -> Vec<Cmd> {
    let mut files: Vec<_> = std::fs::read_dir(dir.join("befehle")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "cmd")).collect();
    files.sort();
    let mut out = vec![];
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        // Nur ausführen, was auch gelöscht werden konnte – sonst liefe es endlos erneut
        if std::fs::remove_file(&f).is_ok() {
            let args: Vec<String> = text.lines().map(String::from).collect();
            out.extend(parse(&args).map(|c| c.cmds).unwrap_or_default());
        }
    }
    out
}

#[cfg(windows)]
pub mod wake {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};
    use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
    use windows::core::w;

    fn event() -> Option<HANDLE> {
        unsafe { CreateEventW(None, false, false, w!("Local\\WandWerkWeckruf")).ok() }
    }
    pub fn signal() {
        unsafe {
            // Der laufenden Instanz erlauben, ihr Fenster nach vorn zu holen
            let _ = AllowSetForegroundWindow(u32::MAX);
            if let Some(e) = event() {
                let _ = SetEvent(e);
            }
        }
    }
    pub struct Waiter(Option<HANDLE>);
    impl Waiter {
        pub fn new() -> Self {
            Waiter(event())
        }
        /// Bis zu zwei Sekunden warten, bei einem Befehl sofort zurückkehren
        pub fn wait(&self) {
            match self.0 {
                Some(e) => unsafe {
                    WaitForSingleObject(e, 2000);
                },
                None => std::thread::sleep(std::time::Duration::from_secs(2)),
            }
        }
    }
}

#[cfg(not(windows))]
pub mod wake {
    pub fn signal() {}
    pub struct Waiter;
    impl Waiter {
        pub fn new() -> Self {
            Waiter
        }
        pub fn wait(&self) {
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(v: &[&str]) -> Result<Cli, Option<String>> {
        parse(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn command_line() {
        assert_eq!(p(&["--profil", "Büro 1", "--tray"]).unwrap(), Cli { cmds: vec![Cmd::Profile("Büro 1".into())], tray: true });
        assert_eq!(p(&["--profile=X=Y"]).unwrap().cmds, [Cmd::Profile("X=Y".into())]);
        assert_eq!(p(&["--naechstes-bild", "/apply", "--identifizieren"]).unwrap().cmds, [Cmd::NextImage, Cmd::Apply, Cmd::Identify]);
        assert_eq!(p(&["--help"]), Err(None));
        assert!(matches!(p(&["--quatsch"]), Err(Some(_))));
        assert!(matches!(p(&["--profil"]), Err(Some(_))));
    }

    #[test]
    fn addresses() {
        assert_eq!(p(&["wandwerk:profil/B%C3%BCro%201"]).unwrap().cmds, [Cmd::Profile("Büro 1".into())]);
        assert_eq!(p(&["wandwerk://profil/Heim/"]).unwrap().cmds, [Cmd::Profile("Heim".into())]);
        assert_eq!(p(&["WANDWERK://naechstes-bild/"]).unwrap().cmds, [Cmd::NextImage]);
        assert_eq!(p(&["wandwerk:"]).unwrap().cmds, [Cmd::Show]);
        assert!(p(&["wandwerk:loeschen/alles"]).is_err());
        assert_eq!(percent_decode("100%ü%4"), "100%ü%4");
    }

    #[test]
    fn hand_over() {
        let d = std::env::temp_dir().join(format!("wandwerk-ipc-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let lock = single_instance(&d);
        assert!(lock.is_some() && single_instance(&d).is_none());
        let c = [Cmd::Profile("Ä = b".into()), Cmd::NextImage];
        send(&d, &c).unwrap();
        send(&d, &[Cmd::Show]).unwrap();
        assert_eq!(receive(&d), [c[0].clone(), c[1].clone(), Cmd::Show]);
        assert!(receive(&d).is_empty());
        std::fs::remove_dir_all(d).unwrap();
    }
}
