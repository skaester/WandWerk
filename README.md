# WandWerk

Hintergrundbilder für jedes Monitor-Setup: Bilder per Drag & Drop auf virtuelle Monitore legen, zurechtrücken,
fertig. Beim An- oder Abstecken von Monitoren wechselt WandWerk von selbst zum passenden Profil.

![Oberfläche](docs/oberflaeche.png)

## Installation

`WandWerk-Setup-<Version>.exe` ausführen (pro Benutzer, ohne Administratorrechte; Windows 10/11, 64 Bit).
Fehlen die [Microsoft PowerToys](https://github.com/microsoft/PowerToys), installiert das Setup sie auf Wunsch mit
(vorausgewählt). Sie werden dabei in der aktuellen Version aus dem Internet geladen: zuerst über winget, sonst vom
GitHub-Projekt mit Prüfung der Microsoft-Signatur.

`WandWerk.exe` läuft auch ohne Installation; dann werden neue Versionen nur gemeldet.

## Bedienung

| Aktion | So geht's |
|---|---|
| Bild platzieren | Aus dem Explorer oder der Liste links auf einen Monitor ziehen |
| Mehrere Bilder | Zusammen auf einen Monitor ziehen: verteilen sich auf die folgenden Monitore |
| Ein Bild über alle Monitore | Auf die Leiste unter den Monitoren oder neben die Monitore ziehen |
| Monitore anordnen | „Anordnen“: Monitor ziehen = verschieben, auf einen anderen ziehen = tauschen (siehe unten) |
| Monitore erkennen | „Identifizieren“ blendet auf jedem Monitor 4 Sekunden lang seine Nummer ein |
| Position / Zoom | Im Monitor ziehen / Mausrad; fein mit Pfeiltasten oder rechts mit Reglern |
| Zurücksetzen | Doppelklick |
| Auf anderen Monitor legen | Strg + Ziehen (liegt dort schon ein Bild, tauschen beide) |
| Anpassung | Ausfüllen, Einpassen, Strecken, Originalgröße, Kacheln; Drehen, Spiegeln |
| Leere Ränder füllen | Bei „Einpassen“ und „Originalgröße“: „Ränder mit unscharfem Bild füllen“ |
| Symbole besser lesbar | Regler „Abdunkeln“ |
| Diashow | Einen Ordner auf einen Monitor ziehen; Wechselzeit im Reiter „Profil“ |
| Bild je FancyZones-Zone | Auf die eingeblendete Zone ziehen (Umschalt = ganzer Monitor) |
| Entfernen / Rückgängig | Entf / Strg+Z |

Änderungen werden automatisch gespeichert und sofort angewendet (☰ → „Änderungen sofort anwenden“).
Monitore ohne Bild behalten ihr Windows-Hintergrundbild. ☰ → „Ursprüngliche Hintergrundbilder zurückholen“ stellt den Stand von vor WandWerk wieder her.

## Monitore virtuell anordnen

![Anordnen](docs/anordnen.png)

Für ein Bild über alle Monitore zählt, wo sie wirklich stehen. Mit „Anordnen“ lassen sich die virtuellen Monitore frei
verschieben (auch mit Lücken oder Höhenversatz) und in der Reihenfolge tauschen; das Gesamtbild liegt dabei blass dahinter.
Kanten rasten ein, mit Umschalt nicht. Fein: Pfeiltasten (5 px, mit Umschalt 50 px) oder X/Y rechts. Esc oder „Fertig“ beendet
den Modus, „Wie in Windows“ verwirft die eigene Anordnung. Sie gehört zum Profil und ändert nichts an den
Windows-Anzeigeeinstellungen.

**Echte Größe:** Neben einem 4K-Monitor wirkt dasselbe Bild auf einem gleich großen Full-HD-Monitor doppelt so groß, weil
dessen Pixel größer sind. „Bildschirmgrößen berücksichtigen“ gleicht das aus, sodass Linien und Motive in gleicher Größe
weiterlaufen. Die Größe meldet der Monitor meist selbst; fehlt oder stimmt sie nicht, lässt sich die Diagonale in Zoll eintragen.

## Profile und Monitor-Erkennung

Jedes Profil merkt sich seine Monitore (Modell, Seriennummer, Auflösung, Lage). Ändert sich das Setup, wählt WandWerk
das passende Profil; bei mehreren das zuletzt benutzte. Unbekannte Setups bekommen automatisch ein neues Profil,
das wieder verschwindet, wenn es leer bleibt. Ein Profil kann an das helle oder dunkle Windows-Design gebunden sein.

## Automatische Aktualisierung des Hintergrundbilds

Neu gesetzt wird bei Änderungen im Editor, anderer Monitor-Anordnung, Diashow-Wechsel, neuen Bildern im Ordner und
geänderten Bilddateien. Ist ein Netzlaufwerk nicht erreichbar, bleibt das bisherige Bild stehen.

**Wallpaper schützen** (☰, ab Werk an): Ändert ein anderes Programm oder jemand in den Windows-Einstellungen das Bild, setzt
WandWerk es innerhalb von etwa 10 Sekunden zurück. Nach drei Malen in zwei Minuten pausiert der Schutz für diesen Monitor, bis
„Anwenden“ gedrückt oder ein anderes Bild gesetzt wird. Monitore ohne Bild in WandWerk bleiben unberührt. Eine Vorgabe per
Gruppenrichtlinie umgeht dieser Schutz allein nicht (siehe „Wenn das Wallpaper sich nicht ändert“).

Dafür muss WandWerk laufen – am besten „Mit Windows starten“.

## Windows-Taskleiste auf allen Monitoren

☰ → „Windows-Taskleiste auf allen Monitoren“ schaltet die Taskleiste auf den Nebenmonitoren ein oder aus. Unter
☰ → Einstellungen lässt sich zusätzlich wählen, auf welchen Taskleisten geöffnete Programme erscheinen. Es ist dieselbe
Einstellung wie in Windows, gilt also für alle Profile. Übernimmt Windows sie nicht innerhalb weniger Sekunden, bietet WandWerk unter
dem Schalter an, den Explorer neu zu starten.

## Wenn das Wallpaper sich nicht ändert

Gibt eine Firmen-Richtlinie ein bestimmtes Wallpaper vor (Gruppenrichtlinie oder Intune) oder sperrt sie es für den ganzen PC, ändert WandWerk es nicht, auch nicht mit
Administratorrechten; das kann nur die IT freigeben. WandWerk zeigt dann einen Hinweis über den Monitoren. Ebenso, wenn ein anderes Programm (z. B. DisplayFusion, UltraMon, Wallpaper
Engine) das Wallpaper selbst verwaltet: Dessen Wallpaper-Funktion muss ausgeschaltet werden, es kann immer nur eines gelten.
Läuft WandWerk unter einem anderen Konto als dem am Desktop angemeldeten (z. B. über ein Admin-Konto gestartet), ändert es nichts.
Steht die Sperre nur im eigenen Konto (HKCU), kann WandWerk sie auf Wunsch aufheben (Einstellungen → „Hintergrundsperre im
eigenen Konto übergehen“) und setzt dann ein Gesamtbild über alle Monitore. Solche Sperren stammen von einem anderen Programm
oder von der Gruppenrichtlinie „Ändern des Desktophintergrunds verhindern“; WandWerk kann das nicht unterscheiden. **Auf einem
Firmen-PC bitte vorher mit der IT klären.** Sperren für den ganzen PC (HKLM) und vorgegebene Bilder bleiben unberührt.
Zum Ausprobieren gibt es im Menü „Als Administrator neu starten“; nötig sind diese Rechte normalerweise nicht. In allen
anderen Fällen hilft ☰ → Diagnose: ein kopierbarer Bericht mit den Antworten und Fehlercodes von Windows.

## PowerToys

| Modul | Zusammenspiel |
|---|---|
| FancyZones | Zonen der aktuellen Layouts anzeigen und einzeln mit Bildern belegen |
| Light Switch | Wechselt das Windows-Design, folgt das passende Profil |
| PowerToys Run / Befehlspalette | Profile und „nächstes Bild“ als Startmenü-Einträge (☰ → PowerToys) |
| Keyboard Manager | Tastenkombination auf `wandwerk:profil/Name` oder `wandwerk:naechstes-bild` legen |
| Workspaces | `WandWerk.exe --profil "Name"` als Programm aufnehmen |

Die Einstellungen der PowerToys werden nur gelesen.

## Befehlszeile

`--profil "Name"`, `--naechstes-profil`, `--naechstes-bild`, `--anwenden`, `--identifizieren`, `--tray`, `--help`.
Läuft WandWerk schon, führt es den Befehl im Hintergrund aus.

## Automatische Updates

Alle 12 Stunden (☰ → Updates) liest WandWerk `latest.json` des neuesten GitHub-Releases, lädt das Setup, prüft dessen
SHA-256-Prüfsumme und installiert es still. Voraussetzung: Die Releases sind ohne Anmeldung erreichbar, das Repository
also öffentlich – oder unter „Update-Quelle“ steht eine andere https-Adresse einer `latest.json`.

Neue Version veröffentlichen: `version` in `Cargo.toml` erhöhen, dann Tag `v<Version>` pushen –
`.github/workflows/release.yml` baut und veröffentlicht Setup, ZIP und `latest.json`.

## Dateien

- Profile und Einstellungen: `%APPDATA%\WandWerk`
- Fertige Bilder: `%LOCALAPPDATA%\WandWerk\bilder`

## Lizenz

WandWerk steht unter der [MIT-Lizenz](LICENSE). Die verwendeten Open-Source-Pakete und ihre Lizenzen sind in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) aufgeführt: überwiegend MIT und Apache-2.0, `option-ext` unter MPL-2.0.
Die vollständigen Lizenztexte liegen Setup und ZIP als `LIZENZEN.txt` bei.
Hintergrundbilder, die du selbst einlegst, unterliegen ihren eigenen Rechten – dafür bist du verantwortlich.

WandWerk ist ein eigenständiges Programm und **nicht mit Microsoft verbunden oder von Microsoft unterstützt**.
„Windows“, „PowerToys“ und „FancyZones“ sind Marken der Microsoft Corporation und werden hier nur beschreibend
genannt. Die PowerToys werden nicht mitgeliefert, sondern auf Wunsch aus der offiziellen Quelle von Microsoft geladen.
