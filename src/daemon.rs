//! Background-process handling for the server (`server -d` / `server stop`).

use std::error::Error;
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct DaemonPaths {
    pub pid: PathBuf,
    pub log: PathBuf,
}

/// Returns the PID and log file paths under `~/.local/share/imagetotext`.
pub fn paths() -> Result<DaemonPaths, Box<dyn Error>> {
    let home = std::env::var("HOME")?;
    let dir = PathBuf::from(home).join(".local/share/imagetotext");
    fs::create_dir_all(&dir)?;
    Ok(DaemonPaths {
        pid: dir.join("server.pid"),
        log: dir.join("server.log"),
    })
}

/// Called by the server process itself so the PID file always belongs to the
/// process that is actually listening.
pub fn write_own_pid() -> Result<(), Box<dyn Error>> {
    if let Ok(path) = std::env::var("IMAGETOTEXT_PID_FILE") {
        fs::write(path, std::process::id().to_string())?;
    }
    Ok(())
}

fn is_alive(pid: i32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

/// Starts `<binary> <args>` detached via `setsid`, with output redirected to
/// the log file. The child writes its own PID (see `write_own_pid`).
pub fn start(binary: &Path, args: &[String]) -> Result<(), Box<dyn Error>> {
    let paths = paths()?;
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&paths.log)?;

    Command::new("setsid")
        .arg(binary)
        .args(args)
        .env("IMAGETOTEXT_PID_FILE", &paths.pid)
        .stdout(log.try_clone()?)
        .stderr(log)
        .spawn()?;

    println!("imagetotext server started in background");
    println!("  PID file: {}", paths.pid.display());
    println!("  Log file: {}", paths.log.display());
    Ok(())
}

/// Sends SIGTERM to the recorded PID and removes the PID file.
pub fn stop() -> Result<(), Box<dyn Error>> {
    let paths = paths()?;
    let raw = match fs::read_to_string(&paths.pid) {
        Ok(raw) => raw,
        Err(_) => return Err("No PID file found – server is not running".into()),
    };
    let pid: i32 = raw.trim().parse()?;

    if !is_alive(pid) {
        fs::remove_file(&paths.pid)?;
        return Err("Server is not running (stale PID file removed)".into());
    }

    let status = Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .status()?;
    if !status.success() {
        return Err("Failed to stop the server".into());
    }

    fs::remove_file(&paths.pid)?;
    println!("imagetotext server stopped (PID {pid})");
    Ok(())
}
