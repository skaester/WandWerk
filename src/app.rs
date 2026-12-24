//! Oberfläche: Bilder links, virtuelle Monitore in der Mitte, Eigenschaften rechts.

use crate::geometry::{self, R};
use crate::icons::{self, Icon};
use crate::ipc::Cmd;
use crate::model::*;
use crate::store::{LibItem, Settings, Slot, Store, ThemeChoice, UpdateMode, file_stem, read_profile};
use crate::style::*;
use crate::worker::{self, Event, Found, Job, Out, ThumbKey, Work};
use crate::{desktop, powertoys, render, tray, update};
use egui::{Align, Color32, CornerRadius, CursorIcon, FontId, Id, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// Ausgewählt: ein Bild (Ebene) oder ein leerer Monitor
#[derive(Clone, PartialEq)]
enum Sel {
    None,
    Layer(usize),
    Monitor(String),
}

/// Was gerade innerhalb des Fensters gezogen wird
#[derive(Clone)]
enum Drag {
    Library(usize),
    Layer(usize),
    /// Bild direkt über seinen Pfad (z. B. aus dem Favoriten-Ordner)
    Path(PathBuf),
}

/// Ziel beim Ablegen
#[derive(Clone, PartialEq, Debug)]
enum Drop {
    Span,
    Area(String, [f32; 4]),
}

/// Ein Monitor wird im Modus „Anordnen“ gezogen: Ausgangslage und eingefrorene Ansicht
struct Moving {
    key: String,
    start: Vec<Monitor>,
}

enum Thumb {
    Loading,
    Ready { tex: egui::TextureHandle, size: (u32, u32), mtime: u64 },
    Failed(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    General,
    PowerToys,
    Updates,
    CommandLine,
    Diagnosis,
}

enum Ask {
    New(String),
    Rename(String),
    SaveAs(String),
    Delete,
}

pub struct App {
    store: Store,
    settings: Settings,
    saved_settings: Settings,
    profiles: Vec<Profile>,
    profile: Profile,
    /// Zustand auf der Festplatte
    saved: Profile,
    /// Profil, für das zuletzt ein Anwenden ausgelöst wurde (für den „Anwenden“-Schalter)
    applied: Option<Profile>,
    /// Bild-relevante Einstellungen beim letzten Anwenden (Zonen-Linien), damit auch deren
    /// Änderung den „Aktualisieren“-Knopf bei abgeschalteter Automatik wieder aktiviert
    applied_zones: Option<(bool, [u8; 3], u32)>,
    monitors: Vec<Monitor>,
    /// Alle von Windows gemeldeten Monitore, auch ignorierte (zum Wiederherstellen)
    all_mons: Vec<Monitor>,
    /// Von den Monitoren gemeldete Größen (vor eigenen Eingaben)
    detected: HashMap<String, f32>,
    dark: bool,
    /// Aktueller virtueller Desktop (1-basiert); None = unbekannt
    desk: Option<u8>,
    zones: HashMap<String, Vec<powertoys::Zone>>,
    pt: powertoys::Status,
    found: Vec<Result<Found, String>>,
    sel: Sel,
    tab_profile: bool,
    undo: Vec<Profile>,
    redo: Vec<Profile>,
    /// Suchtext der Bilderleiste
    lib_search: String,
    /// Fenster „Tastenkürzel“ offen
    help: bool,
    /// Monitore, die der Nutzer trotz Phantom-Verdacht behalten will (nur diese Sitzung)
    phantom_off: Vec<String>,
    last_edit: Option<Instant>,
    /// Offene Änderung: nach kurzer Ruhe speichern und anwenden
    pending: Option<Instant>,
    /// Zuletzt an die Vorschau gemeldeter Stand
    previewed: Option<(Vec<Layer>, u32, bool)>,
    thumbs: HashMap<ThumbKey, Thumb>,
    thumb_tx: Sender<ThumbKey>,
    work: Sender<Work>,
    rx: Receiver<Event>,
    out: Out,
    /// Griff auf die systemweiten Tastenkürzel (hält den Hintergrund-Thread am Leben)
    hotkeys: desktop::Hotkeys,
    /// Welche Aktion wartet gerade auf einen Tastendruck (1..=4), sonst None
    capture_hotkey: Option<u8>,
    /// Griff auf die Abdunkel-Overlays (hält den Overlay-Thread am Leben)
    dimmer: desktop::Dimmer,
    /// Zuletzt an den Dimmer gesendete Rechtecke, um unnötige Updates zu sparen
    dim_last: Vec<desktop::DimRect>,
    tray: Option<tray::Tray>,
    hidden: bool,
    quitting: bool,
    startup: Vec<Cmd>,
    status: (String, Option<bool>),
    toast: Option<(String, Instant)>,
    page: Option<Page>,
    ask: Option<Ask>,
    autostart: bool,
    /// Richtlinien der IT, die das Wallpaper betreffen
    policy: Vec<(String, String)>,
    diagnosis: String,
    /// Programm, das unser Wallpaper überschreibt
    manager: Option<&'static str>,
    /// Windows blendet alle Hintergrundbilder aus
    background_hidden: bool,
    /// Windows nimmt kein Bild an (vermutlich Vorgabe der IT)
    locked: bool,
    /// Beim Start im Infobereich das Fenster für die ersten Frames sicher ausgeblendet halten
    hide_frames: u8,
    /// Eigene Kontosperre wurde zuletzt erfolgreich übergangen (Bild gesetzt, Sperre kehrt aber zurück)
    lock_beaten: bool,
    /// Das ruhige Hinweis-Banner zur wiederkehrenden Sperre ausblenden
    hide_lock_note: bool,
    /// WandWerk läuft unter einem anderen Konto als der Desktop
    account: Option<(String, String)>,
    /// Taskleisten-Einstellung von Windows und wann sie zuletzt gelesen wurde
    taskbar: (desktop::Taskbar, Instant),
    taskbar_set: Option<Instant>,
    update: Option<(update::Manifest, Option<PathBuf>)>,
    update_busy: bool,
    update_msg: String,
    update_manual: bool,
    started: Instant,
    canvas: Vec<(String, Rect)>,
    canvas_rect: Rect,
    span_rect: Rect,
    /// Modus „Monitore anordnen“
    arranging: bool,
    /// Beim Gesamtbild: welcher Monitor im Rahmen-Abschnitt gerade bearbeitet wird (None = alle)
    frame_mon: Option<String>,
    /// Bilder aus dem Favoriten-Ordner (zwischengespeichert) und wofür zuletzt eingelesen
    fav_imgs: Vec<PathBuf>,
    fav_scanned: String,
    /// Monitor, der gerade in Echtgröße angezeigt wird
    big_preview: Option<String>,
    /// Erststart-Hilfe anzeigen
    intro: bool,
    /// Zielordner des letzten PNG-Exports (zum Anzeigen im Explorer)
    export_dir: Option<PathBuf>,
    /// Zuletzt geprüfte Minute für den Tagesplan (Stunde, Minute)
    sched_min: Option<(u8, u8)>,
    /// Stand der Einstellungen beim Öffnen des Fensters – für „Verwerfen“
    settings_backup: Option<Settings>,
    moving: Option<Moving>,
    /// Maßstab und Bildschirmposition des Punkts (0, 0) der Anordnung
    view: (f32, Pos2),
    identify: Option<Instant>,
    _lock: std::fs::File,
}

/// So lange bleiben die Nummern auf den Monitoren stehen
const IDENTIFY: Duration = Duration::from_secs(4);

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()
}

impl App {
    pub fn new(cc: &eframe::CreationContext, store: Store, startup: Vec<Cmd>, hidden: bool, lock: std::fs::File) -> App {
        let ctx = cc.egui_ctx.clone();
        let settings = store.settings();
        load_system_fonts(&ctx);
        setup_style(&ctx);
        apply_theme(&ctx, settings.theme);
        let (tx, rx) = channel();
        let out = Out { tx, ctx };
        let (profiles, bad) = store.profiles();
        let profile = profiles.iter().find(|p| p.name == settings.profile).or(profiles.first()).cloned().unwrap_or_default();
        desktop::register_uri();
        worker::watch(out.clone(), store.clone());
        // Systemweite Tastenkürzel: ausgelöste Kürzel kommen als Befehl zurück, auch wenn das Fenster zu ist
        let hotkeys = {
            let htx = out.tx.clone();
            let hctx = out.ctx.clone();
            desktop::start_hotkeys(move |id| {
                let cmd = match id {
                    1 => Cmd::NextImage,
                    2 => Cmd::PrevImage,
                    3 => Cmd::NextProfile,
                    _ => Cmd::Apply,
                };
                let _ = htx.send(Event::Cmd(cmd));
                hctx.request_repaint();
            })
        };
        let mut a = App {
            work: worker::engine(out.clone(), store.clone()),
            thumb_tx: worker::thumbs(out.clone()),
            saved_settings: settings.clone(),
            saved: profile.clone(),
            // Beim Start gilt das zuletzt gesetzte Hintergrundbild als aktuell → „Aktualisieren“ grau,
            // bis etwas geändert wird oder sich das Monitor-Setup ändert
            applied: Some(profile.clone()),
            applied_zones: Some((settings.zone_lines, settings.zone_color, settings.zone_width)),
            profiles,
            profile,
            monitors: vec![],
            all_mons: vec![],
            detected: HashMap::new(),
            dark: false,
            desk: None,
            zones: HashMap::new(),
            pt: powertoys::status(),
            found: vec![],
            sel: Sel::None,
            tab_profile: false,
            undo: vec![],
            redo: vec![],
            lib_search: String::new(),
            help: false,
            phantom_off: vec![],
            last_edit: None,
            pending: None,
            previewed: None,
            thumbs: HashMap::new(),
            rx,
            tray: None,
            hidden,
            hide_frames: if hidden { 3 } else { 0 },
            quitting: false,
            startup,
            status: (t!("Monitore werden erkannt …", "Detecting monitors …").into(), None),
            toast: None,
            page: None,
            ask: None,
            autostart: desktop::autostart(),
            taskbar: (desktop::taskbar(), Instant::now()),
            taskbar_set: None,
            policy: desktop::wallpaper_policy(),
            diagnosis: String::new(),
            manager: None,
            background_hidden: false,
            locked: false,
            lock_beaten: false,
            hide_lock_note: false,
            account: desktop::other_account(),
            update: None,
            update_busy: false,
            update_msg: String::new(),
            update_manual: false,
            started: Instant::now(),
            canvas: vec![],
            canvas_rect: Rect::NOTHING,
            span_rect: Rect::NOTHING,
            arranging: false,
            frame_mon: None,
            fav_imgs: vec![],
            fav_scanned: String::new(),
            big_preview: None,
            intro: !settings.seen_intro,
            export_dir: None,
            sched_min: None,
            settings_backup: None,
            moving: None,
            view: (1.0, Pos2::ZERO),
            identify: None,
            out,
            store,
            settings,
            hotkeys,
            capture_hotkey: None,
            dimmer: desktop::start_dimmer(),
            dim_last: vec![],
            _lock: lock,
        };
        a.sync_hotkeys();
        if !bad.is_empty() {
            a.status = (bad.join(" · "), Some(false));
        }
        a.set_tray();
        a
    }

    // ---------- Zustand ----------

    fn score(&self) -> u8 {
        setup_score(&self.profile.setup, &self.monitors)
    }

    fn say(&mut self, m: impl Into<String>) {
        self.toast = Some((m.into(), Instant::now()));
    }

    fn set_tray(&mut self) {
        if !self.settings.tray {
            self.tray = None;
        } else if self.tray.is_none() {
            match tray::create(&self.out) {
                Ok(t) => self.tray = Some(t),
                Err(e) if cfg!(windows) => {
                    self.status = (tf!("Infobereich: {e}", "Notification area: {e}"), Some(false));
                    self.show_window();
                }
                Err(_) => {}
            }
        }
    }

    fn show_window(&mut self) {
        self.hidden = false;
        let c = &self.out.ctx;
        c.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        c.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        c.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn save(&mut self) {
        if self.profile != self.saved && !self.profile.name.trim().is_empty() {
            let mut p = self.profile.clone();
            p.name = p.name.trim().to_string();
            let renamed = !self.saved.name.is_empty() && self.saved.name != p.name;
            // Umbenennen darf kein anderes Profil überschreiben
            if self.profiles.iter().any(|o| o.name != self.saved.name && file_stem(&o.name).eq_ignore_ascii_case(&file_stem(&p.name))) {
                self.status = (tf!("Der Name „{}“ ist schon vergeben – Profil heißt weiter „{}“", "The name “{}” is taken – the profile keeps the name “{}”", p.name, self.saved.name), Some(false));
                p.name = self.saved.name.clone();
                self.profile.name = p.name.clone();
            }
            match self.store.save(&p) {
                Ok(()) => {
                    if renamed && !file_stem(&self.saved.name).eq_ignore_ascii_case(&file_stem(&p.name)) {
                        let _ = self.store.delete(&self.saved.name);
                    }
                    self.profiles.retain(|o| o.name != self.saved.name && o.name != p.name);
                    self.profiles.push(p.clone());
                    self.profiles.sort_by_key(|p| p.name.to_lowercase());
                    self.settings.profile = p.name.clone();
                    self.saved = p;
                    // Der Stand im Editor behält evtl. Leerzeichen am Namensende, solange getippt wird
                    self.saved.name = self.profile.name.trim().to_string();
                    if self.profile.name.trim() == self.saved.name && !self.out.ctx.egui_wants_keyboard_input() {
                        self.profile.name = self.saved.name.clone();
                    }
                    self.sync_shortcuts();
                }
                Err(e) => self.status = (e, Some(false)),
            }
        }
        self.save_settings();
    }

    fn save_settings(&mut self) {
        if self.settings != self.saved_settings {
            match self.store.save_settings(&self.settings) {
                Ok(()) => self.saved_settings = self.settings.clone(),
                Err(e) => self.status = (e, Some(false)),
            }
        }
    }

    fn sync_shortcuts(&self) {
        let mut v = vec![];
        if self.settings.shortcuts {
            for p in &self.profiles {
                v.push((tf!("Hintergrund {}", "Wallpaper {}", p.name), format!("--profil \"{}\"", p.name.replace('"', "'"))));
            }
            v.push((t!("Hintergrund – nächstes Bild", "Wallpaper – next picture").to_string(), "--naechstes-bild".to_string()));
        }
        let out = self.out.clone();
        // Eigener Thread: braucht COM und soll die Oberfläche nicht aufhalten
        std::thread::spawn(move || {
            desktop::init_thread();
            if let Err(e) = desktop::sync_shortcuts(&v) {
                out.send(Event::Failed(tf!("Startmenü-Einträge: {e}", "Start menu entries: {e}")));
            }
        });
    }

    /// Systemweite Tastenkürzel neu registrieren (id: 1=Bild vor, 2=Bild zurück, 3=Profil, 4=Anwenden)
    fn sync_hotkeys(&self) {
        let h = &self.settings.hotkeys;
        let mut v = vec![];
        for (id, k) in [(1, h.next_image), (2, h.prev_image), (3, h.next_profile), (4, h.apply)] {
            if let Some([mods, vk]) = k {
                v.push((id, mods, vk));
            }
        }
        self.hotkeys.set(v);
    }

    /// Abdunkel-Overlays an Einstellungen und Monitore anpassen (läuft auch bei zugeklapptem Fenster)
    fn sync_dimmer(&mut self, ctx: &egui::Context) {
        let rects = if self.settings.dim && !self.monitors.is_empty() {
            let active = if self.settings.dim_inactive { desktop::active_monitor_rect() } else { None };
            // Beim Abdunkeln der inaktiven Monitore regelmäßig prüfen, damit ein Fensterwechsel greift
            if self.settings.dim_inactive {
                ctx.request_repaint_after(Duration::from_millis(500));
            }
            dim_rects(&self.monitors, active, self.settings.dim_inactive, self.settings.dim_level)
        } else {
            vec![]
        };
        if rects != self.dim_last {
            self.dim_last = rects.clone();
            self.dimmer.set(rects);
        }
    }

    /// Profil öffnen; passt es zum angeschlossenen Setup, wird es auch angewendet
    fn open_profile(&mut self, name: &str) {
        let Some(p) = self.profiles.iter().find(|p| p.name.eq_ignore_ascii_case(name)).cloned() else {
            self.status = (tf!("Profil „{name}“ gibt es nicht", "There is no profile “{name}”"), Some(false));
            return;
        };
        if p.name == self.saved.name {
            self.pending = Some(Instant::now());
            return;
        }
        self.save();
        // Automatisch angelegte, leer gebliebene Profile nicht ansammeln
        if self.saved.auto && self.saved.layers.is_empty() && self.saved.name != p.name {
            let old = self.saved.name.clone();
            if self.store.delete(&old).is_ok() {
                self.profiles.retain(|o| o.name != old);
                self.settings.last_used.remove(&old);
            }
        }
        self.settings.profile = p.name.clone();
        self.settings.last_used.insert(p.name.clone(), now_secs());
        self.saved = p.clone();
        self.profile = p;
        self.undo.clear();
        self.redo.clear();
        self.last_edit = None;
        self.sel = Sel::None;
        self.moving = None;
        self.found.clear();
        self.previewed = None;
        self.follow_geometry();
        self.pending = Some(Instant::now());
    }

    /// Dieselben Monitore, aber anders angeordnet oder angeschlossen: Profil nachführen
    fn follow_geometry(&mut self) {
        if (1..=3).contains(&self.score()) && self.profile.setup != self.monitors {
            let now = self.monitors.clone();
            self.profile.adopt(&now);
            self.pending = Some(Instant::now());
        }
    }

    fn unique_name(&self, base: &str) -> String {
        let taken = |n: &str| self.profiles.iter().any(|p| file_stem(&p.name).eq_ignore_ascii_case(&file_stem(n)));
        if !taken(base) {
            return base.to_string();
        }
        (2..).map(|i| format!("{base} {i}")).find(|n| !taken(n)).unwrap()
    }

    fn setup_name(&self) -> String {
        let main = self.monitors.iter().find(|m| m.primary).or(self.monitors.first()).map(|m| m.name.clone()).unwrap_or_default();
        self.unique_name(&match self.monitors.len() {
            1 => main,
            n => tf!("{n} Monitore – {main}", "{n} monitors – {main}"),
        })
    }

    /// Den aktuellen Stand als Kopie unter neuem Namen speichern (Speichern unter).
    fn save_as(&mut self, name: &str) {
        self.save();
        let mut p = self.profile.clone();
        p.name = self.unique_name(name.trim());
        p.auto = false;
        match self.store.save(&p) {
            Ok(()) => {
                self.profiles.push(p.clone());
                self.profiles.sort_by_key(|p| p.name.to_lowercase());
                self.open_profile(&p.name);
                self.sync_shortcuts();
                self.say(tf!("Als „{}“ gespeichert", "Saved as “{}”", p.name));
            }
            Err(e) => self.status = (e, Some(false)),
        }
    }

    fn create_profile(&mut self, name: &str, auto: bool) {
        let p = Profile { name: self.unique_name(name.trim()), auto, setup: self.monitors.clone(), ..Default::default() };
        if let Err(e) = self.store.save(&p) {
            self.status = (e, Some(false));
            return;
        }
        self.profiles.push(p.clone());
        self.profiles.sort_by_key(|p| p.name.to_lowercase());
        self.open_profile(&p.name);
        self.sync_shortcuts();
    }

    /// Passendes Profil zum Setup und Windows-Design wählen
    fn auto_select(&mut self) {
        if self.monitors.is_empty() {
            return;
        }
        if self.settings.auto_profile || self.profiles.is_empty() {
            let best = select_profile(&self.profiles, &self.monitors, self.dark, self.desk, &self.settings.last_used).map(|p| p.name.clone());
            match best {
                Some(n) => {
                    let changed = n != self.saved.name;
                    self.open_profile(&n);
                    self.status = (tf!("Setup erkannt – Profil „{n}“", "Setup detected – profile “{n}”"), Some(true));
                    if changed {
                        self.say(tf!("Profil „{n}“", "Profile “{n}”"));
                    }
                }
                None if self.settings.auto_create || self.profiles.is_empty() => {
                    let n = self.setup_name();
                    self.create_profile(&n, true);
                    self.status = (tf!("Neues Setup erkannt – Profil „{}“ angelegt", "New setup detected – profile “{}” created", self.profile.name), Some(true));
                }
                None => self.status = (t!("Unbekanntes Monitor-Setup – kein Profil passt", "Unknown monitor setup – no profile matches").into(), None),
            }
        }
        self.follow_geometry();
        self.pending = Some(Instant::now());
    }

    fn send_job(&mut self, apply: bool, force: bool) {
        let fits = self.score() > 0;
        if apply && force && !fits {
            self.say(t!("Das Profil gehört zu einem anderen Monitor-Setup", "This profile belongs to a different monitor setup"));
        }
        if apply && fits {
            // Der „Anwenden“-Schalter wird grau: Für diesen Stand wurde ein Anwenden ausgelöst.
            self.applied = Some(self.profile.clone());
            self.applied_zones = Some((self.settings.zone_lines, self.settings.zone_color, self.settings.zone_width));
        }
        let _ = self.work.send(Work::Job(Job { profile: self.profile.clone(), monitors: self.monitors.clone(), skipped: self.settings.skipped, apply: apply && fits, force, protect: self.settings.protect && self.policy.is_empty(), override_lock: self.settings.override_lock, zones: self.zones.clone(), zone_lines: self.settings.zone_lines, zone_color: self.settings.zone_color, zone_width: self.settings.zone_width }));
    }

    fn command(&mut self, c: Cmd) {
        match c {
            Cmd::Show => self.show_window(),
            Cmd::Profile(n) => {
                if let Some(t) = &mut self.tray {
                    t.invalidate();
                }
                self.open_profile(&n);
                self.pending = None;
                self.save();
                self.send_job(true, false);
            }
            Cmd::NextProfile => {
                let v: Vec<String> = self.profiles.iter().filter(|p| setup_score(&p.setup, &self.monitors) > 0).map(|p| p.name.clone()).collect();
                if !v.is_empty() {
                    let i = v.iter().position(|n| *n == self.saved.name).map_or(0, |i| (i + 1) % v.len());
                    self.command(Cmd::Profile(v[i].clone()));
                }
            }
            Cmd::NextImage => {
                self.settings.skipped += 1;
                self.save_settings();
                self.send_job(true, false);
            }
            Cmd::PrevImage => {
                self.settings.skipped = self.settings.skipped.saturating_sub(1);
                self.save_settings();
                self.send_job(true, false);
            }
            Cmd::Apply => self.send_job(true, true),
            Cmd::Identify => {
                self.identify = Some(Instant::now());
                desktop::identify(self.monitors.iter().enumerate().map(|(i, m)| ((i + 1).to_string(), m.clone())).collect(), IDENTIFY);
            }
        }
    }

    fn events(&mut self) {
        let evs: Vec<Event> = self.rx.try_iter().collect();
        for e in evs {
            match e {
                Event::Environment { monitors, dark, desk } => {
                    self.all_mons = monitors.clone();
                    let monitors: Vec<Monitor> = monitors.into_iter().filter(|m| !self.settings.ignored.contains_key(&m.key)).collect();
                    let first = self.monitors.is_empty();
                    let setup_changed = setup_score(&self.monitors, &monitors) != 3;
                    let theme_changed = dark != self.dark;
                    let desk_changed = desk != self.desk;
                    self.monitors = monitors;
                    self.detected = self.monitors.iter().map(|m| (m.key.clone(), m.inch)).collect();
                    for m in &mut self.monitors {
                        m.inch = self.settings.inches.get(&m.key).copied().unwrap_or(m.inch);
                    }
                    self.dark = dark;
                    self.desk = desk;
                    // Ändert sich das Monitor-Setup und die Automatik ist aus, muss neu angewendet werden
                    if setup_changed && !first && !self.settings.auto_apply {
                        self.applied = None;
                    }
                    if first || setup_changed || theme_changed || desk_changed {
                        self.auto_select();
                    } else {
                        // nur der Arbeitsbereich (Taskleiste) hat sich geändert
                        self.follow_geometry();
                    }
                    for c in std::mem::take(&mut self.startup) {
                        self.command(c);
                    }
                }
                Event::Zones(z) => {
                    self.zones = z.into_iter().collect();
                    self.pt = powertoys::status();
                }
                Event::Cmd(c) if self.monitors.is_empty() && c != Cmd::Show => self.startup.push(c),
                Event::Cmd(c) => self.command(c),
                Event::Tick => {
                    self.check_schedule();
                    if self.pending.is_none() && !self.monitors.is_empty() {
                        self.send_job(self.settings.auto_apply, false);
                    }
                    self.maybe_check_update();
                }
                Event::Resolved(f) => {
                    if f.len() == self.profile.layers.len() {
                        // Geänderte Bilddateien neu laden
                        for x in f.iter().flatten() {
                            self.thumbs.retain(|k, t| k.0 != x.path || !matches!(t, Thumb::Ready { mtime, .. } if *mtime != x.mtime));
                        }
                        self.found = f;
                    }
                }
                Event::Applied { changed, ms } => {
                    // Sperre könnte aufgehoben worden sein
                    self.policy = desktop::wallpaper_policy();
                    if self.settings.override_lock && changed > 0 {
                        self.lock_beaten = true;
                    }
                    self.status = if changed == 0 {
                        (t!("Hintergrundbilder sind aktuell", "Wallpapers are up to date").into(), Some(true))
                    } else {
                        (tf!("{changed} Hintergrundbild(er) gesetzt ({ms} ms)", "{changed} wallpaper(s) set ({ms} ms)"), Some(true))
                    };
                }
                Event::Restored(n) => self.status = (tf!("Ein anderes Programm hatte das Wallpaper geändert – auf {n} Monitor(en) wiederhergestellt", "Another program had changed the wallpaper – restored on {n} monitor(s)"), Some(true)),
                Event::Exported(r) => match r {
                    Ok(n) => {
                        self.status = (tf!("{n} Bild(er) exportiert", "{n} picture(s) exported"), Some(true));
                        if let Some(d) = self.export_dir.take() {
                            desktop::reveal(&d.to_string_lossy());
                        }
                    }
                    Err(e) => self.status = (tf!("Export fehlgeschlagen: {e}", "Export failed: {e}"), Some(false)),
                },
                Event::Diagnosis(t) => self.diagnosis = t,
                Event::Manager(m) => self.manager = m,
                Event::Locked(l) => self.locked = l,
                Event::Hidden(h) => self.background_hidden = h,
                Event::Failed(e) => {
                    if self.settings.override_lock {
                        self.lock_beaten = false;
                    }
                    // Anwenden ist fehlgeschlagen: Schalter wieder aktiv, damit man es erneut versuchen kann
                    self.applied = None;
                    self.applied_zones = None;
                    self.status = (e, Some(false));
                }
                Event::Thumb { key, result } => {
                    let t = match result {
                        Ok(t) => Thumb::Ready { tex: self.out.ctx.load_texture(key.0.to_string_lossy(), t.img, egui::TextureOptions::LINEAR), size: t.size, mtime: t.mtime },
                        Err(e) => Thumb::Failed(e),
                    };
                    self.thumbs.insert(key, t);
                }
                Event::Update(r) => self.update_result(r),
                Event::UpdateReady(m, f) => {
                    self.update_busy = false;
                    self.update_msg = tf!("Version {} ist geladen und geprüft", "Version {} is downloaded and verified", m.version);
                    self.update = Some((m, Some(f)));
                    // Unsichtbar im Infobereich: gleich installieren; sonst entscheidet der Nutzer über den Zeitpunkt
                    if self.hidden && self.settings.update_mode == UpdateMode::Install {
                        self.install_update();
                    }
                }
            }
        }
    }

    // ---------- Updates ----------

    fn maybe_check_update(&mut self) {
        let due = now_secs().saturating_sub(self.settings.update_checked) > 12 * 3600 && self.started.elapsed() > Duration::from_secs(20);
        if due && self.settings.update_mode != UpdateMode::Off && update::manifest_url(&self.settings.update_source).is_some() {
            self.check_update(false);
        } else if self.hidden && self.settings.update_mode == UpdateMode::Install && self.update.as_ref().is_some_and(|u| u.1.is_some()) {
            self.install_update();
        }
    }

    fn check_update(&mut self, manual: bool) {
        if self.update_busy {
            return;
        }
        self.settings.update_checked = now_secs();
        self.save_settings();
        self.update_busy = true;
        self.update_manual = manual;
        self.update_msg = t!("Suche nach einer neuen Version …", "Looking for a new version …").into();
        let (out, src) = (self.out.clone(), self.settings.update_source.clone());
        std::thread::spawn(move || out.send(Event::Update(update::check(&src))));
    }

    fn update_result(&mut self, r: Result<Option<update::Manifest>, String>) {
        self.update_busy = false;
        match r {
            Ok(Some(m)) => {
                self.update_msg = tf!("Version {} ist verfügbar", "Version {} is available", m.version);
                self.update = Some((m, None));
                if desktop::installed() && self.settings.update_mode == UpdateMode::Install {
                    self.fetch_update();
                }
            }
            Ok(None) => {
                self.update = None;
                self.update_msg = t!("WandWerk ist aktuell", "WandWerk is up to date").into();
            }
            Err(e) => {
                self.update_msg = tf!("Prüfung nicht möglich: {e}", "Could not check: {e}");
                if self.update_manual {
                    self.status = (self.update_msg.clone(), Some(false));
                }
            }
        }
        if self.update_manual {
            self.say(self.update_msg.clone());
        }
    }

    fn fetch_update(&mut self) {
        let Some((m, None)) = self.update.clone() else { return };
        if self.update_busy {
            return;
        }
        self.update_busy = true;
        self.update_msg = tf!("Version {} wird geladen …", "Downloading version {} …", m.version);
        let out = self.out.clone();
        std::thread::spawn(move || match update::fetch(&m) {
            Ok(f) => out.send(Event::UpdateReady(m, f)),
            Err(e) => out.send(Event::Update(Err(e))),
        });
    }

    fn install_update(&mut self) {
        let Some((_, Some(f))) = self.update.clone() else { return };
        self.save();
        match update::install(&f, !self.hidden) {
            Ok(()) => self.quit(),
            Err(e) => {
                self.update = None;
                self.status = (tf!("Update nicht möglich: {e}", "Update failed: {e}"), Some(false));
            }
        }
    }

    /// Mit oder ohne Administratorrechte neu starten
    fn restart(&mut self, admin: bool) {
        self.save();
        crate::ipc::announce_restart(&self.store.dir);
        match desktop::start_again(admin) {
            Ok(()) => self.quit(),
            Err(e) => {
                crate::ipc::cancel_restart(&self.store.dir);
                self.status = (tf!("Neustart nicht möglich: {e}", "Could not restart: {e}"), Some(false));
            }
        }
    }

    fn restart_button(&mut self, ui: &mut Ui) {
        let admin = desktop::is_admin();
        let (l, h) = if admin {
            (t!("Ohne Administratorrechte neu starten", "Restart without administrator rights"), t!("WandWerk läuft gerade als Administrator. Bilder aus dem Explorer lassen sich dann oft nicht ins Fenster ziehen.", "WandWerk is running as administrator. Pictures often cannot be dragged in from Explorer then."))
        } else {
            (t!("Als Administrator neu starten", "Restart as administrator"), t!("Hilft beim Wallpaper normalerweise nicht. Gilt bis zum nächsten Start; Bilder lassen sich dann oft nicht aus dem Explorer ins Fenster ziehen.", "Normally does not help with the wallpaper. Applies until the next start; pictures often cannot be dragged in from Explorer then."))
        };
        if ui.button(l).on_hover_text(h).clicked() {
            ui.close();
            self.restart(!admin);
        }
    }

    fn quit(&mut self) {
        self.save();
        self.quitting = true;
        self.out.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    // ---------- Bilder ----------

    fn thumb(&mut self, path: &Path, turns: u8, mirror: bool, blur: bool, adj: Adj) -> &Thumb {
        let key = (path.to_path_buf(), turns, mirror, blur, adj);
        self.thumbs.entry(key.clone()).or_insert_with(|| {
            let _ = self.thumb_tx.send(key);
            Thumb::Loading
        })
    }

    fn remember(&mut self, path: &Path, folder: bool) -> usize {
        let p = path.display().to_string();
        let now = now_secs();
        if let Some(i) = self.settings.library.iter().position(|l| l.path == p) {
            self.settings.library[i].used = now;
            return i;
        }
        self.settings.library.insert(0, LibItem { path: p, folder, fav: false, used: now });
        // Beim Kürzen zuerst die ältesten Nicht-Favoriten entfernen
        while self.settings.library.len() > 60 {
            let drop = self.settings.library.iter().enumerate().filter(|(_, l)| !l.fav).min_by_key(|(_, l)| l.used).map(|(i, _)| i);
            match drop {
                Some(i) => {
                    self.settings.library.remove(i);
                }
                None => break,
            }
        }
        0
    }

    /// Dateien/Ordner auf ein Ziel legen; mehrere Bilder verteilen sich auf die folgenden Monitore
    fn put(&mut self, items: Vec<(PathBuf, bool)>, target: Option<Drop>) {
        for (p, f) in items.iter().rev() {
            self.remember(p, *f);
        }
        let Some(target) = target else { return };
        let order: Vec<String> = self.ordered().iter().map(|m| m.key.clone()).collect();
        for (i, (path, folder)) in items.into_iter().enumerate() {
            let (monitor, area) = match &target {
                Drop::Span if i == 0 => (String::new(), FULL),
                Drop::Area(k, a) if i == 0 => (k.clone(), *a),
                Drop::Area(k, _) if i < order.len() => {
                    let s = order.iter().position(|o| o == k).unwrap_or(0);
                    (order[(s + i) % order.len()].clone(), FULL)
                }
                _ => break,
            };
            let l = Layer { monitor, area, path: path.display().to_string(), folder, ..Default::default() };
            let n = self.profile.place(l);
            if i == 0 {
                self.sel = Sel::Layer(n);
                self.tab_profile = false;
            }
        }
    }

    /// Nur Bilder und Ordner durchlassen
    fn usable(&mut self, paths: Vec<PathBuf>) -> Vec<(PathBuf, bool)> {
        let n = paths.len();
        let v: Vec<_> = paths.into_iter().filter_map(|p| if p.is_dir() { Some((p, true)) } else { render::is_image(&p).then_some((p, false)) }).collect();
        if v.len() < n {
            self.say(t!("Nur Bilder (JPG, PNG, WebP, BMP, GIF, TIFF) und Ordner werden unterstützt", "Only pictures (JPG, PNG, WebP, BMP, GIF, TIFF) and folders are supported"));
        }
        v
    }

    fn pick(&mut self, folder: bool, target: Option<Drop>) {
        let d = rfd::FileDialog::new();
        let paths = if folder { d.pick_folder().into_iter().collect() } else { d.add_filter(t!("Bilder", "Pictures"), render::EXTENSIONS).pick_files().unwrap_or_default() };
        let v = self.usable(paths);
        self.put(v, target);
    }

    /// Ziel der Auswahl (für „Bild wählen“ und Klick in die Bilderliste)
    fn selected_target(&self) -> Option<Drop> {
        match &self.sel {
            Sel::Layer(i) => self.profile.layers.get(*i).map(|l| if l.is_span() { Drop::Span } else { Drop::Area(l.monitor.clone(), l.area) }),
            Sel::Monitor(k) => Some(Drop::Area(k.clone(), FULL)),
            Sel::None => None,
        }
    }

    // ---------- Kopfzeile ----------

    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let menu = icon_button(ui, Icon::Menu, t!("Menü", "Menu"), 34.0);
            if self.update.is_some() {
                ui.painter().circle(menu.rect.right_top() + vec2(-7.0, 7.0), 4.0, accent(ui), Stroke::new(1.5, ui.visuals().panel_fill));
            }
            egui::Popup::menu(&menu).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| self.main_menu(ui));
            vsep(ui);
            let open = icon_button(ui, Icon::Open, t!("Laden", "Load"), 34.0);
            egui::Popup::menu(&open).show(|ui| {
                ui.set_min_width(230.0);
                if menu_item(ui, t!("Bilder hinzufügen …", "Add pictures …"), t!("Strg+O", "Ctrl+O")).clicked() {
                    self.pick(false, None);
                }
                if ui.button(t!("Ordner als Diashow hinzufügen …", "Add folder as slideshow …")).clicked() {
                    self.pick(true, None);
                }
                ui.separator();
                if ui.button(t!("Neues Profil …", "New profile …")).clicked() {
                    self.ask = Some(Ask::New(self.setup_name()));
                }
                if ui.button(t!("Profil aus Datei laden …", "Load profile from file …")).clicked() {
                    self.import();
                }
            });
            let save = icon_button(ui, Icon::Download, t!("Speichern", "Save"), 34.0);
            egui::Popup::menu(&save).show(|ui| {
                ui.set_min_width(230.0);
                if menu_item(ui, t!("Speichern", "Save"), t!("Strg+S", "Ctrl+S")).clicked() {
                    self.save();
                    self.say(t!("Profil gespeichert", "Profile saved"));
                }
                if menu_item(ui, t!("Speichern unter …", "Save as …"), t!("Strg+Umschalt+S", "Ctrl+Shift+S")).clicked() {
                    self.ask = Some(Ask::SaveAs(tf!("{} (Kopie)", "{} (copy)", self.profile.name.trim())));
                }
                ui.separator();
                if ui.button(t!("Als Datei exportieren …", "Export to file …")).clicked() {
                    let f = rfd::FileDialog::new().set_file_name(format!("{}.toml", file_stem(&self.profile.name))).save_file();
                    if let Some(f) = f {
                        let r = toml::to_string_pretty(&self.profile).map_err(|e| e.to_string()).and_then(|t| std::fs::write(f, t).map_err(|e| e.to_string()));
                        match r {
                            Ok(()) => self.say(t!("Profil exportiert", "Profile exported")),
                            Err(e) => self.status = (e, Some(false)),
                        }
                    }
                }
            });
            vsep(ui);
            // Rückgängig/Wiederholen/Nächstes – links neben „Speichern“, nur Symbole
            let can_undo = !self.undo.is_empty();
            let undo = ui.add_enabled_ui(can_undo, |ui| icon_button(ui, Icon::Undo, if can_undo { t!("Rückgängig (Strg + Z)", "Undo (Ctrl + Z)") } else { t!("Nichts rückgängig zu machen", "Nothing to undo") }, 34.0)).inner;
            if can_undo && undo.clicked() {
                self.do_undo();
            }
            if !self.redo.is_empty() && icon_button(ui, Icon::Redo, t!("Wiederholen (Strg + Y)", "Redo (Ctrl + Y)"), 34.0).clicked() {
                self.do_redo();
            }
            if self.profile.layers.iter().any(|l| l.folder) {
                if icon_button(ui, Icon::Prev, t!("Vorheriges Bild", "Previous picture"), 34.0).clicked() {
                    self.command(Cmd::PrevImage);
                }
                if icon_button(ui, Icon::Next, t!("Nächstes Bild", "Next picture"), 34.0).clicked() {
                    self.command(Cmd::NextImage);
                }
            }
            vsep(ui);
            let mut pick = None;
            egui::ComboBox::from_id_salt("profil").selected_text(RichText::new(t!("Profil", "Profile")).weak()).width(80.0).height(400.0).show_ui(ui, |ui| {
                for p in &self.profiles {
                    let fits = setup_score(&p.setup, &self.monitors) > 0;
                    let r = ui.selectable_label(p.name == self.saved.name, if fits { RichText::new(&p.name) } else { RichText::new(&p.name).weak() });
                    if r.on_hover_text(if fits { t!("Passt zum angeschlossenen Setup", "Matches the connected setup") } else { t!("Für ein anderes Monitor-Setup", "For a different monitor setup") }).clicked() {
                        pick = Some(p.name.clone());
                    }
                }
                ui.separator();
                if ui.button(t!("Neues Profil …", "New profile …")).clicked() {
                    self.ask = Some(Ask::New(self.setup_name()));
                }
                if ui.button(t!("Profil umbenennen …", "Rename profile …")).clicked() {
                    self.ask = Some(Ask::Rename(self.saved.name.clone()));
                }
                if ui.button(t!("Profil löschen …", "Delete profile …")).clicked() {
                    self.ask = Some(Ask::Delete);
                }
            });
            if let Some(n) = pick {
                self.open_profile(&n);
            }
            ui.add_space(4.0);
            let w = (ui.available_width() - 420.0).clamp(120.0, 320.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.profile.name)
                    .font(FontId::new(20.0, semi()))
                    .frame(egui::Frame::NONE)
                    .desired_width(w)
                    .hint_text(t!("Profilname", "Profile name")),
            )
            .on_hover_text(t!("Klicken, um das Profil umzubenennen", "Click to rename the profile"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let ic = match self.settings.theme {
                    ThemeChoice::System => Icon::Monitor,
                    ThemeChoice::Light => Icon::Sun,
                    ThemeChoice::Dark => Icon::Moon,
                };
                if icon_button(ui, ic, &tf!("Design: {} (klicken zum Wechseln)", "Theme: {} (click to change)", self.settings.theme.label()), 36.0).clicked() {
                    self.settings.theme = self.settings.theme.next();
                    apply_theme(ui.ctx(), self.settings.theme);
                }
                // Bei abgeschalteter Automatik ein sichtbarer Knopf zum Anwenden
                if !self.settings.auto_apply {
                    vsep(ui);
                    // Blau, wenn für den aktuellen Stand (Profil ODER Zonen-Linien) noch kein
                    // Anwenden ausgelöst wurde; sonst grau
                    let zones_now = (self.settings.zone_lines, self.settings.zone_color, self.settings.zone_width);
                    let pending = self.applied.as_ref() != Some(&self.profile)
                        || self.applied_zones != Some(zones_now);
                    let fill = pending.then(|| accent(ui));
                    let r = action_button(ui, Icon::Check, t!("Aktualisieren", "Update"), fill);
                    let r = if pending {
                        r.on_hover_text(t!("Einstellungen jetzt anwenden – Hintergrundbilder setzen (F5)", "Apply the settings now – set the wallpapers (F5)"))
                    } else {
                        r.on_hover_text(t!("Alles aktuell – es gibt nichts anzuwenden", "Everything is up to date – nothing to apply"))
                    };
                    if r.clicked() {
                        self.save();
                        self.send_job(true, true);
                        self.say(t!("Hintergrundbilder gesetzt", "Wallpapers set"));
                    }
                }
            });
        });
    }

    fn import(&mut self) {
        let Some(f) = rfd::FileDialog::new().add_filter("TOML", &["toml"]).pick_file() else { return };
        match read_profile(&f) {
            Ok(mut p) => {
                p.name = self.unique_name(p.name.trim());
                p.auto = false;
                match self.store.save(&p) {
                    Ok(()) => {
                        self.profiles.push(p.clone());
                        self.profiles.sort_by_key(|p| p.name.to_lowercase());
                        self.open_profile(&p.name);
                    }
                    Err(e) => self.status = (e, Some(false)),
                }
            }
            Err(e) => self.status = (e, Some(false)),
        }
    }

    /// Tagesplan: beim Erreichen einer eingetragenen Uhrzeit das Profil wechseln
    fn check_schedule(&mut self) {
        let now = desktop::local_hm();
        if self.sched_min == Some(now) {
            return;
        }
        self.sched_min = Some(now);
        if let Some(slot) = self.settings.schedule.iter().find(|s| (s.hour, s.min) == now).cloned()
            && !slot.profile.is_empty()
            && slot.profile != self.saved.name
            && self.profiles.iter().any(|p| p.name == slot.profile)
        {
            self.open_profile(&slot.profile);
            self.say(tf!("Tagesplan: Profil „{}“", "Schedule: profile “{}”", slot.profile));
        }
    }

    fn do_undo(&mut self) {
        if let Some(p) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.profile, p));
            self.last_edit = None;
            self.sel = Sel::None;
            self.pending = Some(Instant::now());
        }
    }
    fn do_redo(&mut self) {
        if let Some(p) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.profile, p));
            self.last_edit = None;
            self.sel = Sel::None;
            self.pending = Some(Instant::now());
        }
    }

    fn main_menu(&mut self, ui: &mut Ui) {
        ui.set_width(300.0);
        ui.horizontal(|ui| {
            ui.label(t!("Sprache", "Language"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(l) = lang_switch(ui, self.settings.language) {
                    self.settings.language = l;
                    crate::i18n::set(l);
                    // Menü des Infobereichs in der neuen Sprache aufbauen
                    self.tray = None;
                    self.set_tray();
                }
            });
        });
        ui.separator();
        // PowerToys, Updates, Befehlszeile und Diagnose sind Reiter in den Einstellungen.
        let settings_label = if self.update.is_some() {
            RichText::new(format!("{}  •", t!("Einstellungen …", "Settings …"))).color(accent(ui))
        } else {
            RichText::new(t!("Einstellungen …", "Settings …"))
        };
        if ui.button(settings_label).on_hover_text(t!("Allgemein, PowerToys, Updates, Befehlszeile und Diagnose", "General, PowerToys, Updates, Command line and Diagnostics")).clicked() {
            self.page = Some(Page::General);
            self.pt = powertoys::status();
            ui.close();
        }
        if ui.button(t!("Tastenkürzel …", "Keyboard shortcuts …")).clicked() {
            self.help = true;
            ui.close();
        }
        ui.separator();
        ui.menu_button(t!("Profil", "Profile"), |ui| {
            if ui.button(t!("Ordner öffnen", "Open folder")).clicked() {
                desktop::open(&self.store.dir.join("profile").to_string_lossy());
                ui.close();
            }
            if ui.button(t!("Teilen (als ZIP) …", "Share (as ZIP) …")).on_hover_text(t!("Profil mitsamt Bildern in eine ZIP-Datei zum Weitergeben", "Profile with its pictures into one ZIP file to share")).clicked() {
                self.save();
                if let Some(mut f) = rfd::FileDialog::new().add_filter("ZIP", &["zip"]).set_file_name(format!("{}.zip", crate::store::file_stem(&self.profile.name))).save_file() {
                    if f.extension().is_none() {
                        f.set_extension("zip");
                    }
                    match self.store.export_zip(&self.profile, &f) {
                        Ok(()) => {
                            desktop::reveal(&f.to_string_lossy());
                            self.say(tf!("Profil als ZIP gespeichert: {}", "Profile saved as ZIP: {}", f.display()));
                        }
                        Err(e) => self.status = (e, Some(false)),
                    }
                }
                ui.close();
            }
            if ui.button(t!("Importieren …", "Import …")).on_hover_text(t!("Eine ZIP-Datei oder „profil.toml“ wählen", "Pick a ZIP file or a “profil.toml”")).clicked() {
                if let Some(f) = rfd::FileDialog::new().add_filter(t!("Profil (ZIP oder TOML)", "Profile (ZIP or TOML)"), &["zip", "toml"]).pick_file() {
                    let res = if f.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
                        self.store.import_zip(&f)
                    } else {
                        self.store.import_profile(&f)
                    };
                    match res {
                        Ok(mut pr) => {
                            pr.name = self.unique_name(&pr.name);
                            pr.auto = false;
                            match self.store.save(&pr) {
                                Ok(()) => {
                                    self.profiles.push(pr.clone());
                                    self.profiles.sort_by_key(|p| p.name.to_lowercase());
                                    self.open_profile(&pr.name);
                                    self.say(tf!("Profil „{}“ importiert", "Profile “{}” imported", pr.name));
                                }
                                Err(e) => self.status = (e, Some(false)),
                            }
                        }
                        Err(e) => self.status = (e, Some(false)),
                    }
                }
                ui.close();
            }
        });
        ui.menu_button(t!("Sicherung", "Backup"), |ui| {
            if ui.button(t!("Alles sichern …", "Back up everything …")).on_hover_text(t!("Alle Profile samt Bildern und die Einstellungen in eine ZIP-Datei", "All profiles with their pictures and the settings into one ZIP file")).clicked() {
                self.save();
                if let Some(mut f) = rfd::FileDialog::new().add_filter("ZIP", &["zip"]).set_file_name("WandWerk-Sicherung.zip").save_file() {
                    if f.extension().is_none() {
                        f.set_extension("zip");
                    }
                    match self.store.backup_all(&f) {
                        Ok(n) => self.say(tf!("{n} Profil(e) gesichert nach {}", "{n} profile(s) backed up to {}", f.display())),
                        Err(e) => self.status = (e, Some(false)),
                    }
                }
                ui.close();
            }
            if ui.button(t!("Wiederherstellen …", "Restore …")).on_hover_text(t!("Profile und Einstellungen aus einer Sicherung übernehmen", "Bring back profiles and settings from a backup")).clicked() {
                if let Some(f) = rfd::FileDialog::new().add_filter("ZIP", &["zip"]).pick_file() {
                    match self.store.restore_all(&f) {
                        Ok(n) => {
                            let (profs, _) = self.store.profiles();
                            self.profiles = profs;
                            self.settings = self.store.settings();
                            if let Some(first) = self.profiles.first().map(|p| p.name.clone()) {
                                self.open_profile(&first);
                            }
                            self.say(tf!("{n} Profil(e) wiederhergestellt", "{n} profile(s) restored"));
                        }
                        Err(e) => self.status = (e, Some(false)),
                    }
                }
                ui.close();
            }
        });
        if ui.button(t!("Hintergrundbilder als PNG exportieren …", "Export wallpapers as PNG …")).on_hover_text(t!("Die fertigen Bilder je Monitor in einen Ordner speichern", "Save the finished per-monitor pictures into a folder")).clicked() {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                self.export_dir = Some(dir.clone());
                let _ = self.work.send(Work::Export(Job { profile: self.profile.clone(), monitors: self.monitors.clone(), skipped: self.settings.skipped, apply: false, force: false, protect: false, override_lock: false, zones: self.zones.clone(), zone_lines: self.settings.zone_lines, zone_color: self.settings.zone_color, zone_width: self.settings.zone_width }, dir));
                self.say(t!("Exportiere …", "Exporting …"));
            }
            ui.close();
        }
        ui.separator();
        self.restart_button(ui);
        if ui.button(t!("Ursprüngliche Hintergrundbilder zurückholen", "Restore the original wallpapers")).clicked() {
            self.settings.auto_apply = false;
            self.pending = None;
            let _ = self.work.send(Work::Restore);
            self.say(t!("„Änderungen sofort anwenden“ ist jetzt aus", "“Apply changes immediately” is now off"));
            ui.close();
        }
        ui.separator();
        if ui.button(t!("WandWerk beenden", "Quit WandWerk")).clicked() {
            self.quit();
        }
    }

    // ---------- Bilder (links) ----------

    /// Bilder des Favoriten-Ordners einlesen, wenn sich der Ordner geändert hat.
    fn rescan_favs(&mut self) {
        if self.fav_scanned == self.settings.fav_dir {
            return;
        }
        self.fav_scanned = self.settings.fav_dir.clone();
        self.fav_imgs.clear();
        if self.settings.fav_dir.is_empty() {
            return;
        }
        if let Ok(rd) = std::fs::read_dir(&self.settings.fav_dir) {
            let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| render::is_image(p)).collect();
            v.sort_by_key(|p| p.file_name().unwrap_or_default().to_string_lossy().to_lowercase());
            v.truncate(200);
            self.fav_imgs = v;
        }
    }

    fn library(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("Bilder", "Pictures")).weak());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, Icon::Slides, t!("Ordner als Diashow hinzufügen", "Add a folder as slideshow"), 26.0).clicked() {
                    self.pick(true, None);
                }
                if icon_button(ui, Icon::Plus, t!("Bilder hinzufügen (Strg+O)", "Add pictures (Ctrl+O)"), 26.0).clicked() {
                    self.pick(false, None);
                }
            });
        });
        if self.settings.library.len() > 5 {
            ui.add_space(4.0);
            ui.add(egui::TextEdit::singleline(&mut self.lib_search).desired_width(f32::INFINITY).hint_text(t!("Suchen …", "Search …")));
        }
        self.rescan_favs();
        ui.add_space(4.0);
        let mut remove = None;
        let mut togglefav = None;
        let favs = self.fav_imgs.clone();
        let q = self.lib_search.trim().to_lowercase();
        let mut order: Vec<usize> = (0..self.settings.library.len())
            .filter(|&i| q.is_empty() || Path::new(&self.settings.library[i].path).file_name().unwrap_or_default().to_string_lossy().to_lowercase().contains(&q))
            .collect();
        order.sort_by_key(|&i| {
            let it = &self.settings.library[i];
            (!it.fav, std::cmp::Reverse(it.used), i)
        });
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if !favs.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t!("★ Favoriten-Ordner", "★ Favourites folder")).weak().small());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, Icon::Open, t!("Ordner öffnen", "Open folder"), 20.0).clicked() {
                            desktop::open(&self.settings.fav_dir);
                        }
                    });
                });
                for p in &favs {
                    let w = ui.available_width() - 4.0;
                    let (r, resp) = ui.allocate_exact_size(vec2(w, 112.0), Sense::click_and_drag());
                    if ui.is_rect_visible(r) {
                        let v = ui.visuals().clone();
                        let hot = resp.hovered() || resp.dragged();
                        ui.painter().rect(r, 8.0, surface(ui), Stroke::new(1.0, if hot { accent(ui) } else { v.widgets.noninteractive.bg_stroke.color }), StrokeKind::Inside);
                        let pic = Rect::from_min_max(r.min + vec2(5.0, 5.0), pos2(r.right() - 5.0, r.bottom() - 24.0));
                        if let Thumb::Ready { tex, size, .. } = self.thumb(p, 0, false, false, Adj::default()) {
                            paint_layer(&ui.painter().with_clip_rect(pic.intersect(ui.clip_rect())), tex, (size.0 as f64, size.1 as f64), to_r(pic), 1.0, &Layer::default(), pic, Color32::WHITE);
                        } else {
                            ui.put(Rect::from_center_size(pic.center(), Vec2::splat(20.0)), egui::Spinner::new());
                        }
                        let name = p.file_name().unwrap_or_default().to_string_lossy();
                        text_in(ui, Rect::from_min_max(pos2(r.left() + 8.0, r.bottom() - 22.0), pos2(r.right() - 8.0, r.bottom() - 4.0)), &name, 12.0, v.text_color());
                        resp.dnd_set_drag_payload(Drag::Path(p.clone()));
                        if let Some(tgt) = self.selected_target() {
                            resp.context_menu(|ui| {
                                if ui.button(t!("Auf die Auswahl legen", "Place on the selection")).clicked() {
                                    self.put(vec![(p.clone(), false)], Some(tgt.clone()));
                                }
                                if ui.button(t!("Über alle Monitore spannen", "Span across all monitors")).clicked() {
                                    self.put(vec![(p.clone(), false)], Some(Drop::Span));
                                }
                            });
                        }
                        if resp.on_hover_cursor(CursorIcon::Grab).double_clicked() {
                            match self.selected_target() {
                                Some(t) => self.put(vec![(p.clone(), false)], Some(t)),
                                None => self.say(t!("Erst einen Monitor anklicken", "Click a monitor first")),
                            }
                        }
                    }
                }
                ui.add_space(6.0);
                ui.separator();
            }
            for i in order {
                let it = self.settings.library[i].clone();
                let w = ui.available_width() - 4.0;
                let (r, resp) = ui.allocate_exact_size(vec2(w, if it.folder { 46.0 } else { 112.0 }), Sense::click_and_drag());
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let v = ui.visuals().clone();
                let hot = resp.hovered() || resp.dragged();
                ui.painter().rect(r, 8.0, surface(ui), Stroke::new(1.0, if hot { accent(ui) } else { v.widgets.noninteractive.bg_stroke.color }), StrokeKind::Inside);
                let name = Path::new(&it.path).file_name().unwrap_or_default().to_string_lossy().into_owned();
                let missing;
                if it.folder {
                    missing = false;
                    let ic = Rect::from_min_size(r.min + vec2(8.0, 8.0), Vec2::splat(30.0));
                    let c = if v.dark_mode { Color32::from_rgb(0xf0, 0x8a, 0xe5) } else { Color32::from_rgb(0xb4, 0x00, 0x9e) };
                    ui.painter().rect_filled(ic, 6.0, c.gamma_multiply(0.18));
                    icons::paint(ui.painter(), ic.shrink(7.0), Icon::Slides, c);
                    text_in(ui, Rect::from_min_max(pos2(ic.right() + 8.0, r.top() + 5.0), pos2(r.right() - 6.0, r.top() + 25.0)), &name, 13.5, v.strong_text_color());
                    text_in(ui, Rect::from_min_max(pos2(ic.right() + 8.0, r.top() + 23.0), pos2(r.right() - 6.0, r.bottom() - 4.0)), t!("Ordner · Diashow", "Folder · slideshow"), 11.5, v.weak_text_color());
                } else {
                    let pic = Rect::from_min_max(r.min + vec2(5.0, 5.0), pos2(r.right() - 5.0, r.bottom() - 24.0));
                    let p = PathBuf::from(&it.path);
                    match self.thumb(&p, 0, false, false, Adj::default()) {
                        Thumb::Ready { tex, size, .. } => {
                            missing = false;
                            let l = Layer::default();
                            let area = to_r(pic);
                            paint_layer(&ui.painter().with_clip_rect(pic.intersect(ui.clip_rect())), tex, (size.0 as f64, size.1 as f64), area, 1.0, &l, pic, Color32::WHITE);
                        }
                        Thumb::Loading => {
                            missing = false;
                            ui.put(Rect::from_center_size(pic.center(), Vec2::splat(20.0)), egui::Spinner::new());
                        }
                        Thumb::Failed(_) => {
                            missing = true;
                            icons::paint(ui.painter(), Rect::from_center_size(pic.center(), Vec2::splat(24.0)), Icon::Picture, err_color(v.dark_mode));
                        }
                    }
                    text_in(ui, Rect::from_min_max(pos2(r.left() + 8.0, r.bottom() - 22.0), pos2(r.right() - 8.0, r.bottom() - 4.0)), &name, 12.0, if missing { err_color(v.dark_mode) } else { v.text_color() });
                }
                if it.fav {
                    ui.painter().text(pos2(r.right() - 13.0, r.top() + 11.0), egui::Align2::CENTER_CENTER, "★", FontId::proportional(15.0), accent(ui));
                }
                resp.dnd_set_drag_payload(Drag::Library(i));
                resp.context_menu(|ui| {
                    let lbl = if it.fav { t!("Favorit entfernen", "Remove favourite") } else { t!("Als Favorit anheften", "Pin as favourite") };
                    if ui.button(lbl).clicked() {
                        togglefav = Some(i);
                    }
                    if let Some(t) = self.selected_target()
                        && ui.button(t!("Auf die Auswahl legen", "Place on the selection")).clicked()
                    {
                        self.put(vec![(it.path.clone().into(), it.folder)], Some(t));
                    }
                    if ui.button(t!("Über alle Monitore spannen", "Span across all monitors")).clicked() {
                        self.put(vec![(it.path.clone().into(), it.folder)], Some(Drop::Span));
                    }
                    ui.separator();
                    if ui.button(t!("Aus der Liste entfernen", "Remove from list")).clicked() {
                        remove = Some(i);
                    }
                });
                let double = resp.double_clicked();
                resp.on_hover_cursor(CursorIcon::Grab).on_hover_text(format!(
                    "{}\n{}",
                    if missing { tf!("Nicht lesbar: {}", "Not readable: {}", it.path) } else { it.path.clone() },
                    t!("Auf einen Monitor ziehen – Doppelklick legt es auf die Auswahl", "Drag onto a monitor – double-click places it on the selection")
                ));
                if double {
                    match self.selected_target() {
                        Some(t) => self.put(vec![(it.path.clone().into(), it.folder)], Some(t)),
                        None => self.say(t!("Erst einen Monitor anklicken", "Click a monitor first")),
                    }
                }
            }
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 4.0, 84.0), Sense::click());
            let v = ui.visuals().clone();
            ui.painter().rect(r, 8.0, Color32::TRANSPARENT, Stroke::new(1.5, if resp.hovered() { accent(ui) } else { v.widgets.noninteractive.bg_stroke.color }), StrokeKind::Inside);
            let mid = |dy: f32, t: &str, s: f32, c: Color32| {
                ui.painter().text(r.center() + vec2(0.0, dy), egui::Align2::CENTER_CENTER, t, FontId::proportional(s), c);
            };
            mid(-16.0, t!("Bilder hier ablegen", "Drop pictures here"), 13.5, v.strong_text_color());
            mid(4.0, t!("oder direkt auf einen Monitor;", "or straight onto a monitor;"), 12.0, v.weak_text_color());
            mid(20.0, t!("Ordner werden zur Diashow", "folders become a slideshow"), 12.0, v.weak_text_color());
            if resp.clicked() {
                self.pick(false, None);
            }
        });
        if let Some(i) = togglefav {
            self.settings.library[i].fav = !self.settings.library[i].fav;
        }
        if let Some(i) = remove {
            self.settings.library.remove(i);
        }
    }

    // ---------- Virtuelle Monitore (Mitte) ----------

    /// Oberste Ebene unter einem Punkt (Anteil am Monitor)
    fn layer_at(&self, key: &str, f: Vec2) -> Option<usize> {
        self.profile.layers.iter().rposition(|l| {
            l.covers(key) && (l.is_span() || (f.x >= l.area[0] && f.y >= l.area[1] && f.x < l.area[0] + l.area[2] && f.y < l.area[1] + l.area[3]))
        })
    }

    /// Monitore in der virtuellen Reihenfolge von links nach rechts
    fn ordered(&self) -> Vec<Monitor> {
        let mut v = self.profile.arranged(&self.profile.setup);
        v.sort_by_key(|m| (m.x, m.y));
        v
    }

    fn show_zones(&self) -> bool {
        self.settings.zones && !self.arranging && self.zones.values().any(|z| !z.is_empty())
    }

    fn drop_at(&self, p: Pos2) -> Option<Drop> {
        if self.span_rect.contains(p) {
            return Some(Drop::Span);
        }
        if !self.canvas_rect.contains(p) {
            return None;
        }
        let Some((k, r)) = self.canvas.iter().find(|(_, r)| r.contains(p)) else { return Some(Drop::Span) };
        let f = (p - r.min) / r.size();
        let shift = self.out.ctx.input(|i| i.modifiers.shift);
        // Freie Teilbereiche (z. B. aus FancyZones) haben Vorrang; mit Umschalt der ganze Monitor
        if !shift
            && let Some(areas) = self.profile.split_areas.get(k)
        {
            let hit = areas.iter().filter(|a| f.x >= a[0] && f.y >= a[1] && f.x < a[0] + a[2] && f.y < a[1] + a[3]);
            if let Some(a) = hit.min_by(|a, b| (a[2] * a[3]).total_cmp(&(b[2] * b[3]))) {
                return Some(Drop::Area(k.clone(), *a));
            }
        }
        // Teilbereiche (Monitor-Splitting) als Ablagefläche; mit Umschalt der ganze Monitor
        if !shift
            && let Some(&[c, rw]) = self.profile.splits.get(k)
            && c as u16 * rw as u16 > 1
        {
            for cell in split_regions(c, rw) {
                if f.x >= cell[0] && f.y >= cell[1] && f.x < cell[0] + cell[2] && f.y < cell[1] + cell[3] {
                    return Some(Drop::Area(k.clone(), cell));
                }
            }
        }
        // Zonen als Ablagefläche; mit Umschalt immer der ganze Monitor
        if self.show_zones() && !shift {
            let hit = self.zones.get(k).into_iter().flatten().filter(|z| f.x >= z[0] && f.y >= z[1] && f.x < z[0] + z[2] && f.y < z[1] + z[3]);
            if let Some(z) = hit.min_by(|a, b| (a[2] * a[3]).total_cmp(&(b[2] * b[3]))) {
                return Some(Drop::Area(k.clone(), *z));
            }
        }
        Some(Drop::Area(k.clone(), FULL))
    }

    fn center(&mut self, ui: &mut Ui) {
        let score = self.score();
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("Monitore", "Monitors")).weak());
            if self.profile.setup.len() > 1 {
                ui.add_space(4.0);
                let r = text_icon_button(ui, Icon::Arrange, t!("Anordnen", "Arrange"), self.arranging);
                if r.on_hover_text(t!("Monitore virtuell verschieben und tauschen, damit ein Gesamtbild zu ihrem Platz auf dem Schreibtisch passt", "Move and swap the monitors virtually so that a spanning picture matches their place on your desk")).clicked() {
                    self.arranging = !self.arranging;
                    self.moving = None;
                }
            }
            if text_icon_button(ui, Icon::Number, t!("Identifizieren", "Identify"), false).on_hover_text(t!("Blendet auf jedem Monitor seine Nummer ein", "Shows its number on every monitor")).clicked() {
                self.command(Cmd::Identify);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.zones.values().any(|z| !z.is_empty()) {
                    ui.checkbox(&mut self.settings.zones, t!("FancyZones-Zonen", "FancyZones zones"))
                        .on_hover_text(t!("Zonen der PowerToys anzeigen; Bilder lassen sich auf einzelne Zonen legen (Umschalt = ganzer Monitor)", "Show PowerToys zones; pictures can be dropped onto single zones (Shift = whole monitor)"));
                }
                let dark = ui.visuals().dark_mode;
                if score > 0 {
                    badge(ui, t!("Setup erkannt", "Setup detected"), Some(ok_color(dark)));
                } else if !self.monitors.is_empty() {
                    badge(ui, t!("anderes Setup", "different setup"), Some(if dark { Color32::from_rgb(0xff, 0xa3, 0x5c) } else { Color32::from_rgb(0xc2, 0x4e, 0x00) }));
                }
            });
        });
        if score == 0 && !self.monitors.is_empty() {
            self.foreign_setup(ui);
        }
        if self.account.is_some() {
            self.account_banner(ui);
        } else if !self.policy.is_empty() {
            if self.settings.override_lock && self.lock_beaten {
                if !self.hide_lock_note {
                    self.lock_ok_banner(ui);
                }
            } else {
                self.policy_banner(ui);
            }
        } else if let Some(m) = self.manager {
            self.manager_banner(ui, m);
        } else if self.background_hidden {
            self.hidden_banner(ui);
        } else if self.locked {
            self.locked_banner(ui);
        } else if !self.phantom_suspects().is_empty() {
            self.phantom_banner(ui);
        }
        let all = ui.available_rect_before_wrap();
        self.span_rect = Rect::from_min_max(pos2(all.left(), all.bottom() - 46.0), all.max);
        self.canvas_rect = Rect::from_min_max(all.min + vec2(0.0, 6.0), pos2(all.right(), self.span_rect.top() - 10.0));
        ui.allocate_rect(all, Sense::hover());
        self.canvas_ui(ui);
        if self.arranging {
            self.arrange_strip(ui);
        } else {
            self.span_strip(ui);
        }
        self.drag_and_drop(ui);
    }

    /// Monitore mit Phantom-Verdacht: gleiche Lage wie ein anderer oder ohne Modell/Seriennummer.
    fn phantom_suspects(&self) -> Vec<Monitor> {
        self.monitors
            .iter()
            .filter(|m| {
                if m.primary || self.settings.ignored.contains_key(&m.key) || self.phantom_off.contains(&m.key) {
                    return false;
                }
                let dup = self.monitors.iter().any(|o| o.key != m.key && o.x == m.x && o.y == m.y && o.w == m.w && o.h == m.h);
                let nameless = m.model.trim().is_empty() && m.serial.trim().is_empty();
                dup || nameless
            })
            .cloned()
            .collect()
    }

    fn phantom_banner(&mut self, ui: &mut Ui) {
        let mut s = self.phantom_suspects();
        // Bevorzugt den namenlosen Verdächtigen vorschlagen, nicht den echten Monitor daneben
        s.sort_by_key(|m| !(m.model.trim().is_empty() && m.serial.trim().is_empty()));
        let Some(m) = s.into_iter().next() else { return };
        let (mut hide, mut real) = (false, false);
        let title = t!("Möglicher Phantom-Monitor", "Possible phantom monitor");
        let text = tf!(
            "„{}“ wirkt wie ein Phantom – gleiche Lage wie ein anderer Monitor oder ohne Modellkennung. Ausblenden?",
            "“{}” looks like a phantom – same position as another monitor, or without model info. Hide it?",
            m.name
        );
        Self::notice_c(ui, accent(ui), title, &text, |ui| {
            hide = ui.button(t!("Ausblenden", "Hide")).clicked();
            real = ui.button(t!("Ist echt", "It is real")).clicked();
        });
        if hide {
            self.ignore_monitor(&m.key);
        }
        if real {
            self.phantom_off.push(m.key);
        }
    }

    fn foreign_setup(&mut self, ui: &mut Ui) {
        egui::Frame::new().fill(surface(ui)).stroke(Stroke::new(1.0, accent(ui))).corner_radius(8.0).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(t!("Dieses Profil gehört zu einem anderen Monitor-Setup und wird gerade nicht angewendet.", "This profile belongs to a different monitor setup and is not applied right now."));
                if ui.button(t!("Auf dieses Setup übertragen", "Move to this setup")).on_hover_text(t!("Ordnet die Bilder den angeschlossenen Monitoren zu", "Assigns the pictures to the connected monitors")).clicked() {
                    let m = self.monitors.clone();
                    self.profile.adopt(&m);
                }
                if ui.button(t!("Neues Profil für dieses Setup", "New profile for this setup")).clicked() {
                    let n = self.setup_name();
                    self.create_profile(&n, false);
                }
            });
        });
    }

    fn canvas_ui(&mut self, ui: &mut Ui) {
        self.canvas.clear();
        let area = self.canvas_rect;
        let mons = self.profile.arranged(&self.profile.setup);
        let v = ui.visuals().clone();
        let bg = ui.interact(area, Id::unique("flaeche"), Sense::click());
        if bg.clicked() {
            self.sel = Sel::None;
        }
        if mons.is_empty() {
            ui.painter().text(area.center(), egui::Align2::CENTER_CENTER, &self.status.0, FontId::proportional(14.0), v.weak_text_color());
            return;
        }
        let real: Vec<R> = geometry::span_rects(&mons.iter().collect::<Vec<_>>(), 0);
        let u = real.iter().copied().reduce(R::union).unwrap();
        let label_h = 26.0;
        // Beim Anordnen Platz zum Verschieben lassen; während des Ziehens bleibt die Ansicht stehen
        if self.moving.is_none() {
            let room = if self.arranging { 0.72 } else { 1.0 };
            let k = (((area.width() - 48.0) as f64 / u.w).min((area.height() - 48.0 - label_h) as f64 / u.h) * room).max(0.01) as f32;
            let origin = area.center() - vec2(u.w as f32, u.h as f32) * k / 2.0 - vec2(0.0, label_h / 2.0);
            self.view = (k, origin - vec2(u.x as f32, u.y as f32) * k);
        }
        let (k, zero) = self.view;
        for (m, r) in mons.iter().zip(&real) {
            let outer = Rect::from_min_size(zero + vec2(r.x as f32, r.y as f32) * k, vec2(r.w as f32, r.h as f32) * k);
            // Platz fürs Gehäuse, ohne das Seitenverhältnis zu verändern
            let f = 1.0 - 6.0 / outer.width().min(outer.height()).max(12.0);
            self.canvas.push((m.key.clone(), Rect::from_center_size(outer.center(), outer.size() * f)));
        }
        self.ghost(ui, &mons, k, zero);
        // Den gezogenen Monitor zuletzt, also obenauf zeichnen
        let mut order: Vec<usize> = (0..mons.len()).collect();
        order.sort_by_key(|&i| self.moving.as_ref().is_some_and(|d| d.key == mons[i].key));
        // `setup` hat dieselbe Reihenfolge, aber die echten Pixelgrößen
        let setup = self.profile.setup.clone();
        for i in order {
            let screen = self.canvas[i].1;
            self.monitor_ui(ui, &setup[i], &mons, screen, i);
        }
        self.outline_selection(ui, &mons);
    }

    /// Teile des Gesamtbilds neben den Monitoren blass zeigen – beim Anordnen und wenn es ausgewählt ist
    fn ghost(&mut self, ui: &mut Ui, mons: &[Monitor], k: f32, zero: Pos2) {
        let Some((i, l)) = self.profile.layers.iter().cloned().enumerate().find(|(_, l)| l.is_span()) else { return };
        if !self.arranging && self.sel != Sel::Layer(i) {
            return;
        }
        let Some(m) = mons.iter().find(|m| l.covers(&m.key)) else { return };
        let Some(a) = geometry::layer_area(&l, m, mons, 0) else { return };
        let path = match self.found.get(i) {
            Some(Ok(f)) => f.path.clone(),
            _ if l.folder => return,
            _ => PathBuf::from(&l.path),
        };
        let clip = self.canvas_rect;
        if let Thumb::Ready { tex, size, .. } = self.thumb(&path, l.turns, l.mirror, false, l.adj) {
            let at = Rect::from_min_size(zero + vec2(m.x as f32, m.y as f32) * k, Vec2::ZERO);
            paint_layer(&ui.painter().with_clip_rect(clip), tex, (size.0 as f64, size.1 as f64), a, k, &l, at, Color32::from_white_alpha(70));
        }
    }

    /// Leiste unter den Monitoren im Modus „Anordnen“
    fn arrange_strip(&mut self, ui: &mut Ui) {
        let r = self.span_rect;
        ui.painter().rect(r, 8.0, surface(ui), Stroke::new(1.0, accent(ui)), StrokeKind::Inside);
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(12.0, 7.0))).layout(Layout::right_to_left(Align::Center)));
        if c.button(t!("Fertig", "Done")).clicked() {
            self.arranging = false;
        }
        if c.add_enabled(!self.profile.places.is_empty(), egui::Button::new(t!("Wie in Windows", "As in Windows"))).on_hover_text(t!("Eigene Anordnung verwerfen", "Discard the custom arrangement")).clicked() {
            self.profile.places.clear();
        }
        let left = Rect::from_min_max(r.min, pos2(c.min_rect().left() - 8.0, r.bottom()));
        icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 26.0, r.center().y), Vec2::splat(18.0)), Icon::Arrange, accent(ui));
        let t = t!("Monitor ziehen = verschieben · auf einen anderen ziehen = tauschen", "Drag a monitor to move it · drop it onto another to swap");
        text_in(ui, Rect::from_min_max(pos2(left.left() + 48.0, left.top()), left.max), t, 13.0, ui.visuals().text_color());
    }

    /// Bedienung eines Monitors im Modus „Anordnen“
    fn arrange_ui(&mut self, ui: &mut Ui, m: &Monitor, resp: &egui::Response) {
        if resp.clicked() || resp.drag_started() {
            self.sel = Sel::Monitor(m.key.clone());
            self.tab_profile = false;
        }
        if resp.drag_started() {
            self.moving = Some(Moving { key: m.key.clone(), start: self.profile.arranged(&self.profile.setup) });
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Move);
        }
        let Some(d) = self.moving.as_ref().filter(|d| d.key == m.key) else { return };
        let (Some(pos), Some(from), Some(i)) = (ui.input(|i| i.pointer.latest_pos()), ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()), d.start.iter().position(|o| o.key == m.key)) else {
            if !resp.dragged() {
                self.moving = None;
            }
            return;
        };
        let k = self.view.0;
        let onto = self.canvas.iter().position(|(o, r)| *o != m.key && r.contains(pos));
        let mut v = d.start.clone();
        if resp.dragged() {
            v[i].x += ((pos.x - from.x) / k).round() as i32;
            v[i].y += ((pos.y - from.y) / k).round() as i32;
            if onto.is_none() && !ui.input(|i| i.modifiers.shift) {
                geometry::snap(&mut v, i, (9.0 / k) as f64);
            }
            if let Some(j) = onto {
                let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::unique("tausch")));
                p.rect(self.canvas[j].1, 3.0, accent(ui).gamma_multiply(0.3), Stroke::new(3.0, accent(ui)), StrokeKind::Inside);
            }
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            self.profile.arrange(&v);
            return;
        }
        // Losgelassen: `profile` enthält die zuletzt gezeigte Lage
        if let Some(j) = onto {
            geometry::swap(&mut v, i, j);
        } else {
            v = self.profile.arranged(&self.profile.setup);
            geometry::separate(&mut v, i);
        }
        self.moving = None;
        self.profile.arrange(&v);
    }

    /// Gruppe „Anordnung“ in den Eigenschaften eines Monitors
    fn arrange_props(&mut self, ui: &mut Ui, key: &str) {
        let mut v = self.profile.arranged(&self.profile.setup);
        let Some(i) = v.iter().position(|m| m.key == key).filter(|_| v.len() > 1) else { return };
        let before = v.clone();
        group(ui, t!("Virtuelle Anordnung", "Virtual arrangement"), |ui| {
            let dirs = [((-1, 0), t!("Nach links", "Move left")), ((1, 0), t!("Nach rechts", "Move right")), ((0, -1), t!("Nach oben", "Move up")), ((0, 1), t!("Nach unten", "Move down"))];
            let near: Vec<_> = dirs.into_iter().filter_map(|(d, l)| geometry::neighbour(&before, i, d).map(|j| (j, l))).collect();
            if !near.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for (j, l) in near {
                        if ui.button(l).on_hover_text(tf!("Mit „{}“ tauschen", "Swap with “{}”", before[j].name)).clicked() {
                            geometry::swap(&mut v, i, j);
                        }
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.label("X");
                ui.add(egui::DragValue::new(&mut v[i].x).suffix(" px"));
                ui.add_space(8.0);
                ui.label("Y");
                ui.add(egui::DragValue::new(&mut v[i].y).suffix(" px"));
            });
            hint(ui, t!("Gilt nur für das Gesamtbild in WandWerk. Die Anordnung in Windows (Mausweg, Fenster) bleibt, wie sie ist.", "Only affects the spanning picture in WandWerk. The arrangement in Windows (mouse, windows) stays as it is."));
            if ui.button(t!("Windows-Anzeigeeinstellungen …", "Windows display settings …")).clicked() {
                desktop::open("ms-settings:display");
            }
        });
        if v != before {
            self.profile.arrange(&v);
        }
        self.size_group(ui);
    }

    /// Gruppe „Echte Größe“: Gesamtbild nach Zentimetern statt nach Pixeln verteilen
    fn size_group(&mut self, ui: &mut Ui) {
        let mut change = None;
        group(ui, t!("Echte Größe", "Real size"), |ui| {
            let mut on = self.profile.real_size;
            if ui.checkbox(&mut on, t!("Bildschirmgrößen berücksichtigen", "Take screen sizes into account")).changed() {
                self.profile.resize(|p| p.real_size = on);
            }
            hint(ui, t!("Das Gesamtbild läuft dann auch zwischen Monitoren mit verschiedener Pixeldichte (z. B. 4K neben Full HD) gleich groß weiter.", "The spanning picture then keeps its size even between monitors with different pixel densities (e.g. 4K next to Full HD)."));
            if !on {
                return;
            }
            for (i, m) in self.profile.setup.iter().enumerate() {
                ui.horizontal(|ui| {
                    let mut v = m.inch;
                    let d = egui::DragValue::new(&mut v).range(0.0..=120.0).speed(0.1).max_decimals(1).custom_formatter(|v, _| if v < 5.0 { t!("unbekannt", "unknown").into() } else { format!("{v:.1}″").replace('.', t!(",", ".")) }).custom_parser(|s| s.trim_end_matches(['″', '"', ' ']).replace(',', ".").parse().ok());
                    if ui.add(d).on_hover_text(t!("Bilddiagonale in Zoll; 0 = Angabe des Monitors verwenden", "Screen diagonal in inches; 0 = use what the monitor reports")).changed() {
                        change = Some((m.key.clone(), v));
                    }
                    ui.add(egui::Label::new(small(&format!("{} · {}", i + 1, m.name))).truncate());
                });
            }
            if self.profile.setup.iter().any(|m| m.inch < 5.0) {
                hint(ui, t!("Unbekannte Größen bitte eintragen (Diagonale in Zoll); sonst zählt der Monitor wie der Hauptmonitor.", "Please enter unknown sizes (diagonal in inches); otherwise the monitor counts like the primary one."));
            }
        });
        if let Some((key, v)) = change {
            // Zwischenstände beim Tippen (unter 5 Zoll) gelten als „nicht eingetragen“
            let v = if v < 5.0 {
                self.settings.inches.remove(&key);
                self.detected.get(&key).copied().unwrap_or(0.0)
            } else {
                self.settings.inches.insert(key.clone(), v);
                v
            };
            self.monitors.iter_mut().filter(|m| m.key == key).for_each(|m| m.inch = v);
            self.profile.resize(|p| p.setup.iter_mut().filter(|m| m.key == key).for_each(|m| m.inch = v));
        }
    }

    /// Hintergrund, Bildebenen und Rahmen eines Monitors in `screen` zeichnen.
    /// Gibt die Lage der Bilder zurück (für Interaktion). `empty_hint`: Platzhalter bei leerem Monitor.
    #[allow(clippy::too_many_arguments)]
    fn paint_monitor_content(&mut self, ui: &mut Ui, p: &egui::Painter, m: &Monitor, mons: &[Monitor], screen: Rect, scale: f32, empty_hint: bool) -> Vec<(usize, R, R)> {
        let v = ui.visuals().clone();
        let layers: Vec<(usize, Layer)> = self.profile.layers.iter().cloned().enumerate().filter(|(_, l)| l.covers(&m.key)).collect();
        let b = self.profile.background;
        p.rect_filled(screen, 2.0, if layers.is_empty() { blend(v.panel_fill, v.text_color(), 0.08) } else { Color32::from_rgb(b[0], b[1], b[2]) });
        let mut geo: Vec<(usize, R, R)> = vec![];
        for (i, l) in &layers {
            let Some(a) = geometry::layer_area(l, m, mons, self.profile.bezel) else { continue };
            // Rahmen beim Einzelbild: Bild nach innen rücken. Beim Gesamtbild läuft das Bild
            // durch; der Rahmen liegt um den Monitor (je Monitor eigen).
            let span = l.is_span();
            let mf = l.frame_for(&m.key);
            let af = if !span && l.frame > 0 {
                let f = l.frame as f64;
                R::new(a.x + f, a.y + f, (a.w - 2.0 * f).max(1.0), (a.h - 2.0 * f).max(1.0))
            } else {
                a
            };
            let clip = to_rect(a, screen, scale).intersect(screen);
            if l.fill {
                // Farbfläche statt Foto
                let r = to_rect(af, screen, scale).intersect(screen);
                paint_fill_preview(&p.with_clip_rect(clip), r, l.frame_a, l.frame_b, l.frame_grad, l.frame_vert);
                geo.push((*i, af, af));
            } else {
                let found = match self.found.get(*i) {
                    Some(Ok(f)) if l.folder => Some(f.path.clone()),
                    Some(Err(e)) => {
                        let e = e.clone();
                        note(ui, clip, &e, err_color(true));
                        continue;
                    }
                    _ if l.folder => None,
                    _ => Some(PathBuf::from(&l.path)),
                };
                let Some(path) = found else { continue };
                if l.backdrop()
                    && let Thumb::Ready { tex, size, .. } = self.thumb(&path, l.turns, l.mirror, true, l.adj)
                {
                    paint_layer(&p.with_clip_rect(clip), tex, (size.0 as f64, size.1 as f64), af, scale, &render::behind(l), screen, Color32::from_gray(l.light()));
                }
                match self.thumb(&path, l.turns, l.mirror, false, l.adj) {
                    Thumb::Ready { tex, size, .. } => {
                        let img = (size.0 as f64, size.1 as f64);
                        geo.push((*i, geometry::place(img, af, l), af));
                        paint_layer(&p.with_clip_rect(clip), tex, img, af, scale, l, screen, Color32::from_gray(l.light()));
                    }
                    Thumb::Loading => {
                        ui.put(Rect::from_center_size(clip.center(), Vec2::splat(26.0)), egui::Spinner::new());
                    }
                    Thumb::Failed(e) => {
                        let e = e.clone();
                        note(ui, clip, &e, err_color(true));
                    }
                }
            }
            if span {
                if mf.frame > 0 {
                    let inner = screen.shrink(mf.frame as f32 * scale);
                    paint_frame_preview(&p.with_clip_rect(clip.intersect(screen)), screen, inner, mf.frame_a, mf.frame_b, mf.frame_grad, mf.frame_vert, mf.round as f32 * scale, mf.shadow as f32 * scale);
                }
            } else if l.frame > 0 {
                paint_frame_preview(&p.with_clip_rect(clip), to_rect(a, screen, scale), to_rect(af, screen, scale), l.frame_a, l.frame_b, l.frame_grad, l.frame_vert, l.frame_round as f32 * scale, l.frame_shadow as f32 * scale);
            }
        }
        if self.settings.zone_lines
            && let Some(zs) = self.zones.get(&m.key)
        {
            let c = self.settings.zone_color;
            let col = Color32::from_rgb(c[0], c[1], c[2]);
            let tw = if self.settings.zone_width == 0 {
                (scale * m.w as f32 / 500.0).clamp(1.0, 4.0)
            } else {
                (self.settings.zone_width as f32 * scale).max(1.0)
            };
            for z in zs {
                let r = Rect::from_min_size(screen.min + vec2(z[0] * screen.width(), z[1] * screen.height()), vec2(z[2] * screen.width(), z[3] * screen.height()));
                p.rect_stroke(r, 0.0, Stroke::new(tw, col), StrokeKind::Inside);
            }
        }
        // Monitor-Splitting: Teilbereiche als feines Raster, leere Felder mit Bild-Symbol
        let split = self.profile.splits.get(&m.key).copied().unwrap_or([1, 1]);
        if let Some(areas) = self.profile.split_areas.get(&m.key) {
            // Freie Bereiche (aus FancyZones): Umrisse und leere Felder markieren
            let gc = v.weak_text_color();
            for a in areas {
                let r = Rect::from_min_size(screen.min + vec2(a[0] * screen.width(), a[1] * screen.height()), vec2(a[2] * screen.width(), a[3] * screen.height()));
                p.rect_stroke(r.shrink(0.5), 0.0, Stroke::new(1.0, gc), StrokeKind::Inside);
                if empty_hint {
                    let used = layers.iter().any(|(_, l)| !l.is_span() && same_area(l.area, *a));
                    if !used {
                        icons::paint(p, Rect::from_center_size(r.center(), Vec2::splat(18.0)), Icon::Picture, gc);
                    }
                }
            }
        } else if split[0] as u16 * split[1] as u16 > 1 {
            let gc = v.weak_text_color();
            for i in 1..split[0] {
                let x = screen.left() + screen.width() * i as f32 / split[0] as f32;
                p.line_segment([pos2(x, screen.top()), pos2(x, screen.bottom())], Stroke::new(1.0, gc));
            }
            for j in 1..split[1] {
                let y = screen.top() + screen.height() * j as f32 / split[1] as f32;
                p.line_segment([pos2(screen.left(), y), pos2(screen.right(), y)], Stroke::new(1.0, gc));
            }
            if empty_hint {
                for cell in split_regions(split[0], split[1]) {
                    let used = layers.iter().any(|(_, l)| !l.is_span() && same_area(l.area, cell));
                    if !used {
                        let cc = screen.min + vec2((cell[0] + cell[2] / 2.0) * screen.width(), (cell[1] + cell[3] / 2.0) * screen.height());
                        icons::paint(p, Rect::from_center_size(cc, Vec2::splat(18.0)), Icon::Picture, gc);
                    }
                }
            }
        } else if empty_hint && layers.is_empty() {
            let c = screen.center();
            icons::paint(p, Rect::from_center_size(c - vec2(0.0, 18.0), Vec2::splat(28.0)), Icon::Picture, v.weak_text_color());
            let g = p.layout(t!("Bild hierher ziehen", "Drag a picture here").into(), FontId::proportional(13.0), v.weak_text_color(), screen.width() - 12.0);
            p.galley(c + vec2(-g.size().x / 2.0, 6.0), g, v.weak_text_color());
        }
        geo
    }

    fn monitor_ui(&mut self, ui: &mut Ui, m: &Monitor, mons: &[Monitor], screen: Rect, nr: usize) {
        let v = ui.visuals().clone();
        let id = Id::unique(("monitor", &m.key));
        let resp = ui.interact(screen, id, Sense::click_and_drag());
        let scale = screen.width() / m.w as f32;
        let p = ui.painter().clone();
        // Gehäuse
        p.rect_filled(screen.expand(4.0), 6.0, if v.dark_mode { Color32::from_rgb(0x0c, 0x0c, 0x0c) } else { Color32::from_rgb(0x3a, 0x3a, 0x3a) });
        let geo = self.paint_monitor_content(ui, &p, m, mons, screen, scale, true);
        if self.show_zones() {
            for (n, z) in self.zones.get(&m.key).into_iter().flatten().enumerate() {
                let r = Rect::from_min_size(screen.min + vec2(z[0], z[1]) * screen.size(), vec2(z[2], z[3]) * screen.size());
                p.rect(r.shrink(1.0), 3.0, Color32::from_black_alpha(30), Stroke::new(1.0, Color32::from_white_alpha(150)), StrokeKind::Inside);
                p.text(r.left_top() + vec2(8.0, 5.0), egui::Align2::LEFT_TOP, (n + 1).to_string(), FontId::proportional(12.0), Color32::from_white_alpha(200));
            }
        }
        // Beschriftung
        let l = format!("{} · {} · {} × {}", nr + 1, m.name, m.w, m.h);
        let lr = Rect::from_min_max(pos2(screen.left(), screen.bottom() + 8.0), pos2(screen.right(), screen.bottom() + 26.0));
        text_in(ui, lr, &l, 12.0, v.weak_text_color());
        let left = self.identify.map_or(Duration::ZERO, |t| IDENTIFY.saturating_sub(t.elapsed()));
        if !left.is_zero() {
            ui.ctx().request_repaint_after(left);
        }
        if self.arranging || !left.is_zero() {
            let s = (screen.width().min(screen.height()) * 0.4).clamp(24.0, 96.0);
            let b = Rect::from_center_size(screen.center(), Vec2::splat(s));
            p.rect_filled(b, s / 8.0, if left.is_zero() { Color32::from_black_alpha(170) } else { Color32::from_rgb(0x00, 0x5f, 0xb8) });
            p.text(b.center(), egui::Align2::CENTER_CENTER, (nr + 1).to_string(), FontId::new(s * 0.62, semi()), Color32::WHITE);
        }
        if self.arranging {
            return self.arrange_ui(ui, m, &resp);
        }

        // Bedienung
        let at = |p: Pos2| (p - screen.min) / screen.size();
        if (resp.clicked() || resp.drag_started() || resp.secondary_clicked())
            && let Some(pos) = resp.interact_pointer_pos()
        {
            // Beim Ziehen zählt, wo angefasst wurde
            let pos = if resp.drag_started() { ui.input(|i| i.pointer.press_origin()).unwrap_or(pos) } else { pos };
            self.sel = match self.layer_at(&m.key, at(pos)) {
                Some(i) => Sel::Layer(i),
                None => Sel::Monitor(m.key.clone()),
            };
            self.tab_profile = false;
            if resp.drag_started() && ui.input(|i| i.modifiers.command) && let Sel::Layer(i) = self.sel {
                egui::DragAndDrop::set_payload(ui.ctx(), Drag::Layer(i));
            }
        }
        let active = match self.sel {
            Sel::Layer(i) => geo.iter().find(|g| g.0 == i).copied(),
            _ => None,
        };
        let moving_layer = egui::DragAndDrop::has_any_payload(ui.ctx());
        if resp.dragged() && !moving_layer && let Some((i, dst, a)) = active {
            let d = resp.drag_delta() / scale;
            let l = &mut self.profile.layers[i];
            l.align = geometry::drag(l.align, dst, a, (d.x as f64, d.y as f64));
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if resp.hovered() && !moving_layer {
            if self.profile.layers.iter().any(|l| l.covers(&m.key)) {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }
            let s = ui.input(|i| i.smooth_scroll_delta().y);
            if s != 0.0
                && let Some(i) = resp.hover_pos().and_then(|p| self.layer_at(&m.key, at(p)))
            {
                self.sel = Sel::Layer(i);
                let l = &mut self.profile.layers[i];
                l.zoom = (l.zoom * (s / 400.0).exp()).clamp(0.1, 5.0);
            }
        }
        if resp.double_clicked() && let Some((i, ..)) = active {
            let l = &mut self.profile.layers[i];
            (l.align, l.zoom) = ([0.0; 2], 1.0);
        }
        resp.context_menu(|ui| self.monitor_menu(ui, &m.key));
    }

    /// Einen (z. B. Phantom-)Monitor ausblenden
    fn ignore_monitor(&mut self, key: &str) {
        // Name aus der Live-Liste oder dem Profil holen; notfalls den Schlüssel nehmen – nie abbrechen
        let name = self
            .all_mons
            .iter()
            .chain(self.profile.setup.iter())
            .find(|m| m.key == key)
            .map(|m| m.name.clone())
            .unwrap_or_else(|| key.to_string());
        self.settings.ignored.insert(key.to_string(), name.clone());
        self.save_settings();
        if self.sel == Sel::Monitor(key.to_string()) {
            self.sel = Sel::None;
        }
        // Sofort aus Live-Liste und Vorschau nehmen, auch wenn der Monitor nur im Profil steht
        self.monitors.retain(|m| m.key != key);
        self.detected = self.monitors.iter().map(|m| (m.key.clone(), m.inch)).collect();
        self.profile.drop_monitor(key);
        self.follow_geometry();
        self.pending = Some(Instant::now());
        self.say(tf!("Monitor „{name}“ ausgeblendet – wieder einblenden unter Einstellungen", "Monitor “{name}” hidden – show it again under Settings"));
    }
    /// Einen ausgeblendeten Monitor wieder anzeigen
    fn show_monitor(&mut self, key: &str) {
        self.settings.ignored.remove(key);
        self.save_settings();
        self.reselect_monitors();
    }
    /// Monitorliste neu aus allen gemeldeten Monitoren und der Ignorierliste aufbauen
    fn reselect_monitors(&mut self) {
        self.monitors = self.all_mons.iter().filter(|m| !self.settings.ignored.contains_key(&m.key)).cloned().collect();
        self.detected = self.monitors.iter().map(|m| (m.key.clone(), m.inch)).collect();
        for m in &mut self.monitors {
            m.inch = self.settings.inches.get(&m.key).copied().unwrap_or(m.inch);
        }
        self.auto_select();
    }
    fn monitor_menu(&mut self, ui: &mut Ui, key: &str) {
        ui.set_min_width(230.0);
        let target = Some(self.selected_target().unwrap_or(Drop::Area(key.to_string(), FULL)));
        if ui.button(t!("Bild wählen …", "Choose picture …")).clicked() {
            self.pick(false, target.clone());
        }
        if ui.button(t!("Ordner als Diashow wählen …", "Choose folder as slideshow …")).clicked() {
            self.pick(true, target.clone());
        }
        if ui.button(t!("Farbfläche …", "Color area …")).on_hover_text(t!("Eine Farbe oder einen Verlauf statt eines Fotos zeigen", "Show a color or gradient instead of a photo")).clicked() {
            if let Some(t) = target {
                self.add_fill(t);
            }
            ui.close();
        }
        if ui.button(t!("Collage aus Bildern …", "Collage from pictures …")).on_hover_text(t!("Mehrere Bilder als Raster auf diesem Monitor", "Several pictures as a grid on this monitor")).clicked() {
            let paths = rfd::FileDialog::new().add_filter(t!("Bilder", "Pictures"), render::EXTENSIONS).pick_files().unwrap_or_default();
            let v = self.usable(paths);
            let imgs: Vec<PathBuf> = v.into_iter().filter(|(_, f)| !f).map(|(p, _)| p).collect();
            if imgs.len() >= 2 {
                self.collage(key, imgs);
            } else {
                self.say(t!("Mindestens zwei Bilder für eine Collage wählen", "Pick at least two pictures for a collage"));
            }
            ui.close();
        }
        if ui.button(t!("In Echtgröße ansehen", "View at real size")).on_hover_text(t!("Zeigt diesen Monitor groß, wie das Bild wirklich aussieht", "Shows this monitor large, how the picture really looks")).clicked() {
            self.big_preview = Some(key.to_string());
            ui.close();
        }
        let has_areas = self.profile.split_areas.contains_key(key);
        let cur = if has_areas { [0, 0] } else { self.profile.splits.get(key).copied().unwrap_or([1, 1]) };
        let zone_count = self.zones.get(key).map_or(0, |z| z.len());
        ui.menu_button(t!("Monitor teilen ▸", "Split monitor ▸"), |ui| {
            ui.set_min_width(190.0);
            hint(ui, t!("Teilt den Monitor in virtuelle Bereiche – jeder nimmt ein eigenes Bild auf.", "Splits the monitor into virtual areas – each takes its own picture."));
            let opts: [(&str, [u8; 2]); 6] = [
                (t!("Nicht teilen", "Do not split"), [1, 1]),
                (t!("2 nebeneinander", "2 side by side"), [2, 1]),
                (t!("3 nebeneinander", "3 side by side"), [3, 1]),
                (t!("2 übereinander", "2 stacked"), [1, 2]),
                (t!("2 × 2", "2 × 2"), [2, 2]),
                (t!("3 × 2", "3 × 2"), [3, 2]),
            ];
            for (label, sp) in opts {
                if ui.selectable_label(cur == sp, label).clicked() {
                    self.set_split(key, sp);
                    ui.close();
                }
            }
            ui.separator();
            let label = if zone_count > 1 {
                tf!("Aus FancyZones übernehmen ({})", "Adopt from FancyZones ({})", zone_count)
            } else {
                t!("Aus FancyZones übernehmen", "Adopt from FancyZones").to_string()
            };
            let label = if has_areas { format!("✓ {label}") } else { label };
            let r = ui.add_enabled(zone_count > 1, egui::Button::new(label));
            if r.on_hover_text(t!("Übernimmt die FancyZones-Zonen dieses Monitors als deckungsgleiche Teilbereiche.", "Adopts this monitor's FancyZones zones as matching split areas.")).clicked() {
                self.split_from_zones(key);
                ui.close();
            }
            if zone_count <= 1 {
                hint(ui, t!("Keine FancyZones-Zonen für diesen Monitor gefunden.", "No FancyZones zones found for this monitor."));
            }
        });
        if let Sel::Layer(i) = self.sel
            && i < self.profile.layers.len()
        {
            ui.separator();
            if !self.profile.layers[i].is_span() && ui.button(t!("Über alle Monitore spannen", "Span across all monitors")).clicked() {
                self.make_span(i);
            }
            if ui.button(t!("Auf alle Monitore kopieren", "Copy to all monitors")).clicked() {
                self.copy_to_all(i);
            }
            if menu_item(ui, t!("Entfernen", "Remove"), t!("Entf", "Del")).clicked() {
                self.remove_layer(i);
            }
        }
        if self.profile.setup.len() > 1 {
            ui.separator();
            if ui.button(t!("Diesen Monitor ausblenden", "Hide this monitor"))
                .on_hover_text(t!("Für Phantom-Monitore, die Windows meldet, obwohl keiner angeschlossen ist. Wiederherstellen unter Einstellungen.", "For phantom monitors Windows reports although none is connected. Restore under Settings."))
                .clicked()
            {
                self.ignore_monitor(key);
                ui.close();
            }
        }
    }

    /// Mehrere Bilder als Raster-Collage auf einen Monitor legen.
    fn collage(&mut self, key: &str, paths: Vec<PathBuf>) {
        if paths.len() < 2 {
            return;
        }
        for p in paths.iter().rev() {
            self.remember(p, false);
        }
        // Vorhandene Einzelbilder/Teilbereiche dieses Monitors entfernen
        self.profile.layers.retain(|o| o.is_span() || o.monitor != key);
        let n = paths.len();
        let cols = (n as f32).sqrt().ceil() as usize;
        let rows = n.div_ceil(cols);
        let mut first = None;
        for (idx, p) in paths.iter().enumerate() {
            let r = idx / cols;
            let c = idx % cols;
            // Letzte Reihe auf die volle Breite strecken, damit keine Lücken bleiben
            let in_row = if r == rows - 1 { n - cols * (rows - 1) } else { cols };
            let (cw, ch) = (1.0 / in_row as f32, 1.0 / rows as f32);
            let area = [c as f32 * cw, r as f32 * ch, cw, ch];
            let k = self.profile.place(Layer { monitor: key.to_string(), area, path: p.display().to_string(), ..Default::default() });
            first.get_or_insert(k);
        }
        if let Some(k) = first {
            self.sel = Sel::Layer(k);
            self.tab_profile = false;
        }
        self.found.clear();
    }

    /// Farbfläche (Vollton/Verlauf) auf einen Monitor oder über alle legen.
    /// Monitor in cols×rows Teilbereiche aufteilen (1×1 = keine Teilung mehr)
    fn set_split(&mut self, key: &str, sp: [u8; 2]) {
        // Ein Raster ersetzt eine etwaige freie (FancyZones-)Aufteilung
        self.profile.split_areas.remove(key);
        if sp[0] as u16 * sp[1] as u16 <= 1 {
            self.profile.splits.remove(key);
        } else {
            // Ein vorhandenes Vollbild in den ersten Teilbereich schieben, damit es nicht alles überdeckt
            let first = split_regions(sp[0], sp[1])[0];
            for l in &mut self.profile.layers {
                if !l.is_span() && l.monitor == key && same_area(l.area, FULL) {
                    l.area = first;
                }
            }
            self.profile.splits.insert(key.to_string(), sp);
        }
        self.found.clear();
    }

    /// Teilbereiche aus den FancyZones-Zonen des Monitors übernehmen (deckungsgleich)
    fn split_from_zones(&mut self, key: &str) {
        let Some(zones) = self.zones.get(key).filter(|z| z.len() > 1).cloned() else {
            self.say(t!("Für diesen Monitor sind keine FancyZones-Zonen vorhanden.", "No FancyZones zones are available for this monitor."));
            return;
        };
        self.profile.splits.remove(key);
        // Ein vorhandenes Vollbild in die erste Zone schieben, damit es nicht alles überdeckt
        if let Some(first) = zones.first() {
            for l in &mut self.profile.layers {
                if !l.is_span() && l.monitor == key && same_area(l.area, FULL) {
                    l.area = *first;
                }
            }
        }
        self.profile.split_areas.insert(key.to_string(), zones);
        self.found.clear();
    }

    fn add_fill(&mut self, target: Drop) {
        let col = [40, 70, 120];
        let l = match target {
            Drop::Span => Layer { monitor: String::new(), members: vec![], fill: true, frame_a: col, frame_b: [10, 20, 40], area: FULL, ..Default::default() },
            Drop::Area(k, area) => Layer { monitor: k, fill: true, frame_a: col, frame_b: [10, 20, 40], area, ..Default::default() },
        };
        let n = self.profile.place(l);
        self.sel = Sel::Layer(n);
        self.tab_profile = false;
        self.found.clear();
    }

    fn make_span(&mut self, i: usize) {
        let l = self.profile.layers.remove(i);
        let n = self.profile.place(Layer { monitor: String::new(), area: FULL, align: [0.0; 2], ..l });
        self.sel = Sel::Layer(n);
    }

    fn copy_to_all(&mut self, i: usize) {
        let l = self.profile.layers[i].clone();
        if l.is_span() {
            self.profile.layers.remove(i);
        }
        for m in self.profile.setup.clone() {
            if m.key != l.monitor {
                self.profile.place(Layer { monitor: m.key, members: vec![], ..l.clone() });
            }
        }
        self.sel = Sel::None;
    }

    fn remove_layer(&mut self, i: usize) {
        if i < self.profile.layers.len() {
            self.profile.layers.remove(i);
            self.found.clear();
        }
        self.sel = Sel::None;
    }

    fn outline_selection(&self, ui: &Ui, mons: &[Monitor]) {
        let st = Stroke::new(2.5, accent(ui));
        // Beim Pro-Monitor-Rahmen nur den gewählten Monitor hervorheben, die übrigen abblenden
        if let (Some(fk), Sel::Layer(i)) = (&self.frame_mon, &self.sel)
            && let Some(l) = self.profile.layers.get(*i)
            && l.is_span()
            && l.covers(fk)
            && (l.frame > 0 || !l.mon_frames.is_empty())
        {
            for (k, r) in &self.canvas {
                if !l.covers(k) {
                    continue;
                }
                if k == fk {
                    ui.painter().rect_stroke(r.expand(2.0), 4.0, Stroke::new(3.0, accent(ui)), StrokeKind::Middle);
                } else {
                    ui.painter().rect_filled(*r, 2.0, Color32::from_black_alpha(120));
                }
            }
            return;
        }
        for (m, (k, r)) in self.profile.setup.iter().zip(&self.canvas) {
            let hit = match &self.sel {
                Sel::Monitor(s) if s == k => Some(r.expand(2.0)),
                Sel::Layer(i) => self.profile.layers.get(*i).and_then(|l| {
                    let a = geometry::layer_area(l, m, mons, self.profile.bezel)?;
                    Some(if l.is_full() { r.expand(2.0) } else { to_rect(a, *r, r.width() / m.w as f32) })
                }),
                _ => None,
            };
            if let Some(h) = hit {
                ui.painter().rect_stroke(h, 4.0, st, StrokeKind::Middle);
            }
        }
    }

    /// Ablagefläche unter den Monitoren: ein Bild über alle
    fn span_strip(&mut self, ui: &mut Ui) {
        let r = self.span_rect;
        let v = ui.visuals().clone();
        let resp = ui.interact(r, Id::unique("gesamtbild"), Sense::click());
        let cur = self.profile.layers.iter().position(|l| l.is_span());
        let on = cur.is_some_and(|i| self.sel == Sel::Layer(i));
        ui.painter().rect(r, 8.0, surface(ui), Stroke::new(if on { 2.0 } else { 1.0 }, if on || resp.hovered() { accent(ui) } else { v.widgets.noninteractive.bg_stroke.color }), StrokeKind::Inside);
        icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 26.0, r.center().y), Vec2::splat(20.0)), Icon::Span, accent(ui));
        let t = match cur {
            Some(i) => tf!("Gesamtbild: {}", "Spanning picture: {}", self.profile.layers[i].file_name()),
            None => t!("Hier ablegen = ein Bild über alle Monitore", "Drop here = one picture across all monitors").to_string(),
        };
        text_in(ui, Rect::from_min_max(pos2(r.left() + 48.0, r.top()), pos2(r.right() - 12.0, r.bottom())), &t, 13.5, v.text_color());
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            match cur {
                Some(i) => {
                    self.sel = Sel::Layer(i);
                    self.tab_profile = false;
                }
                None => self.pick(false, Some(Drop::Span)),
            }
        }
    }

    /// Mausposition, auch während aus dem Explorer gezogen wird
    fn pointer(&self) -> Option<Pos2> {
        let c = &self.out.ctx;
        if let (Some((x, y)), Some(inner)) = (desktop::cursor(), c.input(|i| i.viewport().inner_rect)) {
            return Some(pos2(x as f32, y as f32) / c.pixels_per_point() - inner.min.to_vec2());
        }
        c.pointer_hover_pos().or_else(|| c.pointer_interact_pos())
    }

    fn drag_and_drop(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !dropped.is_empty() {
            let target = self.pointer().and_then(|p| self.drop_at(p));
            let v = self.usable(dropped);
            let n = v.len();
            self.put(v, target.clone());
            if target.is_none() && n > 0 {
                self.say(t!("Zu den Bildern hinzugefügt", "Added to the pictures"));
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            return;
        }
        let files = ctx.input(|i| !i.raw.hovered_files.is_empty());
        let payload = egui::DragAndDrop::payload::<Drag>(&ctx);
        if !files && payload.is_none() {
            return;
        }
        if files {
            // Windows meldet während des Ziehens keine Mausbewegung – selbst nachsehen
            ctx.request_repaint_after(Duration::from_millis(30));
        }
        let Some(pos) = self.pointer() else { return };
        let target = self.drop_at(pos);
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::unique("ziel")));
        let (st, fill) = (Stroke::new(3.0, accent(ui)), accent(ui).gamma_multiply(0.22));
        match &target {
            Some(Drop::Span) => {
                for (_, r) in &self.canvas {
                    p.rect(*r, 3.0, fill, st, StrokeKind::Inside);
                }
                p.rect(self.span_rect, 8.0, fill, st, StrokeKind::Inside);
            }
            Some(Drop::Area(k, a)) => {
                if let Some((_, r)) = self.canvas.iter().find(|c| c.0 == *k) {
                    let z = Rect::from_min_size(r.min + vec2(a[0], a[1]) * r.size(), vec2(a[2], a[3]) * r.size());
                    p.rect(z, 3.0, fill, st, StrokeKind::Inside);
                }
            }
            None => {}
        }
        let Some(d) = payload else { return };
        ctx.set_cursor_icon(CursorIcon::Grabbing);
        let name = match &*d {
            Drag::Library(i) => self.settings.library.get(*i).map(|l| Path::new(&l.path).file_name().unwrap_or_default().to_string_lossy().into_owned()),
            Drag::Layer(i) => self.profile.layers.get(*i).map(|l| l.file_name()),
            Drag::Path(p) => Some(p.file_name().unwrap_or_default().to_string_lossy().into_owned()),
        }
        .unwrap_or_default();
        let g = p.layout_no_wrap(name, FontId::proportional(13.0), ui.visuals().strong_text_color());
        let r = Rect::from_min_size(pos + vec2(14.0, 10.0), g.size() + vec2(16.0, 10.0));
        p.rect(r, 6.0, surface(ui), Stroke::new(1.0, accent(ui)), StrokeKind::Inside);
        p.galley(r.min + vec2(8.0, 5.0), g, Color32::WHITE);
        if ctx.input(|i| i.pointer.any_released()) {
            egui::DragAndDrop::clear_payload(&ctx);
            let Some(t) = target else { return };
            match &*d {
                Drag::Library(i) => {
                    if let Some(l) = self.settings.library.get(*i).cloned() {
                        self.put(vec![(l.path.into(), l.folder)], Some(t));
                    }
                }
                Drag::Layer(i) if *i < self.profile.layers.len() => self.move_layer(*i, t),
                Drag::Layer(_) => {}
                Drag::Path(p) => {
                    let folder = p.is_dir();
                    self.put(vec![(p.clone(), folder)], Some(t));
                }
            }
        }
    }

    /// Bild samt Einstellungen auf ein anderes Ziel legen; liegt dort schon eins, tauschen beide
    fn move_layer(&mut self, i: usize, to: Drop) {
        let old = self.profile.layers[i].clone();
        let (monitor, area) = match to {
            Drop::Span => (String::new(), FULL),
            Drop::Area(k, a) => (k, a),
        };
        if old.monitor == monitor && same_area(old.area, area) {
            return;
        }
        let other = self.profile.layers.iter().position(|l| l.monitor == monitor && same_area(l.area, area)).map(|j| self.profile.layers[j].clone());
        self.profile.layers.remove(i);
        self.profile.place(Layer { monitor: monitor.clone(), area, members: vec![], ..old.clone() });
        if let Some(o) = other {
            self.profile.place(Layer { monitor: old.monitor, area: old.area, members: old.members, ..o });
        }
        self.sel = self.profile.layers.iter().position(|l| l.monitor == monitor && same_area(l.area, area)).map_or(Sel::None, Sel::Layer);
    }

    // ---------- Eigenschaften (rechts) ----------

    fn props(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (on, l) in [(false, t!("Bild", "Picture")), (true, t!("Profil", "Profile"))] {
                let b = egui::Button::new(l).selected(self.tab_profile == on).min_size(vec2(90.0, 30.0));
                if ui.add(b).clicked() {
                    self.tab_profile = on;
                }
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.set_width(ui.available_width() - 6.0);
            if self.tab_profile {
                return self.profile_props(ui);
            }
            match self.sel.clone() {
                Sel::Layer(i) if i < self.profile.layers.len() => self.layer_props(ui, i),
                Sel::Monitor(k) => self.monitor_props(ui, &k),
                _ => {
                    group(ui, t!("So geht’s", "How it works"), |ui| {
                        for t in [
                            t!("• Bild auf einen Monitor ziehen – aus dem Explorer oder der Liste links.", "• Drag a picture onto a monitor – from Explorer or the list on the left."),
                            t!("• Bild im Monitor mit der Maus verschieben, Mausrad zoomt.", "• Move the picture inside the monitor with the mouse, the wheel zooms."),
                            t!("• Strg + Ziehen legt es auf einen anderen Monitor (tauscht).", "• Ctrl + drag moves it to another monitor (swaps)."),
                            t!("• Neben die Monitore oder auf die Leiste darunter gezogen, spannt es sich über alle.", "• Dropped beside the monitors or on the bar below it spans all of them."),
                            t!("• „Anordnen“ verschiebt und tauscht die virtuellen Monitore, „Identifizieren“ zeigt ihre Nummern.", "• “Arrange” moves and swaps the virtual monitors, “Identify” shows their numbers."),
                            t!("• Doppelklick setzt Position und Zoom zurück.", "• Double-click resets position and zoom."),
                        ] {
                            hint(ui, t);
                        }
                    });
                }
            }
        });
    }

    fn layer_props(&mut self, ui: &mut Ui, i: usize) {
        let l = self.profile.layers[i].clone();
        let found = self.found.get(i).cloned();
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
            ui.painter().rect_filled(r, 6.0, accent(ui).gamma_multiply(0.18));
            icons::paint(ui.painter(), r.shrink(8.0), if l.folder { Icon::Slides } else if l.is_span() { Icon::Span } else { Icon::Picture }, accent(ui));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add(egui::Label::new(RichText::new(l.file_name()).font(FontId::new(15.0, semi())).strong()).truncate()).on_hover_text(&l.path);
                let mon = self.profile.setup.iter().find(|m| m.key == l.monitor).map(|m| m.name.clone()).unwrap_or_default();
                let s = if l.is_span() {
                    t!("Gesamtbild über mehrere Monitore", "One picture across several monitors").to_string()
                } else if l.is_full() {
                    mon
                } else {
                    let nr = self.zones.get(&l.monitor).and_then(|z| z.iter().position(|z| same_area(*z, l.area)));
                    nr.map_or(tf!("{mon} · Teilbereich", "{mon} · part"), |n| format!("{mon} · Zone {}", n + 1))
                };
                ui.add(egui::Label::new(small(&s).weak()).truncate());
            });
        });
        if let Some(Err(e)) = &found {
            ui.colored_label(err_color(ui.visuals().dark_mode), e);
        }
        if l.folder {
            if let Some(Ok(f)) = &found {
                hint(ui, &tf!("{} Bilder, gerade: {}", "{} pictures, current: {}", f.count, f.path.file_name().unwrap_or_default().to_string_lossy()));
            }
            // Weitere Ordner in dieselbe Diashow mischen
            let mut rm = None;
            for (j, e) in self.profile.layers[i].extra.clone().iter().enumerate() {
                ui.horizontal(|ui| {
                    if icon_button(ui, Icon::Reset, t!("Ordner nicht mehr mischen", "Stop mixing this folder"), 24.0).clicked() {
                        rm = Some(j);
                    }
                    let name = Path::new(e).file_name().unwrap_or_default().to_string_lossy().into_owned();
                    ui.add(egui::Label::new(small(&format!("+ {name}")).weak()).truncate()).on_hover_text(e);
                });
            }
            if let Some(j) = rm {
                self.profile.layers[i].extra.remove(j);
                self.found.clear();
            }
            if ui.button(t!("Weiteren Ordner mischen …", "Mix another folder …")).clicked()
                && let Some(dir) = rfd::FileDialog::new().pick_folder()
            {
                let s = dir.display().to_string();
                if s != self.profile.layers[i].path && !self.profile.layers[i].extra.contains(&s) {
                    self.profile.layers[i].extra.push(s);
                    self.found.clear();
                }
            }
            // Eigener Wechseltakt dieser Diashow
            let mut own = self.profile.layers[i].interval > 0;
            ui.horizontal(|ui| {
                if ui.checkbox(&mut own, t!("Eigener Takt", "Own interval")).changed() {
                    self.profile.layers[i].interval = if own { self.profile.interval.max(1) } else { 0 };
                    self.found.clear();
                }
                if self.profile.layers[i].interval > 0 {
                    ui.add(egui::DragValue::new(&mut self.profile.layers[i].interval).range(1..=10080).speed(0.2).suffix(" min"));
                }
            });
            hint(ui, if self.profile.daily.is_some() {
                t!("Profil wechselt täglich zur festen Uhrzeit (Reiter „Profil“).", "Profile changes daily at a fixed time (“Profile” tab).")
            } else {
                t!("Ohne eigenen Takt gilt die Wechselzeit aus dem Reiter „Profil“.", "Without an own interval the time from the “Profile” tab applies.")
            });
            // Diashow anhalten: nur das aktuelle Bild behalten (ein Monitor fest, der Rest wechselt weiter)
            if let Some(Ok(f)) = self.found.get(i).cloned()
                && ui.button(t!("Dieses Bild behalten", "Keep this picture")).on_hover_text(t!("Diashow anhalten – nur dieses Bild bleibt auf diesem Monitor", "Stop the slideshow – only this picture stays on this monitor")).clicked()
            {
                self.profile.layers[i].path = f.path.display().to_string();
                self.profile.layers[i].folder = false;
                self.profile.layers[i].extra.clear();
                self.profile.layers[i].interval = 0;
                self.found.clear();
            }
        }
        // Ebene nach möglichen Änderungen oben neu einlesen, damit sie nicht überschrieben werden
        let l = self.profile.layers.get(i).cloned().unwrap_or(l);
        ui.horizontal(|ui| {
            let target = self.selected_target();
            if ui.button(t!("Bild …", "Picture …")).clicked() {
                self.pick(false, target.clone());
            }
            if ui.button(t!("Ordner …", "Folder …")).clicked() {
                self.pick(true, target);
            }
        });
        if l.is_span() {
            let over = |o: &Layer| !o.is_span() && l.covers(&o.monitor);
            let n = self.profile.setup.iter().filter(|m| self.profile.layers.iter().any(|o| over(o) && o.monitor == m.key)).count();
            if n > 0 {
                hint(ui, &tf!("Auf {n} Monitor(en) liegen eigene Bilder über dem Gesamtbild.", "{n} monitor(s) have their own pictures on top of the spanning picture."));
                if ui.button(t!("Einzelne Bilder entfernen", "Remove the single pictures")).clicked() {
                    self.profile.layers.retain(|o| !over(o));
                    self.found.clear();
                    self.sel = self.profile.layers.iter().position(|o| o.is_span()).map_or(Sel::None, Sel::Layer);
                    return;
                }
            }
        }
        // Nach einem neuen Bild zeigt die Auswahl schon auf die neue Ebene
        if self.sel != Sel::Layer(i) || self.profile.layers.get(i).is_none_or(|n| n.path != l.path) {
            return;
        }
        let mut l = l;
        if l.fill {
            group(ui, t!("Farbe", "Color"), |ui| {
                ui.horizontal(|ui| {
                    color_button(ui, "fill_a", &mut l.frame_a);
                    ui.checkbox(&mut l.frame_grad, t!("Farbverlauf", "Gradient"));
                    if l.frame_grad {
                        color_button(ui, "fill_b", &mut l.frame_b);
                    }
                });
                if l.frame_grad {
                    ui.horizontal(|ui| {
                        ui.label(t!("Richtung", "Direction"));
                        ui.selectable_value(&mut l.frame_vert, false, t!("waagerecht", "horizontal"));
                        ui.selectable_value(&mut l.frame_vert, true, t!("senkrecht", "vertical"));
                    });
                }
                hint(ui, t!("Farbfläche statt Foto – füllt den ganzen Bereich.", "A color area instead of a photo – fills the whole area."));
            });
        }
        if !l.fill {
        group(ui, t!("Anpassung", "Fit"), |ui| {
            combo(ui, "", &mut l.fit, &Fit::ALL, Fit::label);
            if l.fit.scalable() {
                let mut z = l.zoom * 100.0;
                slider(ui, "Zoom", &mut z, 10.0..=500.0, 100.0, true);
                // Nur echte Eingaben übernehmen, sonst entstehen Rundungs-„Änderungen“
                if (z - l.zoom * 100.0).abs() > 0.01 {
                    l.zoom = z / 100.0;
                }
            }
            ui.horizontal(|ui| {
                if icon_button(ui, Icon::Turn, t!("Um 90° drehen", "Rotate by 90°"), 30.0).clicked() {
                    l.turns = (l.turns + 1) % 4;
                }
                if icon_button(ui, Icon::Mirror, t!("Spiegeln", "Mirror"), 30.0).clicked() {
                    l.mirror = !l.mirror;
                }
                let mut s = vec![];
                if l.turns > 0 {
                    s.push(format!("{}°", l.turns as u32 * 90));
                }
                if l.mirror {
                    s.push(t!("gespiegelt", "mirrored").to_string());
                }
                ui.label(small(&s.join(", ")).weak());
            });
            let mut d = l.dim * 100.0;
            slider(ui, t!("Abdunkeln", "Darken"), &mut d, 0.0..=90.0, 0.0, false);
            if (d - l.dim * 100.0).abs() > 0.01 {
                l.dim = d / 100.0;
            }
            if matches!(l.fit, Fit::Contain | Fit::Original) {
                ui.checkbox(&mut l.blur, t!("Ränder mit unscharfem Bild füllen", "Fill the borders with the blurred picture"));
            }
            // Farbiger Rahmen um das Bild (beim Gesamtbild je Monitor einstellbar)
            let members: Vec<(String, String)> = if l.is_span() {
                self.profile.setup.iter().filter(|m| l.covers(&m.key)).map(|m| (m.key.clone(), m.name.clone())).collect()
            } else {
                Vec::new()
            };
            let per_mon = members.len() > 1;
            let framed_now = l.frame > 0 || l.mon_frames.iter().any(|f| f.frame > 0);
            let mut framed = framed_now;
            ui.checkbox(&mut framed, t!("Rahmen um das Bild", "Frame around the picture"));
            if framed != framed_now {
                if framed {
                    l.frame = 40;
                } else {
                    l.frame = 0;
                    l.mon_frames.clear();
                }
            }
            if l.frame > 0 || l.mon_frames.iter().any(|f| f.frame > 0) {
                let mut target: Option<String> = match &self.frame_mon {
                    Some(k) if per_mon && members.iter().any(|(mk, _)| mk == k) => Some(k.clone()),
                    _ => None,
                };
                if per_mon {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(t!("Rahmen für", "Frame for"));
                        if ui.selectable_label(target.is_none(), t!("Alle", "All")).clicked() {
                            self.frame_mon = None;
                            target = None;
                        }
                        for (k, name) in &members {
                            let short = name.rsplit([' ', '·']).next().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(name);
                            let own = l.mon_frames.iter().any(|f| &f.key == k && f.frame > 0);
                            let lab = if own { format!("{short} •") } else { short.to_string() };
                            if ui.selectable_label(target.as_deref() == Some(k.as_str()), lab).clicked() {
                                self.frame_mon = Some(k.clone());
                                target = Some(k.clone());
                            }
                        }
                    });
                }
                let mut fr = l.frame_for(target.as_deref().unwrap_or(""));
                let before = fr.clone();
                ui.horizontal(|ui| {
                    ui.label(t!("Breite", "Width"));
                    ui.add(egui::DragValue::new(&mut fr.frame).range(1..=2000).speed(0.5).suffix(" px"));
                    ui.add_space(6.0);
                    color_button(ui, "mf_a", &mut fr.frame_a);
                    ui.checkbox(&mut fr.frame_grad, t!("Farbverlauf", "Gradient"));
                    if fr.frame_grad {
                        color_button(ui, "mf_b", &mut fr.frame_b);
                    }
                });
                if fr.frame_grad {
                    ui.horizontal(|ui| {
                        ui.label(t!("Richtung", "Direction"));
                        ui.selectable_value(&mut fr.frame_vert, false, t!("waagerecht", "horizontal"));
                        ui.selectable_value(&mut fr.frame_vert, true, t!("senkrecht", "vertical"));
                    });
                }
                ui.horizontal(|ui| {
                    ui.label(t!("Ecken", "Corners"));
                    ui.add(egui::DragValue::new(&mut fr.round).range(0..=2000).speed(0.5).suffix(" px"));
                    ui.add_space(10.0);
                    ui.label(t!("Schatten", "Shadow"));
                    ui.add(egui::DragValue::new(&mut fr.shadow).range(0..=400).speed(0.5).suffix(" px"));
                });
                if fr != before {
                    match &target {
                        None => {
                            l.frame = fr.frame;
                            l.frame_a = fr.frame_a;
                            l.frame_b = fr.frame_b;
                            l.frame_grad = fr.frame_grad;
                            l.frame_vert = fr.frame_vert;
                            l.frame_round = fr.round;
                            l.frame_shadow = fr.shadow;
                            l.mon_frames.clear();
                        }
                        Some(k) => {
                            fr.key = k.clone();
                            if let Some(ex) = l.mon_frames.iter_mut().find(|m| &m.key == k) {
                                *ex = fr;
                            } else {
                                l.mon_frames.push(fr);
                            }
                        }
                    }
                }
                if per_mon && let Some(k) = target.clone() {
                    if l.mon_frames.iter().any(|m| m.key == k) && ui.button(t!("↺ wie „Alle“", "↺ like “All”")).clicked() {
                        l.mon_frames.retain(|m| m.key != k);
                    }
                    hint(ui, t!("Eigener Rahmen für diesen Monitor; „Alle“ setzt wieder alle gleich.", "Own frame for this monitor; “All” makes them equal again."));
                }
            }
        });
        group(ui, t!("Bildanpassungen", "Adjustments"), |ui| {
            let mut a = l.adj;
            let mut v = a.bright as f32;
            slider(ui, t!("Helligkeit", "Brightness"), &mut v, -100.0..=100.0, 0.0, false);
            a.bright = v.round() as i16;
            let mut v = a.contrast as f32;
            slider(ui, t!("Kontrast", "Contrast"), &mut v, -100.0..=100.0, 0.0, false);
            a.contrast = v.round() as i16;
            let mut v = a.saturate as f32;
            slider(ui, t!("Sättigung", "Saturation"), &mut v, -100.0..=100.0, 0.0, false);
            a.saturate = v.round() as i16;
            let mut v = a.vignette as f32;
            slider(ui, t!("Vignette", "Vignette"), &mut v, 0.0..=100.0, 0.0, false);
            a.vignette = v.round() as u8;
            ui.horizontal(|ui| {
                ui.label(t!("Tönung", "Tint"));
                color_button(ui, "tint", &mut a.tint);
                let mut v = a.tint_amt as f32;
                ui.spacing_mut().slider_width = (ui.available_width() - 70.0).max(40.0);
                modern_slider(ui, &mut v, 0.0..=100.0, false);
                ui.add_sized([44.0, 24.0], egui::DragValue::new(&mut v).range(0.0..=100.0).speed(0.5).fixed_decimals(0).suffix(" %"));
                a.tint_amt = v.round() as u8;
            });
            ui.horizontal(|ui| {
                if ui.button(t!("Graustufen", "Grayscale")).clicked() {
                    a.saturate = -100;
                }
                if !a.is_id() && ui.button(t!("Alles zurück", "Reset all")).clicked() {
                    a = Adj::default();
                }
            });
            l.adj = a;
        });
        group(ui, t!("Position", "Position"), |ui| {
            for (n, name) in [t!("Waagerecht", "Horizontal"), t!("Senkrecht", "Vertical")].into_iter().enumerate() {
                let mut p = (l.align[n] + 1.0) * 50.0;
                let before = p;
                slider(ui, name, &mut p, 0.0..=100.0, 50.0, false);
                if (p - before).abs() > 0.01 {
                    l.align[n] = p / 50.0 - 1.0;
                }
            }
            ui.horizontal(|ui| {
                align_grid(ui, &mut l.align);
                ui.add_space(6.0);
                ui.vertical(|ui| hint(ui, t!("Oder im Monitor mit der Maus ziehen; Pfeiltasten verschieben fein.", "Or drag inside the monitor; arrow keys move in small steps.")));
            });
        });
        }
        if l.is_span() && self.profile.setup.len() > 1 {
            group(ui, t!("Beteiligte Monitore", "Included monitors"), |ui| {
                let all: Vec<String> = self.profile.setup.iter().map(|m| m.key.clone()).collect();
                for m in &self.profile.setup {
                    let mut on = l.covers(&m.key);
                    if ui.checkbox(&mut on, format!("{} · {} × {}", m.name, m.w, m.h)).changed() {
                        let v: Vec<String> = all.iter().filter(|k| if **k == m.key { on } else { l.covers(k) }).cloned().collect();
                        if !v.is_empty() {
                            l.members = if v.len() == all.len() { vec![] } else { v };
                        }
                    }
                }
                if ui.button(t!("Monitore anordnen …", "Arrange monitors …")).clicked() {
                    self.arranging = true;
                }
            });
            self.size_group(ui);
        }
        self.profile.layers[i] = l.clone();
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if self.profile.setup.len() > 1 {
                if ui.button(t!("Auf alle kopieren", "Copy to all")).clicked() {
                    return self.copy_to_all(i);
                }
                if !l.is_span() && ui.button(t!("Über alle spannen", "Span all")).clicked() {
                    return self.make_span(i);
                }
            }
            if ui.button(RichText::new(t!("Entfernen", "Remove")).color(err_color(ui.visuals().dark_mode))).clicked() {
                self.remove_layer(i);
            }
        });
    }

    fn monitor_props(&mut self, ui: &mut Ui, key: &str) {
        let Some(m) = self.profile.setup.iter().find(|m| m.key == key).cloned() else { return };
        group(ui, &m.name, |ui| {
            egui::Grid::new("moninfo").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                let mut row = |a: &str, b: String| {
                    ui.label(small(a).weak());
                    ui.label(small(&b));
                    ui.end_row();
                };
                row(t!("Auflösung", "Resolution"), format!("{} × {}", m.w, m.h));
                row(t!("Lage in Windows", "Position in Windows"), format!("{}, {}", m.x, m.y));
                row(t!("Modell", "Model"), m.model.clone());
                if !m.serial.is_empty() {
                    row(t!("Seriennummer", "Serial number"), m.serial.clone());
                }
                if m.primary {
                    row(t!("Rolle", "Role"), t!("Hauptmonitor", "Primary monitor").into());
                }
            });
            if !self.profile.layers.iter().any(|l| l.covers(key)) {
                hint(ui, t!("Ohne Bild bleibt hier das Windows-Hintergrundbild stehen.", "Without a picture the Windows wallpaper stays here."));
            }
        });
        self.arrange_props(ui, key);
        let t = Some(Drop::Area(key.to_string(), FULL));
        ui.horizontal(|ui| {
            if ui.button(t!("Bild wählen …", "Choose picture …")).clicked() {
                self.pick(false, t.clone());
            }
            if ui.button(t!("Diashow …", "Slideshow …")).clicked() {
                self.pick(true, t);
            }
        });
    }

    fn profile_props(&mut self, ui: &mut Ui) {
        let cur_desk = self.desk;
        let p = &mut self.profile;
        group(ui, t!("Automatischer Wechsel", "Automatic switching"), |ui| {
            combo(ui, t!("Dieses Profil verwenden", "Use this profile"), &mut p.when, &When::ALL, When::label);
            hint(ui, t!("Folgt dem Windows-Design – z. B. mit PowerToys Light Switch bei Sonnenuntergang.", "Follows the Windows theme – e.g. at sunset with PowerToys Light Switch."));
            let mut bound = p.desktop.is_some();
            ui.checkbox(&mut bound, t!("Nur auf einem bestimmten virtuellen Desktop", "Only on a certain virtual desktop"));
            if bound != p.desktop.is_some() {
                p.desktop = bound.then(|| p.desktop.unwrap_or_else(|| cur_desk.unwrap_or(1)));
            }
            if let Some(n) = p.desktop.as_mut() {
                ui.horizontal(|ui| {
                    ui.label(t!("Virtueller Desktop Nr.", "Virtual desktop no."));
                    ui.add(egui::DragValue::new(n).range(1..=64).speed(0.1));
                });
                match cur_desk {
                    Some(c) => hint(ui, &tf!("Windows meldet gerade Desktop {c}. WandWerk wechselt beim Umschalten automatisch das passende Profil.", "Windows currently reports desktop {c}. WandWerk switches to the matching profile automatically.")),
                    None => hint(ui, t!("Der aktuelle virtuelle Desktop ließ sich nicht ermitteln – nur unter Windows 10/11 verfügbar.", "The current virtual desktop could not be determined – only available on Windows 10/11.")),
                }
            }
        });
        group(ui, t!("Diashow", "Slideshow"), |ui| {
            let mut daily = p.daily.is_some();
            ui.checkbox(&mut daily, t!("Täglich zur festen Uhrzeit wechseln", "Change once a day at a fixed time"));
            if daily != p.daily.is_some() {
                p.daily = daily.then_some(p.daily.unwrap_or(7));
            }
            if let Some(h) = p.daily.as_mut() {
                ui.horizontal(|ui| {
                    ui.label(t!("Uhrzeit", "Time"));
                    ui.add(egui::DragValue::new(h).range(0..=23).suffix(t!(" Uhr", ":00")));
                });
                hint(ui, t!("Jeden Tag ein neues Bild – unabhängig vom Minutentakt.", "A new picture each day – regardless of the minute interval."));
            } else {
                ui.horizontal(|ui| {
                    ui.label(t!("Wechsel alle", "Change every"));
                    ui.add(egui::DragValue::new(&mut p.interval).range(0..=10080).speed(0.2).suffix(" min"));
                });
                if p.interval == 0 {
                    hint(ui, t!("0 = nur über „Nächstes Bild“", "0 = only via “Next picture”"));
                }
            }
            ui.checkbox(&mut p.shuffle, t!("Zufällige Reihenfolge", "Random order"));
            hint(ui, t!("Gilt für alle Ordner im Profil; einzelne Ordner können einen eigenen Takt haben. Neue Bilder werden automatisch aufgenommen.", "Applies to all folders in the profile; a single folder can have its own interval. New pictures are picked up automatically."));
        });
        group(ui, t!("Darstellung", "Appearance"), |ui| {
            ui.horizontal(|ui| {
                ui.label(t!("Hintergrundfarbe", "Background colour"));
                color_button(ui, "bg", &mut p.background);
            });
            ui.horizontal(|ui| {
                ui.label(t!("Rahmenausgleich", "Bezel compensation"));
                ui.add(egui::DragValue::new(&mut p.bezel).range(0..=500).suffix(" px"));
            });
            hint(ui, t!("Lässt beim Gesamtbild den Teil hinter den Monitorrahmen aus, damit Linien gerade durchlaufen.", "Skips the part behind the monitor bezels in a spanning picture so that lines run straight through."));
        });
        group(ui, t!("Monitor-Setup", "Monitor setup"), |ui| {
            for (i, m) in p.setup.iter().enumerate() {
                let main = if m.primary { t!(" · Hauptmonitor", " · primary") } else { "" };
                ui.label(small(&format!("{} · {} · {} × {}{main}", i + 1, m.name, m.w, m.h)));
            }
            if !p.places.is_empty() {
                hint(ui, t!("Mit eigener virtueller Anordnung", "With a custom virtual arrangement"));
            }
        });
    }

    // ---------- Einstellungen und Dialoge ----------

    /// Monitor in Echtgröße (maßstäblich) in einem großen Fenster zeigen.
    fn big_preview_window(&mut self, ctx: &egui::Context) {
        let Some(key) = self.big_preview.clone() else { return };
        let mons = self.monitors.clone();
        let Some(m) = mons.iter().find(|x| x.key == key).cloned() else {
            self.big_preview = None;
            return;
        };
        let mut open = true;
        egui::Window::new(tf!("Echtgröße – {}", "Real size – {}", m.name))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let (maxw, maxh) = (1120.0_f32, 640.0_f32);
                let ar = m.w as f32 / m.h as f32;
                let (mut w, mut h) = (maxw, maxw / ar);
                if h > maxh {
                    h = maxh;
                    w = maxh * ar;
                }
                let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
                let p = ui.painter().clone();
                let scale = rect.width() / m.w as f32;
                p.rect_filled(rect.expand(4.0), 6.0, Color32::from_rgb(0x0c, 0x0c, 0x0c));
                self.paint_monitor_content(ui, &p, &m, &mons, rect, scale, false);
                ui.add_space(6.0);
                let info = tf!("Maßstäblich · echte Auflösung {}×{}", "To scale · real resolution {}×{}", m.w, m.h);
                hint(ui, &info);
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
        if !open {
            self.big_preview = None;
        }
    }

    /// Kurze Einführung beim ersten Start.
    fn intro_window(&mut self, ctx: &egui::Context) {
        if !self.intro {
            return;
        }
        let mut open = true;
        let mut done = false;
        egui::Window::new(t!("Willkommen bei WandWerk", "Welcome to WandWerk"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(460.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(RichText::new(t!("So richtest du deine Hintergrundbilder ein:", "This is how you set up your wallpapers:")).size(15.0).strong());
                ui.add_space(8.0);
                for (ic, s) in [
                    (Icon::Picture, t!("Zieh Bilder aus der Leiste links auf die Monitore.", "Drag pictures from the bar on the left onto the monitors.")),
                    (Icon::Span, t!("Über die Leiste unten spannst du ein Bild über alle Monitore.", "Use the bar at the bottom to span one picture across all monitors.")),
                    (Icon::Arrange, t!("Mit Maus und Mausrad verschiebst und zoomst du das Bild; „Anordnen“ ordnet die Monitore.", "Move and zoom the picture with mouse and wheel; “Arrange” lays out the monitors.")),
                    (Icon::Sun, t!("Rechts gibt es Rahmen mit runden Ecken und Schatten, Abdunkeln und mehr.", "On the right there are frames with rounded corners and shadow, dimming and more.")),
                    (Icon::Monitor, t!("WandWerk wählt je nach angeschlossenen Monitoren das passende Profil.", "WandWerk picks the matching profile for the connected monitors.")),
                ] {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                        icons::paint(ui.painter(), r, ic, accent(ui));
                        ui.add(egui::Label::new(RichText::new(s).size(13.5)).wrap());
                    });
                    ui.add_space(6.0);
                }
                ui.add_space(4.0);
                ui.vertical_centered(|ui| {
                    if text_icon_button(ui, Icon::Next, t!("Los geht’s", "Let’s go"), true).clicked() {
                        done = true;
                    }
                });
            });
        if done || !open {
            self.intro = false;
            self.settings.seen_intro = true;
            self.save_settings();
        }
    }

    fn help_window(&mut self, ctx: &egui::Context) {
        if !self.help {
            return;
        }
        let mut open = true;
        egui::Window::new(t!("Tastenkürzel", "Keyboard shortcuts")).open(&mut open).collapsible(false).resizable(false).default_width(420.0).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            let rows = [
                ("F5", t!("Hintergrundbilder jetzt setzen", "Set the wallpapers now")),
                ("Strg + Z", t!("Rückgängig", "Undo")),
                ("Strg + Y / Strg + Umschalt + Z", t!("Wiederholen", "Redo")),
                ("Strg + O", t!("Bilder hinzufügen", "Add pictures")),
                (t!("Pfeiltasten", "Arrow keys"), t!("Ausgewähltes Bild fein verschieben", "Nudge the selected picture")),
                (t!("Doppelklick auf Monitor", "Double-click a monitor"), t!("Position und Zoom zurücksetzen", "Reset position and zoom")),
                (t!("Mausrad über Monitor", "Mouse wheel over a monitor"), t!("Bild zoomen", "Zoom the picture")),
                ("Entf", t!("Ausgewähltes Bild entfernen", "Remove the selected picture")),
            ];
            let arr = [
                (t!("Pfeiltasten (im Modus „Anordnen“)", "Arrow keys (in “Arrange” mode)"), t!("Monitor verschieben – mit Umschalt größere Schritte", "Move a monitor – hold Shift for larger steps")),
                ("Esc", t!("Anordnen/Verschieben abbrechen", "Cancel arranging/moving")),
            ];
            egui::Grid::new("kuerzel").num_columns(2).spacing([18.0, 8.0]).show(ui, |ui| {
                for (k, d) in rows {
                    ui.label(RichText::new(k).strong());
                    ui.label(d);
                    ui.end_row();
                }
            });
            ui.add_space(8.0);
            ui.label(RichText::new(t!("Monitore anordnen", "Arranging monitors")).weak());
            ui.add_space(4.0);
            egui::Grid::new("kuerzel2").num_columns(2).spacing([18.0, 8.0]).show(ui, |ui| {
                for (k, d) in arr {
                    ui.label(RichText::new(k).strong());
                    ui.label(d);
                    ui.end_row();
                }
            });
        });
        self.help = open;
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        let Some(mut page) = self.page else { return };
        // Beim Öffnen den Stand sichern (für „Verwerfen“)
        if self.settings_backup.is_none() {
            self.settings_backup = Some(self.settings.clone());
        }
        let mut open = true;
        // Fenster frei vergrößerbar; Größe bleibt zwischen den Aufrufen erhalten
        let mut keep = false;
        let mut discard = false;
        egui::Window::new(t!("Einstellungen", "Settings"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([680.0, 620.0])
            .min_size([460.0, 320.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (p, l) in [(Page::General, t!("Allgemein", "General")), (Page::PowerToys, "PowerToys"), (Page::Updates, "Updates"), (Page::CommandLine, t!("Befehlszeile", "Command line")), (Page::Diagnosis, t!("Diagnose", "Diagnostics"))] {
                        if ui.selectable_value(&mut page, p, l).clicked() && p == Page::Diagnosis {
                            self.diagnose();
                        }
                    }
                });
                ui.separator();
                // Inhalt scrollt; die Fußzeile mit „Übernehmen“/„Verwerfen“ bleibt sichtbar
                let foot = 46.0;
                let body = (ui.available_height() - foot).max(140.0);
                egui::ScrollArea::vertical().max_height(body).auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_width(ui.available_width() - 6.0);
                    match page {
                        Page::General => self.page_general(ui),
                        Page::PowerToys => self.page_powertoys(ui),
                        Page::Updates => self.page_updates(ui),
                        Page::Diagnosis => self.page_diagnosis(ui),
                        Page::CommandLine => {
                            let mut t = crate::ipc::help();
                            ui.add(egui::TextEdit::multiline(&mut t).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY));
                        }
                    }
                });
                ui.separator();
                // Nur einfärben, wenn seit dem Öffnen etwas geändert wurde (ohne Hintergrund-Felder
                // wie Update-Zeitstempel, Diashow-Index, zuletzt benutztes Profil …)
                let stable = |s: &Settings| {
                    let mut s = s.clone();
                    s.update_checked = 0;
                    s.skipped = 0;
                    s.profile.clear();
                    s.library.clear();
                    s.last_used.clear();
                    s.inches.clear();
                    s.seen_intro = false;
                    s
                };
                let changed = self.settings_backup.as_ref().map(stable) != Some(stable(&self.settings));
                let blue = changed.then(|| accent(ui));
                let red = changed.then(|| Color32::from_rgb(200, 64, 56));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if action_button(ui, Icon::Check, t!("Übernehmen", "Apply"), blue).clicked() {
                        keep = true;
                    }
                    if action_button(ui, Icon::Close, t!("Verwerfen", "Discard"), red).clicked() {
                        discard = true;
                    }
                });
            });
        // Felder, die das fertige Bild beeinflussen (für sofortiges Neuzeichnen beim Schließen)
        let render_keys = |s: &Settings| (s.zone_lines, s.zone_color, s.zone_width);
        let before = self.settings_backup.as_ref().map(render_keys);
        if discard {
            self.discard_settings(ctx);
            open = false;
        }
        if keep {
            self.settings_backup = None;
            self.save_settings();
            open = false;
        }
        // Schließen über das Fensterkreuz behält die Änderungen
        if !open {
            self.settings_backup = None;
            self.save_settings();
            self.page = None;
            // Ändern sich die Zonen-Linien o. Ä., das Bild gleich neu setzen – nicht erst beim nächsten Refresh
            if before != Some(render_keys(&self.settings)) && !self.monitors.is_empty() {
                self.send_job(self.settings.auto_apply, false);
            }
        } else {
            self.page = Some(page);
        }
    }

    /// „Verwerfen“: Einstellungen auf den Stand beim Öffnen zurücksetzen
    fn discard_settings(&mut self, ctx: &egui::Context) {
        if let Some(b) = self.settings_backup.take() {
            let theme_changed = self.settings.theme != b.theme;
            let shortcuts_changed = self.settings.shortcuts != b.shortcuts;
            let hotkeys_changed = self.settings.hotkeys != b.hotkeys;
            self.settings = b;
            if theme_changed {
                apply_theme(ctx, self.settings.theme);
            }
            if shortcuts_changed {
                self.sync_shortcuts();
            }
            if hotkeys_changed {
                self.sync_hotkeys();
            }
            self.capture_hotkey = None;
            self.save_settings();
        }
    }

    /// Aktueller Stand; wird höchstens einmal je Sekunde neu gelesen, da er auch in Windows änderbar ist
    fn taskbar(&mut self) -> desktop::Taskbar {
        if self.taskbar.1.elapsed() > Duration::from_secs(1) {
            self.taskbar = (desktop::taskbar(), Instant::now());
        }
        self.taskbar.0
    }

    fn set_taskbar(&mut self, t: desktop::Taskbar) {
        match desktop::set_taskbar(t) {
            Ok(()) => {
                self.taskbar = (t, Instant::now());
                self.taskbar_set = Some(Instant::now());
            }
            Err(e) => self.status = (tf!("Taskleiste: {e}", "Taskbar: {e}"), Some(false)),
        }
    }

    fn taskbar_check(&mut self, ui: &mut Ui) {
        let mut t = self.taskbar();
        let r = ui.add_enabled(!t.locked, egui::Checkbox::new(&mut t.all, t!("Windows-Taskleiste auf allen Monitoren", "Windows taskbar on all monitors")));
        if r.changed() {
            self.set_taskbar(t);
        }
        r.on_disabled_hover_text(t!("Von einer Gruppenrichtlinie abgeschaltet", "Disabled by a group policy"));
        if self.taskbar_stuck() {
            hint(ui, t!("Windows zeigt das noch nicht so an. Ein Neustart des Explorers hilft; offene Ordnerfenster schließen sich dabei.", "Windows does not show this yet. Restarting Explorer helps; open folder windows will close."));
            if ui.button(t!("Explorer neu starten", "Restart Explorer")).clicked() {
                // Dem Neustart mehr Zeit geben, bevor wieder nachgesehen wird
                self.taskbar_set = Some(Instant::now() + Duration::from_secs(6));
                desktop::restart_explorer();
            }
        }
    }

    /// Entsprechen die sichtbaren Taskleisten einige Sekunden nach dem Umschalten noch nicht der Einstellung?
    fn taskbar_stuck(&mut self) -> bool {
        let Some(since) = self.taskbar_set else { return false };
        let wait = Duration::from_secs(4).saturating_sub(since.elapsed());
        if !wait.is_zero() {
            self.out.ctx.request_repaint_after(wait);
            return false;
        }
        let t = self.taskbar();
        // Gespiegelte Anzeigen haben dieselbe Lage und nur eine Taskleiste
        let mut places: Vec<_> = self.monitors.iter().map(|m| (m.x, m.y)).collect();
        places.sort();
        places.dedup();
        let more = places.len().saturating_sub(1);
        !t.locked && more > 0 && if t.all { t.shown < more } else { t.shown > 0 }
    }

    fn taskbar_group(&mut self, ui: &mut Ui) {
        group(ui, t!("Taskleiste", "Taskbar"), |ui| {
            self.taskbar_check(ui);
            let mut t = self.taskbar();
            if t.locked {
                return hint(ui, t!("Eine Gruppenrichtlinie (z. B. der Firma) erlaubt die Taskleiste nur auf dem Hauptmonitor.", "A group policy (e.g. of your company) only allows the taskbar on the primary monitor."));
            }
            if t.all {
                let old = t.mode;
                combo(ui, t!("Geöffnete Programme zeigen auf", "Show open apps on"), &mut t.mode, &[0, 1, 2], |m| match m {
                    0 => t!("allen Taskleisten", "all taskbars"),
                    1 => t!("Haupttaskleiste und der Taskleiste beim Fenster", "main taskbar and the one where the window is"),
                    _ => t!("nur der Taskleiste beim Fenster", "only the taskbar where the window is"),
                });
                if t.mode != old {
                    self.set_taskbar(t);
                }
            }
            hint(ui, t!("Das ist die Einstellung von Windows; sie gilt für alle Profile und auch ohne WandWerk.", "This is the Windows setting; it applies to all profiles and also without WandWerk."));
        });
    }

    /// Bericht im Hintergrund erstellen (braucht COM)
    fn diagnose(&mut self) {
        self.policy = desktop::wallpaper_policy();
        self.diagnosis.clear();
        let out = self.out.clone();
        std::thread::spawn(move || {
            desktop::init_thread();
            let trace = worker::TRACE.lock().map(|t| t.join("\n  ")).unwrap_or_default();
            out.send(Event::Diagnosis(format!("{}\nNach dem letzten Setzen:\n  {trace}", desktop::diagnose())));
        });
    }

    fn page_diagnosis(&mut self, ui: &mut Ui) {
        hint(ui, t!("Zeigt, was Windows zum Wallpaper meldet. Es wird nichts geändert oder verschickt. Der Text enthält Dateipfade und damit meist deinen Benutzernamen.", "Shows what Windows reports about the wallpaper. Nothing is changed or sent. The text contains file paths and thus usually your user name."));
        let mut t = if self.diagnosis.is_empty() { t!("Wird erstellt …", "Working …").to_string() } else { format!("WandWerk {}\n{}: {}\n{}", env!("CARGO_PKG_VERSION"), t!("Letzte Meldung", "Last message"), self.status.0, self.diagnosis) };
        ui.horizontal(|ui| {
            if ui.button(t!("Kopieren", "Copy")).clicked() {
                ui.ctx().copy_text(t.clone());
                self.say(t!("Diagnose kopiert", "Diagnostics copied"));
            }
            if ui.button(t!("Neu prüfen", "Check again")).clicked() {
                self.diagnose();
            }
        });
        ui.add(egui::TextEdit::multiline(&mut t).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY));
    }

    /// Hinweis über den Monitoren, wenn die IT das Wallpaper regelt
    /// Bild ist gesetzt, aber ein anderes Programm trägt die Kontosperre immer wieder ein – ruhiger Hinweis statt Alarm
    fn lock_ok_banner(&mut self, ui: &mut Ui) {
        let text = t!("Dein Bild ist gesetzt. Ein anderes Programm (z. B. DisplayFusion) trägt die Sperre in deinem Konto immer wieder ein. WandWerk hebt sie bei jedem Anwenden kurz auf – dein Bild bleibt erhalten. Damit die Meldung ganz verschwindet, schalte in DisplayFusion „DisplayFusion darf den Desktophintergrund verwalten“ aus.", "Your picture is set. Another program (e.g. DisplayFusion) keeps writing the lock back into your account. WandWerk lifts it briefly on every apply – your picture stays. To make this note disappear entirely, turn off “Allow DisplayFusion to manage the Desktop Wallpaper” in DisplayFusion.");
        Self::notice_c(ui, accent(ui), t!("Hintergrundbild gesetzt – Sperre wird umgangen", "Wallpaper set – lock is being bypassed"), text, |ui| {
            if ui.button(t!("Erneut setzen", "Set again")).clicked() {
                self.send_job(true, true);
            }
            if ui.button(t!("Ausblenden", "Hide")).clicked() {
                self.hide_lock_note = true;
            }
            if ui.button(t!("Diagnose …", "Diagnostics …")).clicked() {
                self.page = Some(Page::Diagnosis);
                self.diagnose();
            }
        });
    }
    fn policy_banner(&mut self, ui: &mut Ui) {
        let names: Vec<&str> = self.policy.iter().map(|p| p.0.as_str()).collect();
        let removable = desktop::removable_lock();
        let text = if removable {
            tf!("Eine Sperre verhindert das Ändern des Hintergrundbilds ({}). Sie steht in deinem eigenen Konto und kann von einem Programm wie DisplayFusion oder von deiner IT stammen. WandWerk kann sie für dein Konto aufheben.", "A lock prevents changing the wallpaper ({}). It is in your own account and may come from a program such as DisplayFusion or from your IT. WandWerk can lift it for your account.", names.join(", "))
        } else {
            tf!("Eine Richtlinie deiner IT regelt das Wallpaper ({}). WandWerk ändert es deshalb nicht; Administratorrechte helfen nicht. Eine Ausnahme kann nur deine IT einrichten.", "A policy of your IT controls the wallpaper ({}). WandWerk therefore does not change it; administrator rights do not help. Only your IT can make an exception.", names.join(", "))
        };
        let help_text = t!("Entfernt nur in deinem eigenen Konto den Wert, der das Ändern verhindert, und setzt das Bild über den klassischen Weg (ein Gesamtbild über alle Monitore) – so, wie es auch DisplayFusion tut. Eine maschinenweite Vorgabe bleibt unberührt. Läuft DisplayFusion, schalte dort zusätzlich die Wallpaper-Verwaltung aus.", "Only in your own account, removes the value that prevents changing, and sets the picture the classic way (one combined image across all monitors) – the same way DisplayFusion does. A machine-wide policy is left untouched. If DisplayFusion runs, also turn off its wallpaper management there.");
        Self::notice(ui, t!("Hintergrundbild gesperrt", "Wallpaper locked"), &text, |ui| {
            if removable {
                let b = egui::Button::new(RichText::new(t!("Sperre aufheben und Bild setzen", "Lift the lock and set the picture")).color(egui::Color32::WHITE)).fill(accent(ui));
                if ui.add(b).on_hover_text(help_text).clicked() {
                    self.settings.override_lock = true;
                    self.save();
                    self.send_job(true, true);
                }
            }
            if ui.button(t!("Diagnose …", "Diagnostics …")).clicked() {
                self.page = Some(Page::Diagnosis);
                self.diagnose();
            }
        });
        if removable && self.settings.override_lock {
            hint(ui, t!("Die Option ist eingeschaltet. Bleibt die Sperre trotzdem, setzt Windows sie sofort wieder – dann ist es vermutlich eine echte Richtlinie deiner IT.", "The option is on. If the lock remains anyway, Windows reapplies it at once – then it is probably a real policy of your IT."));
        }
    }

    /// Rahmen für Hinweise über den Monitoren
    fn notice(ui: &mut Ui, title: &str, text: &str, buttons: impl FnOnce(&mut Ui)) {
        Self::notice_c(ui, err_color(ui.visuals().dark_mode), title, text, buttons);
    }
    fn notice_c(ui: &mut Ui, color: egui::Color32, title: &str, text: &str, buttons: impl FnOnce(&mut Ui)) {
        egui::Frame::new().fill(surface(ui)).stroke(Stroke::new(1.0, color)).corner_radius(8.0).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).font(FontId::new(14.0, semi())));
            ui.label(text);
            ui.horizontal(buttons);
        });
    }

    fn account_banner(&mut self, ui: &mut Ui) {
        let Some((own, desk)) = self.account.clone() else { return };
        let text = tf!("WandWerk läuft als {}, am Desktop angemeldet ist {}. Das Wallpaper gehört zum Konto: WandWerk würde das falsche ändern und tut deshalb nichts.", "WandWerk runs as {}, but {} is signed in at the desktop. The wallpaper belongs to the account: WandWerk would change the wrong one and therefore does nothing.", own, desk);
        Self::notice(ui, t!("Falsches Benutzerkonto", "Wrong user account"), &text, |ui| self.restart_button(ui));
    }

    fn locked_banner(&mut self, ui: &mut Ui) {
        Self::notice(ui, t!("Windows lässt das Wallpaper nicht ändern", "Windows does not let the wallpaper be changed"), t!("Meist ist das eine Vorgabe deiner Organisation. Prüfe es in den Windows-Einstellungen: Steht dort „Einige dieser Einstellungen werden von Ihrer Organisation verwaltet“, kann nur deine IT das Wallpaper freigeben, auch Administratorrechte helfen nicht.", "Usually this is a policy of your organization. Check the Windows settings: if they say “Some of these settings are managed by your organization”, only your IT can allow the wallpaper; administrator rights do not help."), |ui| {
            if ui.button(t!("Windows-Einstellungen …", "Windows settings …")).clicked() {
                desktop::open("ms-settings:personalization-background");
            }
            if ui.button(t!("Erneut anwenden", "Apply again")).clicked() {
                self.send_job(true, true);
            }
            if ui.button(t!("Diagnose …", "Diagnostics …")).clicked() {
                self.page = Some(Page::Diagnosis);
                self.diagnose();
            }
        });
    }

    fn hidden_banner(&mut self, ui: &mut Ui) {
        egui::Frame::new().fill(surface(ui)).stroke(Stroke::new(1.0, err_color(ui.visuals().dark_mode))).corner_radius(8.0).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(t!("Windows blendet Hintergrundbilder aus", "Windows hides wallpapers")).font(FontId::new(14.0, semi())));
            ui.label(t!("In den Windows-Einstellungen zur Barrierefreiheit sind Hintergrundbilder abgeschaltet. Solange das so ist, bleibt der Desktop einfarbig.", "Wallpapers are turned off in the Windows accessibility settings. Until this changes, the desktop stays a solid color."));
            if ui.button(t!("Hintergrundbilder einblenden", "Show wallpapers")).clicked() {
                match desktop::show_background() {
                    Ok(()) => self.send_job(true, true),
                    Err(e) => self.status = (e, Some(false)),
                }
            }
        });
    }

    /// Hinweis, wenn ein anderes Programm das Wallpaper verwaltet
    fn manager_banner(&mut self, ui: &mut Ui, name: &str) {
        let how = match name {
            "DisplayFusion" => t!("Öffne in DisplayFusion die Einstellungen für den Desktophintergrund und entferne den Haken bei „DisplayFusion darf den Desktophintergrund verwalten“ (englisch: “Allow DisplayFusion to manage the Desktop Wallpaper”). Alles andere in DisplayFusion kann bleiben.", "Open the desktop wallpaper settings in DisplayFusion and clear “Allow DisplayFusion to manage the Desktop Wallpaper”. Everything else in DisplayFusion can stay.").to_string(),
            _ => tf!("Schalte dort die Wallpaper-Funktion aus oder beende {name}.", "Turn off its wallpaper function or quit {name}."),
        };
        egui::Frame::new().fill(surface(ui)).stroke(Stroke::new(1.0, err_color(ui.visuals().dark_mode))).corner_radius(8.0).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(tf!("{name} überschreibt das Wallpaper von WandWerk", "{name} overrides WandWerk’s wallpaper")).font(FontId::new(14.0, semi())));
            ui.label(how);
            ui.horizontal(|ui| {
                if ui.button(t!("Erledigt – erneut anwenden", "Done – apply again")).clicked() {
                    self.send_job(true, true);
                }
                if ui.button(t!("Diagnose …", "Diagnostics …")).clicked() {
                    self.page = Some(Page::Diagnosis);
                    self.diagnose();
                }
            });
        });
    }

    fn page_general(&mut self, ui: &mut Ui) {
        let profile_names: Vec<String> = self.profiles.iter().map(|p| p.name.clone()).collect();
        let s = &mut self.settings;
        group(ui, "Start", |ui| {
            let mut a = self.autostart;
            if ui.checkbox(&mut a, t!("Mit Windows starten (unsichtbar im Infobereich)", "Start with Windows (hidden in the notification area)")).changed() {
                match desktop::set_autostart(a) {
                    Ok(()) => self.autostart = a,
                    Err(e) => self.status = (e, Some(false)),
                }
            }
            ui.checkbox(&mut s.tray, t!("Symbol im Infobereich – Schließen blendet nur das Fenster aus", "Icon in the notification area – closing only hides the window"));
        });
        group(ui, t!("Monitor-Setup", "Monitor setup"), |ui| {
            ui.checkbox(&mut s.auto_profile, t!("Passendes Profil automatisch wählen", "Choose the matching profile automatically"));
            ui.add_enabled(s.auto_profile, egui::Checkbox::new(&mut s.auto_create, t!("Für unbekannte Setups ein neues Profil anlegen", "Create a new profile for unknown setups")));
            hint(ui, t!("Monitore werden an Modell und Seriennummer erkannt, auch an einem anderen Anschluss.", "Monitors are recognised by model and serial number, even on a different port."));
        });
        group(ui, t!("Hintergrundbild", "Wallpaper"), |ui| {
            ui.checkbox(&mut s.auto_apply, t!("Automatisch aktualisieren", "Update automatically"));
            hint(ui, t!("Setzt das Bild neu bei Änderungen im Editor, anderer Monitor-Anordnung, Diashow-Wechsel und geänderten Bilddateien.", "Sets the wallpaper again after changes in the editor, a different monitor layout, slideshow changes and modified picture files."));
            ui.add_enabled(s.auto_apply, egui::Checkbox::new(&mut s.protect, t!("Wallpaper schützen", "Protect wallpaper")));
            hint(ui, t!("Ändert ein anderes Programm (oder du in Windows) das Bild, setzt WandWerk es innerhalb von etwa 10 Sekunden zurück. Passiert das mehrmals kurz hintereinander, pausiert der Schutz.", "If another program (or you in Windows) changes the picture, WandWerk restores it within about 10 seconds. If that happens several times in a row, the protection pauses."));
            ui.checkbox(&mut s.override_lock, t!("Hintergrundsperre im eigenen Konto übergehen", "Override wallpaper lock in my own account"));
            hint(ui, t!("Hebt eine im eigenen Konto gesetzte Sperre auf (z. B. von DisplayFusion) und setzt das Bild über den klassischen Weg: ein Gesamtbild über alle Monitore. Eine maschinenweite Vorgabe deiner IT bleibt unberührt.", "Lifts a lock set in your own account (e.g. by DisplayFusion) and sets the picture the classic way: one combined image across all monitors. A machine-wide policy of your IT is left untouched."));
        });
        group(ui, t!("Favoriten-Ordner für Bilder", "Favourites folder for pictures"), |ui| {
            hint(ui, t!("Die Bilder dieses Ordners stehen oben in der Bilderleiste immer zum Ziehen bereit.", "The pictures in this folder are always ready to drag at the top of the picture bar."));
            ui.horizontal(|ui| {
                if ui.button(t!("Ordner wählen …", "Choose folder …")).clicked()
                    && let Some(d) = rfd::FileDialog::new().pick_folder()
                {
                    s.fav_dir = d.to_string_lossy().into_owned();
                }
                if !s.fav_dir.is_empty() && ui.button(t!("Entfernen", "Remove")).clicked() {
                    s.fav_dir.clear();
                }
            });
            if s.fav_dir.is_empty() {
                hint(ui, t!("Kein Ordner gewählt.", "No folder chosen."));
            } else {
                ui.label(RichText::new(&s.fav_dir).weak().small());
            }
        });
        group(ui, t!("Tagesplan", "Daily schedule"), |ui| {
            hint(ui, t!("Zu diesen Uhrzeiten wählt WandWerk automatisch das genannte Profil.", "At these times WandWerk automatically selects the named profile."));
            let hm = |n: f64, _: std::ops::RangeInclusive<usize>| format!("{:02}", n as u32);
            let mut rm = None;
            for (idx, slot) in s.schedule.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    if icon_button(ui, Icon::Reset, t!("Entfernen", "Remove"), 24.0).clicked() {
                        rm = Some(idx);
                    }
                    ui.add(egui::DragValue::new(&mut slot.hour).range(0..=23).speed(0.05).custom_formatter(hm));
                    ui.label(":");
                    ui.add(egui::DragValue::new(&mut slot.min).range(0..=59).speed(0.05).custom_formatter(hm));
                    ui.add_space(8.0);
                    egui::ComboBox::from_id_salt(("slot", idx))
                        .selected_text(if slot.profile.is_empty() { t!("Profil wählen", "Choose profile").to_string() } else { slot.profile.clone() })
                        .show_ui(ui, |ui| {
                            for n in &profile_names {
                                ui.selectable_value(&mut slot.profile, n.clone(), n);
                            }
                        });
                });
            }
            if let Some(i) = rm {
                s.schedule.remove(i);
            }
            if ui.button(t!("Uhrzeit hinzufügen …", "Add a time …")).clicked() {
                s.schedule.push(Slot { hour: 8, min: 0, profile: profile_names.first().cloned().unwrap_or_default() });
            }
        });
        if !self.settings.ignored.is_empty() {
            group(ui, t!("Ausgeblendete Monitore", "Hidden monitors"), |ui| {
                hint(ui, t!("Diese Monitore blendet WandWerk aus – etwa Phantom-Monitore, die Windows meldet, obwohl keiner angeschlossen ist.", "WandWerk hides these monitors – e.g. phantom monitors Windows reports although none is connected."));
                let mut restore = None;
                let mut list: Vec<(String, String)> = self.settings.ignored.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                list.sort_by_key(|(_, name)| name.to_lowercase());
                for (k, name) in list {
                    ui.horizontal(|ui| {
                        ui.label(if name.is_empty() { k.clone() } else { name });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button(t!("Wieder anzeigen", "Show again")).clicked() {
                                restore = Some(k.clone());
                            }
                        });
                    });
                }
                if let Some(k) = restore {
                    self.show_monitor(&k);
                }
            });
        }
        self.hotkeys_group(ui);
        self.dim_group(ui);
        self.taskbar_group(ui);
        self.set_tray();
    }

    /// Einstellungsgruppe: Monitore abdunkeln (Overlay je Monitor, wie DisplayFusions Monitor-Fading)
    fn dim_group(&mut self, ui: &mut Ui) {
        group(ui, t!("Monitore abdunkeln", "Dim monitors"), |ui| {
            ui.checkbox(&mut self.settings.dim, t!("Monitore mit einem Overlay abdunkeln", "Dim monitors with an overlay"));
            hint(ui, t!("Legt ein halbtransparentes Overlay über die Monitore – auch über Fenster. Gut gegen grelle Nebenmonitore.", "Places a semi-transparent overlay over the monitors – also over windows. Good against glaring secondary monitors."));
            ui.add_enabled_ui(self.settings.dim, |ui| {
                ui.horizontal(|ui| {
                    ui.label(t!("Stärke", "Strength"));
                    let mut lvl = self.settings.dim_level as f32;
                    if modern_slider(ui, &mut lvl, 0.0..=90.0, false).changed() {
                        self.settings.dim_level = lvl.round() as u8;
                    }
                    ui.label(format!("{} %", self.settings.dim_level));
                });
                ui.checkbox(&mut self.settings.dim_inactive, t!("Nur inaktive Monitore (ohne aktives Fenster)", "Only inactive monitors (without the active window)"));
            });
        });
    }

    /// Einstellungsgruppe: systemweite Tastenkürzel (auch ohne offenes Fenster)
    fn hotkeys_group(&mut self, ui: &mut Ui) {
        // Im Aufnahme-Modus den nächsten Tastendruck einfangen (Esc bricht ab)
        if let Some(action) = self.capture_hotkey {
            let caught = ui.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                    _ => None,
                })
            });
            if let Some((key, m)) = caught {
                if key == egui::Key::Escape {
                    self.capture_hotkey = None;
                } else if let Some(vk) = vk_of(key) {
                    let mut mods = 0u32;
                    if m.ctrl || m.command {
                        mods |= 0x0002;
                    }
                    if m.alt {
                        mods |= 0x0001;
                    }
                    if m.shift {
                        mods |= 0x0004;
                    }
                    let is_fn = (0x70..=0x7B).contains(&vk);
                    // Ein Kürzel ohne Modifikator wäre global zu aufdringlich – außer F-Tasten
                    if mods != 0 || is_fn {
                        let hk = Some([mods, vk]);
                        match action {
                            1 => self.settings.hotkeys.next_image = hk,
                            2 => self.settings.hotkeys.prev_image = hk,
                            3 => self.settings.hotkeys.next_profile = hk,
                            _ => self.settings.hotkeys.apply = hk,
                        }
                        self.capture_hotkey = None;
                        self.sync_hotkeys();
                    }
                }
            }
        }
        group(ui, t!("Globale Tastenkürzel", "Global keyboard shortcuts"), |ui| {
            hint(ui, t!("Wirken systemweit, auch wenn das Fenster zu ist. Mindestens eine Zusatztaste (Strg/Alt/Umsch) nötig; F-Tasten gehen auch allein.", "Work system-wide, even when the window is closed. At least one modifier (Ctrl/Alt/Shift) is required; function keys also work on their own."));
            let rows = [
                (1u8, t!("Nächstes Bild", "Next picture"), self.settings.hotkeys.next_image),
                (2, t!("Voriges Bild", "Previous picture"), self.settings.hotkeys.prev_image),
                (3, t!("Nächstes Profil", "Next profile"), self.settings.hotkeys.next_profile),
                (4, t!("Anwenden", "Apply"), self.settings.hotkeys.apply),
            ];
            let mut clear = None;
            let mut capture = None;
            for (id, label, hk) in rows {
                ui.horizontal(|ui| {
                    ui.add_sized([130.0, 20.0], egui::Label::new(label).halign(Align::LEFT));
                    let txt = if self.capture_hotkey == Some(id) {
                        t!("Taste drücken …", "Press a key …").to_string()
                    } else {
                        hotkey_text(hk)
                    };
                    if ui.add_sized([150.0, 24.0], egui::Button::new(txt)).clicked() {
                        capture = Some(id);
                    }
                    if hk.is_some() && icon_button(ui, Icon::Reset, t!("Entfernen", "Remove"), 24.0).clicked() {
                        clear = Some(id);
                    }
                });
            }
            if let Some(id) = capture {
                self.capture_hotkey = Some(id);
            }
            if let Some(id) = clear {
                match id {
                    1 => self.settings.hotkeys.next_image = None,
                    2 => self.settings.hotkeys.prev_image = None,
                    3 => self.settings.hotkeys.next_profile = None,
                    _ => self.settings.hotkeys.apply = None,
                }
                self.capture_hotkey = None;
                self.sync_hotkeys();
            }
        });
    }

    fn page_powertoys(&mut self, ui: &mut Ui) {
        let dark = ui.visuals().dark_mode;
        let pt = self.pt.clone();
        ui.horizontal(|ui| {
            if pt.installed {
                ui.colored_label(ok_color(dark), tf!("PowerToys {} gefunden", "PowerToys {} found", pt.version));
            } else {
                ui.label(t!("PowerToys sind nicht installiert.", "PowerToys is not installed."));
            }
            if ui.link(t!("Zur Projektseite", "Project page")).clicked() {
                desktop::open("https://github.com/microsoft/PowerToys");
            }
        });
        let state = |ui: &mut Ui, module: &str, name: &str| {
            if pt.installed {
                let on = pt.on(module);
                let s = if on { t!("eingeschaltet", "enabled") } else { t!("ausgeschaltet", "disabled") };
                badge(ui, &format!("{name} {s}"), on.then_some(ok_color(dark)));
            }
        };
        group(ui, "FancyZones", |ui| {
            state(ui, "FancyZones", "FancyZones");
            ui.checkbox(&mut self.settings.zones, t!("Zonen auf den Monitoren zeigen und als Ablageflächen nutzen", "Show zones on the monitors and use them as drop targets"));
            hint(ui, t!("So bekommt jede Zone ihr eigenes Bild. Mit gedrückter Umschalttaste gilt der ganze Monitor.", "This way every zone gets its own picture. Hold Shift for the whole monitor."));
            ui.add_space(6.0);
            ui.checkbox(&mut self.settings.zone_lines, t!("Zonen-Trenner als dünne Linien auf dem Bild einblenden", "Show zone separators as thin lines on the picture"));
            if self.settings.zone_lines {
                ui.horizontal(|ui| {
                    ui.label(t!("Farbe der Linien", "Line color"));
                    color_button(ui, "zone", &mut self.settings.zone_color);
                });
                ui.horizontal(|ui| {
                    ui.label(t!("Linienbreite", "Line width"));
                    let mut autow = self.settings.zone_width == 0;
                    if ui.checkbox(&mut autow, t!("automatisch", "automatic")).changed() {
                        self.settings.zone_width = if autow { 0 } else { 3 };
                    }
                    if !autow {
                        ui.add(egui::DragValue::new(&mut self.settings.zone_width).range(1..=40).speed(0.2).suffix(" px"));
                    }
                });
            }
            hint(ui, t!("Zeichnet die Grenzen deiner FancyZones als feine Linien auf das Hintergrundbild. Danach „Aktualisieren“ (F5) klicken. Nötig: FancyZones an und Zonen für den Monitor festgelegt.", "Draws the borders of your FancyZones as fine lines onto the wallpaper. Then click “Update” (F5). Needs: FancyZones on and zones defined for the monitor."));
        });
        group(ui, t!("PowerToys Run und Befehlspalette", "PowerToys Run and Command Palette"), |ui| {
            ui.horizontal(|ui| {
                state(ui, "PowerToysRun", "PowerToys Run");
                state(ui, "CmdPal", t!("Befehlspalette", "Command Palette"));
            });
            if ui.checkbox(&mut self.settings.shortcuts, t!("Profile als Startmenü-Einträge anlegen", "Create start menu entries for the profiles")).changed() {
                self.sync_shortcuts();
            }
            hint(ui, t!("Danach z. B. Alt+Leertaste, „Hintergrund“ tippen und Profil wählen.", "Then e.g. press Alt+Space, type “Wallpaper” and pick a profile."));
        });
        group(ui, t!("Keyboard Manager und Workspaces", "Keyboard Manager and Workspaces"), |ui| {
            state(ui, "KeyboardManager", "Keyboard Manager");
            hint(ui, t!("Im Keyboard Manager eine Tastenkombination auf „URI öffnen“ bzw. „Programm starten“ legen:", "In Keyboard Manager map a shortcut to “Open URI” or “Run program”:"));
            let exe = std::env::current_exe().map(|e| e.display().to_string()).unwrap_or_default();
            for t in [format!("wandwerk:profil/{}", uri_encode(&self.saved.name)), "wandwerk:naechstes-bild".into(), format!("\"{exe}\" --profil \"{}\"", self.saved.name)] {
                ui.horizontal(|ui| {
                    if icon_button(ui, Icon::Copy, t!("Kopieren", "Copy"), 24.0).clicked() {
                        ui.ctx().copy_text(t.clone());
                        self.toast = Some((t!("Kopiert", "Copied").into(), Instant::now()));
                    }
                    ui.add(egui::Label::new(RichText::new(&t).monospace().size(12.0)).truncate());
                });
            }
        });
        group(ui, "Light Switch", |ui| {
            state(ui, "LightSwitch", "Light Switch");
            hint(ui, t!("Schaltet Light Switch das Windows-Design um, wechselt WandWerk zum passenden Profil. Dazu im Reiter „Profil“ bei „Dieses Profil verwenden“ hell oder dunkel wählen.", "When Light Switch changes the Windows theme, WandWerk switches to the matching profile. Choose light or dark under “Use this profile” on the “Profile” tab."));
        });
    }

    fn page_updates(&mut self, ui: &mut Ui) {
        group(ui, tf!("Installiert: Version {}", "Installed: version {}", env!("CARGO_PKG_VERSION")).as_str(), |ui| {
            combo(ui, t!("Neue Versionen", "New versions"), &mut self.settings.update_mode, &UpdateMode::ALL, UpdateMode::label);
            hint(ui, t!("Geprüft wird alle 12 Stunden. Installiert wird nur ein Setup mit gültiger Prüfsumme; läuft WandWerk im Infobereich, geschieht das still.", "Checked every 12 hours. Only a setup with a valid checksum is installed; silently while WandWerk runs in the notification area."));
            ui.label(small(t!("Update-Quelle (besitzer/repo auf GitHub oder https-Adresse einer latest.json)", "Update source (owner/repo on GitHub or https address of a latest.json)")).weak());
            ui.add(egui::TextEdit::singleline(&mut self.settings.update_source).hint_text(update::BUILT_IN.unwrap_or(t!("noch keine Quelle hinterlegt", "no source set yet"))).desired_width(f32::INFINITY));
            if update::manifest_url(&self.settings.update_source).is_none() {
                ui.colored_label(err_color(ui.visuals().dark_mode), t!("Ohne gültige Quelle gibt es keine automatischen Updates.", "Without a valid source there are no automatic updates."));
            }
            if !desktop::installed() {
                hint(ui, t!("WandWerk läuft ohne Installation: Neue Versionen werden nur gemeldet.", "WandWerk runs without installation: new versions are only announced."));
            }
        });
        if !self.update_msg.is_empty() {
            ui.label(&self.update_msg);
        }
        if let Some((m, _)) = self.update.clone()
            && !m.notes.trim().is_empty()
        {
            group(ui, &tf!("Was ist neu in Version {}", "What’s new in version {}", m.version), |ui| {
                ui.label(m.notes.trim());
            });
        }
        ui.horizontal(|ui| {
            if ui.add_enabled(!self.update_busy, egui::Button::new(t!("Jetzt prüfen", "Check now"))).clicked() {
                self.check_update(true);
            }
            match self.update.clone() {
                Some((_, Some(_))) => {
                    if ui.button(t!("Installieren und neu starten", "Install and restart")).clicked() {
                        self.install_update();
                    }
                }
                Some((m, None)) if desktop::installed() => {
                    if ui.add_enabled(!self.update_busy, egui::Button::new(tf!("Version {} laden", "Download version {}", m.version))).clicked() {
                        self.fetch_update();
                    }
                }
                Some((m, None)) if ui.button(tf!("Setup {} im Browser laden", "Download setup {} in the browser", m.version)).clicked() => desktop::open(&m.url),
                _ => {}
            }
        });
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut ask) = self.ask.take() else { return };
        let (mut keep, mut go) = (true, false);
        let r = egui::Modal::new(Id::unique("frage")).show(ctx, |ui| {
            ui.set_width(340.0);
            match &mut ask {
                Ask::New(n) => {
                    ui.heading(t!("Neues Profil", "New profile"));
                    hint(ui, t!("Für die gerade angeschlossenen Monitore.", "For the currently connected monitors."));
                    let e = ui.add(egui::TextEdit::singleline(n).desired_width(f32::INFINITY));
                    if !e.has_focus() && !e.lost_focus() {
                        e.request_focus();
                    }
                    go = ui.input(|i| i.key_pressed(egui::Key::Enter));
                }
                Ask::Rename(n) => {
                    ui.heading(t!("Profil umbenennen", "Rename profile"));
                    let e = ui.add(egui::TextEdit::singleline(n).desired_width(f32::INFINITY));
                    if !e.has_focus() && !e.lost_focus() {
                        e.request_focus();
                    }
                    go = ui.input(|i| i.key_pressed(egui::Key::Enter));
                }
                Ask::SaveAs(n) => {
                    ui.heading(t!("Speichern unter", "Save as"));
                    hint(ui, t!("Speichert eine Kopie unter neuem Namen.", "Saves a copy under a new name."));
                    let e = ui.add(egui::TextEdit::singleline(n).desired_width(f32::INFINITY));
                    if !e.has_focus() && !e.lost_focus() {
                        e.request_focus();
                    }
                    go = ui.input(|i| i.key_pressed(egui::Key::Enter));
                }
                Ask::Delete => {
                    ui.heading(t!("Profil löschen?", "Delete profile?"));
                    ui.label(tf!("„{}“ wird gelöscht. Die Bilddateien bleiben erhalten.", "“{}” will be deleted. The picture files are kept.", self.saved.name));
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let l = match ask {
                    Ask::Delete => t!("Löschen", "Delete"),
                    Ask::Rename(_) => t!("Umbenennen", "Rename"),
                    Ask::SaveAs(_) => t!("Speichern", "Save"),
                    Ask::New(_) => t!("Anlegen", "Create"),
                };
                go |= ui.button(l).clicked();
                keep = !ui.button(t!("Abbrechen", "Cancel")).clicked();
            });
        });
        if go {
            match ask {
                Ask::New(n) if !n.trim().is_empty() => self.create_profile(&n, false),
                Ask::New(_) => {}
                Ask::Rename(n) if !n.trim().is_empty() => {
                    self.profile.name = n.trim().to_string();
                    self.save();
                }
                Ask::Rename(_) => {}
                Ask::SaveAs(n) if !n.trim().is_empty() => self.save_as(&n),
                Ask::SaveAs(_) => {}
                Ask::Delete => self.delete_profile(),
            }
        } else if keep && !r.should_close() {
            self.ask = Some(ask);
        }
    }

    fn delete_profile(&mut self) {
        let n = self.saved.name.clone();
        if let Err(e) = self.store.delete(&n) {
            self.status = (e, Some(false));
            return;
        }
        self.profiles.retain(|p| p.name != n);
        self.settings.last_used.remove(&n);
        self.sync_shortcuts();
        // Leerer Zwischenstand, damit das gelöschte Profil nicht erneut gespeichert wird
        self.saved = Profile::default();
        self.profile = Profile::default();
        let next = select_profile(&self.profiles, &self.monitors, self.dark, self.desk, &self.settings.last_used).or(self.profiles.first()).map(|p| p.name.clone());
        match next {
            Some(n) => self.open_profile(&n),
            None => {
                let n = self.setup_name();
                self.create_profile(&n, true);
            }
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        let hit = |m, k| ctx.input_mut(|i| i.consume_key(m, k));
        if hit(Modifiers::NONE, Key::F5) {
            self.save();
            self.send_job(true, true);
        }
        if ctx.egui_wants_keyboard_input() || self.ask.is_some() || self.page.is_some() {
            return;
        }
        if hit(Modifiers::COMMAND, Key::Z) {
            self.do_undo();
        }
        if hit(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || hit(Modifiers::COMMAND, Key::Y) {
            self.do_redo();
        }
        if hit(Modifiers::COMMAND | Modifiers::SHIFT, Key::S) {
            self.ask = Some(Ask::SaveAs(tf!("{} (Kopie)", "{} (copy)", self.profile.name.trim())));
        }
        if hit(Modifiers::COMMAND, Key::S) {
            self.save();
            self.say(t!("Profil gespeichert", "Profile saved"));
        }
        if hit(Modifiers::COMMAND, Key::O) {
            self.pick(false, None);
        }
        if self.arranging && hit(Modifiers::NONE, Key::Escape) {
            if let Some(d) = self.moving.take() {
                self.profile.arrange(&d.start);
            } else {
                self.arranging = false;
            }
        }
        if self.arranging
            && self.moving.is_none()
            && let Sel::Monitor(key) = self.sel.clone()
        {
            let mut v = self.profile.arranged(&self.profile.setup);
            for (k, x, y) in [(Key::ArrowLeft, -1, 0), (Key::ArrowRight, 1, 0), (Key::ArrowUp, 0, -1), (Key::ArrowDown, 0, 1)] {
                // Umschalt zuerst: ohne Zusatztaste würde sonst auch dieser Druck passen
                let n = if hit(Modifiers::SHIFT, k) { 50 } else { hit(Modifiers::NONE, k) as i32 * 5 };
                if n > 0 && let Some(m) = v.iter_mut().find(|m| m.key == key) {
                    m.x += x * n;
                    m.y += y * n;
                    self.profile.arrange(&v);
                }
            }
        }
        if let Sel::Layer(i) = self.sel
            && i < self.profile.layers.len()
        {
            if hit(Modifiers::NONE, Key::Delete) {
                return self.remove_layer(i);
            }
            for (k, x, y) in [(Key::ArrowLeft, -1.0, 0.0), (Key::ArrowRight, 1.0, 0.0), (Key::ArrowUp, 0.0, -1.0), (Key::ArrowDown, 0.0, 1.0)] {
                if hit(Modifiers::NONE, k) {
                    let a = &mut self.profile.layers[i].align;
                    *a = [(a[0] + x * 0.01).clamp(-1.0, 1.0), (a[1] + y * 0.01).clamp(-1.0, 1.0)];
                }
            }
        }
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        let stuck = self.taskbar_stuck();
        ui.horizontal(|ui| {
            let d = ui.visuals().dark_mode;
            let c = match self.status.1 {
                Some(true) => ok_color(d),
                Some(false) => err_color(d),
                None => ui.visuals().weak_text_color(),
            };
            let (c, full) = if stuck {
                (ui.visuals().text_color(), t!("Taskleiste: Windows braucht dafür einen Neustart des Explorers – siehe Menü oben links", "Taskbar: Windows needs an Explorer restart for this – see the menu at the top left").to_string())
            } else {
                (c, self.status.0.clone())
            };
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(small(&format!("WandWerk {}", env!("CARGO_PKG_VERSION"))).weak());
                if let Some((m, Some(_))) = &self.update {
                    let t = tf!("Version {} installieren", "Install version {}", m.version);
                    if ui.button(t).clicked() {
                        self.install_update();
                    }
                }
                if !self.settings.auto_apply {
                    badge(ui, t!("Automatik aus", "automatic off"), None);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(small(&full).color(c)).truncate()).on_hover_text(&full);
                });
            });
        });
    }

    fn paint_toast(&mut self, ctx: &egui::Context) {
        let Some((m, since)) = &self.toast else { return };
        if since.elapsed() > Duration::from_secs(3) {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(200));
        let v = ctx.global_style().visuals.clone();
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("toast")));
        let g = p.layout_no_wrap(m.clone(), FontId::proportional(14.0), v.panel_fill);
        let s = ctx.content_rect();
        let r = Rect::from_center_size(pos2(s.center().x, s.bottom() - 120.0), g.size() + vec2(28.0, 16.0));
        p.rect_filled(r, CornerRadius::same(8), v.strong_text_color());
        p.galley(r.min + vec2(14.0, 8.0), g, Color32::WHITE);
    }

    /// Nach kurzer Ruhe speichern und anwenden
    fn settle(&mut self) {
        let ctx = self.out.ctx.clone();
        let now = (self.profile.layers.clone(), self.profile.interval, self.profile.shuffle);
        if self.previewed.as_ref() != Some(&now) {
            // Sofort nachsehen, welche Bilder zu zeigen sind (für die Vorschau)
            let same_files = self.previewed.as_ref().is_some_and(|p| p.0.len() == now.0.len() && p.0.iter().zip(&now.0).all(|(a, b)| (&a.path, a.folder) == (&b.path, b.folder)) && (p.1, p.2) == (now.1, now.2));
            self.previewed = Some(now);
            if !same_files {
                self.found.clear();
                self.send_job(false, false);
            }
        }
        let Some(t) = self.pending else { return };
        let wait = Duration::from_millis(600);
        if t.elapsed() < wait || ctx.input(|i| i.pointer.any_down()) && !self.hidden {
            ctx.request_repaint_after(Duration::from_millis(150));
            return;
        }
        self.pending = None;
        self.save();
        if !self.monitors.is_empty() {
            self.send_job(self.settings.auto_apply, false);
        }
    }
}

