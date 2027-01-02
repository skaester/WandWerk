//! Zugriff auf den Desktop: Monitore, Hintergrundbild, Farbschema, Autostart, Verknüpfungen.
//! Unter Linux wird alles nachgestellt (Tests und Vorschau): `WANDWERK_MONITORS` bzw. die Datei
//! `monitore.txt` in `WANDWERK_HOME`, Format „1920x1080+0+0:Name:Modell:Serie:Zoll;…“.

use crate::model::{Monitor, assign_keys};

/// Seriennummer und Name aus den EDID-Daten eines Monitors
#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_edid(e: &[u8]) -> (String, String) {
    if e.len() < 128 || e[..8] != [0, 255, 255, 255, 255, 255, 255, 0] {
        return Default::default();
    }
    let text = |tag: u8| {
        (0..4)
            .map(|i| &e[54 + i * 18..72 + i * 18])
            .find(|d| d[..3] == [0, 0, 0] && d[3] == tag)
            .map(|d| d[5..].iter().take_while(|&&c| c != 0x0a && c != 0).filter(|c| (0x20..0x7f).contains(*c)).map(|&c| c as char).collect::<String>().trim().to_string())
            .unwrap_or_default()
    };
    let mut serial = text(0xff);
    if serial.is_empty() {
        let n = u32::from_le_bytes([e[12], e[13], e[14], e[15]]);
        // 0, 1 und 0x01010101 sind verbreitete Platzhalter
        if n > 1 && n != 0x0101_0101 && n != u32::MAX {
            serial = n.to_string();
        }
    }
    (serial, text(0xfc))
}

/// Programme, die das Wallpaper selbst verwalten: (Name, Prozess, Kennzeichen im Bildpfad)
const MANAGERS: &[(&str, &str, &str)] = &[
    ("DisplayFusion", "displayfusion", "displayfusion"),
    ("DisplayFusion", "displayfusionservice", "displayfusion"),
    ("UltraMon", "ultramon", "ultramon"),
    ("Wallpaper Engine", "wallpaper64", "wallpaper_engine"),
    ("Wallpaper Engine", "wallpaper32", "wallpaper_engine"),
    ("Lively Wallpaper", "lively", "lively wallpaper"),
    ("Bing Wallpaper", "bingwallpaperapp", "bingwallpaper"),
    ("John’s Background Switcher", "backgroundswitcher", "johnsbackgroundswitcher"),
    ("BGInfo", "bginfo", "bginfo"),
    ("Actual Multiple Monitors", "actualmultiplemonitorscenter", "actual tools"),
];

/// Welches Programm steckt hinter dem fremden Bild? Der Bildpfad ist der beste Hinweis, sonst zählen laufende Programme.
pub fn manager_of(picture: &str, processes: &[String]) -> Option<&'static str> {
    let p = picture.to_lowercase();
    let running = |exe: &str| processes.iter().any(|x| x.to_lowercase().trim_end_matches(".exe") == exe);
    MANAGERS.iter().find(|m| p.contains(m.2)).or_else(|| MANAGERS.iter().find(|m| running(m.1))).map(|m| m.0)
}

/// Bilddiagonale in Zoll aus den EDID-Daten; 0, wenn sie fehlt oder nicht zum Seitenverhältnis passt
#[cfg_attr(not(windows), allow(dead_code))]
pub fn edid_inch(e: &[u8], w: i32, h: i32) -> f32 {
    if e.len() < 128 || w <= 0 || h <= 0 {
        return 0.0;
    }
    // Erste Zeitangabe in Millimetern, ersatzweise die groben Zentimeter
    let mm = (e[66] as u32 | (e[68] as u32 >> 4) << 8, e[67] as u32 | (e[68] as u32 & 15) << 8);
    let has_timing = e[54] != 0 || e[55] != 0;
    let ratio = w.max(h) as f32 / w.min(h) as f32;
    for (a, b, tolerance) in [if has_timing { (mm.0, mm.1, 0.08) } else { (0, 0, 0.0) }, (e[21] as u32 * 10, e[22] as u32 * 10, 0.12)] {
        let (a, b) = (a.max(b) as f32, a.min(b) as f32);
        // Manche Fernseher und Adapter melden nur das Seitenverhältnis (160 × 90, 1600 × 900)
        if b <= 0.0 || (a, b) == (160.0, 90.0) || (a, b) == (1600.0, 900.0) || (a / b / ratio - 1.0).abs() > tolerance {
            continue;
        }
        let inch = (a.hypot(b) / 25.4 * 10.0).round() / 10.0;
        if (5.0..=120.0).contains(&inch) {
            return inch;
        }
    }
    0.0
}

/// Gerätepfad `\\?\DISPLAY#DELA026#5&…&UID0#{…}` → (DELA026, 5&…&UID0)
#[cfg_attr(not(windows), allow(dead_code))]
pub fn split_path(p: &str) -> (String, String) {
    let mut it = p.split('#').skip(1);
    (it.next().unwrap_or_default().to_string(), it.next().unwrap_or_default().to_string())
}

/// Taskleiste auf mehreren Monitoren – die Einstellung von Windows, keine eigene
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Taskbar {
    pub all: bool,
    /// Schaltflächen: 0 = auf allen Taskleisten, 1 = Haupttaskleiste und die beim Fenster, 2 = nur die beim Fenster
    pub mode: u32,
    /// Von einer Gruppenrichtlinie abgeschaltet
    pub locked: bool,
    /// Tatsächlich vorhandene Taskleisten auf Nebenmonitoren
    pub shown: usize,
}

/// Reihenfolge wie auf dem Schreibtisch: von links nach rechts, dann von oben nach unten
fn finish(mut v: Vec<Monitor>) -> Vec<Monitor> {
    assign_keys(&mut v);
    v.sort_by_key(|m| (m.x, m.y));
    v
}

#[cfg(windows)]
pub use win::*;

