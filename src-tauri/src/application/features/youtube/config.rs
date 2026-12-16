use serde_json::Value;

/// YouTube settings, as stored under `feature.YouTube.<key>`. The client secret and the
/// refresh token are not settings: they live in the OS credential store (see `oauth::vault`).
#[derive(Debug, Clone, PartialEq)]
pub struct YouTubeConfig {
    /// `clientId`: the OAuth "Desktop app" client from the user's Google Cloud project.
    pub client_id: String,
    /// `privacy`: "private" (default), "unlisted" or "public".
    pub privacy: String,
    /// `autoUpload`: queue each game the recorder saves.
    pub auto_upload: bool,
    /// `editVideo`: upload an edited copy: the loading screen cut, the rune and lane gold
    /// panels at the start, item notices during the game.
    pub edit_video: bool,
    /// `whilePlaying`: edit and upload while a game is being recorded, instead of pausing.
    pub while_playing: bool,
    /// `rankedOnly`: automatic uploads and "Upload all" take ranked games only.
    pub ranked_only: bool,
}

impl Default for YouTubeConfig {
    fn default() -> Self {
        Self {
            client_id: String::new(),
            privacy: "private".into(),
            auto_upload: true,
            edit_video: true,
            while_playing: false,
            ranked_only: false,
        }
    }
}

/// A known YouTube privacy status; anything else is private.
pub fn privacy(s: &str) -> &'static str {
    match s {
        "unlisted" => "unlisted",
        "public" => "public",
        _ => "private",
    }
}

impl YouTubeConfig {
    pub fn apply(&mut self, settings: &Value) {
        if let Some(s) = settings.get("clientId").and_then(Value::as_str) {
            self.client_id = s.trim().to_string();
        }
        if let Some(s) = settings.get("privacy").and_then(Value::as_str) {
            self.privacy = privacy(s).into();
        }
        if let Some(b) = settings.get("autoUpload").and_then(Value::as_bool) {
            self.auto_upload = b;
        }
        if let Some(b) = settings.get("editVideo").and_then(Value::as_bool) {
            self.edit_video = b;
        }
        if let Some(b) = settings.get("whilePlaying").and_then(Value::as_bool) {
            self.while_playing = b;
        }
        if let Some(b) = settings.get("rankedOnly").and_then(Value::as_bool) {
            self.ranked_only = b;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn privacy_is_private_unless_unlisted_or_public() {
        let mut c = YouTubeConfig::default();
        assert_eq!(c.privacy, "private");
        c.apply(&json!({"privacy": "Public!"}));
        assert_eq!(c.privacy, "private");
        c.apply(&json!({"privacy": "public"}));
        assert_eq!(c.privacy, "public");
        c.apply(&json!({"privacy": "unlisted", "autoUpload": false, "clientId": " id "}));
        assert_eq!(
            (c.privacy.as_str(), c.auto_upload, c.client_id.as_str()),
            ("unlisted", false, "id")
        );
    }
}