impl eframe::App for App {
    /// Läuft auch bei ausgeblendetem Fenster
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        // Sicherheitsnetz: Zeigt das Fenstersystem ein beim Start versteckt gedachtes Fenster
        // trotzdem an (manche Windows-Versionen ignorieren with_visible beim Erzeugen),
        // blenden wir es in den ersten Frames aktiv wieder aus – ohne den Fokus zu nehmen.
        if self.hide_frames > 0 {
            self.hide_frames -= 1;
            if self.hidden {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                ctx.request_repaint();
            }
        }
        self.events();
        self.settle();
        self.sync_dimmer(ctx);
        if tray::QUIT.swap(false, std::sync::atomic::Ordering::Relaxed) {
            self.quit();
        }
        let current = self.saved.name.clone();
        if let Some(t) = &mut self.tray {
            let names: Vec<String> = self.profiles.iter().filter(|p| setup_score(&p.setup, &self.monitors) > 0).map(|p| p.name.clone()).collect();
            t.set(&names, &current);
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            self.save();
            if self.tray.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                self.hidden = true;
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let before = self.profile.clone();
        self.keys(&ctx);
        let bar = ui.visuals().window_fill;
        egui::Panel::top("leiste").frame(egui::Frame::new().fill(bar).inner_margin(Margin::symmetric(16, 10))).show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status").frame(egui::Frame::new().fill(bar).inner_margin(Margin::symmetric(14, 6))).show(ui, |ui| self.status_bar(ui));
        egui::Panel::left("bilder").resizable(false).default_size(236.0).frame(egui::Frame::new().fill(bar).inner_margin(Margin::same(14))).show(ui, |ui| self.library(ui));
        egui::Panel::right("eigenschaften").resizable(true).default_size(340.0).size_range(310.0..=520.0).frame(egui::Frame::new().fill(bar).inner_margin(Margin::same(14))).show(ui, |ui| self.props(ui));
        egui::CentralPanel::default().frame(egui::Frame::new().fill(ui.visuals().panel_fill).inner_margin(Margin::same(14))).show(ui, |ui| self.center(ui));
        self.settings_window(&ctx);
        self.help_window(&ctx);
        self.big_preview_window(&ctx);
        self.intro_window(&ctx);
        self.dialogs(&ctx);
        self.paint_toast(&ctx);

        // Rückgängig: Stand vor der Änderung merken; Ziehen und Tippen zählt als ein Schritt.
        // Ein Profilwechsel (anderes gespeichertes Profil, leerer Verlauf) ist keine Änderung.
        if self.profile != before && self.profile != self.saved {
            let continuous = ctx.egui_wants_keyboard_input() || ctx.input(|i| i.pointer.any_down());
            if self.last_edit.is_none_or(|t| !continuous && t.elapsed() > Duration::from_millis(400) || t.elapsed() > Duration::from_secs(1)) && before.setup == self.profile.setup {
                self.undo.push(before);
                self.redo.clear();
                if self.undo.len() > 100 {
                    self.undo.remove(0);
                }
            }
            self.last_edit = Some(Instant::now());
            self.pending = Some(Instant::now());
            ctx.request_repaint_after(Duration::from_millis(650));
        }
        if self.settings != self.saved_settings && !ctx.egui_wants_keyboard_input() {
            self.save_settings();
        }
    }

