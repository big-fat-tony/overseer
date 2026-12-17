use log::info;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::task;
use tokio::time::{sleep, Duration};

use crate::domain::events::{EventType, LeagueEvent};
use crate::domain::ports::{BannerPort, HovererPort, LeagueEventSubscriber, PickerPort};

use crate::domain::champ_select::models::{ChampSelectSessionPayload, CsAction};

/// How long to wait, once it is the player's turn, before locking in a pick or a ban.
#[derive(Default)]
pub struct PickBanDelays {
    pub hover_ms: AtomicU64,
    pub pick_ms: AtomicU64,
    pub ban_ms: AtomicU64,
}

/// The wait before hovering, once per planning phase.
#[derive(Clone, Copy, PartialEq, Debug)]
enum HoverGate {
    /// The planning phase hasn't been seen yet (or has ended).
    Closed,
    Waiting,
    /// The wait is over: hover on every update, as without a wait.
    Open,
}

/// Locking in this close to the end of the turn is cut short, so a long delay never runs the
/// timer out.
const SAFETY_MS: i64 = 3000;

/// How long to wait before acting: the delay, but never past the turn's end less a margin.
pub fn wait_ms(delay_ms: u64, time_left_ms: Option<i64>) -> u64 {
    match time_left_ms {
        Some(left) => delay_ms.min((left - SAFETY_MS).max(0) as u64),
        None => delay_ms,
    }
}

pub struct AutoPickBanSubscriber {
    hoverer: Arc<dyn HovererPort>,
    picker: Arc<dyn PickerPort>,
    banner: Arc<dyn BannerPort>,
    delays: Arc<PickBanDelays>,
    /// The newest session, for acting after a delay on what is true then.
    latest: Arc<Mutex<Option<Value>>>,
    /// Actions waiting out their delay.
    waiting: Arc<Mutex<HashSet<i64>>>,
    hover_gate: Arc<Mutex<HoverGate>>,
}

impl AutoPickBanSubscriber {
    pub fn new(
        hoverer: Arc<dyn HovererPort>,
        picker: Arc<dyn PickerPort>,
        banner: Arc<dyn BannerPort>,
        delays: Arc<PickBanDelays>,
    ) -> Arc<Self> {
        Arc::new(Self {
            hoverer,
            picker,
            banner,
            delays,
            latest: Arc::new(Mutex::new(None)),
            waiting: Arc::new(Mutex::new(HashSet::new())),
            hover_gate: Arc::new(Mutex::new(HoverGate::Closed)),
        })
    }
}

async fn act(
    picker: &Arc<dyn PickerPort>,
    banner: &Arc<dyn BannerPort>,
    session: &ChampSelectSessionPayload,
    action: &CsAction,
    role: &str,
) {
    match action.action_type.as_str() {
        "pick" => {
            info!("[APB] Calling picker.pick()");
            picker.pick(session, action, role).await;
        }
        "ban" => {
            info!("[APB] Calling banner.ban()");
            banner.ban(session, action, role).await;
        }
        other => info!("[APB] Unknown action type {}", other),
    }
}

