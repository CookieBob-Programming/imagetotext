# imagetotext

A small Rust tool that extracts **all text from an image** and prints it as a string with
**indentation that matches the text positions in the image**. It works both as a terminal
command and as a local web server with a page for uploading, dragging, or pasting an image
from the clipboard.

```text
$ imagetotext screenshot.png
Hello World

                Indented text

                                   Far right
```

## Features

- Layout-preserving output: leading spaces reproduce the horizontal position of each text block.
- Terminal mode: `imagetotext /path/to/image.png`.
- Web UI: file picker, drag & drop, clipboard paste (button or `Ctrl+V`), copy-to-clipboard.
- **Raw switch** in the UI and `--raw` on the CLI: plain text without layout reconstruction.
- **Update notices**: after OCR the CLI prints how to update, and the web page shows a
  banner with a *Click here to update* button when a newer version exists.
- **Self-update**: `imagetotext update` or the *Update* button pulls the latest GitHub release;
  the web server automatically restarts itself afterwards. (Version checks are cached for
  five minutes.)
- **Daemon mode**: `imagetotext server -d` runs in the background, `imagetotext server stop`
  stops it again.
- Simple HTTP API for scripts: `POST /api/ocr` accepts raw image bytes.
- Automatic language/tessdata discovery; optional `--lang`, `--psm`, `--tessdata` overrides.
- OCR runs off the async runtime (`spawn_blocking`), so the server stays responsive.

## Prerequisites

| Requirement | Notes |
| --- | --- |
| Rust | Edition 2024 (tested with 1.100.1) |
| Tesseract | `tesseract` must be on your `PATH` (tested with 5.5.5) |
| Language data | e.g. `eng.traineddata` (see setup below) |
| curl, git, setsid | Needed by `setup.sh`, `update`, and daemon mode (all present on typical Linux systems) |

Check your installation:

```sh
rustc --version
tesseract --version
tesseract --list-langs        # needs at least one language besides "osd"
```

If `eng` is missing, run `./setup.sh` (instructions below) or install your
distribution's `tesseract-ocr-eng` package.

## Build from source

```sh
git clone https://github.com/CookieBob-Programming/imagetotext.git
cd imagetotext

cargo build --release
./target/release/imagetotext --help
```

Run the tests:

```sh
cargo test
```

## Install the language data

The tool looks for a `tessdata` directory containing `*.traineddata` **and** the `configs/tsv`
file in this order:

1. the path passed via `--tessdata`
2. `TESSDATA_PREFIX` (both as the directory itself and as its parent)
3. `./tessdata` (current working directory)
4. `tessdata` next to the executable, and one directory above it
5. `~/.local/share/tessdata`
6. `/usr/share/tessdata`

The bundled `setup.sh` downloads `eng.traineddata` from `tessdata_fast` into
`~/.local/share/tessdata` and copies the TSV config there if the system has it:

```sh
./setup.sh                 # installs eng
./setup.sh eng deu         # installs multiple languages
```

This step makes the installed binary work from **any** directory. `curl` is required.

## Install the binary

Install directly from GitHub (no crates.io account needed):

```sh
cargo install --git https://github.com/CookieBob-Programming/imagetotext.git
```

Or from a local checkout:

```sh
cargo install --path .
```

Both put `imagetotext` into `~/.cargo/bin`. Add that directory to your `PATH`
if it is not there yet:

```sh
# fish (persistent)
fish_add_path ~/.cargo/bin

# bash / zsh (add to ~/.bashrc or ~/.zshrc)
export PATH="$HOME/.cargo/bin:$PATH"
```

Then verify from any directory:

```sh
imagetotext --version
```

> `cargo install` copies only the binary – `setup.sh` is not installed with it.
> Install the language data separately: run `./setup.sh` from a clone, or use
> your distribution's package (e.g. `sudo pacman -S tesseract-data-eng` on Arch).

## Terminal usage

```sh
imagetotext /path/to/image.png
imagetotext /path/to/image.png --lang eng+deu --psm 3
imagetotext /path/to/image.png --raw
imagetotext /path/to/image.png --tessdata /custom/tessdata
imagetotext update                       # reinstall the latest version from GitHub
```

| Option | Default | Description |
| --- | --- | --- |
| `IMAGE` | – | Image file to read (PNG, JPEG, GIF, WebP, BMP, TIFF) |
| `-l, --lang <LANG>` | `eng` (first available language otherwise) | Tesseract language(s), e.g. `eng+deu` |
| `--psm <PSM>` | `6` | Tesseract page segmentation mode (`6` = single uniform block) |
| `--tessdata <DIR>` | auto-detected | Directory with `*.traineddata` and `configs/tsv` |
| `--raw` | off | Print Tesseract plain text without layout reconstruction |
| `-h, --help` | – | Show help |
| `-V, --version` | – | Show version |

