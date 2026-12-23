"""Ergänzt rust.md und webrtc.md um Hinweise, die cargo-about und Signals LICENSE.md auslassen.

Aufruf nur durch erzeugen.sh: ergaenzen.py <mozjpeg-sys> <cubeb-sys> <LICENSE.md Windows> <LICENSE.md Linux> <Opus COPYING>
Bricht ab, wenn eine erwartete Stelle fehlt oder ein Urhebervermerk eine unausgefüllte Vorlage ist.
"""
import re
import sys
from pathlib import Path

mozjpeg, cubeb, windows, linux, opus = map(Path, sys.argv[1:])
ziel = Path(__file__).parent


def lies(pfad):
    return pfad.read_text(encoding="utf-8").replace("\r\n", "\n")


def schreibe(name, text):
    (ziel / name).write_text(text, encoding="utf-8", newline="\n")


def abschnitte(text):
    """Zerlegt Signals LICENSE.md in {Name: Abschnitt samt Überschrift}."""
    teile = re.split(r"^(?=# \S+\n```\n)", text, flags=re.M)
    return {t.split("\n", 1)[0][2:]: t.rstrip("\n") + "\n" for t in teile if t.strip()}


# mozjpeg-sys: Die Lizenz nennt die Urheber, cargo-about setzt trotzdem den allgemeinen BSD-Text ein.
rust = lies(ziel / "rust.md")
lizenz = lies(mozjpeg / "LICENSE")
bsd = lizenz[lizenz.index("Copyright (C)2009"):].replace("<br>", "").strip()
rust, treffer = re.subn(
    r"(^## mozjpeg-sys [^\n]*\n\n```\n)Copyright \(c\) <year> <owner>.*?\n```\n",
    lambda m: m[1] + bsd + "\n```\n", rust, flags=re.M | re.S)
if treffer != 1:
    sys.exit(f"mozjpeg-sys: BSD-Abschnitt {treffer}-mal gefunden, erwartet einmal")

# cubeb-sys baut den Resampler von Speex mit ein, nennt ihn aber nicht in seiner Lizenz.
kopf = re.match(r"/\*(.*?)\*/", lies(cubeb / "libcubeb/subprojects/speex/resample.c"), re.S)
if not kopf or "Copyright" not in kopf[1]:
    sys.exit("cubeb-sys: Lizenzkopf des Speex-Resamplers nicht gefunden")
speex = "\n".join(zeile.removeprefix("   ").rstrip() for zeile in kopf[1].strip().split("\n"))
rust = rust.rstrip("\n") + f"\n\n## Speex-Resampler (in cubeb-sys)\n\n```\n{speex}\n```\n"

# WebRTC: Windows und Linux zusammenführen, Opus ergänzen (fehlt in Signals Liste, steckt aber im Archiv).
teile = abschnitte(lies(windows))
for name, text in abschnitte(lies(linux)).items():
    if teile.setdefault(name, text) != text:
        sys.exit(f"WebRTC: Hinweis zu {name} unterscheidet sich zwischen Windows und Linux")
teile.setdefault("opus", f"# opus\n```\n{lies(opus).strip()}\n\n```\n")
webrtc = "\n".join(teile[name] for name in sorted(teile, key=lambda n: (n != "webrtc", n)))

for name, text in (("rust.md", rust), ("webrtc.md", webrtc)):
    if fund := re.search(r"Copyright \(c\) <year> <(owner|copyright holders)>", text, re.I):
        sys.exit(f"{name}: Vorlage statt Urhebervermerk: {fund[0]}")
    schreibe(name, text)
