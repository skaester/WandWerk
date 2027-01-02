//! Ablage: Profile (je eine TOML-Datei) und Einstellungen unter %APPDATA%\WandWerk.

use crate::i18n::Lang;
use crate::model::Profile;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    pub fn next(self) -> Self {
        match self {
            ThemeChoice::System => ThemeChoice::Light,
            ThemeChoice::Light => ThemeChoice::Dark,
            ThemeChoice::Dark => ThemeChoice::System,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            ThemeChoice::System => t!("System", "System"),
            ThemeChoice::Light => t!("Hell", "Light"),
            ThemeChoice::Dark => t!("Dunkel", "Dark"),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum UpdateMode {
    #[default]
    Install,
    Notify,
    Off,
}

impl UpdateMode {
    pub const ALL: [UpdateMode; 3] = [UpdateMode::Install, UpdateMode::Notify, UpdateMode::Off];
    pub fn label(self) -> &'static str {
        match self {
            UpdateMode::Install => t!("automatisch installieren", "install automatically"),
            UpdateMode::Notify => t!("nur melden", "only notify"),
            UpdateMode::Off => t!("aus", "off"),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct LibItem {
    pub path: String,
    pub folder: bool,
    /// Als Favorit oben angeheftet
    pub fav: bool,
    /// Zuletzt verwendet (Unix-Sekunden) – für die Sortierung
    pub used: u64,
}

/// Ein Eintrag im Tagesplan: zu dieser Uhrzeit das genannte Profil wählen
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Slot {
    pub hour: u8,
    pub min: u8,
    pub profile: String,
}

/// Globale Tastenkürzel (systemweit, auch ohne offenes Fenster). Je Aktion [Modifikatoren, VK-Code]
/// nach Windows-Konvention (MOD_* und Virtual-Key); None = nicht belegt.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct HotKeys {
    pub next_image: Option<[u32; 2]>,
    pub prev_image: Option<[u32; 2]>,
    pub next_profile: Option<[u32; 2]>,
    pub apply: Option<[u32; 2]>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Settings {
    pub language: Lang,
    pub theme: ThemeChoice,
    /// Änderungen sofort auf den Desktop übernehmen
    pub auto_apply: bool,
    /// Von anderen Programmen geändertes Wallpaper wieder zurücksetzen
    pub protect: bool,
    /// Sperre des Hintergrundbilds im eigenen Konto (HKCU) aufheben und klassisch setzen.
    /// Nur auf ausdrücklichen Wunsch und nur im eigenen Konto – eine Firmensperre (HKLM) oder
    /// vorgegebenes Bild wird nicht übergangen (siehe desktop::removable_lock).
    pub override_lock: bool,
    /// Profil nach angeschlossenen Monitoren und Windows-Design wählen
    pub auto_profile: bool,
    /// Für unbekannte Setups ein leeres Profil anlegen
    pub auto_create: bool,
    pub tray: bool,
    pub zones: bool,
    pub shortcuts: bool,
    pub update_mode: UpdateMode,
    /// „besitzer/repo“ auf GitHub oder https-Adresse einer latest.json; leer = beim Bauen hinterlegte Quelle
    pub update_source: String,
    pub update_checked: u64,
    /// Von Hand weitergeschaltete Diashow-Bilder
    pub skipped: u64,
    pub profile: String,
    pub library: Vec<LibItem>,
    pub last_used: HashMap<String, u64>,
    /// Von Hand eingetragene Bildschirmgrößen (Monitor-Schlüssel → Zoll)
    pub inches: HashMap<String, f32>,
    /// Monitore, die WandWerk ausblenden soll (z. B. Phantom-Monitore): Schlüssel → Anzeigename
    pub ignored: HashMap<String, String>,
    /// Ordner, dessen Bilder immer in der Bilderleiste zum Ziehen bereitstehen (leer = keiner)
    pub fav_dir: String,
    /// Erststart-Hilfe schon gesehen
    pub seen_intro: bool,
    /// Tagesplan: zu festen Uhrzeiten automatisch ein Profil wählen
    pub schedule: Vec<Slot>,
    /// FancyZones-Trenner als dünne Linien auf dem Hintergrundbild einblenden
    pub zone_lines: bool,
    /// Farbe der FancyZones-Trennlinien
    pub zone_color: [u8; 3],
    /// Breite der FancyZones-Trennlinien in Pixeln (0 = automatisch nach Monitorgröße)
    pub zone_width: u32,
    /// Globale (systemweite) Tastenkürzel
    pub hotkeys: HotKeys,
    /// Monitore abdunkeln (halbtransparentes Overlay je Monitor)
    pub dim: bool,
    /// Abdunkelung in Prozent (0…90)
    pub dim_level: u8,
    /// Nur die Monitore abdunkeln, auf denen gerade nicht das aktive Fenster liegt
    pub dim_inactive: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: Lang::system(),
            theme: ThemeChoice::System,
            auto_apply: true,
            protect: true,
            override_lock: false,
            auto_profile: true,
            auto_create: true,
            tray: true,
            zones: true,
            shortcuts: false,
            update_mode: UpdateMode::Install,
            update_source: String::new(),
            update_checked: 0,
            skipped: 0,
            profile: String::new(),
            library: vec![],
            last_used: HashMap::new(),
            inches: HashMap::new(),
            ignored: HashMap::new(),
            fav_dir: String::new(),
            seen_intro: false,
            schedule: vec![],
            zone_lines: false,
            zone_color: [255, 255, 255],
            zone_width: 0,
            hotkeys: HotKeys::default(),
            dim: false,
            dim_level: 40,
            dim_inactive: false,
        }
    }
}

#[derive(Clone)]
pub struct Store {
    pub dir: PathBuf,
    /// Fertige Hintergrundbilder (jederzeit neu berechenbar)
    pub render: PathBuf,
}

/// Dateiname zum Profilnamen; für Windows unzulässige Zeichen werden ersetzt
pub fn file_stem(name: &str) -> String {
    let s: String = name.trim().chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
    let s = s.trim_end_matches(['.', ' ']).to_string();
    let base = s.split('.').next().unwrap_or_default().to_uppercase();
    let reserved = matches!(base.as_str(), "" | "CON" | "PRN" | "AUX" | "NUL") || ((base.starts_with("COM") || base.starts_with("LPT")) && base.len() == 4);
    if reserved { format!("_{s}") } else { s }
}

/// Erst vollständig schreiben, dann umbenennen: ein Absturz hinterlässt nie eine halbe Datei
fn write_atomic(p: &Path, text: &str) -> Result<(), String> {
    let tmp = p.with_extension("toml.tmp");
    std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, p)).map_err(|e| format!("{}: {e}", p.display()))
}

