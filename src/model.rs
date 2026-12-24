//! Datenmodell: Monitore, Bilder (Ebenen), Profile – und die Auswahl des passenden Profils.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Ein angeschlossener (oder im Profil gemerkter) Monitor in Desktop-Pixeln.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Monitor {
    /// Wiedererkennung: „MODELL:Seriennummer“, ersatzweise „MODELL@Anschluss“
    pub key: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// Arbeitsbereich ohne Taskleiste (x, y, w, h) – Bezug der FancyZones-Zonen
    pub work: [i32; 4],
    pub primary: bool,
    /// Gerätepfad von Windows (`\\?\DISPLAY#…`)
    pub id: String,
    pub model: String,
    pub instance: String,
    pub serial: String,
    /// Bilddiagonale in Zoll (aus dem Monitor ausgelesen oder eingetragen); 0 = unbekannt
    pub inch: f32,
}

impl Monitor {
    fn geometry(&self) -> (i32, i32, i32, i32) {
        (self.x, self.y, self.w, self.h)
    }
}

/// Schlüssel vergeben. Baugleiche Monitore ohne (eindeutige) Seriennummer unterscheidet der Anschluss.
pub fn assign_keys(v: &mut [Monitor]) {
    for m in v.iter_mut() {
        m.key = if m.serial.is_empty() { format!("{}@{}", m.model, m.instance) } else { format!("{}:{}", m.model, m.serial) };
    }
    let mut n: HashMap<String, usize> = HashMap::new();
    for m in v.iter() {
        *n.entry(m.key.clone()).or_default() += 1;
    }
    for m in v.iter_mut().filter(|m| n[&m.key] > 1) {
        m.key = format!("{}@{}", m.key, m.instance);
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    #[default]
    Cover,
    Contain,
    Stretch,
    Original,
    Tile,
    /// Bild in Originalpixeln, mittig, ohne jede Skalierung (Zoom wird ignoriert)
    Center,
}

impl Fit {
    pub const ALL: [Fit; 6] = [Fit::Cover, Fit::Contain, Fit::Stretch, Fit::Original, Fit::Center, Fit::Tile];
    pub fn label(self) -> &'static str {
        match self {
            Fit::Cover => t!("Ausfüllen", "Fill"),
            Fit::Contain => t!("Einpassen", "Fit"),
            Fit::Stretch => t!("Strecken", "Stretch"),
            Fit::Original => t!("Originalgröße", "Original size"),
            Fit::Center => t!("Zentriert (ohne Skalierung)", "Centered (no scaling)"),
            Fit::Tile => t!("Kacheln", "Tile"),
        }
    }
    /// Zoom-Regler sinnvoll? Bei „Zentriert“ nicht (immer 1:1).
    pub fn scalable(self) -> bool {
        self != Fit::Center
    }
}

pub const FULL: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

/// Rahmen eines einzelnen Monitors bei einem Gesamtbild über mehrere Monitore.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct MonFrame {
    /// Schlüssel des Monitors
    pub key: String,
    pub frame: u32,
    pub frame_a: [u8; 3],
    pub frame_b: [u8; 3],
    pub frame_grad: bool,
    pub frame_vert: bool,
    /// Eckenradius des Rahmens in Pixeln (0 = eckig)
    pub round: u32,
    /// Schlagschatten/Innenrand zwischen Rahmen und Bild in Pixeln (0 = aus)
    pub shadow: u32,
}

impl Default for MonFrame {
    fn default() -> Self {
        MonFrame { key: String::new(), frame: 0, frame_a: [255, 255, 255], frame_b: [0, 0, 0], frame_grad: false, frame_vert: false, round: 0, shadow: 0 }
    }
}

