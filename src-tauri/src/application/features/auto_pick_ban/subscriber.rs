use log::info;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::task;
use tokio::time::{sleep, Duration};

use crate::application::features::auto_pick_ban::pick_order_swap::{
    request, support_chat_needed, swap_to_request, Asked,
};
use crate::application::features::auto_pick_ban::secondary_role::{session_key, SecondaryRole};
use crate::application::features::auto_pick_ban::support_intel;
use crate::domain::events::{EventType, LeagueEvent};
use crate::domain::ports::{
    BannerPort, HovererPort, LcuApiPort, LeagueEventSubscriber, PickerPort,
};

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

/// On the player's second position, the pick waits until this close to the end of the turn,
/// so a swap can still happen.
const LATE_LOCK_MS: i64 = 2000;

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
    secondary: Arc<SecondaryRole>,
    lcu: Arc<dyn LcuApiPort>,
    /// The champ select whose chat is being read.
    chat_key: Arc<Mutex<String>>,
    swaps: Arc<Asked>,
}

impl AutoPickBanSubscriber {
    pub fn new(
        hoverer: Arc<dyn HovererPort>,
        picker: Arc<dyn PickerPort>,
        banner: Arc<dyn BannerPort>,
        delays: Arc<PickBanDelays>,
        secondary: Arc<SecondaryRole>,
        lcu: Arc<dyn LcuApiPort>,
    ) -> Arc<Self> {
        Arc::new(Self {
            hoverer,
            picker,
            banner,
            delays,
            latest: Arc::new(Mutex::new(None)),
            waiting: Arc::new(Mutex::new(HashSet::new())),
            hover_gate: Arc::new(Mutex::new(HoverGate::Closed)),
            secondary,
            lcu,
            chat_key: Arc::new(Mutex::new(String::new())),
            swaps: Arc::new(Asked::default()),
        })
    }

    /// Once per champ select: reads its chat every second for what our support says they play,
    /// until the champ select ends.
    fn watch_chat(&self, key: &str) {
        {
            let mut k = self.chat_key.lock().unwrap();
            if key.is_empty() || *k == key {
                return;
            }
            *k = key.to_string();
        }
        let (lcu, latest, key) = (self.lcu.clone(), self.latest.clone(), key.to_string());
        task::spawn(async move {
            let mut seen = HashSet::new();
            // a champ select lasts a few minutes at most
            for _ in 0..600 {
                let now = latest.lock().unwrap().clone();
                let Some(now) = now.filter(|v| session_key(v) == key) else {
                    break;
                };
                let Ok(s) = serde_json::from_value::<ChampSelectSessionPayload>(now) else {
                    break;
                };
                if !matches!(s.timer.phase.as_str(), "PLANNING" | "BAN_PICK") {
                    break;
                }
                support_intel::read_chat(lcu.as_ref(), &s, &mut seen).await;
                sleep(Duration::from_secs(1)).await;
            }
        });
    }

