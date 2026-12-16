//! The game's Live Client Data API (https://127.0.0.1:2999), only up while a game is running.

use anyhow::{anyhow, Result};
use reqwest::Client;
use serde_json::Value;
use std::time::Duration;

pub struct LiveClientApi {
    client: Client,
}

impl LiveClientApi {
    const BASE: &'static str = "https://127.0.0.1:2999/liveclientdata";

    pub fn new() -> Self {
        let client = Client::builder()
            .danger_accept_invalid_certs(true)
            .timeout(Duration::from_millis(1500))
            .build()
            .expect("failed to build reqwest client");
        Self { client }
    }

    async fn get(&self, path: &str) -> Result<Value> {
        let resp = self
            .client
            .get(format!("{}/{path}", Self::BASE))
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(anyhow!("{path}: HTTP {}", resp.status()));
        }
        Ok(resp.json().await?)
    }

    /// `Name#TAG` of the player at this computer. Fails while no game runs and in spectator mode.
    pub async fn active_player_name(&self) -> Result<String> {
        match self.get("activeplayername").await? {
            Value::String(s) if !s.is_empty() => Ok(s),
            other => Err(anyhow!("unexpected activeplayername: {other}")),
        }
    }

    pub async fn game_time(&self) -> Result<f64> {
        self.get("gamestats")
            .await?
            .get("gameTime")
            .and_then(Value::as_f64)
            .ok_or_else(|| anyhow!("gamestats without gameTime"))
    }

    pub async fn player_list(&self) -> Result<Vec<Value>> {
        match self.get("playerlist").await? {
            Value::Array(a) => Ok(a),
            other => Err(anyhow!("unexpected playerlist: {other}")),
        }
    }

    /// Every event of the game so far.
    pub async fn events(&self) -> Result<Vec<Value>> {
        let v = self.get("eventdata").await?;
        Ok(v.get("Events")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default())
    }
}
