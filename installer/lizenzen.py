#!/usr/bin/env python3
"""Lizenzen der verwendeten Rust-Pakete zusammenstellen (Quelle: cargo metadata und die geladenen Pakete).

  lizenzen.py <Datei>   Lizenztexte aller Pakete im Windows-Programm (liegt Setup und ZIP bei)
  lizenzen.py --liste   THIRD-PARTY-NOTICES.md neu erzeugen (gesamter Abhängigkeitsgraph)
"""
import json, os, re, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def metadata(*extra):
    return json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", *extra], cwd=ROOT))


def shipped():
    """Alles, was ins Windows-Programm gelinkt wird (ohne Bau- und Testabhängigkeiten)"""
    m = metadata("--filter-platform", "x86_64-pc-windows-gnu")
    nodes = {n["id"]: n for n in m["resolve"]["nodes"]}
    root, seen = m["resolve"]["root"], set()
    todo = [root]
    while todo:
        i = todo.pop()
        if i not in seen:
            seen.add(i)
            todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    return sorted((p for p in m["packages"] if p["id"] in seen - {root}), key=lambda p: (p["name"], p["version"]))


def texts(p):
    d = os.path.dirname(p["manifest_path"])
    files = [os.path.join(d, f) for f in sorted(os.listdir(d)) if re.match(r"(?i)(licen[cs]e|copying|notice|unlicense)", f)]
    if p["name"] == "epaint_default_fonts":
        files += [os.path.join(d, "fonts", f) for f in sorted(os.listdir(os.path.join(d, "fonts"))) if f.endswith(".txt")]
    out = []
    for f in files:
        # Manche Pakete legen die Texte in einen Ordner
        for g in [os.path.join(f, x) for x in sorted(os.listdir(f))] if os.path.isdir(f) else [f]:
            out.append((os.path.basename(g), open(g, encoding="utf-8", errors="replace").read().strip()))
    return out


def full(target):
    groups, missing, apache, bsl = {}, [], None, None
    pkgs = shipped()
    for p in pkgs:
        t = texts(p)
        for name, text in t:
            groups.setdefault(text, []).append(f'{p["name"]} {p["version"]}')
            if "apache" in name.lower() and "TERMS AND CONDITIONS" in text:
                apache = apache or text
            if text.startswith("Boost Software License"):
                bsl = bsl or text
        if not any(re.match(r"(?i)(licen[cs]e|copying|unlicense)", n) for n, _ in t):
            missing.append(p)
    # Pakete ohne eigene Lizenzdatei: Standardtext der angegebenen Lizenz
    for p in missing:
        text = apache if "Apache-2.0" in (p["license"] or "") else bsl if p["license"] == "BSL-1.0" else None
        if not text:
            sys.exit(f'Kein Lizenztext für {p["name"]} ({p["license"]})')
        groups.setdefault(text, []).append(f'{p["name"]} {p["version"]}')
    line = "=" * 78
    o = ["WandWerk", "", open(os.path.join(ROOT, "LICENSE"), encoding="utf-8").read().strip(), "", line,
         "Verwendete Open-Source-Pakete / Open source packages used", line, ""]
    o += [f'{p["name"]} {p["version"]} – {p["license"] or "siehe Text"} – {p["repository"] or "https://crates.io/crates/" + p["name"]}' for p in pkgs]
    o += ["", "Der Quellcode jedes Pakets ist unter https://crates.io/crates/<Name>/<Version> erhältlich (auch für MPL-2.0).",
          "The source code of every package is available at https://crates.io/crates/<name>/<version> (also for MPL-2.0).",
          "Die Rust-Standardbibliothek steht unter MIT OR Apache-2.0: https://github.com/rust-lang/rust", ""]
    for text, names in groups.items():
        o += [line, "Gilt für / applies to: " + ", ".join(dict.fromkeys(names)), line, "", text, ""]
    with open(target, "w", encoding="utf-8-sig", newline="\r\n") as f:
        f.write("\n".join(o).replace("\r\n", "\n"))


def listing():
    rows = sorted({(p["name"], p["version"], p["license"] or "siehe Repository") for p in metadata()["packages"] if p["name"] != "wandwerk"}, key=lambda r: (r[0].lower(), r[1]))
    o = ["# Fremd-Lizenzen / Third-party notices", "",
         "WandWerk nutzt die folgenden Open-Source-Pakete (Rust-Crates) unter der jeweils genannten Lizenz. Die Liste umfasst den",
         "gesamten Abhängigkeitsgraphen samt Bau-, Test- und Linux-Abhängigkeiten; nicht alle stecken im Windows-Programm.",
         "Die vollständigen Lizenztexte der ausgelieferten Pakete liegen Setup und ZIP als `LIZENZEN.txt` bei.", "",
         "Die meisten Lizenzen sind permissiv (vor allem MIT und Apache-2.0). Ausnahme: `option-ext` steht unter MPL-2.0; es wird",
         "unverändert verwendet, sein Quellcode liegt auf <https://crates.io/crates/option-ext>. Stehen mehrere Lizenzen zur Wahl,",
         "nutzt WandWerk die permissive. Die Schriftarten von egui stehen unter OFL-1.1, Ubuntu-Font-Lizenz und MIT.", "",
         "Erzeugt mit `installer/lizenzen.py --liste`.", "", "| Paket | Version | Lizenz |", "|-------|---------|--------|"]
    o += [f"| {n} | {v} | {l} |" for n, v, l in rows]
    open(os.path.join(ROOT, "THIRD-PARTY-NOTICES.md"), "w", encoding="utf-8").write("\n".join(o) + "\n")


if __name__ == "__main__":
    listing() if sys.argv[1] == "--liste" else full(sys.argv[1])
