//! Speech to text on this PC: Whisper (whisper.cpp), on the GPU when Overseer is built with
//! `whisper-cuda`, else on the CPU. The model lives in the app's data folder, `whisper/`: the
//! first of `MODEL_FILES` that is there, loaded on first use.

use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Manager};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

/// Best first: large-v3-turbo hears game words and champion names far better; small.en is the
/// fallback (a third of the size, fine on a CPU).
pub const MODEL_FILES: [&str; 2] = ["ggml-large-v3-turbo.bin", "ggml-small.en.bin"];
/// What Whisper takes: mono, 16 kHz.
pub const SAMPLE_RATE: usize = 16_000;

/// A sentence, seconds from the start of the audio.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Segment {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

static MODEL: OnceLock<Mutex<Option<WhisperContext>>> = OnceLock::new();

fn model_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let dir = dir.join("whisper");
    let found = MODEL_FILES.iter().map(|f| dir.join(f)).find(|p| p.exists());
    Ok(found.unwrap_or_else(|| dir.join(MODEL_FILES[0])))
}

/// 16-bit little-endian PCM bytes as Whisper's samples.
pub fn pcm16_to_f32(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b) as f32 / 32768.0)
        .collect()
}

/// Transcribes `samples` (mono, 16 kHz). `prompt` primes the spelling of names (the game's
/// champions, League words).
pub fn transcribe(app: &AppHandle, samples: &[f32], prompt: &str) -> Result<Vec<Segment>, String> {
    transcribe_with(&model_path(app)?, samples, prompt)
}

/// `transcribe` with the model at `path` (loaded once, the first time).
pub fn transcribe_with(
    path: &std::path::Path,
    samples: &[f32],
    prompt: &str,
) -> Result<Vec<Segment>, String> {
    let slot = MODEL.get_or_init(|| Mutex::new(None));
    let mut guard = slot.lock().map_err(|_| "Whisper is broken".to_string())?;
    if guard.is_none() {
        if !path.exists() {
            return Err(format!("The Whisper model isn't there: {}", path.display()));
        }
        let mut params = WhisperContextParameters::default();
        params.use_gpu(cfg!(feature = "whisper-cuda"));
        let ctx = WhisperContext::new_with_params(path, params)
            .map_err(|e| format!("Couldn't load Whisper: {e}"))?;
        *guard = Some(ctx);
    }
    let ctx = guard.as_ref().expect("loaded above");
    let mut state = ctx.create_state().map_err(|e| e.to_string())?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some("en"));
    if !prompt.is_empty() {
        params.set_initial_prompt(prompt);
    }
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_special(false);
    params.set_print_timestamps(false);
    params.set_suppress_blank(true);
    state.full(params, samples).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for i in 0..state.full_n_segments() {
        let Some(seg) = state.get_segment(i) else {
            continue;
        };
        let text = seg
            .to_str_lossy()
            .map_err(|e| e.to_string())?
            .trim()
            .to_string();
        if text.is_empty() || is_filler(&text) {
            continue;
        }
        out.push(Segment {
            start: seg.start_timestamp() as f64 / 100.0,
            end: seg.end_timestamp() as f64 / 100.0,
            text,
        });
    }
    Ok(out)
}

/// What Whisper writes for silence or noise rather than words.
fn is_filler(text: &str) -> bool {
    let t = text
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    t.is_empty()
        || matches!(
            t.as_str(),
            "blank_audio" | "silence" | "music" | "you" | "thank you"
        )
        || (text.starts_with('[') && text.ends_with(']'))
        || (text.starts_with('(') && text.ends_with(')'))
}

/// The review page's piece of talk: the body is 16-bit mono 16 kHz PCM, the `x-prompt` header
/// (URL-encoded) the names to prime Whisper with. Returns the sentences.
#[tauri::command]
pub async fn review_speech_transcribe(
    app: AppHandle,
    request: tauri::ipc::Request<'_>,
) -> Result<Vec<Segment>, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Expected the audio as raw bytes".into());
    };
    let samples = pcm16_to_f32(bytes);
    let prompt = request
        .headers()
        .get("x-prompt")
        .and_then(|v| v.to_str().ok())
        .map(percent_decode)
        .unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || transcribe(&app, &samples, &prompt))
        .await
        .map_err(|e| e.to_string())?
}

/// `%XX` escapes back to text (the header carries the prompt URL-encoded).
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_pcm() {
        let s = pcm16_to_f32(&[0, 0, 0, 0x40, 0, 0xC0]);
        assert_eq!(s, vec![0.0, 0.5, -0.5]);
    }

    #[test]
    fn drops_what_isnt_speech() {
        assert!(is_filler("[BLANK_AUDIO]"));
        assert!(is_filler(" (music) "));
        assert!(is_filler("Thank you."));
        assert!(!is_filler("I should have warded tri."));
    }

    /// Transcribes `%TEMP%/overseer-speech-test.wav` (16 kHz mono 16-bit) with the installed model.
    #[test]
    #[ignore = "needs the model and a test recording"]
    fn transcribes_a_recording() {
        let appdata = std::env::var("APPDATA").unwrap();
        let model = PathBuf::from(appdata)
            .join("bigfatlp.overseer")
            .join("whisper")
            .join(MODEL_FILES[0]);
        let wav = std::fs::read(std::env::temp_dir().join("overseer-speech-test.wav")).unwrap();
        let samples = pcm16_to_f32(&wav[44..]);
        let t = std::time::Instant::now();
        let segs = transcribe_with(
            &model,
            &samples,
            "Ashe, Thresh, Caitlyn, Miss Fortune, tri bush, gank, flash",
        )
        .unwrap();
        let first = t.elapsed();
        let t = std::time::Instant::now();
        transcribe_with(&model, &samples, "").unwrap();
        println!(
            "first {first:?} (with loading), then {:?}: {segs:?}",
            t.elapsed()
        );
        assert!(segs.iter().any(|s| s.text.to_lowercase().contains("ward")));
    }

    #[test]
    fn decodes_the_prompt() {
        assert_eq!(
            percent_decode("Miss%20Fortune%2C%20Kai'Sa"),
            "Miss Fortune, Kai'Sa"
        );
        assert_eq!(percent_decode("100%"), "100%");
    }
}