/// Ein platziertes Bild (oder ein Ordner als Diashow).
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Layer {
    /// Schlüssel des Monitors; leer = Gesamtbild über mehrere Monitore
    pub monitor: String,
    /// Nur Gesamtbild: beteiligte Monitore (leer = alle)
    pub members: Vec<String>,
    pub path: String,
    /// `path` ist ein Ordner, dessen Bilder abwechselnd gezeigt werden
    pub folder: bool,
    /// Weitere Ordner, deren Bilder in dieselbe Diashow gemischt werden
    pub extra: Vec<String>,
    /// Eigener Wechseltakt in Minuten (0 = Takt des Profils)
    pub interval: u32,
    pub fit: Fit,
    pub zoom: f32,
    /// Ausrichtung −1 (links/oben) … 0 (Mitte) … 1 (rechts/unten); unabhängig von der Auflösung
    pub align: [f32; 2],
    /// Vierteldrehungen im Uhrzeigersinn
    pub turns: u8,
    pub mirror: bool,
    /// Freie Ränder mit dem unscharfen Bild füllen (Einpassen, Originalgröße)
    pub blur: bool,
    /// Abdunkeln 0 … 0,9 – damit Desktop-Symbole lesbar bleiben
    pub dim: f32,
    /// Rahmen um das Bild in Pixeln (0 = keiner)
    pub frame: u32,
    /// Rahmenfarbe (bei Verlauf die Startfarbe)
    pub frame_a: [u8; 3],
    /// Zweite Farbe des Rahmenverlaufs
    pub frame_b: [u8; 3],
    /// Rahmen als Farbverlauf statt einer Farbe
    pub frame_grad: bool,
    /// Verlauf senkrecht (oben→unten) statt waagerecht
    pub frame_vert: bool,
    /// Eckenradius des Rahmens in Pixeln (0 = eckig)
    pub frame_round: u32,
    /// Schlagschatten/Innenrand zwischen Rahmen und Bild in Pixeln (0 = aus)
    pub frame_shadow: u32,
    /// Nur Gesamtbild: eigener Rahmen je Monitor (ohne Eintrag gilt der Rahmen oben)
    pub mon_frames: Vec<MonFrame>,
    /// Bildanpassungen (Helligkeit, Kontrast, Sättigung, Tönung, Vignette)
    pub adj: Adj,
    /// Farbfläche statt Foto (Vollton oder Verlauf, über die Rahmenfarben) – `path` wird ignoriert
    pub fill: bool,
    /// Bereich auf dem Monitor (x, y, w, h als Anteil), z. B. eine FancyZones-Zone
    pub area: [f32; 4],
}

/// Bildanpassungen – gemeinsam für Vorschau und fertiges Bild.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[serde(default)]
pub struct Adj {
    /// Helligkeit −100 … 100
    pub bright: i16,
    /// Kontrast −100 … 100
    pub contrast: i16,
    /// Sättigung −100 (Graustufen) … 100
    pub saturate: i16,
    /// Tönungsfarbe
    pub tint: [u8; 3],
    /// Stärke der Tönung 0 … 100
    pub tint_amt: u8,
    /// Vignette (dunkle Ecken) 0 … 100
    pub vignette: u8,
}

impl Adj {
    pub fn is_id(&self) -> bool {
        self.bright == 0 && self.contrast == 0 && self.saturate == 0 && self.tint_amt == 0 && self.vignette == 0
    }
}

impl Default for Layer {
    fn default() -> Self {
        Layer { monitor: String::new(), members: vec![], path: String::new(), folder: false, extra: vec![], interval: 0, fit: Fit::Cover, zoom: 1.0, align: [0.0; 2], turns: 0, mirror: false, blur: false, dim: 0.0, frame: 0, frame_a: [255, 255, 255], frame_b: [0, 0, 0], frame_grad: false, frame_vert: false, frame_round: 0, frame_shadow: 0, mon_frames: vec![], adj: Adj::default(), fill: false, area: FULL }
    }
}

impl Layer {
    /// Helligkeit als Faktor 0 … 255
    pub fn light(&self) -> u8 {
        (255.0 * (1.0 - self.dim.clamp(0.0, 0.9))).round() as u8
    }
    pub fn backdrop(&self) -> bool {
        self.blur && matches!(self.fit, Fit::Contain | Fit::Original)
    }
    pub fn is_span(&self) -> bool {
        self.monitor.is_empty()
    }
    /// Rahmen-Einstellung für einen Monitor: beim Gesamtbild ein eigener je Monitor,
    /// sonst (oder ohne eigenen Eintrag) der Rahmen der Ebene.
    pub fn frame_for(&self, key: &str) -> MonFrame {
        if self.is_span()
            && let Some(mf) = self.mon_frames.iter().find(|m| m.key == key && m.frame > 0)
        {
            return mf.clone();
        }
        MonFrame { key: key.into(), frame: self.frame, frame_a: self.frame_a, frame_b: self.frame_b, frame_grad: self.frame_grad, frame_vert: self.frame_vert, round: self.frame_round, shadow: self.frame_shadow }
    }
    pub fn is_full(&self) -> bool {
        self.area == FULL
    }
    pub fn covers(&self, key: &str) -> bool {
        if self.is_span() { self.members.is_empty() || self.members.iter().any(|m| m == key) } else { self.monitor == key }
    }
    /// Zeichenreihenfolge: Gesamtbild, dann ganzer Monitor, dann Zonen
    pub fn rank(&self) -> u8 {
        if self.is_span() { 0 } else if self.is_full() { 1 } else { 2 }
    }
    pub fn file_name(&self) -> String {
        if self.fill {
            return tf!("Farbfläche", "Color area");
        }
        self.path.rsplit(['\\', '/']).next().unwrap_or(&self.path).to_string()
    }
}