    fn on_exit(&mut self) {
        self.save();
    }
}

// ---------- Hilfsfunktionen ----------

fn to_r(r: Rect) -> R {
    R::new(0.0, 0.0, r.width() as f64, r.height() as f64)
}

/// Monitor-Pixel → Bildschirmposition in der Vorschau
fn to_rect(a: R, screen: Rect, k: f32) -> Rect {
    Rect::from_min_size(screen.min + vec2(a.x as f32, a.y as f32) * k, vec2(a.w as f32, a.h as f32) * k)
}

/// Rahmenring in der Vorschau zeichnen (vier Balken zwischen `outer` und `inner`).
/// `round_px`/`shadow_px` bereits in Vorschau-Pixeln (Eckenradius, Innenschatten).
#[allow(clippy::too_many_arguments)]
/// Farbfläche (Vollton oder Verlauf) in der Vorschau zeichnen.
fn paint_fill_preview(p: &egui::Painter, r: Rect, a: [u8; 3], b: [u8; 3], grad: bool, vert: bool) {
    let ca = Color32::from_rgb(a[0], a[1], a[2]);
    if !grad {
        p.rect_filled(r, 0.0, ca);
        return;
    }
    let cb = Color32::from_rgb(b[0], b[1], b[2]);
    let (tl, tr, br, bl) = if vert { (ca, ca, cb, cb) } else { (ca, cb, cb, ca) };
    let mut m = egui::Mesh::default();
    for (pos, col) in [(r.left_top(), tl), (r.right_top(), tr), (r.right_bottom(), br), (r.left_bottom(), bl)] {
        m.vertices.push(egui::epaint::Vertex { pos, uv: egui::epaint::WHITE_UV, color: col });
    }
    m.indices.extend([0, 1, 2, 0, 2, 3]);
    p.add(m);
}

