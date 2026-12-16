//! Riot's match API (match-v5): the full data of a game, with every player's rune page and
//! stat shards, and the timeline with gold per minute and item purchases. Needs the user's
//! API key (kept in the credential store). Answers are cached on disk: a game never changes.

use anyhow::{anyhow, Result};
use reqwest::Client;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Why the match API gave nothing.
#[derive(Debug)]
pub enum RiotError {
    NoKey,
    KeyRejected,
    NotFound(String),
    Other(String),
}

impl std::fmt::Display for RiotError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoKey => write!(f, "no Riot API key is saved"),
            Self::KeyRejected => write!(
                f,
                "Riot did not accept the API key (development keys expire after 24 hours)"
            ),
            Self::NotFound(id) => write!(f, "Riot has no game {id}"),
            Self::Other(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for RiotError {}

/// The regional host serving a platform's matches.
pub fn region(platform: &str) -> &'static str {
    match platform.to_uppercase().as_str() {
        "NA1" | "BR1" | "LA1" | "LA2" => "americas",
        "KR" | "JP1" => "asia",
        "OC1" | "PH2" | "SG2" | "TH2" | "TW2" | "VN2" => "sea",
        _ => "europe",
    }
}

pub fn match_id(platform: &str, game_id: i64) -> String {
    format!("{}_{game_id}", platform.to_uppercase())
}

async fn get(http: &Client, key: &str, url: &str, id: &str) -> Result<Value, RiotError> {
    let r = http
        .get(url)
        .header("X-Riot-Token", key)
        // Riot's firewall turns away clients without a User-Agent of their own (error 1010)
        .header(
            "User-Agent",
            concat!("overseer/", env!("CARGO_PKG_VERSION")),
        )
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| RiotError::Other(format!("reaching Riot's API: {e}")))?;
    match r.status().as_u16() {
        200 => r
            .json()
            .await
            .map_err(|e| RiotError::Other(format!("reading Riot's answer: {e}"))),
        401 | 403 => Err(RiotError::KeyRejected),
        404 => Err(RiotError::NotFound(id.to_string())),
        429 => Err(RiotError::Other(
            "Riot's API rate limit; trying again shortly".into(),
        )),
        s => Err(RiotError::Other(format!("Riot's API answered {s}"))),
    }
}

fn cache_file(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.json"))
}

/// `{ "match": <info>, "timeline": <info> }` for a game, from the cache or Riot.
pub async fn game(
    http: &Client,
    key: Option<&str>,
    cache: &Path,
    platform: &str,
    game_id: i64,
) -> Result<Value, RiotError> {
    let id = match_id(platform, game_id);
    let file = cache_file(cache, &id);
    if let Ok(bytes) = std::fs::read(&file) {
        if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
            return Ok(v);
        }
    }
    let key = key.ok_or(RiotError::NoKey)?;
    let base = format!(
        "https://{}.api.riotgames.com/lol/match/v5/matches/{id}",
        region(platform)
    );
    let m = get(http, key, &base, &id).await?;
    let t = get(http, key, &format!("{base}/timeline"), &id).await?;
    let v = json!({ "match": m["info"], "timeline": t["info"] });
    if let Err(e) = save(&file, &v) {
        log::warn!("youtube: caching {id}: {e:#}");
    }
    Ok(v)
}

fn save(file: &Path, v: &Value) -> Result<()> {
    if let Some(d) = file.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(v)?)?;
    std::fs::rename(&tmp, file).map_err(|e| anyhow!("{}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platforms_map_to_their_region() {
        assert_eq!(region("EUW1"), "europe");
        assert_eq!(region("na1"), "americas");
        assert_eq!(region("KR"), "asia");
        assert_eq!(region("OC1"), "sea");
        assert_eq!(match_id("euw1", 8078018491), "EUW1_8078018491");
    }
}
