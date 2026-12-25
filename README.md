# GlimmerTeX

Ein einfacher, schneller LaTeX-Editor für Windows 11 und macOS. Kostenlos und lokal: keine Cloud, kein Konto, keine Telemetrie.

## Was er kann

- Ordner oder `.tex`-Datei öffnen, Tabs, automatisches Speichern
- Syntaxhervorhebung, Vervollständigung (Befehle, Umgebungen, Labels, Zitate), Suchen und Ersetzen
- Kompilieren mit `latexmk` (pdfLaTeX, XeLaTeX, LuaLaTeX, BibTeX, Biber), abbrechbar
- Fehler und Warnungen anklicken und zur Zeile springen
- PDF-Vorschau mit Zoom, SyncTeX (Doppelklick im PDF bzw. Strg/⌘+Alt+J im Editor), PDF-Export
- Vorlagen: Artikel, Seminararbeit, Jugend forscht
- Hell und Dunkel, Akzentfarbe, Mica (Windows 11) bzw. Vibrancy (macOS)

## Voraussetzung

Eine TeX-Distribution: [MacTeX](https://tug.org/mactex/), [MiKTeX](https://miktex.org/download) oder [TeX Live](https://tug.org/texlive/).
MiKTeX braucht für `latexmk` zusätzlich [Strawberry Perl](https://strawberryperl.com).

## Installieren

Die Installer sind **nicht signiert**.

- Windows: Bei der SmartScreen-Meldung „Weitere Informationen“ → „Trotzdem ausführen“.
- macOS: Nach dem ersten Startversuch unter „Systemeinstellungen → Datenschutz & Sicherheit“ → „Dennoch öffnen“.

## Sicherheit

- Shell Escape ist aus und lässt sich nur mit Bestätigung für die laufende Sitzung einschalten.
- `.latexmkrc`-Dateien werden nicht geladen, weil sie beim Kompilieren beliebigen Code ausführen könnten.
- Die Oberfläche kann nur Dateien innerhalb des geöffneten Projekts lesen und schreiben.

## Tastenkürzel

Unter macOS ⌘ statt Strg.

| Aktion | Taste |
| --- | --- |
| Datei / Ordner öffnen | Strg+O / Strg+Umschalt+O |
| Speichern | Strg+S |
| Kompilieren | Strg+Enter oder F5 |
| Suchen und Ersetzen | Strg+F |
| Fett / Kursiv | Strg+B / Strg+I |
| Stelle im PDF zeigen | Strg+Alt+J |
| PDF exportieren | Strg+E |

## Entwickeln

Benötigt Node 22, Rust (stable) und die [Voraussetzungen von Tauri](https://tauri.app/start/prerequisites/).

```sh
npm install
npm run tauri dev                                                     # App starten
cargo test --manifest-path src-tauri/Cargo.toml                       # schnelle Tests
cargo test --manifest-path src-tauri/Cargo.toml -- --include-ignored  # mit echtem TeX
```

Der Ende-zu-Ende-Test (`scripts/e2e.mjs`) läuft nur unter Linux; die Schritte stehen in `.github/workflows/build.yml`.

Die Logik liegt in Rust (`src-tauri/src`), die Oberfläche in React (`src`). Die Bedienelemente stammen aus
[WinOnWeb](https://github.com/winuihub/winonweb) (MIT, noch Beta, Version fest eingestellt).

## Installer bauen

Jeder Push auf `main` baut nach den Tests `.exe` und `.dmg` als Artefakte.
Ein Tag wie `v0.1.0` legt zusätzlich einen Release-Entwurf an.