#[allow(clippy::too_many_arguments)]
fn paint_frame_preview(p: &egui::Painter, outer: Rect, inner: Rect, a: [u8; 3], b: [u8; 3], grad: bool, vert: bool, round_px: f32, shadow_px: f32) {
    let inner = inner.intersect(outer);
    // Runde Ecken: den Ring als abgerundeten Strich zeichnen (Verlauf wird dabei als Vollton genähert).
    if round_px > 0.5 {
        let fw = (inner.left() - outer.left()).max(inner.top() - outer.top()).max(0.5);
        let path_r = (round_px - fw / 2.0).max(0.0);
        let mid = outer.shrink(fw / 2.0);
        let col = Color32::from_rgb(a[0], a[1], a[2]);
        p.rect_stroke(mid, CornerRadius::same(path_r.min(255.0) as u8), Stroke::new(fw, col), egui::StrokeKind::Middle);
        if shadow_px > 0.5 {
            let ri = (round_px - fw).max(0.0);
            p.rect_stroke(inner.shrink(shadow_px / 2.0), CornerRadius::same(ri.min(255.0) as u8), Stroke::new(shadow_px, Color32::from_black_alpha(90)), egui::StrokeKind::Middle);
        }
        return;
    }
    let col = |pt: Pos2| -> Color32 {
        if !grad {
            return Color32::from_rgb(a[0], a[1], a[2]);
        }
        let t = if vert { (pt.y - outer.top()) / outer.height().max(1.0) } else { (pt.x - outer.left()) / outer.width().max(1.0) };
        let t = t.clamp(0.0, 1.0);
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Color32::from_rgb(m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2]))
    };
    let bars = [
        Rect::from_min_max(outer.left_top(), pos2(outer.right(), inner.top())),
        Rect::from_min_max(pos2(outer.left(), inner.bottom()), outer.right_bottom()),
        Rect::from_min_max(pos2(outer.left(), inner.top()), pos2(inner.left(), inner.bottom())),
        Rect::from_min_max(pos2(inner.right(), inner.top()), pos2(outer.right(), inner.bottom())),
    ];
    for bar in bars {
        if bar.width() <= 0.0 || bar.height() <= 0.0 {
            continue;
        }
        if !grad {
            p.rect_filled(bar, 0.0, col(bar.left_top()));
        } else {
            let mut mesh = egui::Mesh::default();
            let i0 = mesh.vertices.len() as u32;
            for pt in [bar.left_top(), bar.right_top(), bar.right_bottom(), bar.left_bottom()] {
                mesh.colored_vertex(pt, col(pt));
            }
            mesh.add_triangle(i0, i0 + 1, i0 + 2);
            mesh.add_triangle(i0, i0 + 2, i0 + 3);
            p.add(mesh);
        }
    }
    if shadow_px > 0.5 {
        p.rect_stroke(inner.shrink(shadow_px / 2.0), CornerRadius::ZERO, Stroke::new(shadow_px, Color32::from_black_alpha(90)), egui::StrokeKind::Middle);
    }
}