impl LeagueEventSubscriber for AutoPickBanSubscriber {
    fn on_event(&self, event: &LeagueEvent) {
        if event.event_type != EventType::ChampSelectSession {
            return;
        }

        let source = event.data.get("payload").unwrap_or(&event.data);

        let Ok(session) = serde_json::from_value::<ChampSelectSessionPayload>(source.clone())
        else {
            info!("[APB] Failed to parse ChampSelectSession");
            return;
        };
        *self.latest.lock().unwrap() = Some(source.clone());
        let hoverer = Arc::clone(&self.hoverer);
        let picker = Arc::clone(&self.picker);
        let banner = Arc::clone(&self.banner);
        let delays = Arc::clone(&self.delays);
        let latest = Arc::clone(&self.latest);
        let waiting = Arc::clone(&self.waiting);
        let hover_gate = Arc::clone(&self.hover_gate);

        if session.timer.phase != "PLANNING" {
            *self.hover_gate.lock().unwrap() = HoverGate::Closed;
        }
        task::spawn(async move {
            let phase = session.timer.phase.as_str();
            info!("[APB] Phase = {}", phase);

            match phase {
                "PLANNING" => {
                    info!("[APB] In PLANNING phase");

                    let delay = delays.hover_ms.load(Ordering::SeqCst);
                    let gate = {
                        let mut g = hover_gate.lock().unwrap();
                        let was = *g;
                        if was == HoverGate::Closed {
                            *g = if delay == 0 {
                                HoverGate::Open
                            } else {
                                HoverGate::Waiting
                            };
                        }
                        was
                    };
                    match gate {
                        HoverGate::Waiting => return,
                        HoverGate::Closed if delay > 0 => {
                            let wait = wait_ms(delay, session.timer.adjustedTimeLeftInPhase);
                            info!("[APB] Waiting {} ms before hovering", wait);
                            sleep(Duration::from_millis(wait)).await;
                            {
                                let mut g = hover_gate.lock().unwrap();
                                if *g != HoverGate::Waiting {
                                    return; // the phase ended meanwhile
                                }
                                *g = HoverGate::Open;
                            }
                            let now = latest.lock().unwrap().clone().and_then(|v| {
                                serde_json::from_value::<ChampSelectSessionPayload>(v).ok()
                            });
                            let Some(now) = now.filter(|s| s.timer.phase == "PLANNING") else {
                                return;
                            };
                            if let Some(role) = resolve_role(&now) {
                                info!("[APB] Calling hoverer.hover() after the wait");
                                hoverer.hover(&now, &role).await;
                            }
                            return;
                        }
                        _ => {}
                    }

                    if let Some(role) = resolve_role(&session) {
                        info!("[APB] Role = {}", role);
                        info!("[APB] Calling hoverer.hover()");
                        let _ = hoverer.hover(&session, &role).await;
                    } else {
                        info!("[APB] No role resolved");
                    }
                }

                "BAN_PICK" => {
                    info!("[APB] In BAN_PICK phase");

                    if let Some(action) = find_active_action(&session) {
                        info!("[APB] Active action type = {}", action.action_type);

                        let delay = match action.action_type.as_str() {
                            "pick" => delays.pick_ms.load(Ordering::SeqCst),
                            "ban" => delays.ban_ms.load(Ordering::SeqCst),
                            _ => 0,
                        };
                        if delay == 0 {
                            match resolve_role(&session) {
                                Some(role) => act(&picker, &banner, &session, action, &role).await,
                                None => info!("[APB] No role resolved"),
                            }
                            return;
                        }

                        // once per turn: wait, then act on the session as it is by then
                        let id = action.id;
                        if !waiting.lock().unwrap().insert(id) {
                            return;
                        }
                        let wait = wait_ms(delay, session.timer.adjustedTimeLeftInPhase);
                        info!(
                            "[APB] Waiting {} ms before the {}",
                            wait, action.action_type
                        );
                        sleep(Duration::from_millis(wait)).await;
                        waiting.lock().unwrap().remove(&id);

                        let now = latest.lock().unwrap().clone();
                        let Some(now) = now.and_then(|v| {
                            serde_json::from_value::<ChampSelectSessionPayload>(v).ok()
                        }) else {
                            return;
                        };
                        let Some(action) = find_active_action(&now).filter(|a| a.id == id) else {
                            info!("[APB] Turn {} is over or already done", id);
                            return;
                        };
                        match resolve_role(&now) {
                            Some(role) => act(&picker, &banner, &now, action, &role).await,
                            None => info!("[APB] No role resolved"),
                        }
                    } else {
                        info!("[APB] No active action found");
                    }
                }

                other => {
                    info!("[APB] Ignoring phase {}", other);
                }
            }
        });
    }
}

fn find_active_action(s: &ChampSelectSessionPayload) -> Option<&CsAction> {
    for grp in &s.actions {
        if grp.iter().any(|a| a.isInProgress) {
            for a in grp {
                if a.actorCellId == s.localPlayerCellId && !a.completed {
                    return Some(a);
                }
            }
        }
    }
    None
}

fn resolve_role(s: &ChampSelectSessionPayload) -> Option<String> {
    s.myTeam
        .iter()
        .find(|p| p.cellId == s.localPlayerCellId)
        .and_then(|p| {
            let role = p.assignedPosition.clone()?.to_lowercase();
            match role.as_str() {
                "" => None,
                "utility" => Some("support".into()),
                "middle" => Some("mid".into()),
                _ => Some(role),
            }
        })
}

#[cfg(test)]
mod tests {
    use super::wait_ms;

    #[test]
    fn a_delay_never_runs_the_turn_out() {
        assert_eq!(wait_ms(5000, Some(30_000)), 5000);
        assert_eq!(wait_ms(30_000, Some(20_000)), 17_000);
        assert_eq!(wait_ms(5000, Some(2_000)), 0);
        assert_eq!(wait_ms(5000, None), 5000);
    }
}