/// Bindung an das Windows-Farbschema (umgeschaltet z. B. durch PowerToys Light Switch)
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum When {
    #[default]
    Always,
    Light,
    Dark,
}

impl When {
    pub const ALL: [When; 3] = [When::Always, When::Light, When::Dark];
    pub fn label(self) -> &'static str {
        match self {
            When::Always => t!("immer", "always"),
            When::Light => t!("nur bei hellem Windows-Design", "only with the light Windows theme"),
            When::Dark => t!("nur bei dunklem Windows-Design", "only with the dark Windows theme"),
        }
    }
    fn fits(self, dark: bool) -> bool {
        match self {
            When::Always => true,
            When::Light => !dark,
            When::Dark => dark,
        }
    }
}

/// Virtueller Platz eines Monitors, abweichend von der Anordnung in Windows
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Place {
    pub key: String,
    pub x: i32,
    pub y: i32,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    /// Automatisch angelegt und noch leer: verschwindet beim Wechsel wieder
    pub auto: bool,
    pub when: When,
    pub background: [u8; 3],
    /// Rahmenausgleich beim Gesamtbild (Pixel zwischen zwei Monitoren)
    pub bezel: u32,
    /// Gesamtbild nach echter Bildschirmgröße statt nach Pixeln verteilen
    pub real_size: bool,
    /// Diashow: Wechsel alle … Minuten (0 = nur von Hand)
    pub interval: u32,
    pub shuffle: bool,
    /// Diashow täglich zur festen Stunde wechseln (0…23); None = nach Minuten
    pub daily: Option<u8>,
    /// Nur auf diesem virtuellen Desktop verwenden (1-basiert); None = auf jedem
    pub desktop: Option<u8>,
    pub setup: Vec<Monitor>,
    /// Eigene Anordnung fürs Gesamtbild; leer = wie in Windows
    pub places: Vec<Place>,
    pub layers: Vec<Layer>,
    /// Monitor in virtuelle Teilbereiche aufteilen (Monitor-Schlüssel → [Spalten, Zeilen]); je eigenes Bild
    #[serde(default)]
    pub splits: std::collections::HashMap<String, [u8; 2]>,
    /// Freie Teilbereiche (Bruchteile 0..1), z. B. aus FancyZones übernommen; hat Vorrang vor `splits`
    #[serde(default)]
    pub split_areas: std::collections::HashMap<String, Vec<[f32; 4]>>,
}

impl Default for Profile {
    fn default() -> Self {
        Profile { name: String::new(), auto: false, when: When::Always, background: [0, 0, 0], bezel: 0, real_size: false, interval: 30, shuffle: false, daily: None, desktop: None, setup: vec![], places: vec![], layers: vec![], splits: std::collections::HashMap::new(), split_areas: std::collections::HashMap::new() }
    }
}

/// Welche Monitore abzudunkeln sind: (x, y, w, h, Alpha 0…255). `active` = Rechteck des aktiven
/// Monitors; bei `inactive` werden alle außer diesem abgedunkelt, sonst alle.
pub fn dim_rects(mons: &[Monitor], active: Option<[i32; 4]>, inactive: bool, level: u8) -> Vec<(i32, i32, i32, i32, u8)> {
    let a = ((level.min(90) as f32 / 100.0) * 255.0).round() as u8;
    if a == 0 {
        return vec![];
    }
    mons.iter()
        .filter_map(|m| {
            let dim = if inactive {
                // Ohne bekannten aktiven Monitor nichts abdunkeln (sonst evtl. den Arbeitsmonitor)
                active.is_some_and(|r| !(m.x == r[0] && m.y == r[1]))
            } else {
                true
            };
            dim.then_some((m.x, m.y, m.w, m.h, a))
        })
        .collect()
}

