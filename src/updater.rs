//! Checks GitHub for a newer version and reinstalls the binary with cargo.

use std::error::Error;
use std::path::PathBuf;
use std::process::Command;

use base64::Engine;

pub const REPO_URL: &str = "https://github.com/CookieBob-Programming/imagetotext.git";
// The GitHub API is used instead of raw.githubusercontent.com because the raw
// CDN can serve a stale Cargo.toml right after a push.
const VERSION_API: &str =
    "https://api.github.com/repos/CookieBob-Programming/imagetotext/contents/Cargo.toml?ref=main";

#[derive(Debug, PartialEq)]
pub enum UpdateResult {
    UpToDate,
    Updated(String),
}

/// Extracts the first `version = "..."` value from a Cargo.toml.
pub fn parse_version(manifest: &str) -> Option<String> {
    for line in manifest.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("version") {
            let rest = rest.trim_start();
            if let Some(value) = rest.strip_prefix('=') {
                let value = value.trim().trim_matches('"').to_string();
                if !value.is_empty() {
                    return Some(value);
                }
            }
        }
    }
    None
}

fn remote_version() -> Option<String> {
    let output = Command::new("curl")
        .args([
            "-fsSL",
            "-H",
            "Accept: application/vnd.github+json",
            "--max-time",
            "15",
            VERSION_API,
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let json: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let encoded = json.get("content")?.as_str()?.replace('\n', "");
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .ok()?;
    parse_version(&String::from_utf8_lossy(&decoded))
}

/// The binary that should be restarted: prefer the cargo-installed one, since
/// `cargo install --force` replaces that path with the freshly built version.
pub fn binary_path() -> PathBuf {
    let installed = PathBuf::from(std::env::var("HOME").unwrap_or_default())
        .join(".cargo/bin/imagetotext");
    if installed.is_file() {
        installed
    } else {
        std::env::current_exe().unwrap_or_default()
    }
}

/// Quotes a single argument for use in a `sh -c` command string.
pub fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// Reinstalls from GitHub if the published version differs from the running one.
pub fn update() -> Result<UpdateResult, Box<dyn Error + Send + Sync>> {
    let local = env!("CARGO_PKG_VERSION");

    match remote_version() {
        Some(remote) if remote == local => return Ok(UpdateResult::UpToDate),
        Some(remote) => println!("New version available: {remote} (local: {local})"),
        None => println!("Could not check remote version – installing latest from GitHub"),
    }

    let output = Command::new("cargo")
        .args(["install", "--git", REPO_URL, "--force"])
        .output()?;

    let mut log = String::from_utf8_lossy(&output.stdout).to_string();
    log.push_str(&String::from_utf8_lossy(&output.stderr));

    if !output.status.success() {
        return Err(format!("cargo install failed:\n{}", log.trim()).into());
    }

    Ok(UpdateResult::Updated(log.trim().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_version_from_manifest() {
        let manifest = "[package]\nname = \"imagetotext\"\nversion = \"0.2.0\"\nedition = \"2024\"\n";
        assert_eq!(parse_version(manifest).as_deref(), Some("0.2.0"));
    }

    #[test]
    fn quotes_shell_arguments() {
        assert_eq!(shell_quote("plain"), "'plain'");
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
    }
}
