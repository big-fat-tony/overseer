use serde_json::Value;
use std::path::PathBuf;

/// Recorder settings, as stored under `feature.Recorder.<key>`.
#[derive(Debug, Clone, PartialEq)]
pub struct RecorderConfig {
    /// `folder`: where recordings are written.
    pub folder: PathBuf,
    /// `quality`: "low" | "medium" | "high" | "max".
    pub quality: String,
    /// `resolution`: "native" | "1440p" | "1080p" | "720p" (output height; width keeps the window's aspect).
    pub resolution: String,
    /// `fps`: 30 or 60.
    pub fps: u32,
    /// `rankedOnly`: record ranked games only (solo/duo and flex).
    pub ranked_only: bool,
    /// `downloadReplay`: download each recorded game's replay (.rofl) after the game.
    pub download_replay: bool,
}

impl Default for RecorderConfig {
    fn default() -> Self {
        Self {
            folder: default_folder(),
            quality: "medium".into(),
            resolution: "1080p".into(),
            fps: 30,
            ranked_only: false,
            download_replay: true,
        }
    }
}

pub fn default_folder() -> PathBuf {
    dirs::video_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("league_recordings")
}

impl RecorderConfig {
    /// As the settings are now; `get` gives the value of a key.
    pub fn of(get: impl Fn(&str) -> Option<Value>) -> Self {
        let keys = ["folder", "quality", "resolution", "fps"];
        let all = keys
            .into_iter()
            .filter_map(|k| Some((k.to_string(), get(k)?)));
        let mut cfg = Self::default();
        cfg.apply(&Value::Object(all.collect()));
        cfg
    }

    /// Apply whichever keys are present; `FeatureManager` passes either all saved settings
    /// or one changed key.
    pub fn apply(&mut self, settings: &Value) {
        if let Some(s) = settings.get("folder").and_then(Value::as_str) {
            self.folder = if s.trim().is_empty() {
                default_folder()
            } else {
                PathBuf::from(s.trim())
            };
        }
        if let Some(s) = settings.get("quality").and_then(Value::as_str) {
            self.quality = s.to_string();
        }
        if let Some(s) = settings.get("resolution").and_then(Value::as_str) {
            self.resolution = s.to_string();
        }
        if let Some(n) = settings.get("fps").and_then(Value::as_u64) {
            self.fps = if n >= 60 { 60 } else { 30 };
        }
        if let Some(b) = settings.get("rankedOnly").and_then(Value::as_bool) {
            self.ranked_only = b;
        }
        if let Some(b) = settings.get("downloadReplay").and_then(Value::as_bool) {
            self.download_replay = b;
        }
    }

    /// Constant-QP value for the encoder: lower is better and bigger.
    pub fn cqp(&self) -> u32 {
        match self.quality.as_str() {
            "low" => 30,
            "high" => 20,
            "max" => 16,
            _ => 25,
        }
    }

    /// Output size for a game window of `width`x`height`, even dimensions, never upscaled.
    pub fn output_size(&self, width: u32, height: u32) -> (u32, u32) {
        let target_h = match self.resolution.as_str() {
            "1440p" => 1440,
            "1080p" => 1080,
            "720p" => 720,
            _ => height,
        }
        .min(height);
        let w = (f64::from(width) * f64::from(target_h) / f64::from(height.max(1))).round() as u32;
        (w & !1, target_h & !1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn partial_settings_keep_the_rest() {
        let mut c = RecorderConfig::default();
        c.apply(&json!({"quality": "high"}));
        assert_eq!(c.cqp(), 20);
        assert_eq!(c.fps, 30);
        c.apply(&json!({"fps": 60, "folder": "D:\\Rec"}));
        assert_eq!(c.fps, 60);
        assert_eq!(c.folder, PathBuf::from("D:\\Rec"));
        assert!(c.download_replay);
        c.apply(&json!({"downloadReplay": false}));
        assert!(!c.download_replay);
    }

    #[test]
    fn output_keeps_aspect_and_never_upscales() {
        let c = RecorderConfig::default();
        assert_eq!(c.output_size(2560, 1440), (1920, 1080));
        assert_eq!(c.output_size(1280, 720), (1280, 720));
        assert_eq!(c.output_size(3440, 1440), (2580, 1080));
        let native = RecorderConfig {
            resolution: "native".into(),
            ..c
        };
        assert_eq!(native.output_size(1921, 1081), (1920, 1080));
    }
}
