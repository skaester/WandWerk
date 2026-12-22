//! Hintergrundarbeit: Umgebung beobachten, Bilder berechnen und setzen, Vorschaubilder laden.

use crate::geometry::{self, R};
use crate::ipc::{self, Cmd};
use crate::model::{Adj, Layer, Monitor, Profile, slide_pick, slide_step};
use crate::store::Store;
use crate::{desktop, powertoys, render};
use image::{ImageEncoder, Rgba, RgbaImage};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub enum Event {
    Environment { monitors: Vec<Monitor>, dark: bool, desk: Option<u8> },
    /// Windows-Design oder FancyZones-Zonen haben sich geändert
    Zones(Vec<(String, Vec<powertoys::Zone>)>),
    Cmd(Cmd),
    /// Regelmäßig: Diashow und geänderte Bilddateien prüfen
    Tick,
    Resolved(Vec<Result<Found, String>>),
    Applied { changed: usize, ms: u128 },
    /// So viele von anderen Programmen geänderte Bilder wurden zurückgesetzt
    Restored(usize),
    Failed(String),
    Diagnosis(String),
    /// Dieses Programm verwaltet das Wallpaper und überstimmt WandWerk (None = keins mehr)
    Manager(Option<&'static str>),
    /// Windows nimmt kein Bild an, der Desktop bleibt einfarbig
    Locked(bool),
    /// Windows blendet Hintergrundbilder aus (Barrierefreiheit)
    Hidden(bool),
    Thumb { key: ThumbKey, result: Result<Thumb, String> },
    Update(Result<Option<crate::update::Manifest>, String>),
    UpdateReady(crate::update::Manifest, PathBuf),
    /// Fertige Bilder exportiert (Anzahl) oder Fehler
    Exported(Result<usize, String>),
}

#[derive(Clone)]
pub struct Out {
    pub tx: Sender<Event>,
    pub ctx: egui::Context,
}

impl Out {
    pub fn send(&self, e: Event) {
        let _ = self.tx.send(e);
        self.ctx.request_repaint();
    }
}

/// Monitore, Farbschema, Zonen und Befehle anderer Aufrufe beobachten
pub fn watch(out: Out, store: Store) {
    std::thread::spawn(move || {
        desktop::init_thread();
        let waiter = ipc::wake::Waiter::new();
        let (mut sent, mut last_zones) = (None, None);
        let (mut prev_sig, mut tick) = (String::new(), Instant::now());
        let mut mons = vec![];
        loop {
            for c in ipc::receive(&store.dir) {
                out.send(Event::Cmd(c));
            }
            // Beim An-/Abstecken meldet Windows kurz Zwischenstände: erst nach zwei gleichen Messungen glauben
            let sig = desktop::signature();
            let state = (sig.clone(), desktop::dark(), desktop::virtual_desktop_index());
            if !sig.is_empty() && (sig == prev_sig || sent.is_none()) && sent.as_ref() != Some(&state) {
                match desktop::monitors() {
                    Ok(m) if !m.is_empty() => {
                        mons = m.clone();
                        out.send(Event::Environment { monitors: m, dark: state.1, desk: state.2 });
                        sent = Some(state);
                    }
                    Ok(_) => {}
                    Err(e) => out.send(Event::Failed(e)),
                }
            }
            prev_sig = sig;
            let z: Vec<_> = mons.iter().map(|m| m.key.clone()).zip(powertoys::zones(&mons, desktop::virtual_desktop().as_deref())).collect();
            if last_zones.as_ref() != Some(&z) {
                last_zones = Some(z.clone());
                out.send(Event::Zones(z));
            }
            if tick.elapsed() > Duration::from_secs(10) {
                tick = Instant::now();
                out.send(Event::Tick);
            }
            waiter.wait();
        }
    });
}

/// Aktuelles Bild einer Ebene
#[derive(Clone, PartialEq, Debug)]
pub struct Found {
    pub path: PathBuf,
    pub mtime: u64,
    /// Anzahl der Bilder im Ordner (1 bei einem einzelnen Bild)
    pub count: usize,
}

#[derive(Clone)]
pub struct Job {
    pub profile: Profile,
    pub monitors: Vec<Monitor>,
    pub skipped: u64,
    /// false = nur nachsehen, welche Bilder dran sind (Vorschau)
    pub apply: bool,
    /// Auch setzen, wenn sich nichts geändert hat
    pub force: bool,
    /// Änderungen durch andere Programme zurücksetzen
    pub protect: bool,
    /// Eigene (HKCU) Sperre aufheben und ein Bild über alle Monitore setzen (klassischer Weg)
    pub override_lock: bool,
    /// FancyZones je Monitor-Schlüssel (für die Trennlinien)
    pub zones: HashMap<String, Vec<[f32; 4]>>,
    /// FancyZones-Trenner als Linien einblenden
    pub zone_lines: bool,
    /// Breite der Trennlinien in Pixeln (0 = automatisch)
    pub zone_width: u32,
    /// Farbe der Trennlinien
    pub zone_color: [u8; 3],
}

/// Verhindert, dass WandWerk und ein anderes Programm sich endlos gegenseitig überschreiben
#[derive(Default)]
struct Guard {
    times: Vec<Instant>,
    paused: bool,
}

#[derive(PartialEq, Debug)]
enum Verdict {
    Restore,
    /// Zu oft hintereinander: einmal melden, danach `Paused`
    GiveUp,
    Paused,
}

impl Guard {
    fn ask(&mut self, now: Instant) -> Verdict {
        if self.paused {
            return Verdict::Paused;
        }
        self.times.retain(|t| now.duration_since(*t) < Duration::from_secs(120));
        if self.times.len() >= 3 {
            self.paused = true;
            return Verdict::GiveUp;
        }
        self.times.push(now);
        Verdict::Restore
    }
}

pub enum Work {
    Job(Job),
    /// Hintergrundbilder von vor WandWerk zurückholen
    Restore,
    /// Fertige Bilder je Monitor als PNG in einen Ordner schreiben
    Export(Job, PathBuf),
}

fn mtime(p: &Path) -> Result<u64, String> {
    let m = std::fs::metadata(p).and_then(|m| m.modified()).map_err(|_| tf!("Nicht erreichbar: {}", "Not reachable: {}", p.display()))?;
    Ok(m.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64)
}

pub fn resolve(l: &Layer, p: &Profile, skipped: u64, now: u64, salt: u64) -> Result<Found, String> {
    let path = PathBuf::from(&l.path);
    if l.fill {
        // Farbfläche braucht keine Bilddatei
        return Ok(Found { mtime: 0, path: PathBuf::new(), count: 1 });
    }
    if !l.folder {
        return Ok(Found { mtime: mtime(&path)?, path, count: 1 });
    }
    // Bilder aus dem Hauptordner und allen gemischten Ordnern sammeln
    let mut v: Vec<PathBuf> = vec![];
    for folder in std::iter::once(&l.path).chain(l.extra.iter()) {
        if let Ok(dir) = std::fs::read_dir(PathBuf::from(folder)) {
            v.extend(dir.flatten().map(|e| e.path()).filter(|p| render::is_image(p)));
        }
    }
    if v.is_empty() {
        return Err(tf!("Keine Bilder im Ordner {}", "No pictures in folder {}", path.display()));
    }
    v.sort();
    v.dedup();
    // Eigener Takt der Ebene geht vor, sonst der des Profils; „täglich“ wechselt zur festen Stunde
    let iv = if l.interval > 0 { l.interval } else { p.interval };
    let i = slide_pick(slide_step(now, iv, p.daily, skipped), v.len(), p.shuffle, salt);
    Ok(Found { mtime: mtime(&v[i])?, count: v.len(), path: v.swap_remove(i) })
}

/// Ebenen mit demselben Ordner sollen verschiedene Bilder zeigen
fn salts(layers: &[Layer]) -> Vec<u64> {
    layers.iter().enumerate().map(|(i, l)| layers[..i].iter().filter(|o| o.folder && o.path == l.path).count() as u64).collect()
}

fn render_dir_file(p: &str, dir: &Path) -> bool {
    Path::new(p).parent().is_some_and(|d| d.to_string_lossy().eq_ignore_ascii_case(&dir.to_string_lossy()))
}

/// Zuletzt geladenes Bild (Pfad, Änderungszeit, Drehung, Spiegelung) – beim Gesamtbild brauchen es alle Monitore
type Decoded = Option<((PathBuf, u64, u8, bool), RgbaImage)>;

/// Alle Ebenen eines Monitors auf die Leinwand zeichnen (Bild, Farbfläche, Gesamtbild).
fn paint_layers(canvas: &mut RgbaImage, m: &Monitor, items: &[(&Layer, R, &Result<Found, String>)], cache: &mut Decoded, bg: [u8; 3]) -> Result<(), String> {
    for (l, area, f) in items {
        if l.fill {
            let blank = RgbaImage::new(1, 1);
            if l.is_span() {
                render::draw_span(canvas, &blank, *area, l, &l.frame_for(&m.key), bg)?;
            } else {
                render::draw(canvas, &blank, *area, l)?;
            }
            continue;
        }
        let f = f.as_ref().map_err(|e| e.clone())?;
        let key = (f.path.clone(), f.mtime, l.turns, l.mirror);
        if cache.as_ref().is_none_or(|c| c.0 != key) {
            *cache = Some((key, render::load(&f.path, l.turns, l.mirror)?));
        }
        let img = &cache.as_ref().unwrap().1;
        if l.is_span() {
            render::draw_span(canvas, img, *area, l, &l.frame_for(&m.key), bg)?;
        } else {
            render::draw(canvas, img, *area, l)?;
        }
    }
    Ok(())
}

/// Was an einem Monitor geschehen ist
enum Done {
    Nothing,
    Set,
    Restored,
}

struct Engine {
    out: Out,
    store: Store,
    /// Monitor-ID → zuletzt gesetzte Datei
    last: HashMap<String, PathBuf>,
    /// Monitor-ID → Bild von vor WandWerk
    originals: HashMap<String, String>,
    complained: String,
    /// Monitor-ID → Schutz vor fremden Änderungen
    guards: HashMap<String, Guard>,
    /// Monitor-ID → Datei, die Windows nicht angenommen hat, und der Grund (erst mit „Anwenden“ erneut versuchen)
    refused: HashMap<String, (PathBuf, String)>,
    /// zuletzt über den klassischen Weg gesetztes Gesamtbild
    spanned: Option<PathBuf>,
}

impl Engine {
    fn originals_file(&self) -> PathBuf {
        self.store.dir.join("urspruenglich.toml")
    }

    /// Fertige Bilder je Monitor als PNG in einen Ordner schreiben (Export).
    fn export(&mut self, j: &Job, dir: &Path) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        let found: Vec<_> = j.profile.layers.iter().zip(salts(&j.profile.layers)).map(|(l, s)| resolve(l, &j.profile, j.skipped, now, s)).collect();
        let mons = j.profile.arranged(&j.monitors);
        let mut cache: Decoded = None;
        let mut done = 0usize;
        let result = (|| {
            for m in &j.monitors {
                let items: Vec<(&Layer, R, &Result<Found, String>)> =
                    j.profile.layers.iter().zip(&found).filter_map(|(l, f)| geometry::layer_area(l, m, &mons, j.profile.bezel).map(|a| (l, a, f))).collect();
                if items.is_empty() {
                    continue;
                }
                if let Some(e) = items.iter().find_map(|i| i.2.as_ref().err()) {
                    return Err(e.clone());
                }
                let [r, g, b] = j.profile.background;
                let mut canvas = RgbaImage::from_pixel(m.w as u32, m.h as u32, Rgba([r, g, b, 255]));
                paint_layers(&mut canvas, m, &items, &mut cache, j.profile.background)?;
                if j.zone_lines && let Some(zs) = j.zones.get(&m.key) {
                    render::zone_lines(&mut canvas, zs, j.zone_color, j.zone_width);
                }
                let safe: String = m.name.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
                let name = safe.trim_matches('_');
                let name = if name.is_empty() { format!("Monitor-{}", done + 1) } else { name.to_string() };
                write_png(&dir.join(format!("{name}-{}x{}.png", m.w, m.h)), &canvas)?;
                done += 1;
            }
            Ok(done)
        })();
        self.out.send(Event::Exported(result));
    }

    fn job(&mut self, j: &Job) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        let found: Vec<_> = j.profile.layers.iter().zip(salts(&j.profile.layers)).map(|(l, s)| resolve(l, &j.profile, j.skipped, now, s)).collect();
        self.out.send(Event::Resolved(found.clone()));
        if !j.apply {
            return;
        }
        // Falsches Konto: niemals setzen, es wäre der Desktop eines anderen Benutzers
        if let Some((own, desk)) = desktop::other_account() {
            self.stop(j, tf!("Nichts geändert: WandWerk läuft als {}, am Desktop angemeldet ist {}", "Nothing changed: WandWerk runs as {}, but {} is signed in at the desktop", own, desk));
            return;
        }
        // Nur eine Sperre allein im eigenen Konto (HKCU) darf WandWerk auf Wunsch übergehen; set_spanned entsperrt und berichtet.
        // Maschinenweite (HKLM) oder vorgegebene Sperren bleiben hart gestoppt.
        let mut spanning = false;
        let pol = desktop::wallpaper_policy();
        if j.override_lock && (pol.is_empty() || desktop::removable_lock()) {
            spanning = true;
        } else if let Some(p) = pol.first() {
            self.stop(j, tf!("Nichts geändert: Sperre des Hintergrundbilds ({})", "Nothing changed: wallpaper is locked ({})", p.0));
            return;
        }
        let start = Instant::now();
        let mut errors: Vec<String> = vec![];
        let mut cache: Decoded = None;
        let (mut changed, mut restored) = (0, 0);
        if spanning {
            match self.span(j) {
                Ok(Done::Set) => changed += j.monitors.len(),
                Ok(Done::Restored) => restored += j.monitors.len(),
                Ok(_) => {}
                Err(e) => errors.push(e),
            }
            self.out.send(Event::Locked(false));
        } else {
        if !j.protect {
            self.guards.clear();
        }
        let mons = j.profile.arranged(&j.monitors);
        for m in &j.monitors {
            let items: Vec<(&Layer, R, &Result<Found, String>)> =
                j.profile.layers.iter().zip(&found).filter_map(|(l, f)| geometry::layer_area(l, m, &mons, j.profile.bezel).map(|a| (l, a, f))).collect();
            if items.is_empty() {
                // Nichts zugeordnet: Bild von Windows stehen lassen bzw. zurückholen
                self.refused.remove(&m.id);
                if self.back_to_original(m) {
                    changed += 1;
                }
                continue;
            }
            if let Some(e) = items.iter().find_map(|i| i.2.as_ref().err()) {
                // z. B. Netzlaufwerk noch nicht verbunden: bisheriges Bild behalten, später erneut versuchen
                errors.push(e.clone());
                continue;
            }
            match self.monitor(j, m, &items, &mut cache) {
                Ok(Done::Nothing) => {}
                Ok(Done::Set) => changed += 1,
                Ok(Done::Restored) => restored += 1,
                Err(e) => errors.push(e),
            }
        }
        }
        self.clean();
        errors.dedup();
        let e = errors.join(" · ");
        if e.is_empty() {
            if restored > 0 {
                self.out.send(Event::Restored(restored));
            } else if changed > 0 || j.force || !self.complained.is_empty() {
                self.out.send(Event::Applied { changed, ms: start.elapsed().as_millis() });
            }
        } else if j.force || e != self.complained {
            self.out.send(Event::Failed(e.clone()));
        }
        self.complained = e;
    }

    /// Nichts gesetzt: Grund melden, aber eine schon gemeldete Meldung nicht wiederholen
    fn stop(&mut self, j: &Job, e: String) {
        if j.force || e != self.complained {
            self.out.send(Event::Failed(e.clone()));
        }
        self.complained = e;
    }

    /// Klassischer Weg: die fertigen Bilder aller Monitore zu einem Gesamtbild zusammensetzen und als „Strecken“ setzen.
    /// Nötig, wo das Setzen je Monitor nicht angezeigt wird, und um eine eigene Kontosperre zu übergehen.
    fn span(&mut self, j: &Job) -> Result<Done, String> {
        let mut found: Decoded = None;
        let mut tiles = vec![];
        for m in &j.monitors {
            // Für jeden Monitor das fertige Einzelbild erzeugen (gleicher Weg wie sonst)
            let f = self.tile(j, m, &mut found)?;
            // Fremde Bilder auf nicht zugeordneten Monitoren gingen beim Gesamtbild verloren
            if f.is_none() && desktop::get_wallpaper(&m.id).is_some_and(|c| !c.is_empty() && !render_dir_file(&c, &self.store.render)) {
                return Err(t!("Nicht möglich: Ein Monitor zeigt ein fremdes Bild", "Not possible: one monitor shows a foreign picture").into());
            }
            tiles.push((m, f));
        }
        let mut h = DefaultHasher::new();
        for (m, f) in &tiles {
            (m.x, m.y, m.w, m.h, f).hash(&mut h);
        }
        j.profile.background.hash(&mut h);
        let file = self.store.render.join(format!("span-{:016x}.png", h.finish()));
        let ours = desktop::get_spanned().is_some_and(|c| c.eq_ignore_ascii_case(&file.to_string_lossy()));
        let restore = !j.force && self.spanned.as_ref() == Some(&file);
        if restore {
            if ours || !j.protect {
                return Ok(Done::Nothing);
            }
            match self.guards.entry("*".into()).or_default().ask(Instant::now()) {
                Verdict::Restore => {}
                Verdict::GiveUp => {
                    self.out.send(Event::Manager(desktop::manager_of(&desktop::get_spanned().unwrap_or_default(), &desktop::processes())));
                    return Err(t!("Ein anderes Programm ändert das Wallpaper immer wieder – Schutz pausiert bis „Anwenden“", "Another program keeps changing the wallpaper – protection paused until “Apply”").into());
                }
                Verdict::Paused => return Ok(Done::Nothing),
            }
        } else {
            self.guards.remove("*");
        }
        if j.force || !file.exists() {
            let tmp = file.with_extension("tmp");
            write_png(&tmp, &compose(&tiles, j.profile.background)?)?;
            std::fs::rename(&tmp, &file).map_err(|e| e.to_string())?;
        }
        let unlock = desktop::clear_user_wallpaper_lock();
        let set = desktop::set_spanned(&file);
        std::thread::sleep(Duration::from_millis(700));
        let now = desktop::get_spanned().unwrap_or_default();
        let per: Vec<String> = j.monitors.iter().map(|m| desktop::get_wallpaper(&m.id).unwrap_or_default()).collect();
        let still = desktop::removable_lock();
        trace(format!("Entsperren={} · setzen={} · gespannt={now} · je Monitor: {} · Sperre noch da: {still}", unlock.as_ref().map_or_else(|e| e.clone(), |_| "ok".into()), set.as_ref().map_or_else(|e| e.clone(), |_| "ok".into()), per.join(" | ")));
        if let Err(e) = set {
            self.spanned = None;
            return Err(if still { tf!("{e} – Windows lässt die Sperre nicht entfernen, vermutlich eine echte Richtlinie deiner IT", "{e} – Windows will not let the lock be removed, probably a real policy of your IT") } else { e });
        }
        if !now.eq_ignore_ascii_case(&file.to_string_lossy()) {
            self.spanned = None;
            return Err(t!("Windows hat das Bild trotz klassischem Weg nicht übernommen", "Windows did not accept the picture even the classic way").into());
        }
        self.spanned = Some(file);
        Ok(if restore { Done::Restored } else { Done::Set })
    }

    /// Fertiges Einzelbild eines Monitors erzeugen; None, wenn dem Monitor nichts zugeordnet ist
    fn tile(&mut self, j: &Job, m: &Monitor, cache: &mut Decoded) -> Result<Option<PathBuf>, String> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        let found: Vec<_> = j.profile.layers.iter().zip(salts(&j.profile.layers)).map(|(l, s)| resolve(l, &j.profile, j.skipped, now, s)).collect();
        let mons = j.profile.arranged(&j.monitors);
        let items: Vec<(&Layer, R, &Result<Found, String>)> =
            j.profile.layers.iter().zip(&found).filter_map(|(l, f)| geometry::layer_area(l, m, &mons, j.profile.bezel).map(|a| (l, a, f))).collect();
        if items.is_empty() {
            return Ok(None);
        }
        if let Some(e) = items.iter().find_map(|i| i.2.as_ref().err()) {
            return Err(e.clone());
        }
        let mut hh = DefaultHasher::new();
        format!("1 {} {}x{} {:?} {items:?} {} {:?} {} {:?}", m.id, m.w, m.h, j.profile.background, j.zone_lines, j.zone_color, j.zone_width, j.zones.get(&m.key)).hash(&mut hh);
        let file = self.store.render.join(format!("{:016x}.png", hh.finish()));
        if j.force || !file.exists() {
            let [r, g, b] = j.profile.background;
            let mut canvas = RgbaImage::from_pixel(m.w as u32, m.h as u32, Rgba([r, g, b, 255]));
            paint_layers(&mut canvas, m, &items, cache, j.profile.background)?;
            if j.zone_lines && let Some(zs) = j.zones.get(&m.key) {
                render::zone_lines(&mut canvas, zs, j.zone_color, j.zone_width);
            }
            let tmp = file.with_extension("tmp");
            write_png(&tmp, &canvas)?;
            std::fs::rename(&tmp, &file).map_err(|e| e.to_string())?;
        }
        Ok(Some(file))
    }

    fn monitor(&mut self, j: &Job, m: &Monitor, items: &[(&Layer, R, &Result<Found, String>)], cache: &mut Decoded) -> Result<Done, String> {
        let mut h = DefaultHasher::new();
        // Alles, was das Ergebnis beeinflusst
        format!("1 {} {}x{} {:?} {items:?} {} {:?} {} {:?}", m.id, m.w, m.h, j.profile.background, j.zone_lines, j.zone_color, j.zone_width, j.zones.get(&m.key)).hash(&mut h);
        let file = self.store.render.join(format!("{:016x}.png", h.finish()));
        if !j.force && let Some((_, why)) = self.refused.get(&m.id).filter(|r| r.0 == file && file.exists()) {
            return Err(why.clone());
        }
        let current = desktop::get_wallpaper(&m.id);
        let ours = current.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(&file.to_string_lossy()));
        let restore = !j.force && self.last.get(&m.id) == Some(&file);
        if restore {
            // Schon gesetzt. Zeigt Windows etwas anderes, hat es ein anderes Programm geändert.
            if ours || current.is_none() || !j.protect {
                return Ok(Done::Nothing);
            }
            match self.guards.entry(m.id.clone()).or_default().ask(Instant::now()) {
                Verdict::Restore => {}
                Verdict::GiveUp => {
                    self.out.send(Event::Manager(desktop::manager_of(current.as_deref().unwrap_or_default(), &desktop::processes())));
                    self.out.send(Event::Failed(tf!("{}: Ein anderes Programm ändert das Wallpaper immer wieder – Schutz pausiert bis „Anwenden“", "{}: another program keeps changing the wallpaper – protection paused until “Apply”", m.name)));
                    return Ok(Done::Nothing);
                }
                Verdict::Paused => return Ok(Done::Nothing),
            }
        } else {
            self.guards.remove(&m.id);
            if !j.force && file.exists() && ours {
                self.last.insert(m.id.clone(), file);
                return Ok(Done::Nothing);
            }
        }
        if j.force || !file.exists() {
            let [r, g, b] = j.profile.background;
            let mut canvas = RgbaImage::from_pixel(m.w as u32, m.h as u32, Rgba([r, g, b, 255]));
            paint_layers(&mut canvas, m, items, cache, j.profile.background)?;
            if j.zone_lines && let Some(zs) = j.zones.get(&m.key) {
                render::zone_lines(&mut canvas, zs, j.zone_color, j.zone_width);
            }
            let tmp = file.with_extension("tmp");
            write_png(&tmp, &canvas)?;
            std::fs::rename(&tmp, &file).map_err(|e| e.to_string())?;
        }
        // Steht hier schon ein Bild von WandWerk, ist ein fremdes nicht das von „vor WandWerk“
        let first = !self.last.contains_key(&m.id);
        let before = current.clone();
        if let Some(c) = current.filter(|c| first && !c.is_empty() && !render_dir_file(c, &self.store.render)) {
            self.originals.insert(m.id.clone(), c);
            let _ = std::fs::write(self.originals_file(), toml::to_string(&self.originals).unwrap_or_default());
        }
        let set = desktop::set_wallpaper(&m.id, &file).map(|_| overruled(m, before.as_deref(), &file));
        self.out.send(Event::Hidden(desktop::background_hidden()));
        let refused = match set {
            Err(e) => Some(e),
            // Windows kann Erfolg melden und trotzdem nichts ändern, oder ein anderes Programm ist schneller
            Ok(foreign) => foreign.map(|c| {
                let who = desktop::manager_of(&c, &desktop::processes());
                // Kein Programm gefunden und gar kein Bild: meist eine Vorgabe der IT, die WandWerk nicht lesen kann
                self.out.send(Event::Locked(who.is_none() && c.is_empty()));
                self.out.send(Event::Manager(who));
                match who {
                    Some(p) => tf!("{p} setzt sein eigenes Wallpaper – siehe Hinweis über den Monitoren", "{p} sets its own wallpaper – see the note above the monitors"),
                    None => t!("Windows hat das Bild nicht übernommen", "Windows did not accept the picture").to_string(),
                }
            }),
        };
        if let Some(e) = refused {
            let e = format!("{e} ({})", t!("Einzelheiten: Menü → Diagnose", "details: menu → Diagnostics"));
            self.last.remove(&m.id);
            self.refused.insert(m.id.clone(), (file, e.clone()));
            return Err(e);
        }
        if self.refused.remove(&m.id).is_some() {
            self.out.send(Event::Manager(None));
            self.out.send(Event::Locked(false));
        }
        self.last.insert(m.id.clone(), file);
        Ok(if restore { Done::Restored } else { Done::Set })
    }

    /// Zeigt der Monitor ein Bild von WandWerk, das ursprüngliche wieder setzen
    fn back_to_original(&mut self, m: &Monitor) -> bool {
        self.last.remove(&m.id);
        let ours = desktop::get_wallpaper(&m.id).is_some_and(|c| render_dir_file(&c, &self.store.render));
        let Some(o) = self.originals.get(&m.id).filter(|o| ours && Path::new(o).exists()) else { return false };
        desktop::set_wallpaper(&m.id, Path::new(o)).is_ok()
    }

    fn restore(&mut self) {
        let mut n = 0;
        for m in desktop::monitors().unwrap_or_default() {
            n += self.back_to_original(&m) as usize;
        }
        self.out.send(if n > 0 { Event::Applied { changed: n, ms: 0 } } else { Event::Failed(t!("Kein ursprüngliches Hintergrundbild gespeichert", "No original wallpaper saved").into()) });
    }

    /// Alte Bilder löschen: behalten werden die gesetzten (auch von abgesteckten Monitoren) und die 12 neuesten.
    fn clean(&self) {
        let keep: HashSet<&PathBuf> = self.last.values().chain(self.refused.values().map(|r| &r.0)).chain(&self.spanned).collect();
        let mut old: Vec<_> = std::fs::read_dir(&self.store.render)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| (e.metadata().and_then(|m| m.modified()).ok(), e.path()))
            .filter(|(_, p)| p.extension().is_some_and(|x| x == "png" || x == "tmp") && !keep.contains(p))
            .collect();
        old.sort_by(|a, b| b.cmp(a));
        for (_, p) in old.into_iter().skip(12) {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Bilder an ihre Stelle auf dem gesamten Desktop setzen (Koordinaten können negativ sein)
fn compose(tiles: &[(&Monitor, Option<PathBuf>)], [r, g, b]: [u8; 3]) -> Result<RgbaImage, String> {
    let left = tiles.iter().map(|t| t.0.x).min().unwrap_or(0);
    let top = tiles.iter().map(|t| t.0.y).min().unwrap_or(0);
    let right = tiles.iter().map(|t| t.0.x + t.0.w).max().unwrap_or(1);
    let bottom = tiles.iter().map(|t| t.0.y + t.0.h).max().unwrap_or(1);
    let mut all = RgbaImage::from_pixel((right - left) as u32, (bottom - top) as u32, Rgba([r, g, b, 255]));
    for (m, f) in tiles {
        if let Some(f) = f {
            let img = image::open(f).map_err(|e| e.to_string())?.to_rgba8();
            image::imageops::replace(&mut all, &img, (m.x - left) as i64, (m.y - top) as i64);
        }
    }
    Ok(all)
}

/// Was nach dem letzten Setzen je Monitor geschah (für die Diagnose)
pub static TRACE: Mutex<Vec<String>> = Mutex::new(vec![]);

fn trace(line: String) {
    let mut t = TRACE.lock().unwrap_or_else(|e| e.into_inner());
    // Je Schritt nur der letzte Stand
    let head = line.split(": ").next().unwrap_or_default().to_string() + ": ";
    t.retain(|l| !l.starts_with(&head));
    t.push(line);
}

/// Nach dem Setzen beobachten, ob das Bild stehen bleibt. `Some(Bild)` = Windows zeigt ein fremdes.
fn overruled(m: &Monitor, before: Option<&str>, file: &Path) -> Option<String> {
    let name = file.to_string_lossy();
    let ours = |c: &str| c.eq_ignore_ascii_case(&name);
    let start = Instant::now();
    let mut seen: Vec<(u128, String)> = vec![];
    // Bleibt es eine halbe Sekunde stehen, ist es gut; bis zu 1,5 Sekunden darf Windows sich Zeit lassen
    let mut good = None;
    let result = loop {
        let Some(c) = desktop::get_wallpaper(&m.id) else { break None };
        if seen.last().is_none_or(|s| s.1 != c) {
            seen.push((start.elapsed().as_millis(), c.clone()));
        }
        good = if ours(&c) { good.or(Some(Instant::now())) } else { None };
        if good.is_some_and(|g| g.elapsed() > Duration::from_millis(500)) {
            break None;
        }
        if start.elapsed() > Duration::from_millis(1500) {
            // Nur melden, was sicher fremd ist: das alte Bild oder eines, das unseres verdrängt hat
            break (!ours(&c) && (before == Some(c.as_str()) || seen.iter().any(|s| ours(&s.1)))).then_some(c);
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    trace(format!("{}: {}", m.name, seen.iter().map(|(ms, c)| format!("{ms} ms {c}")).collect::<Vec<_>>().join(" -> ")));
    result
}

fn write_png(p: &Path, img: &RgbaImage) -> Result<(), String> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let rgb: Vec<u8> = img.pixels().flat_map(|p| [p.0[0], p.0[1], p.0[2]]).collect();
    let f = std::io::BufWriter::new(std::fs::File::create(p).map_err(|e| e.to_string())?);
    PngEncoder::new_with_quality(f, CompressionType::Fast, FilterType::Adaptive)
        .write_image(&rgb, img.width(), img.height(), image::ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())
}

/// Rechen-Thread; bei mehreren wartenden Aufträgen zählt nur der neueste
pub fn engine(out: Out, store: Store) -> Sender<Work> {
    let (tx, rx) = channel::<Work>();
    std::thread::spawn(move || {
        desktop::init_thread();
        let mut e = Engine { out, store, last: HashMap::new(), originals: HashMap::new(), complained: String::new(), guards: HashMap::new(), refused: HashMap::new(), spanned: None };
        e.originals = std::fs::read_to_string(e.originals_file()).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default();
        while let Ok(first) = rx.recv() {
            if let Work::Export(j, dir) = &first {
                let (j, dir) = (j.clone(), dir.clone());
                e.export(&j, &dir);
                continue;
            }
            let (mut next, mut force, mut restore) = (first, false, false);
            loop {
                match &next {
                    Work::Job(j) => force |= j.force && j.apply,
                    Work::Restore => restore = true,
                    Work::Export(j, dir) => {
                        let (j, dir) = (j.clone(), dir.clone());
                        e.export(&j, &dir);
                    }
                }
                match rx.try_recv() {
                    Ok(n) => next = n,
                    Err(_) => break,
                }
            }
            if restore {
                e.restore();
            }
            if let Work::Job(mut j) = next {
                j.force |= force;
                e.job(&j);
            }
        }
    });
    tx
}

/// (Datei, Drehung, gespiegelt, unscharf)
pub type ThumbKey = (PathBuf, u8, bool, bool, Adj);

pub struct Thumb {
    pub img: egui::ColorImage,
    /// Originalgröße (nach Drehung)
    pub size: (u32, u32),
    pub mtime: u64,
}

pub fn thumbs(out: Out) -> Sender<ThumbKey> {
    let (tx, rx) = channel::<ThumbKey>();
    let rx: Arc<Mutex<Receiver<ThumbKey>>> = Arc::new(Mutex::new(rx));
    for _ in 0..2 {
        let (rx, out) = (rx.clone(), out.clone());
        std::thread::spawn(move || {
            loop {
                let Ok(key) = rx.lock().unwrap().recv() else { return };
                let load = || {
                    let mtime = mtime(&key.0)?;
                    let img = render::load(&key.0, key.1, key.2)?;
                    let mut t = if key.3 { render::blurred(&img) } else { render::thumbnail(&img, 1600) };
                    render::adjust(&mut t, &key.4);
                    let c = egui::ColorImage::from_rgba_unmultiplied([t.width() as usize, t.height() as usize], t.as_raw());
                    Ok(Thumb { img: c, size: img.dimensions(), mtime })
                };
                let result = load();
                out.send(Event::Thumb { key, result });
            }
        });
    }
    tx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composes_the_whole_desktop() {
        let dir = std::env::temp_dir().join(format!("wandwerk-span-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mon = |x, y, w, h| Monitor { x, y, w, h, ..Default::default() };
        let (a, b) = (mon(0, 0, 34, 14), mon(-14, -6, 14, 25));
        let f = dir.join("a.png");
        write_png(&f, &RgbaImage::from_pixel(34, 14, Rgba([200, 0, 0, 255]))).unwrap();
        let g = dir.join("b.png");
        write_png(&g, &RgbaImage::from_pixel(14, 25, Rgba([0, 200, 0, 255]))).unwrap();
        let all = compose(&[(&a, Some(f)), (&b, Some(g))], [1, 2, 3]).unwrap();
        assert_eq!(all.dimensions(), (48, 25));
        assert_eq!(all.get_pixel(0, 0).0, [0, 200, 0, 255], "links oben: Hochkant-Monitor");
        assert_eq!(all.get_pixel(14, 5).0, [1, 2, 3, 255], "Lücke über dem breiten Monitor");
        assert_eq!(all.get_pixel(14, 6).0, [200, 0, 0, 255], "breiter Monitor");
        assert_eq!(all.get_pixel(47, 20).0, [1, 2, 3, 255], "Lücke unten rechts");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn guard_stops_endless_fights() {
        let (mut g, t) = (Guard::default(), Instant::now());
        let at = |s| t + Duration::from_secs(s);
        // seltene Änderungen werden immer zurückgesetzt
        for i in 0..10 {
            assert_eq!(g.ask(at(i * 60)), Verdict::Restore);
        }
        assert_eq!(g.ask(at(1000)), Verdict::Restore);
        assert_eq!(g.ask(at(1010)), Verdict::Restore);
        assert_eq!(g.ask(at(1020)), Verdict::Restore);
        assert_eq!(g.ask(at(1030)), Verdict::GiveUp);
        assert_eq!(g.ask(at(9999)), Verdict::Paused);
    }

    #[test]
    fn folders() {
        let d = std::env::temp_dir().join(format!("wandwerk-ordner-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for f in ["b.JPG", "a.png", "notiz.txt"] {
            std::fs::write(d.join(f), "").unwrap();
        }
        let p = Profile { interval: 0, ..Default::default() };
        let l = Layer { path: d.display().to_string(), folder: true, ..Default::default() };
        let f = resolve(&l, &p, 0, 5, 0).unwrap();
        assert_eq!((f.path.file_name().unwrap().to_str().unwrap(), f.count), ("a.png", 2));
        assert_eq!(resolve(&l, &p, 1, 5, 0).unwrap().path, d.join("b.JPG"));
        assert_eq!(salts(&[l.clone(), Layer::default(), l.clone()]), [0, 0, 1]);
        std::fs::remove_dir_all(&d).unwrap();
        assert!(resolve(&l, &p, 0, 5, 0).is_err());
    }
}