/// Ebene mit derselben Rechnung wie im fertigen Bild zeichnen
#[allow(clippy::too_many_arguments)]
fn paint_layer(p: &egui::Painter, tex: &egui::TextureHandle, img: (f64, f64), area: R, k: f32, l: &Layer, screen: Rect, tint: Color32) {
    let d = to_rect(geometry::place(img, area, l), screen, k);
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    if l.fit != Fit::Tile {
        p.image(tex.id(), d, uv, tint);
        return;
    }
    let clip = p.clip_rect().intersect(to_rect(area, screen, k));
    // Winzige Kacheln wären nur Rauschen und würden die Oberfläche bremsen
    let (w, h) = (d.width().max(3.0), d.height().max(3.0));
    let start = |o: f32, s: f32, c: f32| c - (c - o).rem_euclid(s);
    let mut mesh = egui::Mesh::with_texture(tex.id());
    let mut y = start(d.top(), h, clip.top());
    while y < clip.bottom() {
        let mut x = start(d.left(), w, clip.left());
        while x < clip.right() {
            mesh.add_rect_with_uv(Rect::from_min_size(pos2(x, y), vec2(w, h)), uv, tint);
            x += w;
        }
        y += h;
    }
    p.add(mesh);
}

/// Einzeiliger, gekürzter Text in einem Rechteck
fn text_in(ui: &Ui, r: Rect, t: &str, size: f32, c: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(t.to_string(), FontId::proportional(size), c);
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width());
    let g = ui.painter().layout_job(job);
    ui.painter().galley(pos2(r.left(), r.center().y - g.size().y / 2.0), g, c);
}

