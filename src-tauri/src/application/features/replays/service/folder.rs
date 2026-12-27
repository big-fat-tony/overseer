//! Where the League client saves replays. Overseer points the client at a folder of its own, once:
//! only when the client still uses its default, and never again after that, so a folder the user
//! chooses later stays. The folder it had is remembered. No replay is moved or deleted; the ones
//! already in the earlier folder are still found there.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};

use super::{complete_replay_version, ReplayService};

const PATH: &str = "/lol-replays/v1/rofls/path";
const DEFAULT_PATH: &str = "/lol-replays/v1/rofls/path/default";
/// The client's own settings; the folder is the one its Settings > Replays page changes.
const SETTINGS: &str = "/lol-settings/v2/local/lol-replays";
const FOLDER_KEY: &str = "replays-folder-path";

/// The client writes paths with forward slashes.
fn norm(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_string()
}

fn same(a: &str, b: &str) -> bool {
    norm(a).to_lowercase() == norm(b).to_lowercase()
}

impl ReplayService {
    pub(super) async fn client_folder(&self) -> Result<String> {
        self.folder_at(PATH).await
    }

    async fn folder_at(&self, endpoint: &str) -> Result<String> {
        let folder = self.api.get(endpoint).await?;
        (folder.as_str().filter(|f| !f.is_empty()))
            .map(str::to_string)
            .ok_or_else(|| anyhow!("the client's replays folder is not a path: {folder}"))
    }

    /// Points the client at overseer's folder, unless that was done before or the user has
    /// chosen a folder.
    pub(super) async fn use_own_folder(&self) -> Result<()> {
        if self.host.previous_folder().is_some() {
            return Ok(());
        }
        let current = self.client_folder().await?;
        let default = self.folder_at(DEFAULT_PATH).await?;
        let own = norm(&self.host.folder().to_string_lossy());
        if same(&current, &own) {
            self.host.remember_previous_folder(&default);
            return Ok(());
        }
        if !same(&current, &default) {
            return Ok(());
        }
        std::fs::create_dir_all(&own).with_context(|| format!("could not create {own}"))?;
        let settings: Value = self.api.get(SETTINGS).await?;
        let version = settings
            .get("schemaVersion")
            .and_then(Value::as_i64)
            .unwrap_or(1);
        self.api
            .patch(
                SETTINGS,
                Some(&json!({ "schemaVersion": version, "data": { FOLDER_KEY: own } })),
            )
            .await?;
        let now = self.client_folder().await?;
        if !same(&now, &own) {
            bail!("the client still uses {now}");
        }
        self.host.remember_previous_folder(&current);
        log::info!("replays: the client now saves replays in {own} (it was {current})");
        Ok(())
    }

    /// Another folder may well be one the client can write to: no need to wait any longer.
    pub(super) fn saw_folder(&self, folder: &str) {
        self.change_trouble(|s| {
            let changed = (s.folder.as_deref()).is_some_and(|before| !same(before, folder));
            s.folder = Some(folder.to_string());
            if changed && !s.limited() {
                s.clear_hold();
            }
        });
    }

    /// The complete replay called `name` in a folder the client used before, with its version.
    pub(super) async fn in_earlier_folder(
        &self,
        current: &str,
        name: &str,
    ) -> Option<(PathBuf, String)> {
        let default = self.folder_at(DEFAULT_PATH).await.ok();
        let own = self.host.folder().to_string_lossy().into_owned();
        [self.host.previous_folder(), default, Some(own)]
            .into_iter()
            .flatten()
            .filter(|folder| !same(folder, current))
            .find_map(|folder| {
                let path = Path::new(&folder).join(name);
                let version = complete_replay_version(&path)?;
                Some((path, version))
            })
    }
}
