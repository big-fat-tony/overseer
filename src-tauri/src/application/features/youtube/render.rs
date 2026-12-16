//! Draw the overlay panels (`overlay.html`) as transparent 2560x1440 PNGs with headless
//! Microsoft Edge, which every Windows 10 and 11 machine has.

use anyhow::{anyhow, bail, Result};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const PAGE: &str = include_str!("overlay.html");

fn edge() -> Result<PathBuf> {
    let mut dirs = Vec::new();
    for var in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
        if let Ok(d) = std::env::var(var) {
            dirs.push(PathBuf::from(d));
        }
    }
    dirs.into_iter()
        .map(|d| {
            d.join("Microsoft")
                .join("Edge")
                .join("Application")
                .join("msedge.exe")
        })
        .find(|p| p.is_file())
        .ok_or_else(|| anyhow!("Microsoft Edge was not found; it draws the video panels"))
}

/// One panel to draw: its PNG name and the page's query string (`panel=…`).
pub struct Panel {
    pub name: String,
    pub query: String,
}

/// Draw `panels` into `dir` from the page data; returns the PNG paths in the same order.
pub fn render(dir: &Path, data: &Value, panels: &[Panel]) -> Result<Vec<PathBuf>> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("overlay.html"), PAGE)?;
    std::fs::write(dir.join("data.js"), format!("window.GAME = {data};"))?;
    let edge = edge()?;
    let page = dir.join("overlay.html");
    let url_base = format!(
        "file:///{}",
        page.display()
            .to_string()
            .replace('\\', "/")
            .replace(' ', "%20")
    );
    let mut out = Vec::new();
    for p in panels {
        let png = dir.join(format!("{}.png", p.name));
        let _ = std::fs::remove_file(&png);
        let mut cmd = Command::new(&edge);
        cmd.args([
            "--headless",
            "--disable-gpu",
            "--hide-scrollbars",
            "--no-first-run",
            "--default-background-color=00000000",
            "--window-size=2560,1440",
            "--force-device-scale-factor=1",
            "--virtual-time-budget=8000",
        ])
        // a profile of its own, so a running Edge is not asked to do the work
        .arg(format!(
            "--user-data-dir={}",
            dir.join(format!(".edge-{}", p.name)).display()
        ))
        .arg(format!("--screenshot={}", png.display()))
        .arg(format!("{url_base}?{}", p.query));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let status = cmd.status().map_err(|e| anyhow!("starting Edge: {e}"))?;
        if !status.success() {
            bail!("Edge could not draw the {} panel ({status})", p.name);
        }
        // msedge.exe can hand the work to another process and return before the file exists
        let start = Instant::now();
        while !png.metadata().map(|m| m.len() > 0).unwrap_or(false) {
            if start.elapsed() > Duration::from_secs(30) {
                bail!("Edge drew no {} panel", p.name);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        std::thread::sleep(Duration::from_millis(300));
        out.push(png);
    }
    Ok(out)
}