fn note(ui: &Ui, r: Rect, t: &str, c: Color32) {
    let g = ui.painter().layout(t.to_string(), FontId::proportional(12.0), c, (r.width() - 16.0).max(20.0));
    let b = Rect::from_center_size(r.center(), g.size() + vec2(12.0, 8.0));
    let p = ui.painter().with_clip_rect(r);
    p.rect_filled(b, 4.0, Color32::from_black_alpha(180));
    p.galley(b.min + vec2(6.0, 4.0), g, c);
}

/// 3×3-Feld für die häufigsten Ausrichtungen
fn align_grid(ui: &mut Ui, a: &mut [f32; 2]) {
    let (r, resp) = ui.allocate_exact_size(vec2(66.0, 48.0), Sense::click());
    let v = ui.visuals();
    ui.painter().rect(r, 5.0, v.extreme_bg_color, v.widgets.noninteractive.bg_stroke, StrokeKind::Inside);
    let cell = r.size() / 3.0;
    let hover = resp.hover_pos().map(|p| (p - r.min) / cell).map(|c| (c.x.clamp(0.0, 2.0) as i32, c.y.clamp(0.0, 2.0) as i32));
    for y in 0..3 {
        for x in 0..3 {
            let c = r.min + vec2(x as f32 + 0.5, y as f32 + 0.5) * cell;
            let on = (a[0] - (x - 1) as f32).abs() < 0.02 && (a[1] - (y - 1) as f32).abs() < 0.02;
            let col = if on { accent(ui) } else { ui.visuals().weak_text_color() };
            ui.painter().circle_filled(c, if on || hover == Some((x, y)) { 5.0 } else { 2.5 }, col);
            if resp.clicked() && hover == Some((x, y)) {
                *a = [(x - 1) as f32, (y - 1) as f32];
            }
        }
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(t!("Ausrichten", "Align"));
}

fn uri_encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// egui-Taste → Windows-Virtual-Key (nur sinnvoll belegbare Tasten)
fn vk_of(key: egui::Key) -> Option<u32> {
    use egui::Key::*;
    let v = match key {
        A => 0x41, B => 0x42, C => 0x43, D => 0x44, E => 0x45, F => 0x46, G => 0x47, H => 0x48,
        I => 0x49, J => 0x4A, K => 0x4B, L => 0x4C, M => 0x4D, N => 0x4E, O => 0x4F, P => 0x50,
        Q => 0x51, R => 0x52, S => 0x53, T => 0x54, U => 0x55, V => 0x56, W => 0x57, X => 0x58,
        Y => 0x59, Z => 0x5A,
        Num0 => 0x30, Num1 => 0x31, Num2 => 0x32, Num3 => 0x33, Num4 => 0x34,
        Num5 => 0x35, Num6 => 0x36, Num7 => 0x37, Num8 => 0x38, Num9 => 0x39,
        F1 => 0x70, F2 => 0x71, F3 => 0x72, F4 => 0x73, F5 => 0x74, F6 => 0x75, F7 => 0x76, F8 => 0x77,
        F9 => 0x78, F10 => 0x79, F11 => 0x7A, F12 => 0x7B,
        ArrowLeft => 0x25, ArrowUp => 0x26, ArrowRight => 0x27, ArrowDown => 0x28,
        Space => 0x20, Enter => 0x0D, Tab => 0x09, Backspace => 0x08, Delete => 0x2E,
        Insert => 0x2D, Home => 0x24, End => 0x23, PageUp => 0x21, PageDown => 0x22,
        Minus => 0xBD, Plus | Equals => 0xBB,
        _ => return None,
    };
    Some(v)
}

/// Name eines Virtual-Keys für die Anzeige
fn vk_name(vk: u32) -> String {
    match vk {
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0x25 => "←".into(), 0x26 => "↑".into(), 0x27 => "→".into(), 0x28 => "↓".into(),
        0x20 => t!("Leer", "Space").into(), 0x0D => "Enter".into(), 0x09 => "Tab".into(),
        0x08 => t!("Rück", "Backspace").into(), 0x2E => t!("Entf", "Del").into(),
        0x2D => t!("Einfg", "Ins").into(), 0x24 => t!("Pos1", "Home").into(), 0x23 => "End".into(),
        0x21 => t!("Bild↑", "PgUp").into(), 0x22 => t!("Bild↓", "PgDn").into(),
        0xBD => "-".into(), 0xBB => "+".into(),
        _ => "?".into(),
    }
}

/// Tastenkürzel als Text, z. B. „Strg+Alt+N“
fn hotkey_text(hk: Option<[u32; 2]>) -> String {
    match hk {
        None => t!("nicht belegt", "not set").to_string(),
        Some([m, vk]) => {
            let mut s = vec![];
            if m & 0x0002 != 0 {
                s.push(t!("Strg", "Ctrl").to_string());
            }
            if m & 0x0001 != 0 {
                s.push("Alt".to_string());
            }
            if m & 0x0004 != 0 {
                s.push(t!("Umsch", "Shift").to_string());
            }
            if m & 0x0008 != 0 {
                s.push("Win".to_string());
            }
            s.push(vk_name(vk));
            s.join("+")
        }
    }
}