/// Teilbereiche (Bruchteile 0..1) eines Monitors bei `cols`×`rows` Aufteilung, zeilenweise.
pub fn split_regions(cols: u8, rows: u8) -> Vec<[f32; 4]> {
    let (c, r) = (cols.max(1), rows.max(1));
    let (cw, rh) = (1.0 / c as f32, 1.0 / r as f32);
    (0..r).flat_map(|y| (0..c).map(move |x| [x as f32 * cw, y as f32 * rh, cw, rh])).collect()
}

impl Profile {
    /// Bild ablegen: ersetzt, was bisher denselben Platz einnahm. Liefert den Index der Ebene.
    pub fn place(&mut self, l: Layer) -> usize {
        self.layers.retain(|o| {
            if l.is_span() {
                return !o.is_span();
            }
            o.is_span() || o.monitor != l.monitor || (!l.is_full() && !same_area(o.area, l.area))
        });
        self.auto = false;
        // Hinter die letzte Ebene derselben Art einsortieren
        let i = self.layers.iter().take_while(|o| o.rank() <= l.rank()).count();
        self.layers.insert(i, l);
        i
    }

    /// Anordnung von Windows. Mit `real_size` bekommt jeder Monitor die Breite und Höhe, die er bei der
    /// Pixeldichte des Hauptmonitors hätte – ein halb so fein auflösender ist dann doppelt so groß.
    pub fn windows_layout(&self, mons: &[Monitor]) -> Vec<Monitor> {
        let density = |m: &Monitor| (m.inch > 0.0).then(|| (m.w as f64).hypot(m.h as f64) / m.inch as f64);
        let main = mons.iter().find(|m| m.primary).and_then(density).or_else(|| mons.iter().find_map(density));
        let Some(main) = main.filter(|_| self.real_size) else { return mons.to_vec() };
        let sizes: Vec<_> = mons
            .iter()
            .map(|m| {
                let f = density(m).map_or(1.0, |d| (main / d).clamp(0.1, 10.0));
                ((m.w as f64 * f).round() as i32, (m.h as f64 * f).round() as i32)
            })
            .collect();
        crate::geometry::relayout(mons, &sizes)
    }

    /// Änderung vornehmen, die Monitorgrößen betrifft; eine eigene Anordnung rückt passend nach
    pub fn resize(&mut self, change: impl FnOnce(&mut Profile)) {
        let before = self.arranged(&self.setup);
        change(self);
        if !self.places.is_empty() {
            let sizes: Vec<_> = self.windows_layout(&self.setup).iter().map(|m| (m.w, m.h)).collect();
            self.arrange(&crate::geometry::relayout(&before, &sizes));
        }
    }

    /// Monitore an ihren virtuellen Plätzen (und mit virtueller Größe, siehe `windows_layout`).
    /// Fehlt einer in der eigenen Anordnung, gilt die von Windows.
    pub fn arranged(&self, mons: &[Monitor]) -> Vec<Monitor> {
        let mons = self.windows_layout(mons);
        let moved: Option<Vec<Monitor>> = mons.iter().map(|m| self.places.iter().find(|p| p.key == m.key).map(|p| Monitor { x: p.x, y: p.y, ..m.clone() })).collect();
        moved.unwrap_or(mons)
    }

    /// Anordnung übernehmen; entspricht sie der von Windows, wird nichts gespeichert
    pub fn arrange(&mut self, v: &[Monitor]) {
        let plain = self.windows_layout(&self.setup);
        let d: Vec<_> = v.iter().filter_map(|m| plain.iter().find(|s| s.key == m.key).map(|s| (m.x - s.x, m.y - s.y))).collect();
        let same = d.windows(2).all(|w| w[0] == w[1]);
        self.places = if same { vec![] } else { v.iter().map(|m| Place { key: m.key.clone(), x: m.x, y: m.y }).collect() };
    }

    /// Profil auf andere Monitore übertragen (Schlüssel der Ebenen umschreiben)
    /// Einen Monitor aus dem Profil nehmen (ausgeblendeter/Phantom-Monitor)
    pub fn drop_monitor(&mut self, key: &str) {
        self.setup.retain(|m| m.key != key);
        self.places.retain(|p| p.key != key);
        // Einzelbilder dieses Monitors entfernen, Gesamtbilder behalten (Monitor nur aus der Mitgliederliste nehmen)
        self.layers.retain(|l| l.is_span() || l.monitor != key);
        for l in &mut self.layers {
            l.members.retain(|m| m != key);
        }
    }

