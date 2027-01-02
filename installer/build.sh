#!/bin/bash
# Baut Windows-EXE, Installer, latest.json und ZIP nach dist/ (unter Linux; braucht mingw-w64 und nsis).
# Mit FERTIGE_EXE=<Pfad> wird keine EXE gebaut, sondern die angegebene verpackt.
set -euo pipefail
cd "$(dirname "$0")/.."
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
T=x86_64-pc-windows-gnu
if [ -z "${FERTIGE_EXE:-}" ]; then
  cargo build --release --target $T
  FERTIGE_EXE=target/$T/release/WandWerk.exe
fi
rm -rf dist && mkdir -p dist
cp "$FERTIGE_EXE" dist/WandWerk.exe
python3 installer/lizenzen.py dist/LIZENZEN.txt
makensis -V2 -DVERSION="$V" -DEXE="$PWD/dist/WandWerk.exe" -DLIZENZEN="$PWD/dist/LIZENZEN.txt" -DOUT="$PWD/dist/WandWerk-Setup-$V.exe" installer/wandwerk.nsi
SUM=$(sha256sum "dist/WandWerk-Setup-$V.exe" | cut -d' ' -f1)
python3 -c 'import json,os,sys,re
raw = os.environ.get("NOTES", "")
# Interne Commit-Trailer (Co-Authored-By, Claude-Session, …) nicht in die „Was ist neu“-Notiz übernehmen
lines = [l for l in raw.splitlines() if not re.match(r"(?i)\s*(co-authored-by|claude-session)\s*:", l)]
notes = "\n".join(lines).strip()
print(json.dumps({"version": sys.argv[1], "url": "WandWerk-Setup-%s.exe" % sys.argv[1], "sha256": sys.argv[2], "notes": notes}))' "$V" "$SUM" > dist/latest.json
(cd dist && python3 -c 'import sys,zipfile
with zipfile.ZipFile(sys.argv[1],"w",zipfile.ZIP_DEFLATED) as z: [z.write(f) for f in sys.argv[2:]]' "WandWerk-$V.zip" "WandWerk-Setup-$V.exe" WandWerk.exe LIZENZEN.txt)
ls -l dist