impl Store {
    pub fn open() -> Store {
        let (dir, render) = match std::env::var_os("WANDWERK_HOME") {
            Some(h) => (PathBuf::from(&h), PathBuf::from(&h).join("bilder")),
            None => (
                dirs::config_dir().unwrap_or_else(|| ".".into()).join("WandWerk"),
                dirs::data_local_dir().unwrap_or_else(|| ".".into()).join("WandWerk").join("bilder"),
            ),
        };
        let _ = std::fs::create_dir_all(dir.join("profile"));
        let _ = std::fs::create_dir_all(&render);
        Store { dir, render }
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.join("profile").join(format!("{}.toml", file_stem(name)))
    }

    /// Alle lesbaren Profile, alphabetisch; dazu Meldungen zu unlesbaren Dateien
    pub fn profiles(&self) -> (Vec<Profile>, Vec<String>) {
        let (mut ok, mut bad): (Vec<Profile>, Vec<String>) = (vec![], vec![]);
        for e in std::fs::read_dir(self.dir.join("profile")).into_iter().flatten().flatten() {
            let p = e.path();
            if p.extension().is_none_or(|x| x != "toml") {
                continue;
            }
            match read_profile(&p) {
                Ok(p) if ok.iter().any(|o| o.name.eq_ignore_ascii_case(&p.name)) => bad.push(tf!("Profil „{}“ ist doppelt vorhanden", "Profile “{}” exists twice", p.name)),
                Ok(p) => ok.push(p),
                Err(e) => bad.push(e),
            }
        }
        ok.sort_by_key(|p| p.name.to_lowercase());
        (ok, bad)
    }

    pub fn save(&self, p: &Profile) -> Result<(), String> {
        write_atomic(&self.path(&p.name), &toml::to_string_pretty(p).map_err(|e| e.to_string())?)
    }

    pub fn delete(&self, name: &str) -> Result<(), String> {
        std::fs::remove_file(self.path(name)).map_err(|e| e.to_string())
    }

