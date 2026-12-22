//! Symbol im Infobereich mit Menü.

use crate::worker::{Event, Out};

#[cfg(windows)]
pub struct Tray {
    icon: tray_icon::TrayIcon,
    profiles: tray_icon::menu::Submenu,
    shown: (Vec<String>, String),
}

#[cfg(windows)]
impl Tray {
    /// Menü an Profile und aktives Profil anpassen
    pub fn set(&mut self, names: &[String], current: &str) {
        use tray_icon::menu::CheckMenuItem;
        if self.shown.0 == names && self.shown.1 == current {
            return;
        }
        let _ = self.icon.set_tooltip(Some(format!("WandWerk – {current}")));
        while self.profiles.remove_at(0).is_some() {}
        for n in names {
            let _ = self.profiles.append(&CheckMenuItem::with_id(format!("prof:{n}"), n.replace('&', "&&"), true, n == current, None));
        }
        self.shown = (names.to_vec(), current.to_string());
    }
    /// Windows schaltet den Haken beim Klick selbst um: beim nächsten `set` neu aufbauen
    pub fn invalidate(&mut self) {
        self.shown.0.clear();
        self.shown.1.clear();
    }
}

/// Vom Menü „Beenden“ gesetzt
pub static QUIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
pub fn create(out: &Out) -> Result<Tray, String> {
    use crate::ipc::Cmd;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
    use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let item = |id: &str, t: &str| MenuItem::with_id(id, t, true, None);
    let menu = Menu::new();
    let profiles = Submenu::new(t!("Profil", "Profile"), true);
    menu.append_items(&[
        &item("open", t!("WandWerk öffnen", "Open WandWerk")),
        &PredefinedMenuItem::separator(),
        &profiles,
        &item("prev", t!("Vorheriges Bild", "Previous picture")),
        &item("next", t!("Nächstes Bild", "Next picture")),
        &item("apply", t!("Neu anwenden", "Apply again")),
        &item("identify", t!("Monitore identifizieren", "Identify monitors")),
        &PredefinedMenuItem::separator(),
        &item("quit", t!("Beenden", "Quit")),
    ])
    .map_err(|e| e.to_string())?;
    let (rgba, n) = crate::icons::app_icon_rgba(32);
    let icon = TrayIconBuilder::new()
        .with_tooltip("WandWerk")
        .with_icon(tray_icon::Icon::from_rgba(rgba, n, n).map_err(|e| e.to_string())?)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()
        .map_err(|e| e.to_string())?;
    let o = out.clone();
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if matches!(e, TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }) {
            o.send(Event::Cmd(Cmd::Show));
        }
    }));
    let o = out.clone();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
        let c = match e.id.0.as_str() {
            "open" => Cmd::Show,
            "prev" => Cmd::PrevImage,
            "next" => Cmd::NextImage,
            "apply" => Cmd::Apply,
            "identify" => Cmd::Identify,
            "quit" => {
                QUIT.store(true, std::sync::atomic::Ordering::Relaxed);
                o.ctx.request_repaint();
                return;
            }
            id => match id.strip_prefix("prof:") {
                Some(n) => Cmd::Profile(n.to_string()),
                None => return,
            },
        };
        o.send(Event::Cmd(c));
    })));
    Ok(Tray { icon, profiles, shown: Default::default() })
}

#[cfg(not(windows))]
pub struct Tray;
#[cfg(not(windows))]
impl Tray {
    pub fn set(&mut self, _: &[String], _: &str) {}
    pub fn invalidate(&mut self) {}
}
#[cfg(not(windows))]
pub fn create(_: &Out) -> Result<Tray, String> {
    let _ = Event::Tick;
    Err(t!("Der Infobereich wird nur unter Windows unterstützt", "The notification area is only supported on Windows").into())
}