    /// Once per champ select: asks our support to swap pick order when they pick after us and
    /// we don't know yet what they play.
    fn ask_pick_order_swap(&self, key: &str, session: &Value, parsed: &ChampSelectSessionPayload) {
        if support_intel::support_known(parsed) {
            return;
        }
        let Some(id) = swap_to_request(session) else {
            return;
        };
        if key.is_empty() || !self.swaps.first_time(key) {
            return;
        }
        let lcu = self.lcu.clone();
        task::spawn(async move {
            info!("[APB] Asking our support to swap pick order (swap {id})");
            if let Err(e) = request(lcu.as_ref(), id).await {
                log::warn!("[APB] Couldn't ask for a pick order swap: {e}");
            }
        });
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
        let secondary = Arc::clone(&self.secondary);
        let key = session_key(source);
        support_intel::on_session(&key);
        self.watch_chat(&key);
        self.ask_pick_order_swap(&key, source, &session);
        let assigned = assigned_position(&session);
        // only ask in chat when they pick after us and the pick order swap didn't happen
        let support_hovered = support_hovered(&session)
            || support_intel::support_known(&session)
            || !support_chat_needed(source);

        if session.timer.phase != "PLANNING" {
            *self.hover_gate.lock().unwrap() = HoverGate::Closed;
        }
        task::spawn(async move {
            secondary.on_session(&key, &assigned).await;
            {
                // in its own task: the three lines take a couple of seconds to send
                let secondary = Arc::clone(&secondary);
                let (key, assigned) = (key.clone(), assigned.clone());
                task::spawn(async move {
                    secondary
                        .ask_support(&key, &assigned, support_hovered)
                        .await
                });
            }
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
                        // On bot, the pick waits for our support's pillar: their hover, their
                        // chat, or the player's override in Overseer.
                        let for_support = |s: &ChampSelectSessionPayload| {
                            resolve_role(s).as_deref() == Some("bottom")
                                && !support_intel::support_known(s)
                        };
                        let late = action.action_type == "pick"
                            && (secondary.is_secondary_now(&key) || for_support(&session))
                            && session.timer.adjustedTimeLeftInPhase.is_some();
                        if late {
                            let id = action.id;
                            if !waiting.lock().unwrap().insert(id) {
                                return;
                            }
                            let left = session.timer.adjustedTimeLeftInPhase.unwrap_or(0);
                            let deadline = tokio::time::Instant::now()
                                + Duration::from_millis((left - LATE_LOCK_MS).max(0) as u64);
                            info!(
                                "[APB] Waiting for a swap or our support's pick, locking in with {} ms left at the latest",
                                LATE_LOCK_MS
                            );
                            // until the last moment, until a swap puts us on our main role, and
                            // until we know what our support plays
                            let mut now_session = None;
                            loop {
                                let waiting_for_support = now_session
                                    .as_ref()
                                    .map_or(for_support(&session), for_support);
                                if tokio::time::Instant::now() >= deadline
                                    || !(secondary.is_secondary_now(&key) || waiting_for_support)
                                {
                                    break;
                                }
                                sleep(Duration::from_millis(500)).await;
                                now_session = latest.lock().unwrap().clone().and_then(|v| {
                                    serde_json::from_value::<ChampSelectSessionPayload>(v).ok()
                                });
                                if let Some(now) = &now_session {
                                    secondary.on_session(&key, &assigned_position(now)).await;
                                }
                            }
                            waiting.lock().unwrap().remove(&id);
                            let now = latest.lock().unwrap().clone().and_then(|v| {
                                serde_json::from_value::<ChampSelectSessionPayload>(v).ok()
                            });
                            let Some(now) = now else { return };
                            let Some(action) = find_active_action(&now).filter(|a| a.id == id)
                            else {
                                info!("[APB] Turn {} is over or already done", id);
                                return;
                            };
                            match resolve_role(&now) {
                                Some(role) => act(&picker, &banner, &now, action, &role).await,
                                None => info!("[APB] No role resolved"),
                            }
                            return;
                        }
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

/// The player's position as champ select gives it ("BOTTOM"), or "".
fn assigned_position(s: &ChampSelectSessionPayload) -> String {
    s.myTeam
        .iter()
        .find(|p| p.cellId == s.localPlayerCellId)
        .and_then(|p| p.assignedPosition.clone())
        .unwrap_or_default()
}

/// Whether a teammate on support has a champion hovered or locked. Also true when no
/// teammate is on support (a mode without positions): nobody to ask.
fn support_hovered(s: &ChampSelectSessionPayload) -> bool {
    let mut supports = s.myTeam.iter().filter(|p| {
        p.cellId != s.localPlayerCellId
            && p.assignedPosition
                .as_deref()
                .is_some_and(|a| a.eq_ignore_ascii_case("utility"))
    });
    match supports.next() {
        None => true,
        Some(p) => p.championId != 0 || p.championPickIntent != 0,
    }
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
