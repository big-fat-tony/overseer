//! Talking a review through: the review page records what the player says while they watch,
//! Whisper on this PC (`speech.rs`) turns each piece into timed sentences, and the Claude CLI
//! (`claude -p`, the player's own Claude account) turns those into a filled-in review. Windows
//! voice typing is there for typing by voice.

use serde_json::Value;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

/// Long enough for Sonnet on a long talk with a few wiki searches; past this something is wrong.
const CLAUDE_TIMEOUT: Duration = Duration::from_secs(300);

/// The Claude CLI: on PATH, else where its installer puts it.
fn claude_exe() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let installed = home.map(|h| h.join(".local").join("bin").join("claude.exe"));
    match installed {
        Some(p) if p.exists() => p,
        _ => PathBuf::from("claude"),
    }
}

/// The text of Claude's answer from `--output-format json` output.
fn answer_text(stdout: &str) -> Result<String, String> {
    let v: Value = serde_json::from_str(stdout.trim())
        .map_err(|e| format!("Claude's answer wasn't readable: {e}"))?;
    if v.get("is_error").and_then(Value::as_bool).unwrap_or(false) {
        let why = v
            .get("result")
            .and_then(Value::as_str)
            .unwrap_or("unknown error");
        return Err(format!("Claude couldn't answer: {why}"));
    }
    v.get("result")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "Claude's answer was empty".to_string())
}

/// Sends `prompt` to Claude Sonnet in a scratch folder (so no project instructions apply) and
/// returns its answer text. Its only tool is the coaching wiki's search: `qmd search` and
/// `qmd get` in the shell, every other command refused.
#[tauri::command]
pub async fn review_dictate_fill(prompt: String) -> Result<String, String> {
    let dir = std::env::temp_dir().join("overseer-review-dictate");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut cmd = tokio::process::Command::new(claude_exe());
    cmd.args([
        "-p",
        "--model",
        "sonnet",
        "--output-format",
        "json",
        "--tools",
        "Bash",
        "--allowedTools",
        "Bash(qmd search:*)",
        "Bash(qmd get:*)",
        "--no-session-persistence",
        "--strict-mcp-config",
    ])
    .current_dir(&dir)
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Couldn't start the Claude CLI ({e}). Is Claude Code installed?"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(prompt.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
    }
    let out = tokio::time::timeout(CLAUDE_TIMEOUT, child.wait_with_output())
        .await
        .map_err(|_| "Claude took too long to answer".to_string())?
        .map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() && stdout.trim().is_empty() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Claude CLI failed: {}", err.trim()));
    }
    answer_text(&stdout)
}

/// Starts Windows voice typing (Win+H) in whatever has focus: the page focuses its text box
/// first.
#[tauri::command]
pub fn dictation_start() -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
            KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_H, VK_LWIN,
        };
        let key = |vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let none = KEYBD_EVENT_FLAGS(0);
        let inputs = [
            key(VK_LWIN, none),
            key(VK_H, none),
            key(VK_H, KEYEVENTF_KEYUP),
            key(VK_LWIN, KEYEVENTF_KEYUP),
        ];
        let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
        if sent as usize != inputs.len() {
            return Err("Windows didn't take the voice typing shortcut".into());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    Err("Voice typing is a Windows feature".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_answer_or_the_error() {
        let ok = r#"{"type":"result","is_error":false,"result":"{\"bookmark\":\"ward\"}"}"#;
        assert_eq!(answer_text(ok).unwrap(), r#"{"bookmark":"ward"}"#);
        let bad = r#"{"type":"result","is_error":true,"result":"Not logged in"}"#;
        assert!(answer_text(bad).unwrap_err().contains("Not logged in"));
        assert!(answer_text("garbage").is_err());
    }
}
