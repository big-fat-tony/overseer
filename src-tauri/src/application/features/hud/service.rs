//! Shows the HUD while a game runs: notes for your champion, your support and the enemy bot
//! lane. During the loading screen they are separate boxes across the middle of the screen,
//! from what champ select showed; once the game runs, one panel on the left edge, from the
//! game's own player list.

use super::notes::{ChampRange, HudCards, HudNotes, RangeDuel};
use crate::adapters::outbound::live_client_api::LiveClientApi;
use crate::domain::ports::{ChampionResolverPort, ChampionTraitsPort};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{
    AppHandle, Emitter, LogicalPosition, Manager, PhysicalPosition, PhysicalSize, WebviewUrl,
    WebviewWindowBuilder,
};

const LABEL: &str = "hud";
const WIDTH: f64 = 330.0;
const HEIGHT: f64 = 720.0;

/// The loading screen's boxes: window label suffix and the card each shows, left to right.
const BOXES: [&str; 4] = ["own", "allySupport", "enemyAdc", "enemySupport"];
const BOX_WIDTH: f64 = 330.0;
const BOX_HEIGHT: f64 = 250.0;
const BOX_GAP: f64 = 16.0;
/// The game plan sits above the row, as wide as it.
const PLAN: &str = "plan";
const PLAN_HEIGHT: f64 = 256.0;
/// When the lane notes give way to the mid game ones.
/// How long a dry run's loading screen lasts before the boxes move into the panel.
const DRY_RUN_LOADING: Duration = Duration::from_secs(8);
const MID_GAME_SECS: f64 = 14.0 * 60.0;

/// Our champion and the enemy ADC and support, as the in-game player list names them.
#[derive(Debug, Default, PartialEq)]
pub struct BotLane {
    pub own: String,
    pub ally_support: String,
    pub enemy_adc: String,
    pub enemy_support: String,
}

/// Champion ids from champ select: ours, our support's, and the enemy team's.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct DraftLane {
    pub own: i32,
    pub ally_support: i32,
    pub enemies: Vec<i32>,
}

/// Reads our champion, our support and the enemy picks from a champ select session.
pub fn draft_lane(session: &Value) -> Option<DraftLane> {
    let me = session.get("localPlayerCellId").and_then(Value::as_i64)?;
    let id = |p: &Value| {
        let get = |k: &str| p.get(k).and_then(Value::as_i64).filter(|&v| v > 0);
        get("championId")
            .or_else(|| get("championPickIntent"))
            .unwrap_or(0) as i32
    };
    let team = |k: &str| {
        session
            .get(k)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let mine = team("myTeam");
    let own = mine
        .iter()
        .find(|p| p.get("cellId").and_then(Value::as_i64) == Some(me))
        .map(id)
        .unwrap_or(0);
    let ally_support = mine
        .iter()
        .filter(|p| p.get("cellId").and_then(Value::as_i64) != Some(me))
        .find(|p| p.get("assignedPosition").and_then(Value::as_str) == Some("utility"))
        .map(id)
        .unwrap_or(0);
    let enemies = team("theirTeam")
        .iter()
        .map(|p| p.get("championId").and_then(Value::as_i64).unwrap_or(0) as i32)
        .filter(|&c| c > 0)
        .collect();
    Some(DraftLane {
        own,
        ally_support,
        enemies,
    })
}

/// Reads the bot lane from `/liveclientdata/playerlist`. `me` is the active player's `Name#TAG`.
pub fn bot_lane(players: &[Value], me: &str) -> Option<BotLane> {
    let s = |p: &Value, k: &str| p.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let is_me = |p: &&Value| {
        let riot_id = s(p, "riotId");
        let name = s(p, "summonerName");
        (!riot_id.is_empty() && riot_id.eq_ignore_ascii_case(me))
            || (!name.is_empty()
                && (name.eq_ignore_ascii_case(me) || me.starts_with(&format!("{name}#"))))
    };
    let mine = players.iter().find(is_me)?;
    let team = s(mine, "team");
    let at = |ours: bool, position: &str| {
        players
            .iter()
            .filter(|p| !std::ptr::eq(*p, mine))
            .find(|p| {
                (s(p, "team") == team) == ours && s(p, "position").eq_ignore_ascii_case(position)
            })
            .map(|p| s(p, "championName"))
            .unwrap_or_default()
    };
    Some(BotLane {
        own: s(mine, "championName"),
        ally_support: at(true, "UTILITY"),
        enemy_adc: at(false, "BOTTOM"),
        enemy_support: at(false, "UTILITY"),
    })
}

/// Where the in-game panel goes, in screen pixels (as Windows' display settings count them).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct PanelPlace {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct HudLayout {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    panel: Option<PanelPlace>,
}

