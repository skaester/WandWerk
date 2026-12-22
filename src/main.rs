//! WandWerk – Hintergrundbilder auf virtuellen Monitoren platzieren, je Monitor-Setup ein Profil.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[macro_use]
mod i18n;
mod app;
mod desktop;
mod geometry;
mod icons;
mod ipc;
mod model;
mod powertoys;
mod render;
mod store;
mod style;
mod tray;
mod update;
mod worker;

fn main() -> eframe::Result {
    let store = store::Store::open();
    i18n::set(store.settings().language);
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Für den Installer-Bau: Programmsymbol als PNG schreiben
    if let [a, file, size] = &args[..]
        && a == "--symbol"
    {
        let (rgba, n) = icons::app_icon_rgba(size.parse().unwrap_or(256));
        let _ = image::save_buffer(file, &rgba, n, n, image::ExtendedColorType::Rgba8);
        return Ok(());
    }
    let cli = match ipc::parse(&args) {
        Ok(c) => c,
        Err(e) => {
            desktop::message_box("WandWerk", &format!("{}{}", e.map(|e| e + "\n\n").unwrap_or_default(), ipc::help()));
            return Ok(());
        }
    };
    let Some(lock) = ipc::single_instance_or_wait(&store.dir) else {
        // Läuft schon: Befehle übergeben, ohne Befehl das Fenster zeigen
        let cmds = if cli.cmds.is_empty() && !cli.tray { vec![ipc::Cmd::Show] } else { cli.cmds };
        if !cmds.is_empty() {
            let _ = ipc::send(&store.dir, &cmds);
        }
        return Ok(());
    };
    // Ein Befehl ohne laufende Instanz (z. B. aus PowerToys Run) startet unauffällig im Infobereich
    let hidden = cfg!(windows) && (cli.tray || !cli.cmds.is_empty() && !cli.cmds.contains(&ipc::Cmd::Show));
    let (rgba, n) = icons::app_icon_rgba(64);
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("WandWerk")
            .with_app_id("WandWerk")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([900.0, 560.0])
            .with_drag_and_drop(true)
            .with_visible(!hidden)
            // Ein aktiviertes Fenster würde Windows trotz with_visible(false) zeigen und den Fokus stehlen.
            // Beim Start im Infobereich (Autostart, --tray) also nicht aktivieren.
            .with_active(!hidden)
            .with_icon(egui::IconData { rgba, width: n, height: n }),
        ..Default::default()
    };
    eframe::run_native("WandWerk", opts, Box::new(move |cc| Ok(Box::new(app::App::new(cc, store, cli.cmds, hidden, lock)))))
}
