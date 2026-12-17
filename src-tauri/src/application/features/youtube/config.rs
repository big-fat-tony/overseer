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
    /// `replaceOriginal`: no longer used. The edit is for YouTube only: the player shows the HUD
    /// notes and the game's stats over the unedited recording, so the recording stays as it is.
    pub replace_original: bool,
    /// `whilePlaying`: edit and upload while a game is being recorded, instead of pausing.
    pub while_playing: bool,
    /// `rankedOnly`: automatic uploads and "Upload all" take ranked games only.
    pub ranked_only: bool,
    /// `mainAccount`: the player's main Riot ID ("Name#TAG"). Games played on any other
    /// account are marked as alt-account games. Empty: nothing is marked.
    pub main_account: String,
}

impl Default for YouTubeConfig {
    fn default() -> Self {
        Self {
            client_id: String::new(),
            privacy: "private".into(),
            auto_upload: true,
            edit_video: true,
            replace_original: false,
            while_playing: false,
            ranked_only: false,
            main_account: String::new(),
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
    /// Uploads never replace the recording on disk: the edited video is a copy for YouTube,
    /// deleted after the upload.
    pub fn edit_in_place(&self) -> bool {
        false
    }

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
        if let Some(b) = settings.get("replaceOriginal").and_then(Value::as_bool) {
            self.replace_original = b;
        }
        if let Some(b) = settings.get("whilePlaying").and_then(Value::as_bool) {
            self.while_playing = b;
        }
        if let Some(b) = settings.get("rankedOnly").and_then(Value::as_bool) {
            self.ranked_only = b;
        }
        if let Some(s) = settings.get("mainAccount").and_then(Value::as_str) {
            self.main_account = s.trim().to_string();
        }
    }

    /// The account, when it is known and isn't the main one. Riot IDs compare without case
    /// and spaces around the parts.
    pub fn alt_account(&self, account: Option<&str>) -> Option<String> {
        let norm = |s: &str| {
            s.split('#')
                .map(|p| p.trim().to_lowercase())
                .collect::<Vec<_>>()
                .join("#")
        };
        let account = account?.trim();
        if self.main_account.is_empty() || account.is_empty() {
            return None;
        }
        (norm(account) != norm(&self.main_account)).then(|| account.to_string())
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

    #[test]
    fn alt_account_is_any_account_but_the_main_one() {
        let mut c = YouTubeConfig::default();
        // no main account set: nothing is an alt
        assert_eq!(c.alt_account(Some("Smurf#EUNE")), None);
        c.apply(&json!({"mainAccount": " Preaches#EUW "}));
        assert_eq!(c.alt_account(Some("preaches # euw")), None);
        assert_eq!(
            c.alt_account(Some("Smurf#EUNE")).as_deref(),
            Some("Smurf#EUNE")
        );
        // an older recording doesn't know its account
        assert_eq!(c.alt_account(None), None);
    }
}