pub struct HudService {
    app: AppHandle,
    notes_path: PathBuf,
    live: LiveClientApi,
    resolver: Arc<dyn ChampionResolverPort>,
    traits: Arc<dyn ChampionTraitsPort>,
    current: Mutex<Option<HudCards>>,
    /// The last champ select, for the loading screen.
    draft: Mutex<Option<DraftLane>>,
    /// The game the HUD is showing; 0 for none. A new game or the end of one stops its task.
    game: AtomicI64,
    /// Champ select's matchup cards are up (no game yet).
    in_draft: AtomicBool,
    /// Bumped on each draft change, so an older lookup doesn't show over a newer one.
    draft_generation: AtomicU64,
}

impl HudService {
    pub fn new(
        app: AppHandle,
        notes_path: PathBuf,
        resolver: Arc<dyn ChampionResolverPort>,
        traits: Arc<dyn ChampionTraitsPort>,
    ) -> Arc<Self> {
        Arc::new(Self {
            app,
            notes_path,
            live: LiveClientApi::new(),
            resolver,
            traits,
            current: Mutex::new(None),
            draft: Mutex::new(None),
            game: AtomicI64::new(0),
            in_draft: AtomicBool::new(false),
            draft_generation: AtomicU64::new(0),
        })
    }

    pub fn notes(&self) -> HudNotes {
        HudNotes::load(&self.notes_path)
    }

    fn layout_path(&self) -> PathBuf {
        self.notes_path.with_file_name("hud-layout.json")
    }

    /// The panel's place, if the player chose one; else it goes on the left edge.
    pub fn panel_place(&self) -> Option<PanelPlace> {
        let text = std::fs::read_to_string(self.layout_path()).ok()?;
        serde_json::from_str::<HudLayout>(&text).ok()?.panel
    }

    pub fn set_panel_place(&self, place: Option<PanelPlace>) -> anyhow::Result<()> {
        let place = place.filter(|p| p.width >= 200 && p.height >= 200);
        let text = serde_json::to_string_pretty(&HudLayout { panel: place })?;
        std::fs::write(self.layout_path(), text)?;
        // An open panel moves at once.
        if let Some(w) = self.app.get_webview_window(LABEL) {
            match place {
                Some(p) => {
                    let _ = w.set_size(PhysicalSize::new(p.width, p.height));
                    let _ = w.set_position(PhysicalPosition::new(p.x, p.y));
                }
                None => {
                    let _ = w.close();
                    if let Some(cards) = self.current() {
                        self.show(cards);
                    }
                }
            }
        }
        Ok(())
    }

    pub fn current(&self) -> Option<HudCards> {
        self.current.lock().unwrap().clone()
    }

