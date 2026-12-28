//! When champ select gives the player their second position, not their first: ask the
//! teammate who has the player's main role to swap, once, in the team chat, and hold the pick
//! back until the last moment so a swap can still happen.

use log::{info, warn};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use tokio::time::{sleep, Duration};

use crate::application::features::auto_pick_ban::draft_pick_strategy::PickConditions;
use crate::domain::ports::LcuApiPort;

const LOBBY: &str = "/lol-lobby/v2/lobby";
const CONVERSATIONS: &str = "/lol-chat/v1/conversations";

/// Asked of the support when we play bot and they haven't hovered: what they play decides
/// which of our marksmen fits (engage or enchanter), so their hover comes first. One line each,
/// as people type in chat.
pub const SUPPORT_ASK: [&str; 3] = [
    "yo support, can you hover your pick",
    "so I know if you play engage/enchanter",
    "and can pick accordingly",
];

/// The player's position preferences in the lobby, as the client names positions ("BOTTOM").
#[derive(Debug, Clone, PartialEq)]
pub struct Preferences {
    pub first: String,
    pub second: String,
}

pub fn preferences(lobby: &Value) -> Option<Preferences> {
    let me = lobby.get("localMember")?;
    let s = |k: &str| {
        me.get(k)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_uppercase()
    };
    let (first, second) = (s("firstPositionPreference"), s("secondPositionPreference"));
    (!first.is_empty()).then_some(Preferences { first, second })
}

/// Whether `assigned` (the champ select's position, "BOTTOM", "MIDDLE", …) is the player's
/// second position rather than their first. Fill and autofill aren't: there is no one to ask.
pub fn is_secondary(prefs: &Preferences, assigned: &str) -> bool {
    let assigned = assigned.to_ascii_uppercase();
    !assigned.is_empty()
        && assigned != prefs.first
        && assigned == prefs.second
        && prefs.first != "FILL"
}

fn position_name(position: &str) -> &str {
    match position {
        "TOP" => "top",
        "JUNGLE" => "jungle",
        "MIDDLE" => "mid",
        "BOTTOM" => "bot",
        "UTILITY" => "support",
        _ => "",
    }
}

/// The swap request, e.g. "bot main here, I got mid as my secondary. Bot, want to swap?"
pub fn swap_message(prefs: &Preferences) -> String {
    let main = position_name(&prefs.first);
    let got = position_name(&prefs.second);
    let mut ask = main.to_string();
    if let Some(first) = ask.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    format!("{main} main here, I got {got} as my secondary. {ask}, want to swap?")
}

/// What is known about the current champ select.
#[derive(Default)]
struct State {
    /// The champ select it is about (its chat room id), so a new one starts over.
    key: String,
    secondary: bool,
    /// The lobby's positions, once read.
    prefs: Option<Preferences>,
    /// Whether this champ select has been looked at (the lobby read, the ask sent).
    handled: bool,
}

pub struct SecondaryRole {
    api: Arc<dyn LcuApiPort>,
    /// Says when nothing may be written in chat (the pick list order is forced).
    conditions: Arc<PickConditions>,
    state: Mutex<State>,
    /// The champ select the support was last asked in: once per champ select.
    asked_support: Mutex<String>,
}

impl SecondaryRole {
    pub fn new(api: Arc<dyn LcuApiPort>, conditions: Arc<PickConditions>) -> Arc<Self> {
        Arc::new(Self {
            api,
            conditions,
            state: Mutex::new(State::default()),
            asked_support: Mutex::new(String::new()),
        })
    }

    /// Whether the player is on their second position in the champ select `key`.
    pub fn is_secondary_now(&self, key: &str) -> bool {
        let s = self.state.lock().unwrap();
        s.key == key && s.secondary
    }

    /// Called with every champ select session: the first time a champ select shows the
    /// player's position, reads the lobby's preferences and asks for a swap when it's the second.
    pub async fn on_session(&self, key: &str, assigned: &str) {
        if key.is_empty() || assigned.is_empty() {
            return;
        }
        {
            let mut s = self.state.lock().unwrap();
            if s.key == key && s.handled {
                // a swap moved us off the second position
                if let Some(p) = s.prefs.clone() {
                    if !is_secondary(&p, assigned) {
                        s.secondary = false;
                    }
                }
                return;
            }
            *s = State {
                key: key.to_string(),
                handled: true,
                ..State::default()
            };
        }
        let prefs = match self.api.get(LOBBY).await {
            Ok(lobby) => preferences(&lobby),
            Err(e) => {
                warn!("[APB] Couldn't read the lobby's positions: {e}");
                None
            }
        };
        let Some(prefs) = prefs else { return };
        if !is_secondary(&prefs, assigned) {
            return;
        }
        info!(
            "[APB] Got the secondary position {} (main {}): asking for a swap, locking in late",
            prefs.second, prefs.first
        );
        {
            let mut s = self.state.lock().unwrap();
            if s.key == key {
                s.secondary = true;
                s.prefs = Some(prefs.clone());
            }
        }
        self.ask_to_swap(&prefs).await;
    }

