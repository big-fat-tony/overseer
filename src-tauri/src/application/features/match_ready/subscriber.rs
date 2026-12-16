use crate::domain::delay_state::DelayState;
use crate::domain::events::{EventType, LeagueEvent};
use crate::domain::ports::{LcuApiPort, LeagueEventSubscriber};
use log::info;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::time::{sleep, Duration};

const READY_CHECK: &str = "/lol-matchmaking/v1/ready-check";
const ACCEPT: &str = "/lol-matchmaking/v1/ready-check/accept";

/// Accepts the "match found" prompt, driven by the client's own ready-check resource
/// (the one its Accept button uses) rather than Riot's internal messaging events.
pub struct MatchReadySubscriber {
    api: Arc<dyn LcuApiPort>,
    delay: Arc<DelayState>,
    /// The ready-check resource updates every second while it is open; accept only once.
    pending: Arc<AtomicBool>,
}

impl MatchReadySubscriber {
    pub fn new(api: Arc<dyn LcuApiPort>, delay: Arc<DelayState>) -> Arc<Self> {
        Arc::new(Self {
            api,
            delay,
            pending: Arc::new(AtomicBool::new(false)),
        })
    }

    fn accept_with_delay(&self) {
        let delay = self.delay.get();
        let api = Arc::clone(&self.api);
        let pending = Arc::clone(&self.pending);

        info!("[MATCH READY] Accepting in {} ms", delay);

        tokio::spawn(async move {
            sleep(Duration::from_millis(delay)).await;

            // The player may have accepted or declined themselves during the delay.
            match api.get(READY_CHECK).await {
                Ok(state) if should_accept(&state) => match api.post(ACCEPT, None).await {
                    Ok(_) => info!("[MATCH READY] Accepted"),
                    Err(e) => info!("[MATCH READY] Accept failed: {:?}", e),
                },
                Ok(_) => info!("[MATCH READY] Ready check no longer open, not accepting"),
                Err(e) => info!("[MATCH READY] Could not read ready check: {:?}", e),
            }

            pending.store(false, Ordering::SeqCst);
        });
    }
}

/// True while a ready check is open and the player hasn't answered it.
pub fn should_accept(ready_check: &Value) -> bool {
    ready_check.get("state").and_then(Value::as_str) == Some("InProgress")
        && ready_check.get("playerResponse").and_then(Value::as_str) == Some("None")
}

impl LeagueEventSubscriber for MatchReadySubscriber {
    fn on_event(&self, event: &LeagueEvent) {
        if event.event_type != EventType::ReadyCheck || !should_accept(&event.data) {
            return;
        }

        if self.pending.swap(true, Ordering::SeqCst) {
            return;
        }

        self.accept_with_delay();
    }
}

#[cfg(test)]
mod tests {
    use super::should_accept;
    use serde_json::json;

    #[test]
    fn accepts_only_an_open_unanswered_ready_check() {
        assert!(should_accept(
            &json!({ "state": "InProgress", "playerResponse": "None" })
        ));
        assert!(!should_accept(
            &json!({ "state": "InProgress", "playerResponse": "Accepted" })
        ));
        assert!(!should_accept(
            &json!({ "state": "InProgress", "playerResponse": "Declined" })
        ));
        assert!(!should_accept(
            &json!({ "state": "Invalid", "playerResponse": "None" })
        ));
        assert!(!should_accept(&json!(null)));
    }
}