    pub fn adopt(&mut self, now: &[Monitor]) {
        let map = map_monitors(&self.setup, now);
        for l in &mut self.layers {
            if let Some(n) = map.get(&l.monitor) {
                l.monitor = n.clone();
            }
            for m in &mut l.members {
                if let Some(n) = map.get(m) {
                    *m = n.clone();
                }
            }
        }
        for p in &mut self.places {
            if let Some(n) = map.get(&p.key) {
                p.key = n.clone();
            }
        }
        self.setup = now.to_vec();
    }
}

pub fn same_area(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
}

/// Zuordnung gemerkter Monitore zu den angeschlossenen: gleicher Schlüssel, sonst Modell, Größe, Lage.
pub fn map_monitors(old: &[Monitor], now: &[Monitor]) -> HashMap<String, String> {
    let mut pairs = vec![];
    for (i, a) in old.iter().enumerate() {
        for (j, b) in now.iter().enumerate() {
            let mut s = 1;
            s += if a.key == b.key { 1000 } else { 0 };
            s += if a.model == b.model { 100 } else { 0 };
            s += if (a.w, a.h) == (b.w, b.h) { 40 } else { 0 };
            s += if (a.x, a.y) == (b.x, b.y) { 20 } else { 0 };
            s += if a.primary == b.primary { 5 } else { 0 };
            pairs.push((-s, i, j));
        }
    }
    pairs.sort();
    let (mut ui, mut uj, mut out) = (vec![], vec![], HashMap::new());
    for (_, i, j) in pairs {
        if !ui.contains(&i) && !uj.contains(&j) {
            ui.push(i);
            uj.push(j);
            out.insert(old[i].key.clone(), now[j].key.clone());
        }
    }
    out
}

/// Wie gut passt ein gemerktes Setup zu den angeschlossenen Monitoren?
/// 3 = dieselben Monitore in derselben Anordnung, 2 = dieselben Monitore, 1 = baugleiche Monitore, 0 = anderes Setup
pub fn setup_score(saved: &[Monitor], now: &[Monitor]) -> u8 {
    fn eq<T: Ord>(a: &[Monitor], b: &[Monitor], f: impl Fn(&Monitor) -> T) -> bool {
        let (mut x, mut y): (Vec<T>, Vec<T>) = (a.iter().map(&f).collect(), b.iter().map(&f).collect());
        x.sort();
        y.sort();
        x == y
    }
    if saved.is_empty() || saved.len() != now.len() {
        0
    } else if eq(saved, now, |m| (m.key.clone(), m.geometry())) {
        3
    } else if eq(saved, now, |m| m.key.clone()) {
        2
    } else if eq(saved, now, |m| (m.model.clone(), m.w, m.h)) {
        1
    } else {
        0
    }
}

/// Passendes Profil zum Setup und Farbschema: bestes Setup zuerst, dann eine ausdrückliche
/// Hell/Dunkel-Bindung, dann das zuletzt benutzte. None = kein Profil kennt dieses Setup.
pub fn select_profile<'a>(all: &'a [Profile], now: &[Monitor], dark: bool, desk: Option<u8>, last_used: &HashMap<String, u64>) -> Option<&'a Profile> {
    all.iter()
        .filter_map(|p| {
            let s = setup_score(&p.setup, now);
            // Ein auf einen anderen (bekannten) Desktop gebundenes Profil kommt nicht infrage
            let desk_ok = p.desktop.is_none() || desk.is_none() || p.desktop == desk;
            (s > 0 && desk_ok).then(|| {
                // Rang: genau dieser Desktop (2) vor „auf jedem“ (1) vor „gebunden, Desktop unbekannt“ (0)
                let desk_rank = if p.desktop.is_some() && p.desktop == desk {
                    2u8
                } else if p.desktop.is_none() {
                    1
                } else {
                    0
                };
                ((desk_rank, p.when.fits(dark), s, p.when != When::Always, last_used.get(&p.name).copied().unwrap_or(0)), p)
            })
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|x| x.1)
}

