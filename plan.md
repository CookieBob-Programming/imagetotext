# Plan – imagetotext (Rust CLI + Webserver)

Datum: 2026-12-14

## Ziel
Ein Rust-Tool `imagetotext`, das allen Text eines Bildes erkennt und als String mit
Leerzeichen-Einrückung ausgibt, die den x-Positionen im Bild entspricht.
Zwei Aufrufwege: `imagetotext /path/to/image.png` im Terminal sowie
`imagetotext server` mit einer Website (Datei-Upload, Drag & Drop, Bild aus Clipboard).

Erfolgskriterium: Beide Wege liefern für ein Testbild mit drei unterschiedlich
eingerückten Textzeilen einen String, in dem die Zeilen durch führende Leerzeichen
versetzt sind; `curl` gegen den Server liefert denselben String.

## Ist-Stand
- Verzeichnis `/home/bob/Code/imagetotext` war leer.
- Verifiziert: `rustc`/`cargo` 1.100.1, `tesseract` 5.5.5 (Leptonica 1.87.0).
- Global installierte Sprachen: nur `afr`, `osd` (`tesseract --list-langs`).
  Kein `eng`, kein Schreibzugriff auf `/usr/share/tessdata`, kein Passwordless-sudo.
- Abhilfe (bereits erledigt, keine Repository-Datei): `eng.traineddata` (tessdata_fast)
  und `configs/` nach `tessdata/` heruntergeladen/kopiert. Verifizierter Aufruf:
  `TESSDATA_PREFIX=/home/bob/Code/imagetotext/tessdata tesseract /tmp/ittest.png - -l eng --psm 6 tsv`
  liefert TSV mit `left/top/width/height/text` pro Wort.
- Getestete Tesseract-Besonderheit: `TESSDATA_PREFIX` muss hier auf das `tessdata`-Ver-
  zeichnis selbst zeigen (nicht auf dessen Parent), und `configs/tsv` muss darin liegen.

