//! What is known about our support's pillar in the current champ select from sources other
//! than their hover: the player saying so in Overseer (a manual override), or the support
//! saying so in chat. Kept in one place so the pick, the hover and the page agree.

use crate::application::features::auto_pick_ban::support_chat::classify;
use crate::domain::champ_select::models::{ChampSelectSessionPayload, CsPlayer};
use crate::domain::champ_select::pillar::Pillar;
use crate::domain::ports::LcuApiPort;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// The player chose it in Overseer: beats everything.
    Manual,
    /// The support's hover or lock.
    Hover,
    /// The support's own chat message.
    Chat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Known {
    pub pillar: Pillar,
    pub source: Source,
}

#[derive(Default)]
struct State {
    /// The champ select this is about (see `secondary_role::session_key`); a new one clears it.
    key: String,
    manual: Option<Pillar>,
    chat: Option<Pillar>,
}

static STATE: Mutex<State> = Mutex::new(State {
    key: String::new(),
    manual: None,
    chat: None,
});

/// Called with every champ select session: a new champ select forgets the last one's.
pub fn on_session(key: &str) {
    let mut s = STATE.lock().unwrap();
    if !key.is_empty() && s.key != key {
        *s = State {
            key: key.to_string(),
            ..State::default()
        };
    }
}

/// The player's choice in Overseer; None clears it.
pub fn set_manual(pillar: Option<Pillar>) {
    STATE.lock().unwrap().manual = pillar;
}

/// What the support's chat said, newest wins.
pub fn set_from_chat(pillar: Pillar) {
    STATE.lock().unwrap().chat = Some(pillar);
}

/// The manual override, else what chat said. The hover is read from the session itself.
pub fn known() -> Option<Known> {
    let s = STATE.lock().unwrap();
    s.manual
        .map(|pillar| Known {
            pillar,
            source: Source::Manual,
        })
        .or(s.chat.map(|pillar| Known {
            pillar,
            source: Source::Chat,
        }))
}

const CONVERSATIONS: &str = "/lol-chat/v1/conversations";

/// Our support's cell in champ select: the teammate on "utility", not us.
pub fn support_cell(s: &ChampSelectSessionPayload) -> Option<&CsPlayer> {
    s.myTeam.iter().find(|p| {
        p.cellId != s.localPlayerCellId
            && p.assignedPosition
                .as_deref()
                .is_some_and(|a| a.eq_ignore_ascii_case("utility"))
    })
}

/// Whether our support's pillar is known: they have hovered or locked a champion, or the
/// player or the support said it. True when there's no support to wait for.
pub fn support_known(s: &ChampSelectSessionPayload) -> bool {
    match support_cell(s) {
        None => true,
        Some(p) => p.championId != 0 || p.championPickIntent != 0 || known().is_some(),
    }
}

/// Reads the champ select chat for messages from our support that say their pillar; the
/// newest one that does is kept. `seen` holds the message ids already read.
pub async fn read_chat(
    api: &dyn LcuApiPort,
    session: &ChampSelectSessionPayload,
    seen: &mut HashSet<String>,
) {
    let Some(support) = support_cell(session) else {
        return;
    };
    let Ok(conversations) = api.get(CONVERSATIONS).await else {
        return;
    };
    let Some(room) = conversations.as_array().and_then(|cs| {
        cs.iter()
            .find(|c| c.get("type").and_then(Value::as_str) == Some("championSelect"))
            .and_then(|c| c.get("id").and_then(Value::as_str))
            .map(str::to_string)
    }) else {
        return;
    };
    let Ok(Value::Array(messages)) = api.get(&format!("{CONVERSATIONS}/{room}/messages")).await
    else {
        return;
    };
    for m in &messages {
        let s = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or("");
        let id = s("id").to_string();
        if id.is_empty() || !seen.insert(id) {
            continue;
        }
        let from_support = (!support.obfuscatedPuuid.is_empty()
            && s("fromObfuscatedPuuid") == support.obfuscatedPuuid)
            || (!support.puuid.is_empty() && s("fromPuuid") == support.puuid);
        if !from_support || s("type") != "groupchat" {
            continue;
        }
        if let Some(pillar) = classify(s("body")) {
            log::info!("[APB] Our support said {:?} in chat: {}", pillar, s("body"));
            set_from_chat(pillar);
        }
    }
}
