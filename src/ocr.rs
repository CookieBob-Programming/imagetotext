//! Ruft Tesseract auf und wandelt dessen TSV-Ausgabe in eingerückten Text um.

use std::error::Error;
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::layout;

#[derive(Debug, Clone)]
pub struct OcrConfig {
    pub lang: String,
    pub psm: u8,
    /// Verzeichnis, das *.traineddata und configs/tsv enthält.
    pub tessdata: Option<PathBuf>,
}

#[derive(Debug)]
pub enum OcrError {
    Io(std::io::Error),
    Tesseract(String),
}

impl fmt::Display for OcrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OcrError::Io(e) if e.kind() == std::io::ErrorKind::NotFound => {
                write!(f, "Tesseract nicht gefunden – bitte installieren ({e})")
            }
            OcrError::Io(e) => write!(f, "Datei- oder Prozessfehler: {e}"),
            OcrError::Tesseract(e) => write!(f, "Tesseract: {e}"),
        }
    }
}

impl Error for OcrError {}

impl From<std::io::Error> for OcrError {
    fn from(e: std::io::Error) -> Self {
        OcrError::Io(e)
    }
}

fn has_traineddata(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries.filter_map(Result::ok).any(|entry| {
                entry.path().extension().and_then(|e| e.to_str()) == Some("traineddata")
            })
        })
        .unwrap_or(false)
}

/// Sucht ein nutzbares tessdata-Verzeichnis (explizit, ENV, Projekt, Home, System).
pub fn find_tessdata(explicit: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(path) = explicit {
        candidates.push(path.to_path_buf());
    }
    if let Some(value) = std::env::var_os("TESSDATA_PREFIX") {
        let prefix = PathBuf::from(value);
        // Manche Builds erwarten das tessdata-Verzeichnis selbst, andere den Parent.
        candidates.push(prefix.join("tessdata"));
        candidates.push(prefix);
    }
    candidates.push(PathBuf::from("tessdata"));
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("tessdata"));
        candidates.push(dir.join("../tessdata"));
    }
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(PathBuf::from(home).join(".local/share/tessdata"));
    }
    candidates.push(PathBuf::from("/usr/share/tessdata"));

    candidates.into_iter().find(|dir| has_traineddata(dir))
}

fn tesseract_cmd(tessdata: Option<&Path>) -> Command {
    let mut command = Command::new("tesseract");
    if let Some(dir) = tessdata {
        command.env("TESSDATA_PREFIX", dir);
    }
    command
}

/// Sprachen abfragen; `eng` bevorzugen, sonst die erste nicht-OSD-Sprache.
pub fn list_languages(tessdata: Option<&Path>) -> Result<Vec<String>, OcrError> {
    let output = tesseract_cmd(tessdata).arg("--list-langs").output()?;
    if !output.status.success() {
        return Err(OcrError::Tesseract(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .skip(1)
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect())
}

pub fn pick_language(tessdata: Option<&Path>) -> String {
    let languages = list_languages(tessdata).unwrap_or_default();
    if languages.iter().any(|lang| lang == "eng") {
        return "eng".to_string();
    }
    if let Some(lang) = languages.iter().find(|lang| lang.as_str() != "osd") {
        return lang.clone();
    }
    "eng".to_string()
}

fn image_extension(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        "png"
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        "jpg"
    } else if bytes.starts_with(b"GIF8") {
        "gif"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(&b"WEBP"[..]) {
        "webp"
    } else if bytes.starts_with(&[0x49, 0x49, 0x2a, 0x00])
        || bytes.starts_with(&[0x4d, 0x4d, 0x00, 0x2a])
    {
        "tif"
    } else if bytes.starts_with(b"BM") {
        "bmp"
    } else {
        // Tesseract/Leptonica erkennt den Typ auch bei falscher Endung meist selbst.
        "png"
    }
}

fn run(bytes: &[u8], cfg: &OcrConfig, tsv: bool) -> Result<Vec<u8>, OcrError> {
    let mut file = tempfile::Builder::new()
        .prefix("imagetotext-")
        .suffix(&format!(".{}", image_extension(bytes)))
        .tempfile()?;
    file.write_all(bytes)?;
    file.flush()?;

    let mut command = tesseract_cmd(cfg.tessdata.as_deref());
    command
        .arg(file.path())
        .arg("stdout")
        .arg("-l")
        .arg(&cfg.lang)
        .arg("--psm")
        .arg(cfg.psm.to_string())
        .arg("-c")
        .arg("preserve_interword_spaces=1");
    if tsv {
        command.arg("tsv");
    }

    let output = command.output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let hint = if stderr.contains("Failed loading language")
            || stderr.contains("Error opening data file")
        {
            " (Sprachdateien fehlen – Pfad mit --tessdata prüfen)"
        } else {
            ""
        };
        return Err(OcrError::Tesseract(format!("{stderr}{hint}")));
    }

    Ok(output.stdout)
}

/// Erkennt Text und gibt ihn mit positionserhaltender Einrückung zurück.
pub fn recognize(bytes: &[u8], cfg: &OcrConfig) -> Result<String, OcrError> {
    let output = run(bytes, cfg, true)?;
    let tsv = String::from_utf8_lossy(&output);
    Ok(layout::render(&layout::parse_tsv(&tsv)))
}

/// Rohe Tesseract-Ausgabe ohne Layout-Rekonstruktion (`--raw`).
pub fn plain_text(bytes: &[u8], cfg: &OcrConfig) -> Result<String, OcrError> {
    let output = run(bytes, cfg, false)?;
    Ok(String::from_utf8_lossy(&output).trim().to_string())
}