The recognized text goes to **stdout**. Errors go to stderr with exit code 1; update
notices also go to stderr (on success), so piping the text stays clean:

```text
$ imagetotext screenshot.png > text.txt
Update available: vX.Y.Z (you have vA.B.C). Run: imagetotext update
```

## Web server

```sh
imagetotext server                              # foreground
imagetotext server --host 127.0.0.1 --port 3000
imagetotext server -d                           # background (alias: --daemon)
imagetotext server stop                         # stop the running server
```

The PID is written to `~/.local/share/imagetotext/server.pid` for both foreground
and daemon servers; in daemon mode the output additionally goes to
`~/.local/share/imagetotext/server.log`. `server stop` sends `SIGTERM` to that PID
and removes the PID file.

Open <http://127.0.0.1:3000>. The page supports:

- choosing a file,
- drag & drop,
- pasting an image with the clipboard button or `Ctrl+V`,
- a **Raw text (no layout)** switch – same as `--raw` on the CLI; toggling it
  immediately re-runs the OCR with the currently loaded image,
- copying the result to the clipboard,
- an **Update** button – pulls the latest GitHub release and restarts the page
  automatically once the new server is listening,
- an update banner with **Click here to update** whenever a newer version is available
  (also shown after an OCR result).

> **Clipboard note:** browsers only expose the Clipboard API in a secure context
> (`localhost` or HTTPS). The browser may also ask for permission on first use.

### HTTP API

Send raw image bytes; get the indented text back as `text/plain; charset=utf-8`:

```sh
curl -s -X POST --data-binary @/path/to/image.png \
  http://127.0.0.1:3000/api/ocr

# plain text without layout reconstruction
curl -s -X POST --data-binary @/path/to/image.png \
  'http://127.0.0.1:3000/api/ocr?raw=true'
```

| Status | Meaning |
| --- | --- |
| `200` | Success; body is the text |
| `400` | Empty request body |
| `422` | OCR failed (e.g. missing language data) |
| `500` | Internal server error |

Successful OCR responses carry `X-Update-Available: <version>` when a newer release exists.
The page also checks on load via:

```sh
curl -s http://127.0.0.1:3000/api/update-status   # newer version, or empty (204)
```

Upload limit: 20 MB.

Trigger the self-update (same as the button / `imagetotext update`):

```sh
curl -s -X POST http://127.0.0.1:3000/api/update
```

If a new version was installed, the server exits and a detached helper starts the
fresh binary again on the same host/port in daemon mode. Already up-to-date
replies with `Already up to date.` and no restart happens.

## How the indentation works

Tesseract's TSV output gives a bounding box (`left`, `top`, `width`, `height`) for every
recognized word. From these values the tool estimates one monospace cell width and one line
height, then writes the words into a character grid:

- the column is derived from the word's `left` coordinate relative to the leftmost word,
- the row is derived from the word's `top` coordinate,
- at least one space is kept between words on the same row,
- trailing whitespace is trimmed, leading whitespace (the indentation) is preserved,
- large vertical gaps are collapsed to a single blank line.

It is a monospace approximation, not a pixel-perfect reproduction of the original font.

## Project structure

```text
src/main.rs              CLI definition and entry point
src/ocr.rs               Tesseract invocation, language/tessdata discovery
src/layout.rs            TSV parsing and indentation reconstruction (+ unit tests)
src/server.rs            Axum routes, OCR endpoint, update endpoint, restart logic
src/daemon.rs            PID file, background start, `server stop`
src/updater.rs           Remote version check and `cargo install --git --force`
src/web/index.html       Embedded single-page UI
setup.sh                 Optional language-data installer
Cargo.toml               Dependencies: axum 0.8, base64 0.22, clap 4.6, serde 1,
                         serde_json 1, tempfile 3, tokio 1
```

## Troubleshooting

- **`Tesseract: Failed loading language 'eng'`** – run `./setup.sh` or pass
  `--tessdata /path/to/tessdata`.
- **No TSV output / empty result** – the `configs/tsv` file must exist in the tessdata
  directory; `setup.sh` copies it from `/usr/share/tessdata/configs`.
- **"Tesseract not found"** – install Tesseract and make sure
  it is on your `PATH`.
- **Clipboard button does nothing** – use `localhost` or HTTPS and grant the browser
  permission; some browsers require a prior user gesture.
- **Poor recognition** – try `--psm 3` for structured pages, `--psm 11` for sparse text,
  or add the correct language with `--lang`.
- **`server stop` says "No PID file found"** – the server was started in foreground or is
  already stopped; check `~/.local/share/imagetotext/server.pid`.
- **Update fails** – it needs network access, `curl`, `git` and `cargo`; the running
  version is compared with the `version` in the remote `Cargo.toml`. If the check fails,
  the latest commit is installed anyway.
- **After a web update the page does not reload** – the server comes back as a daemon on the
  same port; reload manually after a few seconds and check `server.log`.

## License

MIT