    /// Keeps the draft for the loading screen, and shows its matchup cards in the panel already
    /// during champ select, updated as picks come in.
    pub fn on_champ_select(self: &Arc<Self>, session: &Value) {
        let Some(d) = draft_lane(session) else {
            return;
        };
        {
            let mut draft = self.draft.lock().unwrap();
            if draft.as_ref() == Some(&d) {
                return;
            }
            *draft = Some(d);
        }
        if self.game.load(Ordering::SeqCst) != 0 {
            return;
        }
        let generation = self.draft_generation.fetch_add(1, Ordering::SeqCst) + 1;
        let me = self.clone();
        tauri::async_runtime::spawn(async move {
            let cards = me.draft_cards(&me.notes()).await;
            // a newer pick, or the game, took over meanwhile
            if me.draft_generation.load(Ordering::SeqCst) != generation
                || me.game.load(Ordering::SeqCst) != 0
            {
                return;
            }
            match cards {
                // the loading screen's view: the matchup and the game plan
                Some(cards) if cards.has_any() => {
                    me.in_draft.store(true, Ordering::SeqCst);
                    me.show(cards);
                }
                _ => {
                    if me.in_draft.swap(false, Ordering::SeqCst) {
                        me.hide();
                    }
                }
            }
        });
    }

    pub fn on_gameflow_session(self: &Arc<Self>, session: &Value) {
        let phase = session.get("phase").and_then(Value::as_str).unwrap_or("");
        let game_id = session
            .get("gameData")
            .and_then(|d| d.get("gameId"))
            .and_then(Value::as_i64)
            .unwrap_or(0);

        match phase {
            "GameStart" | "InProgress" if game_id != 0 => {
                self.in_draft.store(false, Ordering::SeqCst);
                if self.game.swap(game_id, Ordering::SeqCst) == game_id {
                    return;
                }
                let me = self.clone();
                tauri::async_runtime::spawn(async move { me.follow_game(game_id).await });
            }
            "GameStart" | "InProgress" => {}
            "ChampSelect" => {}
            _ => {
                // the game ended, or champ select did without a game (a dodge)
                let drafting = self.in_draft.swap(false, Ordering::SeqCst);
                if self.game.swap(0, Ordering::SeqCst) != 0 || drafting {
                    *self.draft.lock().unwrap() = None;
                    self.hide();
                }
            }
        }
    }

    /// The loading screen's cards, from champ select. Enemy positions aren't shown there, so
    /// the ADC is the enemy marksman with notes, and the support an enemy with support notes.
    async fn draft_cards(&self, notes: &HudNotes) -> Option<HudCards> {
        let draft = self.draft.lock().unwrap().clone()?;
        let name = |id: i32| {
            let r = self.resolver.clone();
            async move {
                if id > 0 {
                    r.resolve_name(id).await.unwrap_or_default()
                } else {
                    String::new()
                }
            }
        };
        let own = name(draft.own).await;
        let ally = name(draft.ally_support).await;

        let mut adc = String::new();
        let mut support = String::new();
        let mut enemy_marksman = String::new();
        for &id in &draft.enemies {
            let n = name(id).await;
            let marksman = self.traits.traits(id).await.marksman;
            if enemy_marksman.is_empty() && marksman {
                enemy_marksman = n.clone();
            }
            if adc.is_empty() && marksman && notes.has_enemy_adc(&n) {
                adc = n;
            } else if support.is_empty() && !marksman && notes.has_enemy_support(&n) {
                support = n;
            }
        }
        let mut cards = notes.cards(&own, &ally, &adc, &support);
        cards.phase = "loading".into();
        cards.range = self.range_duel(&own, &enemy_marksman).await;
        Some(cards)
    }

    /// Our attack range and the enemy marksman's, when we play a marksman.
    async fn range_duel(&self, own: &str, enemy: &str) -> Option<RangeDuel> {
        let range_of = |name: &str| {
            let name = name.to_string();
            async move {
                if name.is_empty() {
                    return None;
                }
                let id = self.resolver.resolve_id(&name).await?;
                let t = self.traits.traits(id).await;
                (t.attack_range > 0).then_some((t, name))
            }
        };
        let (own_traits, own) = range_of(own).await?;
        if !own_traits.marksman {
            return None;
        }
        let enemy = range_of(enemy).await.map(|(t, champion)| ChampRange {
            champion,
            range: t.attack_range,
        });
        Some(RangeDuel {
            own: ChampRange {
                champion: own,
                range: own_traits.attack_range,
            },
            enemy,
        })
    }