    pub fn settings(&self) -> Settings {
        let p = self.dir.join("einstellungen.toml");
        let Ok(t) = std::fs::read_to_string(&p) else { return Settings::default() };
        toml::from_str(&t).unwrap_or_else(|_| {
            // Beschädigte Datei aufheben statt überschreiben
            let _ = std::fs::rename(&p, p.with_extension("toml.defekt"));
            Settings::default()
        })
    }

    pub fn save_settings(&self, s: &Settings) -> Result<(), String> {
        write_atomic(&self.dir.join("einstellungen.toml"), &toml::to_string_pretty(s).map_err(|e| e.to_string())?)
    }

    /// Profil mitsamt Bildern in einen Ordner `<Ziel>/<Name>` schreiben (Bilder unter `bilder/`, Pfade relativ).
    pub fn export_profile(&self, p: &Profile, dest: &Path) -> Result<PathBuf, String> {
        let target = dest.join(file_stem(&p.name));
        let imgs = target.join("bilder");
        std::fs::create_dir_all(&imgs).map_err(|e| format!("{}: {e}", imgs.display()))?;
        let mut out = p.clone();
        let mut map: HashMap<String, String> = HashMap::new();
        let mut n = 0usize;
        let copy = |src: &str, folder: bool, map: &mut HashMap<String, String>, n: &mut usize| -> String {
            if src.trim().is_empty() {
                return src.to_string();
            }
            if let Some(r) = map.get(src) {
                return r.clone();
            }
            let from = PathBuf::from(src);
            let base = from.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "bild".into());
            let rel = format!("bilder/{:02}_{base}", *n);
            let to = target.join(&rel);
            let ok = if folder { copy_dir(&from, &to).is_ok() } else { std::fs::copy(&from, &to).is_ok() };
            *n += 1;
            let r = if ok { rel } else { src.to_string() };
            map.insert(src.to_string(), r.clone());
            r
        };
        for l in &mut out.layers {
            l.path = copy(&l.path, l.folder, &mut map, &mut n);
            for e in &mut l.extra {
                *e = copy(e, true, &mut map, &mut n);
            }
        }
        write_atomic(&target.join("profil.toml"), &toml::to_string_pretty(&out).map_err(|e| e.to_string())?)?;
        Ok(target)
    }

    /// Ein mit `export_profile` geschriebenes `profil.toml` einlesen; Bilder in die Ablage kopieren, Pfade absolut machen.
    pub fn import_profile(&self, toml_path: &Path) -> Result<Profile, String> {
        let base = toml_path.parent().unwrap_or(Path::new("."));
        let mut pr = read_profile(toml_path)?;
        let dest = self.dir.join("import").join(file_stem(&pr.name));
        std::fs::create_dir_all(&dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        let mut n = 0usize;
        let bring = |src: &str, folder: bool, n: &mut usize| -> String {
            if src.trim().is_empty() {
                return src.to_string();
            }
            let from = if Path::new(src).is_absolute() { PathBuf::from(src) } else { base.join(src) };
            // Schon vorhandene absolute Pfade so lassen
            if Path::new(src).is_absolute() && from.exists() {
                return src.to_string();
            }
            let name = from.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "bild".into());
            let to = dest.join(format!("{:02}_{name}", *n));
            *n += 1;
            let ok = if folder { copy_dir(&from, &to).is_ok() } else { std::fs::copy(&from, &to).is_ok() };
            if ok { to.display().to_string() } else { src.to_string() }
        };
        for l in &mut pr.layers {
            l.path = bring(&l.path, l.folder, &mut n);
            for e in &mut l.extra {
                *e = bring(e, true, &mut n);
            }
        }
        Ok(pr)
    }

    /// Profil als eine ZIP-Datei speichern (enthält `profil.toml` und die Bilder).
    pub fn export_zip(&self, p: &Profile, zip_path: &Path) -> Result<(), String> {
        let tmp = self.dir.join("export_tmp");
        let _ = std::fs::remove_dir_all(&tmp);
        let folder = self.export_profile(p, &tmp)?;
        let r = zip_dir(&folder, zip_path);
        let _ = std::fs::remove_dir_all(&tmp);
        r
    }

    /// Profil aus einer ZIP-Datei lesen (Bilder werden in die Ablage übernommen).
    pub fn import_zip(&self, zip_path: &Path) -> Result<Profile, String> {
        let tmp = self.dir.join("import_zip_tmp");
        let _ = std::fs::remove_dir_all(&tmp);
        let r = (|| {
            unzip(zip_path, &tmp)?;
            let toml = find_file(&tmp, "profil.toml").ok_or_else(|| t!("Keine profil.toml in der ZIP-Datei", "No profil.toml in the ZIP file").to_string())?;
            self.import_profile(&toml)
        })();
        let _ = std::fs::remove_dir_all(&tmp);
        r
    }

    /// Komplett-Sicherung: alle Profile samt Bildern und die Einstellungen in eine ZIP-Datei.
    pub fn backup_all(&self, zip_path: &Path) -> Result<usize, String> {
        let tmp = self.dir.join("backup_tmp");
        let _ = std::fs::remove_dir_all(&tmp);
        let r = (|| {
            let (profiles, _) = self.profiles();
            let pdir = tmp.join("profile");
            std::fs::create_dir_all(&pdir).map_err(|e| format!("{}: {e}", pdir.display()))?;
            for p in &profiles {
                self.export_profile(p, &pdir)?;
            }
            if let Ok(s) = std::fs::read(self.dir.join("einstellungen.toml")) {
                let _ = std::fs::write(tmp.join("einstellungen.toml"), s);
            }
            zip_dir(&tmp, zip_path)?;
            Ok(profiles.len())
        })();
        let _ = std::fs::remove_dir_all(&tmp);
        r
    }

    /// Sicherung wiederherstellen: Profile und Einstellungen aus der ZIP-Datei übernehmen.
    /// Gibt die Zahl wiederhergestellter Profile zurück.
    pub fn restore_all(&self, zip_path: &Path) -> Result<usize, String> {
        let tmp = self.dir.join("restore_tmp");
        let _ = std::fs::remove_dir_all(&tmp);
        let r = (|| {
            unzip(zip_path, &tmp)?;
            // Einstellungen zuerst, aber nur wenn sie lesbar sind
            let es = tmp.join("einstellungen.toml");
            if let Ok(t) = std::fs::read_to_string(&es)
                && let Ok(mut s) = toml::from_str::<Settings>(&t)
            {
                // Die Update-Quelle bestimmt, welches Setup still installiert wird: nie aus einer Datei übernehmen
                s.update_source = self.settings().update_source;
                let _ = self.save_settings(&s);
            }
            let mut n = 0;
            for toml in find_all(&tmp, "profil.toml") {
                if let Ok(pr) = self.import_profile(&toml)
                    && self.save(&pr).is_ok()
                {
                    n += 1;
                }
            }
            if n == 0 {
                return Err(t!("Keine Profile in der Sicherung gefunden", "No profiles found in the backup").to_string());
            }
            Ok(n)
        })();
        let _ = std::fs::remove_dir_all(&tmp);
        r
    }
}