/// Welches Bild eines Ordners ist gerade dran? Allein aus Uhrzeit und Weiterschalt-Zähler berechnet,
/// damit die Diashow einen Neustart übersteht. `salt` lässt mehrere Monitore verschiedene Bilder zeigen.
/// Wie oft wurde schon gewechselt? Entweder täglich zur Stunde `daily` oder alle `interval_min` Minuten.
pub fn slide_step(now_secs: u64, interval_min: u32, daily: Option<u8>, skipped: u64) -> u64 {
    let base = match daily {
        Some(h) => now_secs.saturating_sub(h as u64 * 3600) / 86_400,
        None if interval_min == 0 => 0,
        None => now_secs / (interval_min as u64 * 60),
    };
    base + skipped
}

/// Aus dem Schritt den Bildindex wählen (geordnet oder gemischt).
pub fn slide_pick(step: u64, n: usize, shuffle: bool, salt: u64) -> usize {
    if n == 0 {
        return 0;
    }
    let n64 = n as u64;
    if !shuffle {
        return ((step + salt) % n64) as usize;
    }
    let mut perm: Vec<usize> = (0..n).collect();
    let mut x = (step / n64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x5851_f42d_4c95_7f2d;
    for i in (1..n).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        perm.swap(i, (x % (i as u64 + 1)) as usize);
    }
    perm[((step + salt) % n64) as usize]
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn slide_index(now_secs: u64, interval_min: u32, skipped: u64, n: usize, shuffle: bool, salt: u64) -> usize {
    slide_pick(slide_step(now_secs, interval_min, None, skipped), n, shuffle, salt)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn mon(model: &str, serial: &str, x: i32, w: i32, h: i32) -> Monitor {
        let mut v = [Monitor { name: model.into(), model: model.into(), serial: serial.into(), instance: format!("5&1&0&UID{x}"), x, w, h, work: [x, 0, w, h - 40], primary: x == 0, id: format!("{model}{x}"), ..Default::default() }];
        assign_keys(&mut v);
        v[0].clone()
    }
    fn prof(name: &str, setup: &[Monitor], when: When) -> Profile {
        Profile { name: name.into(), setup: setup.to_vec(), when, ..Default::default() }
    }

    #[test]
    fn dim_rects_pick_the_right_monitors() {
        let a = mon("DELA", "1", 0, 1920, 1080);
        let mut b = mon("DELB", "2", 1920, 2560, 1440);
        b.y = -200;
        let mons = vec![a.clone(), b.clone()];
        // Alle abdunkeln (level 40 → alpha 102)
        let all = dim_rects(&mons, None, false, 40);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0], (0, 0, 1920, 1080, 102));
        assert_eq!(all[1].4, 102);
        // Nur inaktive: aktiver Monitor ist A → nur B abdunkeln
        let only_b = dim_rects(&mons, Some([0, 0, 1920, 1080]), true, 40);
        assert_eq!(only_b.len(), 1);
        assert_eq!(only_b[0].0, 1920);
        // Inaktiv-Modus ohne bekannten aktiven Monitor: nichts
        assert!(dim_rects(&mons, None, true, 40).is_empty());
        // Stärke 0 → nichts
        assert!(dim_rects(&mons, None, false, 0).is_empty());
    }

    #[test]
    fn split_regions_tile_the_monitor() {
        let two = split_regions(2, 1);
        assert_eq!(two, vec![[0.0, 0.0, 0.5, 1.0], [0.5, 0.0, 0.5, 1.0]]);
        let grid = split_regions(2, 2);
        assert_eq!(grid.len(), 4);
        // Alle Teilflächen zusammen ergeben wieder die volle Fläche
        let sum: f32 = grid.iter().map(|c| c[2] * c[3]).sum();
        assert!((sum - 1.0).abs() < 1e-6);
        assert_eq!(grid[3], [0.5, 0.5, 0.5, 0.5]);
        // 0/0 wird auf mindestens 1×1 angehoben
        assert_eq!(split_regions(0, 0), vec![[0.0, 0.0, 1.0, 1.0]]);
    }

    #[test]
    fn keys_distinguish_identical_monitors() {
        let mut v = vec![mon("AOC1", "", 0, 1920, 1080), mon("AOC1", "", 1920, 1920, 1080), mon("DEL1", "7", 9, 1, 1), mon("DEL1", "7", 10, 1, 1), mon("X", "1", 11, 1, 1)];
        assign_keys(&mut v);
        let mut k: Vec<_> = v.iter().map(|m| m.key.clone()).collect();
        k.sort();
        k.dedup();
        assert_eq!(k.len(), 5);
        assert_eq!(v[4].key, "X:1");
    }

    #[test]
    fn detects_setup() {
        let (a, b) = (mon("DEL1", "7", 0, 2560, 1440), mon("AOC", "", 2560, 1920, 1080));
        let office = [a.clone(), b.clone()];
        assert_eq!(setup_score(&office, &[b.clone(), a.clone()]), 3, "Reihenfolge egal");
        let mut moved = office.clone();
        moved[1].x = -1920;
        assert_eq!(setup_score(&office, &moved), 2);
        let other_port = [a.clone(), Monitor { key: "AOC@anders".into(), ..b.clone() }];
        assert_eq!(setup_score(&office, &other_port), 1);
        assert_eq!(setup_score(&office, &[a.clone()]), 0);
        assert_eq!(setup_score(&[], &[]), 0);

        let all = [prof("Büro", &office, When::Always), prof("Solo", &[a.clone()], When::Always)];
        let lu = HashMap::new();
        assert_eq!(select_profile(&all, &[a], false, None, &lu).unwrap().name, "Solo");
        assert_eq!(select_profile(&all, &moved, false, None, &lu).unwrap().name, "Büro");
        assert!(select_profile(&all, &[b], false, None, &lu).is_none());
    }

    #[test]
    fn theme_and_last_used() {
        let s = [mon("A", "1", 0, 10, 10)];
        let all = [prof("egal", &s, When::Always), prof("Nacht", &s, When::Dark), prof("egal2", &s, When::Always)];
        let lu = HashMap::from([("egal2".to_string(), 5u64)]);
        assert_eq!(select_profile(&all, &s, true, None, &lu).unwrap().name, "Nacht");
        assert_eq!(select_profile(&all, &s, false, None, &lu).unwrap().name, "egal2");
        // gibt es nur ein Nacht-Profil, ist es auch tagsüber besser als keins
        assert_eq!(select_profile(&all[1..2], &s, false, None, &lu).unwrap().name, "Nacht");
    }

    #[test]
    fn virtual_desktop_binding() {
        let s = [mon("A", "1", 0, 10, 10)];
        let d2 = Profile { desktop: Some(2), ..prof("Zwei", &s, When::Always) };
        let all = [prof("Immer", &s, When::Always), d2];
        let lu = HashMap::new();
        // Auf Desktop 2 gewinnt das daran gebundene Profil
        assert_eq!(select_profile(&all, &s, false, Some(2), &lu).unwrap().name, "Zwei");
        // Auf Desktop 1 kommt das an Desktop 2 gebundene nicht infrage
        assert_eq!(select_profile(&all, &s, false, Some(1), &lu).unwrap().name, "Immer");
        // Ohne Desktop-Information bleibt das ungebundene Profil
        assert_eq!(select_profile(&all, &s, false, None, &lu).unwrap().name, "Immer");
    }

    #[test]
    fn placing_replaces_same_spot_only() {
        let on = |m: &str, area| Layer { monitor: m.into(), area, ..Default::default() };
        let half = [0.0, 0.0, 0.5, 1.0];
        let mut p = Profile::default();
        p.place(on("A", half));
        p.place(on("A", [0.5, 0.0, 0.5, 1.0]));
        assert_eq!(p.layers.len(), 2);
        p.place(on("A", half));
        assert_eq!(p.layers.len(), 2);
        let i = p.place(on("", FULL));
        assert!(i == 0 && p.layers[0].is_span(), "Gesamtbild liegt unten");
        p.place(on("B", FULL));
        let i = p.place(on("A", FULL));
        assert_eq!(p.layers.len(), 3, "ganzer Monitor ersetzt seine Zonen");
        assert_eq!(p.layers[i].monitor, "A");
        p.place(on("", FULL));
        assert_eq!(p.layers.len(), 3);
    }

    #[test]
    fn adopt_moves_layers() {
        let mut p = prof("x", &[mon("A", "1", 0, 1920, 1080), mon("B", "2", 1920, 2560, 1440)], When::Always);
        p.place(Layer { monitor: "B:2".into(), ..Default::default() });
        p.adopt(&[mon("C", "3", 0, 2560, 1440), mon("A", "1", 2560, 1920, 1080)]);
        assert_eq!(p.layers[0].monitor, "C:3");
    }

    #[test]
    fn own_arrangement() {
        let ms = [mon("A", "1", 0, 1920, 1080), mon("B", "2", 1920, 2560, 1440)];
        let mut p = prof("x", &ms, When::Always);
        assert_eq!(p.arranged(&ms), ms);
        let mut v = ms.to_vec();
        (v[0].x, v[0].y) = (2560, 100);
        v[1].x = 0;
        p.arrange(&v);
        assert_eq!(p.arranged(&ms), v);
        let t = toml::to_string_pretty(&p).unwrap();
        assert_eq!(toml::from_str::<Profile>(&t).unwrap(), p);
        // Andere Lage in Windows ändert die eigene Anordnung nicht, ein neuer Monitor hebt sie auf
        assert_eq!(p.arranged(&[Monitor { x: -1920, ..ms[0].clone() }, ms[1].clone()]), v);
        let c = [ms[0].clone(), mon("C", "3", 1920, 10, 10)];
        assert_eq!(p.arranged(&c), c);
        // Baugleicher Ersatz übernimmt den Platz
        p.adopt(&[ms[0].clone(), mon("B", "9", 1920, 2560, 1440)]);
        assert_eq!(p.arranged(&p.setup.clone())[1].x, 0);
        // Nur gemeinsam verschoben = wie Windows
        p.setup = ms.to_vec();
        p.arrange(&ms.clone().map(|m| Monitor { x: m.x + 7, ..m }));
        assert!(p.places.is_empty());
    }

    #[test]
    fn real_sizes() {
        // 27" mit 4K neben 27" mit Full HD: gleich groß auf dem Tisch
        let ms = [Monitor { inch: 27.0, ..mon("A", "1", 0, 3840, 2160) }, Monitor { inch: 27.0, ..mon("B", "2", 3840, 1920, 1080) }];
        let mut p = prof("x", &ms, When::Always);
        assert_eq!(p.arranged(&ms), ms);
        p.resize(|p| p.real_size = true);
        let v = p.arranged(&ms);
        assert_eq!((v[1].x, v[1].y, v[1].w, v[1].h), (3840, 0, 3840, 2160));
        assert!(p.places.is_empty());
        // Eigene Anordnung (B links) bleibt beim Ausschalten lückenlos
        let mut w = v.clone();
        crate::geometry::swap(&mut w, 0, 1);
        p.arrange(&w);
        p.resize(|p| p.real_size = false);
        let v = p.arranged(&ms);
        assert_eq!(v[1].x + 1920, v[0].x);
        // Unbekannte Größe zählt wie der Hauptmonitor
        p.real_size = true;
        p.places.clear();
        let v = p.arranged(&[ms[0].clone(), Monitor { inch: 0.0, ..ms[1].clone() }]);
        assert_eq!(v[1].w, 1920);
    }

    #[test]
    fn slideshow() {
        // jede Runde zeigt alle Bilder genau einmal, auch gemischt
        for sh in [false, true] {
            let mut seen: Vec<_> = (0..5).map(|k| slide_index(k * 600 + 3000, 10, 0, 5, sh, 0)).collect();
            seen.sort();
            assert_eq!(seen, [0, 1, 2, 3, 4]);
            assert_ne!(slide_index(0, 10, 0, 5, sh, 0), slide_index(0, 10, 0, 5, sh, 1));
        }
        assert_eq!(slide_index(99999, 0, 2, 5, false, 0), 2);
        assert_eq!(slide_index(1, 1, 1, 0, true, 0), 0);
        // Täglich um 6 Uhr: innerhalb eines Tages gleicher Schritt, nach 24 h ein weiterer
        let day = 86_400;
        assert_eq!(slide_step(6 * 3600 + 10, 0, Some(6), 0), 0);
        assert_eq!(slide_step(6 * 3600 + day - 10, 0, Some(6), 0), 0);
        assert_eq!(slide_step(6 * 3600 + day + 10, 0, Some(6), 0), 1);
        // Eigener Minutentakt bleibt unberührt
        assert_eq!(slide_step(600, 10, None, 0), 1);
    }

    #[test]
    fn profile_survives_toml() {
        let mut p = prof("Büro \"1\"", &[mon("A", "1", 0, 10, 10)], When::Dark);
        p.place(Layer { path: r"C:\Bilder\ü.jpg".into(), zoom: 1.25, align: [-1.0, 0.5], ..Default::default() });
        let t = toml::to_string_pretty(&p).unwrap();
        assert_eq!(toml::from_str::<Profile>(&t).unwrap(), p);
    }


}