    async fn follow_game(self: Arc<Self>, game_id: i64) {
        let still_on = || self.game.load(Ordering::SeqCst) == game_id;
        let notes = self.notes();

        if let Some(cards) = self.draft_cards(&notes).await {
            if cards.has_any() && still_on() {
                self.show(cards);
            }
        }

        // The player list is up during the loading screen already: it names the lane exactly.
        let mut lane = None;
        while still_on() && lane.is_none() {
            if let (Ok(me), Ok(players)) = (
                self.live.active_player_name().await,
                self.live.player_list().await,
            ) {
                lane = bot_lane(&players, &me);
            }
            if lane.is_none() {
                tokio::time::sleep(Duration::from_secs(3)).await;
            }
        }
        let Some(lane) = lane else { return };
        log::info!("HUD: game {game_id}: {lane:?}");

        let mut cards = notes.cards(
            &lane.own,
            &lane.ally_support,
            &lane.enemy_adc,
            &lane.enemy_support,
        );
        cards.range = self.range_duel(&lane.own, &lane.enemy_adc).await;
        if !cards.has_any() {
            log::info!("HUD: no notes for this game");
            self.hide();
            return;
        }
        // Still on the loading screen until the game clock runs: show the loading cards in the
        // side panel (with the lane as the game names it), then the lane ones.
        // During loading the Live Client's clock stands still (often well above 0); it runs
        // once the game does.
        let mut boxes_fixed = false;
        let mut last: Option<f64> = None;
        while still_on() {
            if let Ok(t) = self.live.game_time().await {
                if last.is_some_and(|l| t - l > 1.0) {
                    break;
                }
                last = Some(t);
            }
            if !boxes_fixed {
                let mut loading = cards.clone();
                loading.phase = "loading".into();
                self.show(loading);
                boxes_fixed = true;
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        if !still_on() {
            return;
        }
        log::info!("HUD: game {game_id}: the game clock runs, side panel");
        self.show(cards.clone());

        while still_on() {
            tokio::time::sleep(Duration::from_secs(20)).await;
            let Ok(t) = self.live.game_time().await else {
                continue;
            };
            let phase = if t >= MID_GAME_SECS { "mid" } else { "lane" };
            if cards.phase != phase && still_on() {
                cards.phase = phase.into();
                self.show(cards.clone());
            }
        }
    }

    /// Shows a made-up game from the settings page, in the side panel.
    pub fn dry_run(
        self: &Arc<Self>,
        own: &str,
        ally_support: &str,
        enemy_adc: &str,
        enemy_support: &str,
        phase: &str,
    ) {
        let mut cards = self
            .notes()
            .cards(own, ally_support, enemy_adc, enemy_support);
        cards.dry_run = true;
        let (me, own, enemy_adc, phase) = (
            self.clone(),
            own.to_string(),
            enemy_adc.to_string(),
            phase.to_string(),
        );
        // the ranges come from Data Dragon, so after a lookup
        tauri::async_runtime::spawn(async move {
            cards.range = me.range_duel(&own, &enemy_adc).await;
            if phase == "loading" {
                cards.phase = "loading".into();
                me.show(cards);
            } else if phase == "game" {
                // The loading screen, then the game, as in a game.
                cards.phase = "loading".into();
                me.show(cards.clone());
                tokio::time::sleep(DRY_RUN_LOADING).await;
                // unless hidden or replaced by another dry run meanwhile
                if me.current().as_ref() == Some(&cards) {
                    cards.phase = "lane".into();
                    me.show(cards);
                }
            } else {
                cards.phase = if phase == "mid" { "mid" } else { "lane" }.into();
                me.show(cards);
            }
        });
    }

    fn box_label(card: &str) -> String {
        format!("{LABEL}-{card}")
    }

    fn set_current(&self, cards: &HudCards) {
        *self.current.lock().unwrap() = Some(cards.clone());
        for (_, w) in self.app.webview_windows() {
            if w.label() == LABEL || w.label().starts_with(&format!("{LABEL}-")) {
                let _ = w.emit("hud-cards", cards);
            }
        }
    }

    fn close_boxes(&self) {
        for card in BOXES.into_iter().chain([PLAN]) {
            if let Some(w) = self.app.get_webview_window(&Self::box_label(card)) {
                let _ = w.close();
            }
        }
    }

    /// The side panel, for the game itself.
    pub fn show(&self, cards: HudCards) {
        self.close_boxes();
        self.set_current(&cards);
        if self.app.get_webview_window(LABEL).is_some() {
            return;
        }
        let opened = match self.panel_place() {
            Some(p) => self
                .open(LABEL, "hud", (0.0, 0.0), (WIDTH, HEIGHT))
                .map(|w| {
                    let _ = w.set_size(PhysicalSize::new(p.width, p.height));
                    let _ = w.set_position(PhysicalPosition::new(p.x, p.y));
                }),
            None => {
                let y = self
                    .screen()
                    .map(|(_, h)| ((h - HEIGHT) * 0.3).max(0.0))
                    .unwrap_or(120.0);
                // Left edge, below the top bar: out of the way of the minimap, scoreboard and chat.
                self.open(LABEL, "hud", (12.0, y), (WIDTH, HEIGHT))
                    .map(|_| ())
            }
        };
        if let Err(e) = opened {
            log::error!("HUD: could not open the panel: {e}");
        }
    }

    /// One box per card in a row across the middle of the screen, for the loading screen.
    pub fn show_boxes(&self, cards: HudCards) {
        if let Some(w) = self.app.get_webview_window(LABEL) {
            let _ = w.close();
        }
        self.set_current(&cards);
        let present: Vec<&str> = BOXES.into_iter().filter(|c| cards.has_card(c)).collect();
        let (sw, sh) = self.screen().unwrap_or((1920.0, 1080.0));
        let n = present.len() as f64;
        let total = n * BOX_WIDTH + (n - 1.0).max(0.0) * BOX_GAP;
        let x0 = ((sw - total) / 2.0).max(0.0);
        let plan = cards.has_card(PLAN);
        let group = BOX_HEIGHT + if plan { PLAN_HEIGHT + BOX_GAP } else { 0.0 };
        let top = ((sh - group) / 2.0).max(0.0);
        let y = if plan {
            top + PLAN_HEIGHT + BOX_GAP
        } else {
            top
        };
        if plan
            && self
                .app
                .get_webview_window(&Self::box_label(PLAN))
                .is_none()
        {
            let width = total.max(2.0 * BOX_WIDTH + BOX_GAP);
            let x = ((sw - width) / 2.0).max(0.0);
            let url = format!("hud?card={PLAN}");
            if let Err(e) = self.open(&Self::box_label(PLAN), &url, (x, top), (width, PLAN_HEIGHT))
            {
                log::error!("HUD: could not open the plan box: {e}");
            }
        }
        for (i, card) in present.into_iter().enumerate() {
            let label = Self::box_label(card);
            if self.app.get_webview_window(&label).is_some() {
                continue;
            }
            let x = x0 + i as f64 * (BOX_WIDTH + BOX_GAP);
            let url = format!("hud?card={card}");
            if let Err(e) = self.open(&label, &url, (x, y), (BOX_WIDTH, BOX_HEIGHT)) {
                log::error!("HUD: could not open the {card} box: {e}");
            }
        }
    }

    pub fn hide(&self) {
        *self.current.lock().unwrap() = None;
        self.close_boxes();
        if let Some(w) = self.app.get_webview_window(LABEL) {
            let _ = w.close();
        }
    }

    /// The primary screen's size in logical pixels.
    fn screen(&self) -> Option<(f64, f64)> {
        let m = self.app.primary_monitor().ok()??;
        let size = m.size().to_logical::<f64>(m.scale_factor());
        Some((size.width, size.height))
    }

    fn open(
        &self,
        label: &str,
        url: &str,
        pos: (f64, f64),
        size: (f64, f64),
    ) -> tauri::Result<tauri::WebviewWindow> {
        let w = WebviewWindowBuilder::new(&self.app, label, WebviewUrl::App(url.into()))
            .title("Overseer HUD")
            .inner_size(size.0, size.1)
            .position(pos.0, pos.1)
            .decorations(false)
            // A transparent window can draw nothing at all on some setups: a solid panel is reliable.
            .background_color(tauri::window::Color(12, 16, 22, 255))
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .focused(false)
            .build()?;
        // Clicks go through to the game.
        w.set_ignore_cursor_events(true)?;
        let _ = w.set_position(LogicalPosition::new(pos.0, pos.1));
        Ok(w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn players() -> Vec<Value> {
        vec![
            json!({ "championName": "Miss Fortune", "riotId": "Me#EUW", "team": "ORDER", "position": "BOTTOM" }),
            json!({ "championName": "Leona", "riotId": "Sup#EUW", "team": "ORDER", "position": "UTILITY" }),
            json!({ "championName": "Jinx", "riotId": "Them#EUW", "team": "CHAOS", "position": "BOTTOM" }),
            json!({ "championName": "Lulu", "riotId": "Too#EUW", "team": "CHAOS", "position": "UTILITY" }),
            json!({ "championName": "Zed", "riotId": "Mid#EUW", "team": "CHAOS", "position": "MIDDLE" }),
        ]
    }

    #[test]
    fn finds_us_and_the_enemy_bot_lane() {
        assert_eq!(
            bot_lane(&players(), "me#euw"),
            Some(BotLane {
                own: "Miss Fortune".into(),
                ally_support: "Leona".into(),
                enemy_adc: "Jinx".into(),
                enemy_support: "Lulu".into(),
            })
        );
    }

    #[test]
    fn positions_missing_leaves_the_enemies_blank() {
        let p: Vec<Value> = players()
            .into_iter()
            .map(|mut v| {
                v["position"] = json!("");
                v
            })
            .collect();
        let lane = bot_lane(&p, "Me#EUW").unwrap();
        assert_eq!(lane.own, "Miss Fortune");
        assert_eq!(lane.enemy_adc, "");
    }

    #[test]
    fn reads_the_draft_from_champ_select() {
        let session = json!({
            "localPlayerCellId": 3,
            "myTeam": [
                { "cellId": 3, "championId": 21, "assignedPosition": "bottom" },
                { "cellId": 4, "championId": 0, "championPickIntent": 89, "assignedPosition": "utility" },
                { "cellId": 2, "championId": 64, "assignedPosition": "jungle" }
            ],
            "theirTeam": [
                { "cellId": 5, "championId": 222 },
                { "cellId": 6, "championId": 0 },
                { "cellId": 7, "championId": 117 }
            ]
        });
        assert_eq!(
            draft_lane(&session),
            Some(DraftLane {
                own: 21,
                ally_support: 89,
                enemies: vec![222, 117],
            })
        );
    }

    #[test]
    fn not_in_the_list_is_none() {
        assert_eq!(bot_lane(&players(), "Someone#ELSE"), None);
    }

    #[test]
    fn older_lists_match_by_summoner_name() {
        let p = vec![json!({ "championName": "Ashe", "summonerName": "Me", "team": "ORDER" })];
        assert_eq!(bot_lane(&p, "Me#EUW").unwrap().own, "Ashe");
    }
}