#[cfg(windows)]
mod win {
    use super::*;
    use std::path::Path;
    use windows::Win32::Devices::Display::*;
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR};
    use winreg::RegKey;
    use winreg::enums::*;

    /// COM für den aufrufenden Hintergrund-Thread starten
    pub fn init_thread() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
    }

    fn take(p: PWSTR) -> String {
        unsafe {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as *const _));
            s
        }
    }

    fn wallpaper() -> windows::core::Result<IDesktopWallpaper> {
        unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
    }

    unsafe extern "system" fn mon_cb(h: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        unsafe {
            let v = &mut *(l.0 as *mut Vec<MONITORINFOEXW>);
            let mut mi = MONITORINFOEXW::default();
            mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(h, &mut mi as *mut _ as *mut MONITORINFO).as_bool() {
                v.push(mi);
            }
        }
        true.into()
    }

    fn infos() -> Vec<MONITORINFOEXW> {
        let mut v: Vec<MONITORINFOEXW> = vec![];
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(mon_cb), LPARAM(&mut v as *mut _ as isize));
        }
        v
    }

    fn wide(s: &[u16]) -> String {
        String::from_utf16_lossy(&s[..s.iter().position(|&c| c == 0).unwrap_or(s.len())])
    }

    fn device_id(device: &[u16]) -> String {
        let mut dd = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        // 1 = EDD_GET_DEVICE_INTERFACE_NAME
        let ok = unsafe { EnumDisplayDevicesW(PCWSTR(device.as_ptr()), 0, &mut dd, 1).as_bool() };
        if ok { wide(&dd.DeviceID) } else { String::new() }
    }

    /// Billiger Fingerabdruck der Anordnung – ändert er sich, lohnt die vollständige Abfrage
    pub fn signature() -> String {
        infos()
            .iter()
            .map(|i| {
                let (r, w) = (i.monitorInfo.rcMonitor, i.monitorInfo.rcWork);
                format!("{},{},{},{}/{},{},{},{}:{};", r.left, r.top, r.right, r.bottom, w.left, w.top, w.right, w.bottom, device_id(&i.szDevice))
            })
            .collect()
    }

    /// Anzeigenamen (z. B. „DELL U2720Q“) je Gerätepfad
    fn friendly_names() -> Vec<(String, String)> {
        unsafe {
            let (mut np, mut nm) = (0u32, 0u32);
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != ERROR_SUCCESS {
                return vec![];
            }
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
            if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None) != ERROR_SUCCESS {
                return vec![];
            }
            paths.truncate(np as usize);
            paths
                .iter()
                .filter_map(|p| {
                    let mut t = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
                    t.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
                    t.header.size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
                    t.header.adapterId = p.targetInfo.adapterId;
                    t.header.id = p.targetInfo.id;
                    (DisplayConfigGetDeviceInfo(&mut t.header) == 0).then(|| (wide(&t.monitorDevicePath), wide(&t.monitorFriendlyDeviceName)))
                })
                .collect()
        }
    }

    pub fn monitors() -> Result<Vec<Monitor>, String> {
        let names = friendly_names();
        let infos = infos();
        let listed = || -> windows::core::Result<Vec<(String, RECT)>> {
            unsafe {
                let d = wallpaper()?;
                Ok((0..d.GetMonitorDevicePathCount()?)
                    .filter_map(|i| {
                        let id = take(d.GetMonitorDevicePathAt(i).ok()?);
                        // Abgesteckte Monitore bleiben in der Liste, haben aber kein Rechteck
                        let r = d.GetMonitorRECT(&HSTRING::from(&id)).ok()?;
                        (!id.is_empty() && r.right > r.left && r.bottom > r.top).then_some((id, r))
                    })
                    .collect())
            }
        };
        // EnumDisplayMonitors (GDI) ist maßgeblich dafür, was wirklich auf dem Desktop liegt.
        let gdi: Vec<RECT> = infos.iter().map(|i| i.monitorInfo.rcMonitor).collect();
        let ids = match listed().ok().filter(|v| !v.is_empty()) {
            // Windows meldet über IDesktopWallpaper gelegentlich Phantom-Monitore (etwa bei Hybrid-GPUs
            // oder abgesteckten Docks), die nicht zum sichtbaren Desktop gehören. Nur behalten, was GDI kennt.
            Some(list) => {
                let real: Vec<_> = list.iter().filter(|(_, r)| gdi.contains(r)).cloned().collect();
                if real.is_empty() { list } else { real }
            }
            // Ersatzweise (z. B. solange der Explorer noch startet) dieselben Gerätepfade über GDI
            None => infos.iter().map(|i| (device_id(&i.szDevice), i.monitorInfo.rcMonitor)).filter(|x| !x.0.is_empty()).collect(),
        };
        let v = ids
            .into_iter()
            .map(|(id, r)| {
                let (model, instance) = split_path(&id);
                let edid: Vec<u8> = RegKey::predef(HKEY_LOCAL_MACHINE)
                    .open_subkey(format!(r"SYSTEM\CurrentControlSet\Enum\DISPLAY\{model}\{instance}\Device Parameters"))
                    .and_then(|k| k.get_raw_value("EDID"))
                    .map(|v| v.bytes.to_vec())
                    .unwrap_or_default();
                let (serial, edid_name) = parse_edid(&edid);
                let info = infos.iter().map(|i| i.monitorInfo).find(|i| i.rcMonitor == r);
                let work = info.map_or(r, |i| i.rcWork);
                let name = names.iter().find(|n| n.0.eq_ignore_ascii_case(&id)).map(|n| n.1.clone()).filter(|n| !n.is_empty()).unwrap_or(edid_name);
                Monitor {
                    key: String::new(),
                    name: if name.is_empty() { t!("Eingebauter Bildschirm", "Built-in display").to_string() } else { name },
                    x: r.left,
                    y: r.top,
                    w: r.right - r.left,
                    h: r.bottom - r.top,
                    work: [work.left, work.top, work.right - work.left, work.bottom - work.top],
                    primary: r.left == 0 && r.top == 0,
                    id,
                    model,
                    instance,
                    serial,
                    inch: edid_inch(&edid, r.right - r.left, r.bottom - r.top),
                }
            })
            .collect();
        Ok(finish(v))
    }

    /// Aktuelles Bild; leer = einfarbig, None = Abfrage nicht möglich (z. B. startet der Explorer gerade)
    pub fn get_wallpaper(id: &str) -> Option<String> {
        unsafe { wallpaper().ok()?.GetWallpaper(&HSTRING::from(id)).ok().map(take) }
    }

    /// Bild für genau einen Monitor setzen
    pub fn set_wallpaper(id: &str, file: &Path) -> Result<(), String> {
        unsafe {
            let d = wallpaper().map_err(|e| explain(&e))?;
            d.SetWallpaper(&HSTRING::from(id), &HSTRING::from(file.as_os_str())).map_err(|e| explain(&e))?;
            // Die Bilder sind pixelgenau; nur setzen, wenn nötig, sonst zeichnet Windows doppelt
            if d.GetPosition().is_ok_and(|p| p != DWPOS_FILL) {
                d.SetPosition(DWPOS_FILL).map_err(|e| explain(&e))?;
            }
        }
        Ok(())
    }

    /// Blendet Windows Hintergrundbilder aus (Barrierefreiheit: „Hintergrundbilder entfernen“)?
    pub fn background_hidden() -> bool {
        let mut b = BOOL(0);
        unsafe { SystemParametersInfoW(SPI_GETDISABLEOVERLAPPEDCONTENT, 0, Some(&mut b as *mut _ as *mut _), Default::default()) }.is_ok() && b.as_bool()
    }

    pub fn show_background() -> Result<(), String> {
        unsafe { SystemParametersInfoW(SPI_SETDISABLEOVERLAPPEDCONTENT, 0, None, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) }.map_err(|e| explain(&e))
    }

    /// Das über die klassische Schnittstelle gesetzte Bild
    pub fn get_spanned() -> Option<String> {
        let mut b = [0u16; 1024];
        unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, b.len() as u32, Some(b.as_mut_ptr() as *mut _), Default::default()) }.ok()?;
        Some(wide(&b))
    }

    /// Ein Bild über den ganzen Desktop setzen (klassisch, Modus „Strecken über alle Monitore“).
    /// Derselbe Weg wie DisplayFusion: Sperre lösen, Registry schreiben, setzen, Windows zum Neuladen anstoßen.
    pub fn set_spanned(file: &Path) -> Result<(), String> {
        // Eine Sperre im eigenen Konto (z. B. von DisplayFusion) würde das Setzen sonst blockieren
        let _ = clear_user_wallpaper_lock();
        let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(r"Control Panel\Desktop").map_err(|e| e.to_string())?;
        let p = file.to_string_lossy().to_string();
        k.set_value("WallpaperStyle", &"22")
            .and_then(|_| k.set_value("TileWallpaper", &"0"))
            .and_then(|_| k.set_value("WallPaper", &p))
            .map_err(|e| e.to_string())?;
        let f = HSTRING::from(file.as_os_str());
        let r = unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(f.as_ptr() as *mut _), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) };
        // Explorer anstoßen, die Einstellung neu einzulesen (hilft, wenn das Bild sonst erst verzögert erscheint)
        unsafe {
            let s = HSTRING::from("Policy");
            let _ = SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(s.as_ptr() as isize), SMTO_ABORTIFHUNG, 1500, None);
        }
        r.map_err(|e| explain(&e))
    }

    // Bewusste Sicherheits-/Compliance-Grenze – bitte NICHT aufweichen (gilt modellunabhängig):
    // WandWerk hebt ausschließlich eine Sperre im EIGENEN Benutzerkonto (HKCU) auf, und nur wenn der
    // Benutzer das ausdrücklich eingeschaltet hat (Einstellung override_lock). Solche HKCU-Sperren
    // stammen meist von einem anderen Wallpaper-Programm (z. B. DisplayFusion) und sind die eigene
    // Konfiguration des Benutzers auf seinem eigenen Rechner – das ist ein legitimer Eingriff.
    // Eine maschinenweite Sperre (HKLM) oder eine echte, vorgegebene Richtlinie (Policies\System
    // „Wallpaper“, PersonalizationCSP) wird NUR erkannt und erklärt, NIE umgangen – dafür sorgen die
    // !locked(HKLM)- und !prescribed(...)-Prüfungen unten. Diese Funktion also nicht auf HKLM oder
    // echte Richtlinien ausdehnen; eine Firmensperre bleibt eine Firmensperre.
    /// Ist die einzige Sperre der im eigenen Konto (HKCU) gesetzte Wert, den der Benutzer selbst wieder entfernen darf?
    pub fn removable_lock() -> bool {
        const BASE: &str = r"Software\Microsoft\Windows\CurrentVersion";
        let locked = |hive| RegKey::predef(hive).open_subkey(format!(r"{BASE}\Policies\ActiveDesktop")).and_then(|k| k.get_raw_value("NoChangingWallPaper")).ok().is_some_and(|v| v.to_string().trim_matches('"') != "0");
        let prescribed = |hive| {
            let r = RegKey::predef(hive);
            r.open_subkey(format!(r"{BASE}\Policies\System")).and_then(|k| k.get_value::<String, _>("Wallpaper")).is_ok_and(|w| !w.trim().is_empty())
                || r.open_subkey(format!(r"{BASE}\PersonalizationCSP")).is_ok_and(|k| k.get_value::<String, _>("DesktopImagePath").or_else(|_| k.get_value("DesktopImageUrl")).is_ok())
        };
        locked(HKEY_CURRENT_USER) && !locked(HKEY_LOCAL_MACHINE) && !prescribed(HKEY_CURRENT_USER) && !prescribed(HKEY_LOCAL_MACHINE)
    }

    /// Nur im eigenen Konto (HKCU): die Sperre abschalten – erst auf 0 setzen, dann entfernen – und prüfen, ob es wirkte
    pub fn clear_user_wallpaper_lock() -> Result<(), String> {
        const BASE: &str = r"Software\Microsoft\Windows\CurrentVersion";
        let mut errs = vec![];
        for sub in [r"Policies\ActiveDesktop", r"Policies\System"] {
            match RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(format!(r"{BASE}\{sub}"), KEY_SET_VALUE | KEY_QUERY_VALUE) {
                Ok(k) => {
                    // Erst abschalten (Wert 0), dann ganz entfernen – je nachdem, was Windows zulässt
                    let _ = k.set_value("NoChangingWallPaper", &0u32);
                    let _ = k.delete_value("NoChangingWallPaper");
                }
                // Schlüssel gibt es nicht (Fehler 2) – in Ordnung
                Err(e) if e.raw_os_error() == Some(2) => {}
                Err(e) => errs.push(format!("{sub}: {e}")),
            }
        }
        // Es zählt nur, ob die Sperre jetzt wirklich aus ist
        if !removable_lock() {
            Ok(())
        } else if errs.is_empty() {
            Err(t!("Windows erlaubt das Entfernen der Sperre nicht", "Windows does not allow removing the lock").into())
        } else {
            Err(errs.join("; "))
        }
    }

    pub fn is_admin() -> bool {
        unsafe { IsUserAnAdmin().as_bool() }
    }

    /// Läuft WandWerk unter einem anderen Konto als dem am Desktop angemeldeten? (eigenes, angemeldetes)
    pub fn other_account() -> Option<(String, String)> {
        use windows::Win32::System::RemoteDesktop::*;
        let ask = |class| unsafe {
            let (mut p, mut n) = (PWSTR::null(), 0);
            WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, class, &mut p, &mut n).ok()?;
            let s = p.to_string().unwrap_or_default();
            WTSFreeMemory(p.0 as *mut _);
            Some(s).filter(|s| !s.is_empty())
        };
        let desk = format!("{}\\{}", ask(WTSDomainName)?, ask(WTSUserName)?);
        let own = format!("{}\\{}", std::env::var("USERDOMAIN").ok()?, std::env::var("USERNAME").ok()?);
        (!own.eq_ignore_ascii_case(&desk)).then_some((own, desk))
    }

    /// WandWerk ein zweites Mal starten – mit oder ohne Administratorrechte
    pub fn start_again(admin: bool) -> Result<(), String> {
        let exe = HSTRING::from(std::env::current_exe().map_err(|e| e.to_string())?.as_os_str());
        // Ohne Rechte: der Explorer startet Programme mit den normalen Rechten des Benutzers
        let r = unsafe {
            if admin {
                ShellExecuteW(None, windows::core::w!("runas"), &exe, None, None, SW_SHOWNORMAL)
            } else {
                ShellExecuteW(None, windows::core::w!("open"), windows::core::w!("explorer.exe"), &HSTRING::from(format!("\"{}\"", exe.to_string_lossy())), None, SW_SHOWNORMAL)
            }
        };
        if r.0 as usize > 32 { Ok(()) } else { Err(t!("Windows hat den Start nicht erlaubt", "Windows did not allow the start").into()) }
    }

    /// Namen aller laufenden Programme
    pub fn processes() -> Vec<String> {
        use windows::Win32::System::Diagnostics::ToolHelp::*;
        let mut v = vec![];
        unsafe {
            let Ok(h) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
            let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut ok = Process32FirstW(h, &mut e).is_ok();
            while ok {
                v.push(wide(&e.szExeFile));
                ok = Process32NextW(h, &mut e).is_ok();
            }
            let _ = CloseHandle(h);
        }
        v
    }

    fn explain(e: &windows::core::Error) -> String {
        format!("{} (0x{:08X})", e.message(), e.code().0 as u32)
    }

    /// Richtlinien, die das Wallpaper vorgeben oder sperren – nur gelesen: (Kurzname, Registry-Fundstelle)
    pub fn wallpaper_policy() -> Vec<(String, String)> {
        const BASE: &str = r"Software\Microsoft\Windows\CurrentVersion";
        let mut v = vec![];
        for (hive, name) in [(HKEY_CURRENT_USER, "HKCU"), (HKEY_LOCAL_MACHINE, "HKLM")] {
            let root = RegKey::predef(hive);
            let key = |sub: &str| root.open_subkey(format!(r"{BASE}\{sub}")).ok();
            if let Some(w) = key(r"Policies\System").and_then(|k| k.get_value::<String, _>("Wallpaper").ok()).filter(|w| !w.trim().is_empty()) {
                v.push((t!("Desktophintergrund vorgegeben", "Desktop wallpaper is prescribed").into(), format!(r"{name}\{BASE}\Policies\System: Wallpaper = {w}")));
            }
            if key(r"Policies\ActiveDesktop").and_then(|k| k.get_raw_value("NoChangingWallPaper").ok()).is_some_and(|v| {
                // Manche Verwaltungswerkzeuge schreiben den Wert als Text statt als Zahl
                v.to_string().trim_matches('"') != "0"
            }) {
                v.push((t!("Ändern des Desktophintergrunds verhindert", "Changing the desktop wallpaper is prevented").into(), format!(r"{name}\{BASE}\Policies\ActiveDesktop: NoChangingWallPaper = 1")));
            }
            if let Some(w) = key("PersonalizationCSP").and_then(|k| k.get_value::<String, _>("DesktopImagePath").or_else(|_| k.get_value("DesktopImageUrl")).ok()).filter(|w| !w.trim().is_empty()) {
                v.push((t!("Desktophintergrund durch Geräteverwaltung (Intune) vorgegeben", "Desktop wallpaper is prescribed by device management (Intune)").into(), format!(r"{name}\{BASE}\PersonalizationCSP: DesktopImage = {w}")));
            }
        }
        v
    }

    /// Alles, was fürs Setzen des Wallpapers wichtig ist, als Text (ändert nichts)
    pub fn diagnose() -> String {
        let mut o = vec![];
        let win = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
        let get = |n: &str| win.as_ref().ok().and_then(|k| k.get_value::<String, _>(n).ok()).unwrap_or_default();
        o.push(format!("Windows: {} {} (Build {})", get("EditionID"), get("DisplayVersion"), get("CurrentBuildNumber")));
        o.push(format!("Administratorrechte: {}", is_admin()));
        o.push(other_account().map_or("Konto: wie am Desktop angemeldet".into(), |(a, b)| format!("Konto: {a}, am Desktop angemeldet: {b}")));
        let p = wallpaper_policy();
        o.push(if p.is_empty() { "Richtlinien: keine gefunden".into() } else { format!("Richtlinien:\n{}", p.iter().map(|x| format!("  {} – {}", x.0, x.1)).collect::<Vec<_>>().join("\n")) });
        let all = processes();
        let mut known: Vec<&str> = all.iter().filter_map(|p| manager_of("", std::slice::from_ref(p))).collect();
        known.sort();
        known.dedup();
        o.push(format!("Laufende Wallpaper-Programme: {}", if known.is_empty() { "keine bekannten".into() } else { known.join(", ") }));
        let d = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Control Panel\Desktop").and_then(|k| k.get_value::<String, _>("WallPaper"));
        o.push(format!("Control Panel\\Desktop WallPaper: {}", d.unwrap_or_else(|e| e.to_string())));
        o.push(format!("Klassisch gesetzt: {}", get_spanned().unwrap_or_default()));
        o.push(format!("Hintergrundbilder ausgeblendet: {}", background_hidden()));
        o.push(format!("Fernsitzung: {}", unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0));
        let write = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(r"Control Panel\Desktop", KEY_SET_VALUE);
        o.push(format!("Einstellungen schreibbar: {}", write.map_or_else(|e| e.to_string(), |_| "true".into())));
        // Weitere Vorgaben, deren Name nach Hintergrund oder Design klingt
        for (hive, h) in [(HKEY_CURRENT_USER, "HKCU"), (HKEY_LOCAL_MACHINE, "HKLM")] {
            for sub in [
                r"Software\Microsoft\Windows\CurrentVersion\Policies\System",
                r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer",
                r"Software\Microsoft\Windows\CurrentVersion\Policies\ActiveDesktop",
                r"Software\Policies\Microsoft\Windows\Personalization",
                r"Software\Policies\Microsoft\Windows\Control Panel\Desktop",
                r"Software\Microsoft\PolicyManager\current\device\Personalization",
                r"Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers",
            ] {
                let Ok(k) = RegKey::predef(hive).open_subkey(sub) else { continue };
                for (n, v) in k.enum_values().flatten() {
                    let l = n.to_lowercase();
                    if ["wallpaper", "desktop", "theme", "background"].iter().any(|w| l.contains(w)) && !l.contains("history") {
                        o.push(format!("  {h}\\{sub}: {n} = {}", v.to_string().chars().take(200).collect::<String>()));
                    }
                }
            }
        }
        let themes = std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Themes");
        match std::fs::read_dir(&themes) {
            Err(e) => o.push(format!("Themes-Ordner: {e}")),
            Ok(d) => {
                for f in d.flatten().filter(|f| f.file_name().to_string_lossy().starts_with("Transcoded")) {
                    let m = f.metadata().ok();
                    let age = m.as_ref().and_then(|m| m.modified().ok()?.elapsed().ok()).map_or(0, |a| a.as_secs());
                    o.push(format!("  Themes\\{}: {} Byte, vor {age} s", f.file_name().to_string_lossy(), m.map_or(0, |m| m.len())));
                }
            }
        }
        unsafe {
            match wallpaper() {
                Err(e) => o.push(format!("IDesktopWallpaper: {}", explain(&e))),
                Ok(d) => {
                    o.push(format!("Status: {}", d.GetStatus().map_or_else(|e| explain(&e), |s| format!("{}", s.0))));
                    o.push(format!("Position: {}", d.GetPosition().map_or_else(|e| explain(&e), |s| format!("{}", s.0))));
                    let n = d.GetMonitorDevicePathCount();
                    o.push(format!("Monitore: {}", n.as_ref().map_or_else(explain, |n| n.to_string())));
                    for i in 0..n.unwrap_or(0) {
                        let id = match d.GetMonitorDevicePathAt(i) {
                            Ok(p) => take(p),
                            Err(e) => {
                                o.push(format!("  {i}: {}", explain(&e)));
                                continue;
                            }
                        };
                        let h = HSTRING::from(&id);
                        let rect = d.GetMonitorRECT(&h);
                        let on_gdi = rect.as_ref().is_ok_and(|r| infos().iter().any(|i| i.monitorInfo.rcMonitor == *r));
                        let r = rect.map_or_else(|e| explain(&e), |r| format!("{},{} {}x{} · auf Desktop (GDI): {on_gdi}", r.left, r.top, r.right - r.left, r.bottom - r.top));
                        let w = d.GetWallpaper(&h).map_or_else(|e| explain(&e), take);
                        o.push(format!("  {i}: {id}\n     {r}\n     {w}"));
                    }
                }
            }
            o.push("EnumDisplayMonitors (GDI):".into());
            for i in infos() {
                let r = i.monitorInfo.rcMonitor;
                o.push(format!("  {},{} {}x{} · {}", r.left, r.top, r.right - r.left, r.bottom - r.top, device_id(&i.szDevice)));
            }
        }
        o.join("\n")
    }

    /// Windows-Design dunkel? (Umschalter u. a.: PowerToys Light Switch)
    pub fn dark() -> bool {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
            .and_then(|k| k.get_value::<u32, _>("SystemUsesLightTheme"))
            .is_ok_and(|v| v == 0)
    }

    /// Kennung des aktuellen virtuellen Desktops als „{GUID}“ (für FancyZones)
    pub fn virtual_desktop() -> Option<String> {
        let b = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops")
            .and_then(|k| k.get_raw_value("CurrentVirtualDesktop"))
            .ok()?
            .bytes;
        let g = windows::core::GUID::from_values(
            u32::from_le_bytes(b.get(0..4)?.try_into().ok()?),
            u16::from_le_bytes(b.get(4..6)?.try_into().ok()?),
            u16::from_le_bytes(b.get(6..8)?.try_into().ok()?),
            b.get(8..16)?.try_into().ok()?,
        );
        Some(format!("{{{g:?}}}"))
    }

    /// Nummer des aktuellen virtuellen Desktops (1-basiert) aus der Reihenfolge in der Registry.
    pub fn virtual_desktop_index() -> Option<u8> {
        let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops").ok()?;
        let cur = key.get_raw_value("CurrentVirtualDesktop").ok()?.bytes;
        if cur.len() != 16 {
            return None;
        }
        let ids = key.get_raw_value("VirtualDesktopIDs").ok()?.bytes;
        let i = ids.chunks_exact(16).position(|c| c == &cur[..])?;
        Some((i as u8).saturating_add(1))
    }

    /// Aktuelle Ortszeit (Stunde, Minute) für den Tagesplan
    pub fn local_hm() -> (u8, u8) {
        use windows::Win32::System::SystemInformation::GetLocalTime;
        let st = unsafe { GetLocalTime() };
        (st.wHour as u8, st.wMinute as u8)
    }

    const ADVANCED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
    const POLICY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";

    pub fn taskbar() -> Taskbar {
        let mut shown = 0;
        let mut last = None;
        while let Ok(h) = unsafe { FindWindowExW(None, last, windows::core::w!("Shell_SecondaryTrayWnd"), None) } {
            // Obergrenze, falls sich die Fensterliste währenddessen ändert
            if h.is_invalid() || shown >= 32 {
                break;
            }
            shown += 1;
            last = Some(h);
        }
        let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey(ADVANCED);
        let get = |n: &str| k.as_ref().ok().and_then(|k| k.get_value::<u32, _>(n).ok());
        let locked = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().any(|h| RegKey::predef(h).open_subkey(POLICY).and_then(|k| k.get_value::<u32, _>("TaskbarNoMultimon")).is_ok_and(|v| v != 0));
        // Ohne Eintrag gilt die Vorgabe der Windows-Version: am Ergebnis ablesen
        Taskbar { all: get("MMTaskbarEnabled").map_or(shown > 0, |v| v != 0), mode: get("MMTaskbarMode").unwrap_or(0).min(2), locked, shown }
    }

    pub fn set_taskbar(t: Taskbar) -> Result<(), String> {
        let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(ADVANCED).map_err(|e| e.to_string())?;
        k.set_value("MMTaskbarEnabled", &(t.all as u32)).map_err(|e| e.to_string())?;
        k.set_value("MMTaskbarMode", &t.mode).map_err(|e| e.to_string())?;
        // Der Explorer liest seine Taskleisten-Einstellungen daraufhin neu ein. Mit Zeitlimit statt
        // SendNotifyMessage, weil der Text bis zur Zustellung gültig bleiben muss; eigener Thread,
        // damit hängende Programme die Oberfläche nicht aufhalten.
        std::thread::spawn(|| unsafe {
            let text = windows::core::w!("TraySettings");
            SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(text.0 as isize), SMTO_ABORTIFHUNG, 1000, None);
        });
        Ok(())
    }

    /// Explorer (Taskleiste, Desktop) neu starten; offene Ordnerfenster schließen sich dabei
    pub fn restart_explorer() {
        std::thread::spawn(|| {
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new("taskkill").args(["/f", "/im", "explorer.exe"]).creation_flags(0x0800_0000).status();
            // Meist startet Windows ihn selbst wieder; sonst nachhelfen
            for _ in 0..12 {
                std::thread::sleep(std::time::Duration::from_millis(250));
                if unsafe { FindWindowW(windows::core::w!("Shell_TrayWnd"), None) }.is_ok_and(|h| !h.is_invalid()) {
                    return;
                }
            }
            let _ = std::process::Command::new("explorer.exe").spawn();
        });
    }

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

    pub fn autostart() -> bool {
        RegKey::predef(HKEY_CURRENT_USER).open_subkey(RUN_KEY).and_then(|k| k.get_value::<String, _>("WandWerk")).is_ok()
    }

    pub fn set_autostart(on: bool) -> Result<(), String> {
        let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN_KEY).map_err(|e| e.to_string())?;
        if on {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            k.set_value("WandWerk", &format!("\"{}\" --tray", exe.display())).map_err(|e| e.to_string())
        } else {
            let _ = k.delete_value("WandWerk");
            Ok(())
        }
    }

    /// `wandwerk:`-Adressen auf dieses Programm zeigen lassen
    pub fn register_uri() {
        let Ok(exe) = std::env::current_exe() else { return };
        let r = || -> std::io::Result<()> {
            let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(r"Software\Classes\wandwerk")?;
            k.set_value("", &"URL:WandWerk")?;
            k.set_value("URL Protocol", &"")?;
            let (c, _) = k.create_subkey(r"shell\open\command")?;
            c.set_value("", &format!("\"{}\" \"%1\"", exe.display()))
        };
        let _ = r();
    }

    /// Mit dem Installer installiert? Nur dann darf das Setup still aktualisieren.
    pub fn installed() -> bool {
        let dir: Option<String> = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\WandWerk")
            .and_then(|k| k.get_value("InstallLocation"))
            .ok();
        let exe = std::env::current_exe().ok().and_then(|e| e.canonicalize().ok());
        dir.and_then(|d| Path::new(&d).canonicalize().ok()).is_some_and(|d| exe.is_some_and(|e| e.parent() == Some(&d)))
    }

    /// Startmenü-Einträge je Profil (Name, Argumente); PowerToys Run und die Befehlspalette finden sie von selbst.
    /// Eine leere Liste entfernt den Ordner wieder.
    pub fn sync_shortcuts(list: &[(String, String)]) -> Result<(), String> {
        let dir = dirs::config_dir().ok_or("APPDATA")?.join(r"Microsoft\Windows\Start Menu\Programs\WandWerk Profile");
        let wanted: Vec<_> = list.iter().map(|(n, a)| (dir.join(format!("{}.lnk", crate::store::file_stem(n))), a)).collect();
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if e.path().extension().is_some_and(|x| x == "lnk") && !wanted.iter().any(|w| w.0 == e.path()) {
                let _ = std::fs::remove_file(e.path());
            }
        }
        if wanted.is_empty() {
            let _ = std::fs::remove_dir(&dir);
            return Ok(());
        }
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        for (file, args) in wanted {
            let r = || -> windows::core::Result<()> {
                unsafe {
                    let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                    l.SetPath(&HSTRING::from(exe.as_os_str()))?;
                    l.SetArguments(&HSTRING::from(args.as_str()))?;
                    l.cast::<IPersistFile>()?.Save(&HSTRING::from(file.as_os_str()), true)
                }
            };
            r().map_err(|e| e.message())?;
        }
        Ok(())
    }

    /// Mauszeiger in Bildschirm-Pixeln (egui erfährt sie beim Ziehen aus dem Explorer nicht)
    pub fn cursor() -> Option<(i32, i32)> {
        let mut p = POINT::default();
        unsafe { GetCursorPos(&mut p).ok()? };
        Some((p.x, p.y))
    }

    struct Plate {
        number: String,
        name: String,
    }

    unsafe extern "system" fn plate_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            if msg != WM_PAINT {
                return DefWindowProcW(h, msg, w, l);
            }
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            let brush = CreateSolidBrush(COLORREF(0x00b8_5f00)); // BGR: Akzentblau #005FB8
            FillRect(dc, &r, brush);
            let _ = DeleteObject(brush.into());
            let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Plate;
            if let Some(p) = p.as_ref() {
                SetBkMode(dc, TRANSPARENT);
                SetTextColor(dc, COLORREF(0x00ff_ffff));
                let size = r.bottom;
                let text = |s: &str, height: i32, weight: i32, mut area: RECT, flags: DRAW_TEXT_FORMAT| {
                    let f = CreateFontW(-height, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, windows::core::w!("Segoe UI"));
                    let old = SelectObject(dc, f.into());
                    let mut t: Vec<u16> = s.encode_utf16().collect();
                    DrawTextW(dc, &mut t, &mut area, flags | DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
                    SelectObject(dc, old);
                    let _ = DeleteObject(f.into());
                };
                text(&p.number, size * 6 / 10, 600, RECT { bottom: size * 8 / 10, ..r }, DRAW_TEXT_FORMAT(0));
                text(&p.name, size / 12, 400, RECT { left: size / 20, right: r.right - size / 20, top: size * 78 / 100, bottom: size * 95 / 100 }, DT_END_ELLIPSIS);
            }
            let _ = EndPaint(h, &ps);
            LRESULT(0)
        }
    }

    /// Große Nummer in der Mitte jedes Monitors einblenden (klickt durch, nimmt keinen Fokus)
    pub fn identify(list: Vec<(String, Monitor)>, time: std::time::Duration) {
        use std::sync::atomic::{AtomicBool, Ordering};
        static BUSY: AtomicBool = AtomicBool::new(false);
        if BUSY.swap(true, Ordering::AcqRel) {
            return;
        }
        std::thread::spawn(move || unsafe {
            let class = windows::core::w!("WandWerkNummer");
            // Mehrfaches Anmelden derselben Klasse schlägt folgenlos fehl
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plate_proc), lpszClassName: class, ..Default::default() });
            let mut open = vec![];
            for (number, m) in list {
                let s = m.w.min(m.h) * 2 / 5;
                let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
                let Ok(h) = CreateWindowExW(ex, class, None, WS_POPUP, m.x + (m.w - s) / 2, m.y + (m.h - s) / 2, s, s, None, None, None, None) else { continue };
                let plate = Box::new(Plate { number, name: m.name });
                SetWindowLongPtrW(h, GWLP_USERDATA, &*plate as *const Plate as isize);
                let _ = SetLayeredWindowAttributes(h, COLORREF(0), 235, LWA_ALPHA);
                SetWindowRgn(h, Some(CreateRoundRectRgn(0, 0, s + 1, s + 1, s / 6, s / 6)), true);
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                open.push((h, plate));
            }
            let end = std::time::Instant::now() + time;
            while std::time::Instant::now() < end {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            for (h, plate) in open {
                let _ = DestroyWindow(h);
                drop(plate);
            }
            BUSY.store(false, Ordering::Release);
        });
    }

    pub fn open(target: &str) {
        unsafe {
            ShellExecuteW(None, windows::core::w!("open"), &HSTRING::from(target), None, None, SW_SHOWNORMAL);
        }
    }

    /// Datei im Explorer anzeigen und markieren (zum Weitergeben).
    pub fn reveal(path: &str) {
        unsafe {
            ShellExecuteW(None, windows::core::w!("open"), windows::core::w!("explorer.exe"), &HSTRING::from(format!("/select,\"{path}\"")), None, SW_SHOWNORMAL);
        }
    }

    pub fn message_box(title: &str, text: &str) {
        unsafe {
            MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), MB_OK | MB_ICONINFORMATION);
        }
    }

    pub fn system_lang_is_german() -> bool {
        unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() & 0x3ff == 0x07 }
    }

    /// Griff auf die systemweiten Tastenkürzel: ein eigener Thread hält die Registrierung.
    pub struct Hotkeys {
        tid: u32,
        tx: std::sync::mpsc::Sender<Vec<(u32, u32, u32)>>,
    }

    impl Hotkeys {
        /// Neue Belegung setzen: je Eintrag (id, Modifikatoren, Virtual-Key).
        pub fn set(&self, keys: Vec<(u32, u32, u32)>) {
            let _ = self.tx.send(keys);
            unsafe {
                let _ = PostThreadMessageW(self.tid, WM_APP, WPARAM(0), LPARAM(0));
            }
        }
    }

    impl Drop for Hotkeys {
        fn drop(&mut self) {
            unsafe {
                let _ = PostThreadMessageW(self.tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
    }

    /// Systemweite Tastenkürzel registrieren; `fire` wird mit der id des ausgelösten Kürzels aufgerufen.
    pub fn start_hotkeys(fire: impl Fn(u32) + Send + 'static) -> Hotkeys {
        use windows::Win32::System::Threading::GetCurrentThreadId;
        use windows::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey};
        let (tx, rx) = std::sync::mpsc::channel::<Vec<(u32, u32, u32)>>();
        let (tid_tx, tid_rx) = std::sync::mpsc::channel::<u32>();
        std::thread::spawn(move || unsafe {
            // Nachrichtenschlange des Threads erzwingen, damit PostThreadMessage ankommt
            let mut msg = MSG::default();
            let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
            let _ = tid_tx.send(GetCurrentThreadId());
            let mut ids: Vec<i32> = vec![];
            loop {
                let r = GetMessageW(&mut msg, None, 0, 0);
                if r.0 <= 0 {
                    break; // 0 = WM_QUIT, -1 = Fehler
                }
                if msg.message == WM_HOTKEY {
                    fire(msg.wParam.0 as u32);
                } else if msg.message == WM_APP {
                    // jüngste Liste nehmen
                    let mut latest = None;
                    while let Ok(v) = rx.try_recv() {
                        latest = Some(v);
                    }
                    if let Some(keys) = latest {
                        for id in ids.drain(..) {
                            let _ = UnregisterHotKey(None, id);
                        }
                        for (id, mods, vk) in keys {
                            let m = HOT_KEY_MODIFIERS(mods | MOD_NOREPEAT.0);
                            if RegisterHotKey(None, id as i32, m, vk).is_ok() {
                                ids.push(id as i32);
                            }
                        }
                    }
                }
            }
            for id in ids.drain(..) {
                let _ = UnregisterHotKey(None, id);
            }
        });
        let tid = tid_rx.recv().unwrap_or(0);
        Hotkeys { tid, tx }
    }

    /// Ein abzudunkelnder Monitor: Rechteck (Bildschirmpixel) und Alpha 0…255
    pub type DimRect = (i32, i32, i32, i32, u8);

    /// Griff auf die Abdunkel-Overlays: ein eigener Thread hält die Fenster und pumpt ihre Nachrichten.
    pub struct Dimmer {
        tid: u32,
        tx: std::sync::mpsc::Sender<Vec<DimRect>>,
    }

    impl Dimmer {
        /// Neue Overlays setzen: je Eintrag ein Monitor-Rechteck mit Alpha. Leer = alles aus.
        pub fn set(&self, rects: Vec<DimRect>) {
            let _ = self.tx.send(rects);
            unsafe {
                let _ = PostThreadMessageW(self.tid, WM_APP, WPARAM(0), LPARAM(0));
            }
        }
    }

    impl Drop for Dimmer {
        fn drop(&mut self) {
            unsafe {
                let _ = PostThreadMessageW(self.tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
    }

    unsafe extern "system" fn dim_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            match msg {
                WM_PAINT => {
                    let mut ps = PAINTSTRUCT::default();
                    let hdc = BeginPaint(h, &mut ps);
                    let mut rc = RECT::default();
                    let _ = GetClientRect(h, &mut rc);
                    let brush = CreateSolidBrush(COLORREF(0)); // schwarz
                    FillRect(hdc, &rc, brush);
                    let _ = DeleteObject(brush.into());
                    let _ = EndPaint(h, &ps);
                    LRESULT(0)
                }
                // Klicks durchreichen: das Overlay darf nie Eingaben fangen
                WM_NCHITTEST => LRESULT(-1), // HTTRANSPARENT
                _ => DefWindowProcW(h, msg, w, l),
            }
        }
    }

    /// Abdunkel-Overlays starten. Click-through, immer oben, ohne Fokus zu nehmen.
    pub fn start_dimmer() -> Dimmer {
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::System::Threading::GetCurrentThreadId;
        let (tx, rx) = std::sync::mpsc::channel::<Vec<DimRect>>();
        let (tid_tx, tid_rx) = std::sync::mpsc::channel::<u32>();
        std::thread::spawn(move || unsafe {
            let hinst: HINSTANCE = GetModuleHandleW(None).map(|h| h.into()).unwrap_or_default();
            let class = windows::core::w!("WandWerkDim");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(dim_proc),
                hInstance: hinst,
                lpszClassName: class,
                hCursor: HCURSOR::default(),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let mut msg = MSG::default();
            let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
            let _ = tid_tx.send(GetCurrentThreadId());
            let mut wins: Vec<HWND> = vec![];
            let ex = WINDOW_EX_STYLE(WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0 | WS_EX_TOPMOST.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0);
            loop {
                let r = GetMessageW(&mut msg, None, 0, 0);
                if r.0 <= 0 {
                    break;
                }
                if msg.message == WM_APP {
                    let mut latest = None;
                    while let Ok(v) = rx.try_recv() {
                        latest = Some(v);
                    }
                    if let Some(rects) = latest {
                        // Fehlende Fenster anlegen
                        while wins.len() < rects.len() {
                            let hwnd = CreateWindowExW(ex, class, PCWSTR::null(), WS_POPUP, 0, 0, 0, 0, None, None, Some(hinst), None).unwrap_or_default();
                            wins.push(hwnd);
                        }
                        for (i, hwnd) in wins.iter().enumerate() {
                            if let Some(&(x, y, w, h, a)) = rects.get(i) {
                                let _ = SetLayeredWindowAttributes(*hwnd, COLORREF(0), a, LWA_ALPHA);
                                let _ = SetWindowPos(*hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE);
                                let _ = ShowWindow(*hwnd, SW_SHOWNOACTIVATE);
                                let _ = InvalidateRect(Some(*hwnd), None, true);
                            } else {
                                let _ = ShowWindow(*hwnd, SW_HIDE);
                            }
                        }
                    }
                } else {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            for hwnd in wins.drain(..) {
                let _ = DestroyWindow(hwnd);
            }
        });
        let tid = tid_rx.recv().unwrap_or(0);
        Dimmer { tid, tx }
    }

    /// Rechteck (Bildschirmpixel) des Monitors, auf dem das aktive Fenster liegt.
    pub fn active_monitor_rect() -> Option<[i32; 4]> {
        unsafe {
            let fg = GetForegroundWindow();
            if fg.0.is_null() {
                return None;
            }
            let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONULL);
            if mon.0.is_null() {
                return None;
            }
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetMonitorInfoW(mon, &mut mi).as_bool() {
                let r = mi.rcMonitor;
                Some([r.left, r.top, r.right - r.left, r.bottom - r.top])
            } else {
                None
            }
        }
    }
}

#[cfg(not(windows))]
pub use sim::*;

#[cfg(not(windows))]
mod sim {
    use super::*;
    use std::path::{Path, PathBuf};

    fn home() -> PathBuf {
        crate::store::Store::open().dir
    }

    pub fn init_thread() {}

    pub fn signature() -> String {
        std::fs::read_to_string(home().join("monitore.txt")).ok().or_else(|| std::env::var("WANDWERK_MONITORS").ok()).unwrap_or_else(|| "2560x1440+0+0:DELL U2720Q:DELA0EC:7K1;1920x1080+2560+200:LG 24MK:GSM5B34:".into())
    }

    pub fn monitors() -> Result<Vec<Monitor>, String> {
        let v = signature()
            .trim()
            .split(';')
            .enumerate()
            .filter_map(|(i, s)| {
                let mut f = s.split(':');
                let g: Vec<i32> = f.next()?.replace("+-", "+~").split(['x', '+']).filter_map(|n| n.replace('~', "-").parse().ok()).collect();
                let [w, h, x, y] = g[..] else { return None };
                let mut next = || f.next().unwrap_or_default().to_string();
                let (name, model, serial, inch) = (next(), next(), next(), next().parse().unwrap_or(0.0));
                Some(Monitor { key: String::new(), name, x, y, w, h, work: [x, y, w, h - 48], primary: x == 0 && y == 0, id: format!("SIM{i}"), model, instance: format!("5&1&0&UID{i}"), serial, inch })
            })
            .collect();
        Ok(finish(v))
    }

    pub fn get_wallpaper(id: &str) -> Option<String> {
        // Datei `leer`: Setzen je Monitor bleibt wirkungslos
        if home().join("leer").exists() {
            return Some(String::new());
        }
        std::fs::read_to_string(home().join(format!("desktop-{id}.txt"))).ok()
    }
    pub fn set_wallpaper(id: &str, file: &Path) -> Result<(), String> {
        // Richtlinie oder DisplayFusion: Windows meldet Erfolg, ändert aber nichts
        if home().join("richtlinie").exists() || home().join("programme").exists() || home().join("leer").exists() {
            return Ok(());
        }
        std::fs::write(home().join(format!("desktop-{id}.txt")), file.display().to_string()).map_err(|e| e.to_string())
    }
    pub fn wallpaper_policy() -> Vec<(String, String)> {
        std::fs::read_to_string(home().join("richtlinie")).map(|t| vec![(t!("Desktophintergrund vorgegeben", "Desktop wallpaper is prescribed").into(), t.trim().to_string())]).unwrap_or_default()
    }
    /// Datei `ausgeblendet`
    pub fn background_hidden() -> bool {
        home().join("ausgeblendet").exists()
    }
    pub fn show_background() -> Result<(), String> {
        std::fs::remove_file(home().join("ausgeblendet")).map_err(|e| e.to_string())
    }
    pub fn get_spanned() -> Option<String> {
        std::fs::read_to_string(home().join("gespannt.txt")).ok()
    }
    pub fn set_spanned(file: &Path) -> Result<(), String> {
        std::fs::write(home().join("gespannt.txt"), file.display().to_string()).map_err(|e| e.to_string())
    }
    /// Datei `sperre_entfernbar`
    pub fn removable_lock() -> bool {
        home().join("sperre_entfernbar").exists()
    }
    pub fn clear_user_wallpaper_lock() -> Result<(), String> {
        let _ = std::fs::remove_file(home().join("richtlinie"));
        let _ = std::fs::remove_file(home().join("sperre_entfernbar"));
        Ok(())
    }
    pub fn is_admin() -> bool {
        home().join("admin").exists()
    }
    /// Datei `konto`: Name des Kontos, unter dem WandWerk angeblich läuft
    pub fn other_account() -> Option<(String, String)> {
        std::fs::read_to_string(home().join("konto")).ok().map(|k| (k.trim().to_string(), "SIM".into()))
    }
    pub fn start_again(_admin: bool) -> Result<(), String> {
        std::env::current_exe().and_then(|e| std::process::Command::new(e).spawn()).map(|_| ()).map_err(|e| e.to_string())
    }
    /// Datei `programme`: ein Programm je Zeile
    pub fn processes() -> Vec<String> {
        std::fs::read_to_string(home().join("programme")).unwrap_or_default().lines().map(String::from).collect()
    }
    pub fn diagnose() -> String {
        format!("Simulation\nRichtlinien: {:?}", wallpaper_policy())
    }
    pub fn dark() -> bool {
        home().join("dunkel").exists()
    }
    pub fn virtual_desktop() -> Option<String> {
        virtual_desktop_index().map(|n| format!("sim-{n}"))
    }
    /// Datei `desktop`: Nummer des aktuellen virtuellen Desktops (1-basiert)
    pub fn virtual_desktop_index() -> Option<u8> {
        std::fs::read_to_string(home().join("desktop")).ok()?.trim().parse().ok()
    }
    /// Datei `uhrzeit` (HH:MM) für Tests, sonst Systemzeit (UTC in der Simulation)
    pub fn local_hm() -> (u8, u8) {
        if let Ok(t) = std::fs::read_to_string(home().join("uhrzeit")) {
            let mut it = t.trim().split(':');
            if let (Some(Ok(h)), Some(Ok(m))) = (it.next().map(str::parse::<u8>), it.next().map(str::parse::<u8>)) {
                return (h, m);
            }
        }
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        (((secs / 3600) % 24) as u8, ((secs / 60) % 60) as u8)
    }
    pub fn autostart() -> bool {
        false
    }
    pub fn set_autostart(_: bool) -> Result<(), String> {
        Err(t!("Nur unter Windows möglich", "Only available on Windows").into())
    }
    /// Datei `taskleiste`: „an Modus gesperrt vorhandene“, z. B. „1 0 0 2“
    pub fn taskbar() -> Taskbar {
        let t = std::fs::read_to_string(home().join("taskleiste")).unwrap_or_default();
        let v: Vec<u32> = t.split_whitespace().filter_map(|n| n.parse().ok()).collect();
        let [all, mode, locked, shown] = v[..] else { return Taskbar::default() };
        Taskbar { all: all != 0, mode, locked: locked != 0, shown: shown as usize }
    }
    pub fn set_taskbar(t: Taskbar) -> Result<(), String> {
        std::fs::write(home().join("taskleiste"), format!("{} {} {} {}", t.all as u32, t.mode, t.locked as u32, t.shown)).map_err(|e| e.to_string())
    }
    pub fn restart_explorer() {
        println!("Explorer neu starten");
    }
    pub fn register_uri() {}
    pub fn installed() -> bool {
        false
    }
    pub fn sync_shortcuts(_: &[(String, String)]) -> Result<(), String> {
        Ok(())
    }
    pub fn cursor() -> Option<(i32, i32)> {
        None
    }
    pub fn identify(list: Vec<(String, Monitor)>, _: std::time::Duration) {
        for (n, m) in list {
            println!("Nummer {n}: {} bei {},{}", m.name, m.x, m.y);
        }
    }
    pub fn open(target: &str) {
        println!("open {target}");
    }
    pub fn reveal(path: &str) {
        println!("reveal {path}");
    }
    pub fn message_box(title: &str, text: &str) {
        println!("{title}\n{text}");
    }
    pub fn system_lang_is_german() -> bool {
        !std::env::var("LANG").unwrap_or_default().starts_with("en")
    }

    /// Nachgestellt: globale Tastenkürzel gibt es nur unter Windows.
    pub struct Hotkeys;
    impl Hotkeys {
        pub fn set(&self, keys: Vec<(u32, u32, u32)>) {
            let _ = keys;
        }
    }
    pub fn start_hotkeys(_fire: impl Fn(u32) + Send + 'static) -> Hotkeys {
        Hotkeys
    }

    pub type DimRect = (i32, i32, i32, i32, u8);

    /// Nachgestellt: Abdunkel-Overlays gibt es nur unter Windows.
    pub struct Dimmer;
    impl Dimmer {
        pub fn set(&self, rects: Vec<DimRect>) {
            let _ = rects;
        }
    }
    pub fn start_dimmer() -> Dimmer {
        Dimmer
    }

    /// Nachgestellt: aktiver Monitor über Datei `aktiv` (Index) im WANDWERK_HOME, sonst keiner.
    pub fn active_monitor_rect() -> Option<[i32; 4]> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edid() {
        let mut e = vec![0u8; 128];
        e[..8].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 0]);
        e[12..16].copy_from_slice(&123456u32.to_le_bytes());
        assert_eq!(parse_edid(&e).0, "123456");
        e[72..90].copy_from_slice(b"\0\0\0\xff\0ABC123\n      ");
        e[90..108].copy_from_slice(b"\0\0\0\xfc\0DELL U2720Q\n ");
        assert_eq!(parse_edid(&e), ("ABC123".into(), "DELL U2720Q".into()));
        assert_eq!(parse_edid(&e[..50]), Default::default());
    }

    #[test]
    fn finds_wallpaper_managers() {
        let run = ["explorer.exe".to_string(), "DisplayFusion.exe".to_string()];
        assert_eq!(manager_of(r"C:\Users\x\AppData\Local\DisplayFusion\WallpaperGenerated_2_Full.png", &[]), Some("DisplayFusion"));
        assert_eq!(manager_of(r"C:\Bilder\a.jpg", &run), Some("DisplayFusion"));
        // Der Pfad zählt mehr als ein zufällig laufendes Programm
        assert_eq!(manager_of(r"C:\x\Realtime Soft\UltraMon\UltraMon Wallpaper.bmp", &run), Some("UltraMon"));
        assert_eq!(manager_of(r"C:\Bilder\a.jpg", &run[..1]), None);
        // Auch der Hintergrunddienst von DisplayFusion wird erkannt
        let svc = ["explorer.exe".to_string(), "DisplayFusionService.exe".to_string()];
        assert_eq!(manager_of(r"C:\Bilder\a.jpg", &svc), Some("DisplayFusion"));
    }

    #[test]
    fn physical_size() {
        let mut e = vec![0u8; 128];
        assert_eq!(edid_inch(&e, 1920, 1080), 0.0);
        // 597 × 336 mm (27 Zoll)
        (e[54], e[66], e[67], e[68]) = (1, 0x55, 0x50, 0x21);
        assert_eq!(edid_inch(&e, 2560, 1440), 27.0);
        assert_eq!(edid_inch(&e, 1440, 2560), 27.0, "hochkant");
        assert_eq!(edid_inch(&e, 1280, 1024), 0.0, "falsches Seitenverhältnis");
        // Nur Seitenverhältnis gemeldet: Zentimeter-Angabe benutzen
        (e[66], e[67], e[68], e[21], e[22]) = (160, 90, 0, 53, 30);
        assert_eq!(edid_inch(&e, 1920, 1080), 24.0);
    }

    #[test]
    fn device_path() {
        assert_eq!(split_path(r"\\?\DISPLAY#GSM1388#4&125707d6&0&UID8388688#{e6f07b5f-ee97}"), ("GSM1388".into(), "4&125707d6&0&UID8388688".into()));
        assert_eq!(split_path("x"), Default::default());
    }
}
