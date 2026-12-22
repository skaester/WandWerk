//! Automatische Updates.
//!
//! Quelle ist eine kleine Datei `latest.json` ({"version", "url", "sha256"}), die der Release-Ablauf
//! (.github/workflows/release.yml) neben das Setup legt. Geladen wird unter Windows über PowerShell,
//! damit Proxy, Firmen-Zertifikate und Windows-Anmeldung wie im Browser gelten (wie bei StartFolge).
//! Installiert wird nur, wenn die Prüfsumme des Setups stimmt.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub type Version = (u32, u32, u32);

/// Beim Bauen aus dem Git-Remote übernommen („besitzer/repo“), siehe build.rs
pub const BUILT_IN: Option<&str> = option_env!("WANDWERK_REPO");

pub fn parse_version(s: &str) -> Option<Version> {
    let mut it = s.trim().trim_start_matches('v').split('.').map(|p| p.parse::<u32>().ok());
    let v = (it.next()??, it.next()??, it.next()??);
    if it.next().is_some() { None } else { Some(v) }
}

pub fn current() -> Version {
    parse_version(env!("CARGO_PKG_VERSION")).unwrap_or((0, 0, 0))
}

#[derive(Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Manifest {
    pub version: String,
    /// Absolut oder relativ zur Adresse der latest.json
    pub url: String,
    pub sha256: String,
    /// Optionale „Was ist neu“-Notiz aus der latest.json
    pub notes: String,
}

/// Eingabe des Nutzers → Adresse der latest.json
pub fn manifest_url(source: &str) -> Option<String> {
    let s = source.trim();
    let s = if s.is_empty() { BUILT_IN? } else { s };
    if s.starts_with("https://") {
        return Some(s.to_string());
    }
    let ok = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    let (owner, repo) = s.split_once('/')?;
    (ok(owner) && ok(repo)).then(|| format!("https://github.com/{owner}/{repo}/releases/latest/download/latest.json"))
}

fn absolute(base: &str, url: &str) -> Result<String, String> {
    if url.starts_with("https://") {
        return Ok(url.to_string());
    }
    if url.contains("://") || url.contains(['/', '\\', '?', '#']) || url.is_empty() {
        return Err(t!("Ungültige Adresse in latest.json", "Invalid address in latest.json").into());
    }
    let dir = base.split(['?', '#']).next().unwrap_or(base).rsplit_once('/').map_or(base, |x| x.0);
    Ok(format!("{dir}/{url}"))
}

/// Datei per HTTPS laden
fn download(url: &str, to: &Path) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err(t!("Nur https-Adressen sind erlaubt", "Only https addresses are allowed").into());
    }
    #[cfg(windows)]
    let out = {
        use std::os::windows::process::CommandExt;
        // Adresse und Ziel als Umgebungsvariablen, damit nichts davon als Befehl gelesen werden kann
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command",
                "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; \
                 [Net.ServicePointManager]::SecurityProtocol=[Net.ServicePointManager]::SecurityProtocol -bor 3072; \
                 Invoke-WebRequest -UseBasicParsing -UseDefaultCredentials -TimeoutSec 300 -Uri $env:WW_URL -OutFile $env:WW_ZIEL"])
            .env("WW_URL", url)
            .env("WW_ZIEL", to)
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .output()
    };
    #[cfg(not(windows))]
    let out = std::process::Command::new("curl").args(["-fsSL", "--proto", "=https", "--max-time", "300", "-o"]).arg(to).arg(url).output();
    let out = out.map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let e = String::from_utf8_lossy(&out.stderr);
    let e = e.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().trim();
    Err(if e.is_empty() { t!("Abruf fehlgeschlagen", "Download failed").into() } else { e.to_string() })
}

fn work_dir() -> Result<PathBuf, String> {
    let d = std::env::temp_dir().join("WandWerk-Update");
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    Ok(d)
}

/// Neueste Version nachsehen; Some, wenn sie neuer als die laufende ist
pub fn check(source: &str) -> Result<Option<Manifest>, String> {
    let url = manifest_url(source).ok_or(t!("Keine Update-Quelle eingetragen", "No update source set"))?;
    let f = work_dir()?.join("latest.json");
    download(&url, &f)?;
    let text = std::fs::read_to_string(&f).map_err(|e| e.to_string())?;
    let mut m: Manifest = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| t!("Unter der Adresse liegt keine gültige latest.json", "No valid latest.json at this address"))?;
    let v = parse_version(&m.version).ok_or(t!("Ungültige Versionsnummer", "Invalid version number"))?;
    m.version = format!("{}.{}.{}", v.0, v.1, v.2);
    m.url = absolute(&url, &m.url)?;
    Ok((v > current()).then_some(m))
}

fn sum(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// Setup laden und prüfen; liefert den Pfad des geprüften Setups
pub fn fetch(m: &Manifest) -> Result<PathBuf, String> {
    let f = work_dir()?.join(format!("WandWerk-Setup-{}.exe", m.version));
    let good = |f: &Path| std::fs::read(f).is_ok_and(|d| sum(&d).eq_ignore_ascii_case(m.sha256.trim()));
    if good(&f) {
        return Ok(f);
    }
    download(&m.url, &f)?;
    if good(&f) {
        return Ok(f);
    }
    let _ = std::fs::remove_file(&f);
    Err(t!("Die Prüfsumme des Setups stimmt nicht – Update verworfen", "The checksum of the setup does not match – update discarded").into())
}

/// Geprüftes Setup still starten; es wartet, bis WandWerk beendet ist, und startet es danach neu.
pub fn install(setup: &Path, show: bool) -> Result<(), String> {
    let mut c = std::process::Command::new(setup);
    c.args(["/S", if show { "/UPDATE=show" } else { "/UPDATE=tray" }]);
    c.spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(parse_version("v1.0.9"), Some((1, 0, 9)));
        assert_eq!(parse_version("1.0"), None);
        assert!(parse_version("1.0.10") > parse_version("1.0.9"));
    }

    #[test]
    fn sources() {
        assert_eq!(manifest_url("ich/wandwerk").unwrap(), "https://github.com/ich/wandwerk/releases/latest/download/latest.json");
        assert_eq!(manifest_url("https://x.de/a/latest.json").unwrap(), "https://x.de/a/latest.json");
        assert_eq!(manifest_url("http://x.de/latest.json"), None);
        assert_eq!(manifest_url("a/b/../c"), None);
        assert_eq!(manifest_url("a/b';calc"), None);
    }

    #[test]
    fn setup_address() {
        let b = "https://x.de/a/latest.json?raw=1";
        assert_eq!(absolute(b, "S.exe").unwrap(), "https://x.de/a/S.exe");
        assert_eq!(absolute(b, "https://y.de/S.exe").unwrap(), "https://y.de/S.exe");
        for bad in ["http://y.de/S.exe", "../S.exe", "file:///c", ""] {
            assert!(absolute(b, bad).is_err(), "{bad}");
        }
        assert!(download("file:///etc/passwd", Path::new("/dev/null")).is_err());
    }

    #[test]
    fn checksum_is_enforced() {
        let m = Manifest { version: format!("9.9.{}", std::process::id()), url: "https://localhost:1/x".into(), sha256: sum(b"gut"), notes: String::new() };
        let f = work_dir().unwrap().join(format!("WandWerk-Setup-{}.exe", m.version));
        std::fs::write(&f, b"gut").unwrap();
        assert_eq!(fetch(&m).unwrap(), f);
        std::fs::write(&f, b"manipuliert").unwrap();
        assert!(fetch(&m).is_err());
        let _ = std::fs::remove_file(f);
    }
}
