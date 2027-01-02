# WandWerk – Hinweise für Claude

Windows-Programm in Rust (egui). Oberfläche Deutsch/Englisch (`t!("de", "en")` aus `src/i18n.rs`), Doku auf Deutsch.
Aussehen wie StartFolge/myMagic (Bausteine in `src/style.rs`, Richtlinie: `DESIGN.md` in my_Magic).

## Aufbau

- `model.rs` Profile, Ebenen, Profilauswahl · `geometry.rs` Lageberechnung (Vorschau **und** fertiges Bild) · `render.rs` Bild je Monitor
- `worker.rs` Hintergrund-Threads (Beobachten, Rechnen, Vorschaubilder) · `app.rs` Oberfläche
- `desktop.rs` Windows-API, unter Linux nachgestellt · `powertoys.rs` FancyZones lesen · `ipc.rs` Befehlszeile/laufende Instanz · `update.rs`

## Bauen und testen

- `cargo test`, `cargo clippy` und `cargo clippy --target x86_64-pc-windows-gnu`
- Alles für die Auslieferung: `installer/build.sh` → `dist/` (braucht `mingw-w64`, `nsis`)
- Oberfläche unter Linux: Xvfb + xdotool (`mesa-vulkan-drivers` nötig); Ablage `WANDWERK_HOME=<Ordner>`, Monitore in
  `<Ordner>/monitore.txt` („1920x1080+0+0:Name:Modell:Serie:Zoll;…“, im Betrieb änderbar), dunkles Windows-Design = Datei `<Ordner>/dunkel`,
  Wallpaper-Richtlinie = Datei `<Ordner>/richtlinie`, fremde Wallpaper-Programme = Datei `<Ordner>/programme`,
  Setzen je Monitor wirkungslos = Datei `<Ordner>/leer`, fremdes Konto = Datei `<Ordner>/konto`, eigene (aufhebbare) Sperre = Datei `<Ordner>/sperre_entfernbar` (klassischer Weg schreibt `gespannt.txt`), Bilder ausgeblendet = `<Ordner>/ausgeblendet`,
  aktueller virtueller Desktop (1-basiert) = Datei `<Ordner>/desktop`,
  PowerToys-Daten `WANDWERK_POWERTOYS=<Ordner>`

## Auslieferung

Wie StartFolge: immer als **ZIP** (Firewall des Nutzers), nie als nackte EXE; `*.exe` und `*.zip` nie auf `main` committen.

Neue Version: `version` in `Cargo.toml` erhöhen, nach `main` pushen, dann Tag `v<Version>` pushen –
`.github/workflows/release.yml` veröffentlicht Setup, ZIP und `latest.json` als GitHub-Release. Daraus aktualisieren sich
installierte Kopien, aber nur, wenn das Repository öffentlich ist (Abruf ohne Anmeldung).

## Firmenvorgaben

Sperrt eine Organisation das Wallpaper maschinenweit (HKLM) oder gibt sie ein Bild vor, wird das nur erkannt und erklärt, nie umgangen.
Eine Sperre allein im eigenen Konto (HKCU) kann von einem Programm oder von einer Gruppenrichtlinie stammen, das ist nicht unterscheidbar (Texte müssen das sagen). WandWerk darf sie auf ausdrücklichen Wunsch aufheben (`override_lock`) und dann klassisch (ein Gesamtbild) setzen.