/// Einen Ordner mit allen Bilddateien (nicht rekursiv in Unterordner) kopieren.
fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let p = e.path();
        if p.is_file() && let Some(name) = p.file_name() {
            let _ = std::fs::copy(&p, to.join(name));
        }
    }
    Ok(())
}

/// Alle Dateien mit diesem Namen unterhalb von `dir` (rekursiv).
fn find_all(dir: &Path, name: &str) -> Vec<PathBuf> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(find_all(&p, name));
            } else if p.file_name().is_some_and(|f| f == name) {
                out.push(p);
            }
        }
    }
    out
}

fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    find_all(dir, name).into_iter().next()
}

/// Einen Ordner mitsamt Unterordnern in eine ZIP-Datei schreiben.
fn zip_dir(src: &Path, zip_path: &Path) -> Result<(), String> {
    let file = std::fs::File::create(zip_path).map_err(|e| format!("{}: {e}", zip_path.display()))?;
    let mut zw = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    fn add(zw: &mut zip::ZipWriter<std::fs::File>, base: &Path, dir: &Path, opts: zip::write::SimpleFileOptions) -> Result<(), String> {
        for e in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
            let p = e.path();
            let rel = p.strip_prefix(base).unwrap_or(&p).to_string_lossy().replace('\\', "/");
            if p.is_dir() {
                zw.add_directory(format!("{rel}/"), opts).map_err(|e| e.to_string())?;
                add(zw, base, &p, opts)?;
            } else {
                zw.start_file(rel, opts).map_err(|e| e.to_string())?;
                let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
                zw.write_all(&bytes).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }
    add(&mut zw, src, src, opts)?;
    zw.finish().map_err(|e| e.to_string())?;
    Ok(())
}

/// Eine ZIP-Datei nach `dest` entpacken; Pfade mit „..“ werden übersprungen.
/// Grenze gegen präparierte Dateien: das 20-Fache der ZIP-Größe, mindestens 1 GiB (Bilder schrumpfen in ZIPs kaum).
fn unzip(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let size = std::fs::metadata(zip_path).map_err(|e| format!("{}: {e}", zip_path.display()))?.len();
    unzip_max(zip_path, dest, size.saturating_mul(20).max(1 << 30))
}

/// Gezählt wird, was wirklich entpackt wird; die Größenangaben in der ZIP-Datei könnten falsch sein.
fn unzip_max(zip_path: &Path, dest: &Path, max: u64) -> Result<(), String> {
    let mut left = max;
    let file = std::fs::File::open(zip_path).map_err(|e| format!("{}: {e}", zip_path.display()))?;
    let mut ar = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    for i in 0..ar.len() {
        let f = ar.by_index(i).map_err(|e| e.to_string())?;
        let Some(name) = f.enclosed_name() else { continue };
        let out = dest.join(name);
        if f.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        } else {
            if let Some(par) = out.parent() {
                std::fs::create_dir_all(par).map_err(|e| e.to_string())?;
            }
            let mut to = std::fs::File::create(&out).map_err(|e| format!("{}: {e}", out.display()))?;
            let n = std::io::copy(&mut f.take(left.saturating_add(1)), &mut to).map_err(|e| format!("{}: {e}", out.display()))?;
            left = left.checked_sub(n).ok_or_else(|| t!("Die ZIP-Datei ist entpackt zu groß", "The ZIP file is too large when unpacked").to_string())?;
        }
    }
    Ok(())
}