    /// Once per champ select, when we play bot and still need to know what our support plays,
    /// asks them in the team chat to hover, so the pick can fit their support. `support_hovered`
    /// is true when there's nothing to ask: they hovered, we know their pillar, or they pick
    /// before us (or a pick order swap is still open).
    pub async fn ask_support(&self, key: &str, assigned: &str, support_hovered: bool) {
        if key.is_empty() || !assigned.eq_ignore_ascii_case("bottom") || support_hovered {
            return;
        }
        if !self.conditions.chat_allowed() {
            return;
        }
        {
            let mut asked = self.asked_support.lock().unwrap();
            if *asked == key {
                return;
            }
            *asked = key.to_string();
        }
        if self.send(&SUPPORT_ASK).await {
            info!("[APB] Asked our support to hover their pick");
        }
    }

    async fn ask_to_swap(&self, prefs: &Preferences) {
        if self.send(&[swap_message(prefs).as_str()]).await {
            info!("[APB] Asked for a swap in the team chat");
        }
    }

    /// Sends `lines` to the champ select chat, one message each, in order. False when there
    /// was no chat to send to, a message failed, or the list order is forced (then nothing is
    /// written, also when that is switched on between two lines).
    async fn send(&self, lines: &[&str]) -> bool {
        // The champ select chat room joins a moment after champ select starts.
        for _ in 0..10 {
            if !self.conditions.chat_allowed() {
                return false;
            }
            if let Ok(conversations) = self.api.get(CONVERSATIONS).await {
                let id = conversations.as_array().and_then(|cs| {
                    cs.iter()
                        .find(|c| c.get("type").and_then(Value::as_str) == Some("championSelect"))
                        .and_then(|c| c.get("id").and_then(Value::as_str))
                        .map(str::to_string)
                });
                if let Some(id) = id {
                    for (i, line) in lines.iter().enumerate() {
                        if i > 0 {
                            // 1 to 2 seconds apart, at random, like someone typing
                            sleep(typing_pause()).await;
                        }
                        if !self.conditions.chat_allowed() {
                            return false;
                        }
                        let body = json!({ "body": line, "type": "chat" });
                        let path = format!("{CONVERSATIONS}/{id}/messages");
                        if let Err(e) = self.api.post(&path, Some(&body)).await {
                            warn!("[APB] Couldn't send to the champ select chat: {e}");
                            return false;
                        }
                    }
                    return true;
                }
            }
            sleep(Duration::from_secs(1)).await;
        }
        warn!("[APB] No champ select chat to send to");
        false
    }
}

/// A random pause of 1 to 2 seconds between chat lines.
fn typing_pause() -> Duration {
    use rand::Rng;
    Duration::from_millis(rand::thread_rng().gen_range(1000..=2000))
}

