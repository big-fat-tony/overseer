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

/// The servers whose matches the same regional host serves, `platform` first.
pub fn platforms_near(platform: &str) -> Vec<String> {
    let all: &[&str] = match region(platform) {
        "americas" => &["NA1", "BR1", "LA1", "LA2"],
        "asia" => &["KR", "JP1"],
        "sea" => &["OC1", "PH2", "SG2", "TH2", "TW2", "VN2"],
        _ => &["EUW1", "EUN1", "TR1", "RU", "ME1"],
    };
    let first = platform.to_uppercase();
    std::iter::once(first.clone())
        .chain(all.iter().map(|p| p.to_string()).filter(|p| *p != first))
        .collect()
}

/// Like `game`, but when Riot does not know the game on `platform`, tries the other servers of
/// its region: a game played on another account (EUNE while the client is signed in on EUW)
/// can't be placed by the League client. Returns the server it was found on.
pub async fn game_near(
    http: &Client,
    key: Option<&str>,
    cache: &Path,
    platform: &str,
    game_id: i64,
) -> Result<(String, Value), RiotError> {
    let mut first_err = None;
    for p in platforms_near(platform) {
        match game(http, key, cache, &p, game_id).await {
            Ok(v) => {
                if first_err.is_some() {
                    log::info!("youtube: game {game_id} was played on {p}, not {platform}");
                }
                return Ok((p, v));
            }
            Err(RiotError::NotFound(id)) => {
                first_err.get_or_insert(RiotError::NotFound(id));
            }
            Err(e) => return Err(e),
        }
    }
    Err(first_err.unwrap_or_else(|| RiotError::NotFound(match_id(platform, game_id))))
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
        assert_eq!(platforms_near("eun1")[..2], ["EUN1", "EUW1"]);
        assert_eq!(platforms_near("KR"), ["KR", "JP1"]);
        assert_eq!(region("KR"), "asia");
        assert_eq!(region("OC1"), "sea");
        assert_eq!(match_id("euw1", 8078018491), "EUW1_8078018491");
    }

    /// Finds a real game from a wrong server guess: OVERSEER_NEAR_TEST="<platform>|<game id>".
    #[tokio::test]
    #[ignore]
    async fn finds_a_real_game_on_another_server() {
        let spec = std::env::var("OVERSEER_NEAR_TEST").expect("OVERSEER_NEAR_TEST");
        let (platform, id) = spec.split_once('|').unwrap();
        let key = crate::application::features::youtube::oauth::vault::riot_api_key().unwrap();
        let cache = std::env::temp_dir().join("overseer-near-test");
        let (found, v) = game_near(
            &Client::new(),
            key.as_deref(),
            &cache,
            platform,
            id.parse().unwrap(),
        )
        .await
        .unwrap();
        println!(
            "found on {found}, {} participants",
            v["match"]["participants"].as_array().map_or(0, |a| a.len())
        );
        let _ = std::fs::remove_dir_all(&cache);
    }
}