## Recherche
- [Command Line Usage | tessdoc](https://tesseract-ocr.github.io/tessdoc/Command-Line-Usage.html) –
  TSV-Ausgabe liefert pro Wort `level=5` mit `left, top, width, height, conf, text`;
  `--psm 6` = ein einheitlicher Textblock, `-c preserve_interword_spaces=1` erhält Abstände.
- [axum 0.8.9 docs](https://docs.rs/axum/latest/axum/) – Router/Handler/Extractor,
  `axum::serve(listener, app)`, `tokio` mit `full` Feature; `multipart` ist opt-in-Feature.
- [axum Multipart extractor](https://docs.rs/axum/latest/axum/extract/struct.Multipart.html) –
  Datei-Uploads via `next_field()`/`bytes()`; Default-Limit 2 MB (via `DefaultBodyLimit` erweiterbar).
  **Verworfen:** Multipart für den Upload, weil der Clipboard-Pfad bereits ein `Blob` liefert;
  ein Raw-Body-Endpoint (`Bytes`) hält beide Pfade identisch und einfach.
- [clap 4.6.10](https://docs.rs/clap/latest/clap/_derive/_tutorial/index.html) –
  `Parser`/`Subcommand` Derive für `imagetotext [IMAGE]` und `imagetotext server`.
- Versionscheck via crates.io API: axum 0.8.9 (2026-04-14), clap 4.6.10 (2026-11-24).

## Lösung
1. `Cargo.toml:1` – Binary `imagetotext`, Edition 2024, deps: `clap` (derive), `axum` 0.8
   (features `multipart`, `macros` bei Bedarf), `tokio` (full), `serde`/`serde_json`,
   `tempfile`, `futures-util`.
2. `src/ocr.rs:1` – `OcrConfig { lang, psm, tessdata }`; `recognize(bytes, cfg) -> Result<String>`:
   Bytes in temporäre Datei mit korrekter Endung (Magic-Bytes-Erkennung), Tesseract als
   Kindprozess (`stdout`, `-l`, `--psm`, `tsv`), `TESSDATA_PREFIX` setzen, TSV parsen.
   Fehler als eigener `AppError` mit verständlicher Meldung (Tesseract nicht gefunden etc.).
   Sprache auto-detect: `eng` bevorzugen, sonst erste brauchbare Sprache aus `--list-langs`.
3. `src/layout.rs:1` – TSV-Wörter (level 5) nach `(block, par, line)` gruppieren, innerhalb
   der Zeile nach `left` sortieren. Monospace-Zelle schätzen: `char_w = median(width/chars)`,
   `line_h = median(height)`; Ursprung = min `left`/min `top`. Wort + Leerzeichen in ein
   `Vec<Vec<char>>`-Raster schreiben, Spalte `round((left-origin)/char_w)`. Ausgabe: Zeilen
   mit `trim_end`, führende Leerzeichen behalten (Einrückung), leere Rasterzeilen auf maximal
   eine Leerzeile kollabieren. Unit-Tests mit synthetischen Wörtern.
4. `src/server.rs:1` – Axum-Router: `GET /` liefert eingebettetes HTML, `POST /api/ocr`
   nimmt `Bytes` (rohe Bilddaten) und gibt den eingerückten Text als `text/plain; charset=utf-8`
   zurück. `DefaultBodyLimit` auf 20 MB. `server(host, port, cfg)` startet `TcpListener`.
5. `src/web/index.html:1` – Single-Page-UI: Dateiauswahl + Drop-Zone, Button „Bild aus
   Zwischenablage" (`navigator.clipboard.read()` → Image-Blob), `<pre>` für das Ergebnis,
   Kopieren-Button. Beide Pfade POSTen dieselben Bytes an `/api/ocr`. Hinweis, dass
   Clipboard-Zugriff nur auf `localhost`/HTTPS funktioniert.
6. `src/main.rs:1` – Clap-CLI: `image` (optional), Subcommand `server` (`--host`, `--port`),
   globale Flags `--lang`, `--psm`, `--tessdata`, `--raw` (Tesseract-Klartext ohne Layout).
   Ohne Argument Hilfe anzeigen. Ausgabe auf stdout (Terminal) bzw. HTTP-Response (Server).
7. `README.md:1` – Installation, Voraussetzungen (tesseract + `tessdata`), Nutzung
   Terminal/Server/API, Clipboard-Hinweis.
8. `.gitignore:1` – `/target`, `/tessdata/*.traineddata` (heruntergeladene Modelle nicht committen).

Explizit NICHT im Scope: eigene OCR-Engine, Mehrseitige PDFs, Sprachmodelle/Nachkorrektur,
Bild-Vorverarbeitung (Deskew), Authentifizierung des Servers, HTTPS-Zertifikate.

## Risiken / Offene Fragen
- [x] Fehlendes `eng.traineddata` → lokal in `tessdata/` bereitgestellt; Tool sucht
  `./tessdata`, Exe-Verzeichnis, XDG-Datenverzeichnis, `--tessdata`, `TESSDATA_PREFIX`.
- [ ] Clipboard-API braucht secure context + Browser-Erlaubnis → UI zeigt klare Fehlermeldung.
- [ ] Tesseract-Texterkennung ist nie perfekt; Einrückung ist eine monospaced
  Annäherung, keine exakte Wiedergabe des Fonts. Akzeptiert.
- [ ] Bei sehr großen Bildern kann OCR blockieren → OCR in `tokio::task::spawn_blocking`.

## Test / Verifikation
- `cargo build --release` – fehlerfreier Build.
- `TESSDATA_PREFIX=tessdata cargo run -- /tmp/ittest.png` – Ausgabe zeigt
  `Hello World`, dann leerzeichen-eingerückt `Indented text`, dann weiter eingerückt `Far right`.
- `cargo test` – Layout-Unit-Tests grün.
- `TESSDATA_PREFIX=tessdata cargo run -- server --port 8765` (Hintergrund), dann
  `curl -s http://127.0.0.1:8765/ | head -5` (HTML) und
  `curl -s -X POST --data-binary @/tmp/ittest.png http://127.0.0.1:8765/api/ocr`
  (gleicher eingerückter Text).