/// The champ select's identity: its chat room, which is new for every champ select.
pub fn session_key(session: &Value) -> String {
    session
        .pointer("/chatDetails/multiUserChatId")
        .or_else(|| session.pointer("/chatDetails/chatRoomName"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            session
                .get("gameId")
                .and_then(Value::as_i64)
                .filter(|id| *id != 0)
                .map(|id| id.to_string())
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prefs(first: &str, second: &str) -> Preferences {
        Preferences {
            first: first.into(),
            second: second.into(),
        }
    }

    /// A client with one champ select chat that records what is posted to it.
    #[derive(Default)]
    struct Chat(Mutex<Vec<String>>);

    #[async_trait::async_trait]
    impl LcuApiPort for Chat {
        async fn get(&self, path: &str) -> anyhow::Result<Value> {
            if path == LOBBY {
                return Ok(json!({ "localMember": {
                    "firstPositionPreference": "BOTTOM", "secondPositionPreference": "MIDDLE"
                }}));
            }
            assert_eq!(path, CONVERSATIONS);
            Ok(json!([{ "id": "cs1", "type": "championSelect" }]))
        }
        async fn post(&self, path: &str, body: Option<&Value>) -> anyhow::Result<Option<Value>> {
            assert_eq!(path, format!("{CONVERSATIONS}/cs1/messages"));
            let body = body.unwrap();
            assert_eq!(body["type"], "chat");
            self.0
                .lock()
                .unwrap()
                .push(body["body"].as_str().unwrap().into());
            Ok(None)
        }
        async fn put(&self, _: &str, _: Option<&Value>) -> anyhow::Result<Option<Value>> {
            unreachable!()
        }
        async fn patch(&self, _: &str, _: Option<&Value>) -> anyhow::Result<Option<Value>> {
            unreachable!()
        }
        async fn delete(&self, _: &str) -> anyhow::Result<Option<Value>> {
            unreachable!()
        }
    }

    #[test]
    fn typing_pauses_are_one_to_two_seconds() {
        for _ in 0..50 {
            let p = typing_pause();
            assert!(p >= Duration::from_secs(1) && p <= Duration::from_secs(2));
        }
    }

    // (paused: tokio's clock jumps over the pauses between two lines)
    #[tokio::test(start_paused = true)]
    async fn asks_the_support_once_per_champ_select_when_we_play_bot() {
        let chat = Arc::new(Chat::default());
        let r = SecondaryRole::new(chat.clone(), Arc::new(PickConditions::new()));
        let sent = || chat.0.lock().unwrap().clone();

        r.ask_support("cs1", "MIDDLE", false).await;
        r.ask_support("cs1", "BOTTOM", true).await;
        assert!(
            sent().is_empty(),
            "not on bot, or the support already hovered"
        );

        r.ask_support("cs1", "BOTTOM", false).await;
        r.ask_support("cs1", "BOTTOM", false).await;
        assert_eq!(sent(), SUPPORT_ASK.map(String::from).to_vec());

        r.ask_support("cs2", "BOTTOM", false).await;
        assert_eq!(sent().len(), 6, "a new champ select asks again");
    }

    // (paused: tokio's clock jumps over the pauses between two lines)
    #[tokio::test(start_paused = true)]
    async fn writes_nothing_while_the_list_order_is_forced() {
        let chat = Arc::new(Chat::default());
        let conditions = Arc::new(PickConditions::new());
        let r = SecondaryRole::new(chat.clone(), conditions.clone());
        let sent = || chat.0.lock().unwrap().clone();

        conditions.set_ignored(true);
        r.ask_support("cs1", "BOTTOM", false).await;
        r.on_session("cs1", "MIDDLE").await;
        assert!(sent().is_empty());
        assert!(r.is_secondary_now("cs1"), "the pick still waits for a swap");

        // the other modes write as before
        conditions.set_ignored(false);
        r.on_session("cs2", "MIDDLE").await;
        assert_eq!(sent().len(), 1);
        r.ask_support("cs2", "BOTTOM", false).await;
        assert_eq!(sent().len(), 1 + SUPPORT_ASK.len());
    }

    #[test]
    fn reads_the_lobby_positions() {
        let lobby = json!({ "localMember": {
            "firstPositionPreference": "BOTTOM", "secondPositionPreference": "MIDDLE"
        }});
        assert_eq!(preferences(&lobby), Some(prefs("BOTTOM", "MIDDLE")));
        assert_eq!(preferences(&json!({ "localMember": {} })), None);
        assert_eq!(preferences(&json!({})), None);
    }

    #[test]
    fn only_the_second_position_is_secondary() {
        let p = prefs("BOTTOM", "MIDDLE");
        assert!(is_secondary(&p, "middle"));
        assert!(!is_secondary(&p, "BOTTOM"));
        assert!(!is_secondary(&p, "TOP")); // autofilled
        assert!(!is_secondary(&p, ""));
        assert!(!is_secondary(&prefs("FILL", "MIDDLE"), "MIDDLE"));
    }

    #[test]
    fn writes_the_swap_request() {
        assert_eq!(
            swap_message(&prefs("BOTTOM", "MIDDLE")),
            "bot main here, I got mid as my secondary. Bot, want to swap?"
        );
    }

    #[test]
    fn tells_champ_selects_apart_by_their_chat() {
        let s = json!({ "chatDetails": { "multiUserChatId": "abc" }, "gameId": 5 });
        assert_eq!(session_key(&s), "abc");
        assert_eq!(session_key(&json!({ "gameId": 7 })), "7");
        assert_eq!(session_key(&json!({ "gameId": 0 })), "");
    }
}
