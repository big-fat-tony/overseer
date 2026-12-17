use serde_json::{json, Value};
use std::sync::Arc;
use tauri::State;

use crate::application::features::dodge_timer::service::{Account, DodgeTimerService};

/// Every account's dodges, and the account signed in to the client (null when it is closed).
#[tauri::command]
pub async fn dodge_timer_status(
    dodges: State<'_, Arc<DodgeTimerService>>,
) -> Result<Value, String> {
    let current = dodges.current().await.map(|(a, _)| a);
    Ok(json!({ "accounts": dodges.accounts(), "current": current }))
}

/// Marks a dodge by hand for the account signed in now, or for `puuid` when given.
#[tauri::command]
pub async fn dodge_timer_add(
    puuid: Option<String>,
    name: Option<String>,
    queue_id: Option<i64>,
    dodges: State<'_, Arc<DodgeTimerService>>,
) -> Result<(), String> {
    let account = match puuid {
        Some(puuid) => Account {
            puuid,
            name: name.unwrap_or_default(),
        },
        None => {
            dodges
                .current()
                .await
                .ok_or("The League client isn't open, so the account isn't known.")?
                .0
        }
    };
    dodges.add(&account, queue_id.unwrap_or(420));
    Ok(())
}

#[tauri::command]
pub fn dodge_timer_remove(
    puuid: String,
    at: i64,
    dodges: State<'_, Arc<DodgeTimerService>>,
) -> bool {
    dodges.remove(&puuid, at)
}