pub fn read_profile(p: &Path) -> Result<Profile, String> {
    let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let t = std::fs::read_to_string(p).map_err(|e| format!("{name}: {e}"))?;
    let mut r: Profile = toml::from_str(&t).map_err(|e| format!("{name}: {}", e.message()))?;
    if r.name.trim().is_empty() {
        r.name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    }
    r.layers.sort_by_key(|l| l.rank());
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(file_stem("Büro: A/B"), "Büro_ A_B");
        assert_eq!(file_stem("nul"), "_nul");
        assert_eq!(file_stem("..\\x"), "_.._x");
        assert_eq!(file_stem(".."), "_");
    }

    #[test]
    fn export_import() {
        use crate::model::Layer;
        let d = std::env::temp_dir().join(format!("wandwerk-exim-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("profile")).unwrap();
        let s = Store { dir: d.clone(), render: d.clone() };
        // Ein Bild und ein Diashow-Ordner anlegen
        let img = d.join("foto.jpg");
        std::fs::write(&img, b"x").unwrap();
        let dia = d.join("dia");
        std::fs::create_dir_all(&dia).unwrap();
        std::fs::write(dia.join("a.png"), b"x").unwrap();
        let p = Profile {
            name: "Reise".into(),
            layers: vec![
                Layer { path: img.display().to_string(), ..Default::default() },
                Layer { path: dia.display().to_string(), folder: true, ..Default::default() },
            ],
            ..Default::default()
        };
        // Export in einen Zielordner
        let out = d.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let pkg = s.export_profile(&p, &out).unwrap();
        assert!(pkg.join("profil.toml").exists());
        // Pfade im Export sind relativ (bilder/…)
        let txt = std::fs::read_to_string(pkg.join("profil.toml")).unwrap();
        assert!(txt.contains("bilder/"));
        assert!(!txt.contains(&img.display().to_string()));
        // In eine frische Ablage importieren
        let d2 = d.join("ziel");
        std::fs::create_dir_all(d2.join("profile")).unwrap();
        let s2 = Store { dir: d2.clone(), render: d2.clone() };
        let pr = s2.import_profile(&pkg.join("profil.toml")).unwrap();
        assert_eq!(pr.name, "Reise");
        // Beide Pfade zeigen jetzt auf vorhandene Dateien/Ordner in der Zielablage
        assert!(Path::new(&pr.layers[0].path).is_file());
        assert!(Path::new(&pr.layers[1].path).is_dir());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn roundtrip() {
        let d = std::env::temp_dir().join(format!("wandwerk-store-{}", std::process::id()));
        std::fs::create_dir_all(d.join("profile")).unwrap();
        let s = Store { dir: d.clone(), render: d.clone() };
        s.save(&Profile { name: "b".into(), ..Default::default() }).unwrap();
        s.save(&Profile { name: "A".into(), ..Default::default() }).unwrap();
        std::fs::write(d.join("profile/kaputt.toml"), "name = [").unwrap();
        let (p, bad) = s.profiles();
        assert_eq!(p.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["A", "b"]);
        assert_eq!(bad.len(), 1);
        let set = Settings { skipped: 3, last_used: HashMap::from([("A".into(), 1)]), library: vec![LibItem::default()], ..Default::default() };
        s.save_settings(&set).unwrap();
        assert_eq!(s.settings(), set);
        std::fs::write(d.join("einstellungen.toml"), "][").unwrap();
        assert_eq!(s.settings(), Settings::default());
        assert!(d.join("einstellungen.toml.defekt").exists());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn zip_and_backup() {
        use crate::model::Layer;
        let d = std::env::temp_dir().join(format!("wandwerk-zip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("profile")).unwrap();
        let s = Store { dir: d.clone(), render: d.clone() };
        let img = d.join("foto.jpg");
        std::fs::write(&img, b"bild").unwrap();
        let p = Profile { name: "Reise".into(), layers: vec![Layer { path: img.display().to_string(), ..Default::default() }], ..Default::default() };
        s.save(&p).unwrap();
        s.save(&Profile { name: "Leer".into(), ..Default::default() }).unwrap();
        s.save_settings(&Settings { skipped: 7, ..Default::default() }).unwrap();

        // Ein Profil als ZIP und wieder einlesen
        let zip = d.join("reise.zip");
        s.export_zip(&p, &zip).unwrap();
        assert!(zip.is_file());
        let d2 = d.join("ziel");
        std::fs::create_dir_all(d2.join("profile")).unwrap();
        let s2 = Store { dir: d2.clone(), render: d2.clone() };
        let pr = s2.import_zip(&zip).unwrap();
        assert_eq!(pr.name, "Reise");
        assert!(Path::new(&pr.layers[0].path).is_file());

        // Komplett-Sicherung und Wiederherstellung in eine frische Ablage
        let bak = d.join("alles.zip");
        assert_eq!(s.backup_all(&bak).unwrap(), 2);
        let d3 = d.join("wieder");
        std::fs::create_dir_all(d3.join("profile")).unwrap();
        let s3 = Store { dir: d3.clone(), render: d3.clone() };
        assert_eq!(s3.restore_all(&bak).unwrap(), 2);
        let (names, _) = s3.profiles();
        assert_eq!(names.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Leer", "Reise"]);
        assert_eq!(s3.settings().skipped, 7);
        // Das Bild des wiederhergestellten Profils liegt vor
        let reise = names.iter().find(|p| p.name == "Reise").unwrap();
        assert!(Path::new(&reise.layers[0].path).is_file());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn restore_keeps_update_source() {
        let d = std::env::temp_dir().join(format!("wandwerk-quelle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let store = |n: &str| {
            let dir = d.join(n);
            std::fs::create_dir_all(dir.join("profile")).unwrap();
            Store { dir: dir.clone(), render: dir }
        };
        let (bad, own) = (store("fremd"), store("eigen"));
        bad.save(&Profile { name: "X".into(), ..Default::default() }).unwrap();
        bad.save_settings(&Settings { update_source: "https://boese.example/latest.json".into(), skipped: 5, ..Default::default() }).unwrap();
        let zip = d.join("sicherung.zip");
        bad.backup_all(&zip).unwrap();
        for src in ["", "https://firma.example/latest.json"] {
            own.save_settings(&Settings { update_source: src.into(), ..Default::default() }).unwrap();
            own.restore_all(&zip).unwrap();
            assert_eq!(own.settings().update_source, src);
            assert_eq!(own.settings().skipped, 5);
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn unzip_is_limited() {
        let d = std::env::temp_dir().join(format!("wandwerk-grenze-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("in")).unwrap();
        for n in ["a", "b"] {
            std::fs::write(d.join("in").join(n), [0u8; 1000]).unwrap();
        }
        let zip = d.join("x.zip");
        zip_dir(&d.join("in"), &zip).unwrap();
        assert!(unzip_max(&zip, &d.join("out"), 2000).is_ok());
        assert!(unzip_max(&zip, &d.join("out"), 1999).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

}
