//! Champion names and skins from Data Dragon, so skins can be listed and built without the
//! client. Each patch's answers are kept on disk under its version and fetched once.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use serde_json::Value;

const DD: &str = "https://ddragon.leagueoflegends.com";

pub struct DataDragon {
    dir: PathBuf,
    client: reqwest::Client,
    version: tokio::sync::Mutex<Option<String>>,
}

impl DataDragon {
    /// `dir`: where the patches' answers are kept (one folder per version).
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            client: reqwest::Client::new(),
            version: tokio::sync::Mutex::new(None),
        }
    }

    /// The current patch: Data Dragon's newest version, asked once a run. Offline, the newest
    /// one kept on disk.
    async fn version(&self) -> Result<String> {
        let mut v = self.version.lock().await;
        if let Some(v) = v.as_ref() {
            return Ok(v.clone());
        }
        let found = match self.fetch(&format!("{DD}/api/versions.json")).await {
            Ok(list) => list
                .as_array()
                .and_then(|a| a.first())
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| anyhow!("Data Dragon listed no versions"))?,
            Err(e) => newest_kept(&self.dir).ok_or(e)?,
        };
        *v = Some(found.clone());
        Ok(found)
    }

    async fn fetch(&self, url: &str) -> Result<Value> {
        let resp = self.client.get(url).send().await?.error_for_status()?;
        Ok(resp.json().await?)
    }

    /// A Data Dragon file of this patch, from disk when it was fetched before.
    async fn cached(&self, file: &str) -> Result<Value> {
        let version = self.version().await?;
        let path = self.dir.join(&version).join(file);
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(v) = serde_json::from_str(&text) {
                return Ok(v);
            }
        }
        let url = format!("{DD}/cdn/{version}/data/en_US/{file}");
        let v = self
            .fetch(&url)
            .await
            .with_context(|| format!("fetching {url}"))?;
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&path, v.to_string());
        Ok(v)
    }

    /// Champion id -> its name in the game's files (Data Dragon's id: MonkeyKing for Wukong).
    pub async fn aliases(&self) -> Result<HashMap<i64, String>> {
        let list = self.cached("champion.json").await?;
        Ok(list
            .get("data")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter_map(|(alias, c)| {
                let id = c.get("key")?.as_str()?.parse().ok()?;
                Some((id, alias.clone()))
            })
            .collect())
    }

    /// A champion's skins: skin number -> name (no chromas: Data Dragon doesn't list them).
    pub async fn skins(&self, alias: &str) -> Result<HashMap<u32, String>> {
        let c = self.cached(&format!("champion/{alias}.json")).await?;
        Ok(c.pointer(&format!("/data/{alias}/skins"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|s| {
                let num = s.get("num")?.as_u64()? as u32;
                let name = s.get("name")?.as_str()?.to_string();
                Some((num, name))
            })
            .collect())
    }
}

/// The newest version folder kept under `dir`.
fn newest_kept(dir: &Path) -> Option<String> {
    let mut versions: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    versions.sort_by_key(|v| {
        v.split('.')
            .map(|p| p.parse::<u32>().unwrap_or(0))
            .collect::<Vec<_>>()
    });
    versions.pop()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_kept_compares_versions_by_number() {
        let dir = std::env::temp_dir().join(format!("ddragon-test-{}", std::process::id()));
        for v in ["14.9.1", "14.10.1", "13.24.1"] {
            std::fs::create_dir_all(dir.join(v)).unwrap();
        }
        assert_eq!(newest_kept(&dir).as_deref(), Some("14.10.1"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
