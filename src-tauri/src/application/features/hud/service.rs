//! The bot lane matchup: notes for your champion, your support and the enemy bot lane, with
//! everyone's attack range. In champ select it builds up pick by pick on the Champion select
//! page (the `matchup` event); during the loading screen it shows as boxes across the middle of
//! the screen; once the game runs, as a side panel only if the player turned that on.

use super::notes::{HudCards, HudNotes, Lane, LanePick, Likely};
use crate::adapters::outbound::live_client_api::LiveClientApi;
use crate::domain::ports::{ChampionResolverPort, ChampionTraitsPort};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{
    AppHandle, Emitter, LogicalPosition, Manager, PhysicalPosition, PhysicalSize, WebviewUrl,
    WebviewWindowBuilder,
};

const LABEL: &str = "hud";
/// The Champion select page's matchup, as picks lock.
pub const MATCHUP_EVENT: &str = "matchup";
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
    /// Our support's predicted pick while they haven't locked one.
    pub likely_support: Option<LikelySupport>,
}

/// Our support's most played champion lately (from Champion select's lobby lookup).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LikelySupport {
    pub champion_id: i32,
    pub games: u32,
    pub of: u32,
}

/// Locked picks by cell: completed pick actions. None for a session without actions.
fn locked_picks(session: &Value) -> Option<std::collections::HashMap<i64, i32>> {
    let actions = session.get("actions")?.as_array()?;
    Some(
        actions
            .iter()
            .flat_map(|turn| turn.as_array().cloned().unwrap_or_default())
            .filter(|a| a.get("type").and_then(Value::as_str) == Some("pick"))
            .filter(|a| a.get("completed").and_then(Value::as_bool) == Some(true))
            .filter_map(|a| {
                let cell = a.get("actorCellId").and_then(Value::as_i64)?;
                let champ = a
                    .get("championId")
                    .and_then(Value::as_i64)
                    .filter(|&c| c > 0)?;
                Some((cell, champ as i32))
            })
            .collect(),
    )
}

/// Reads our champion, our support and the enemy picks from a champ select session: locked
/// picks only, so a hover doesn't come and go. Without actions (a trimmed session), the
/// champions the cells show.
pub fn draft_lane(session: &Value) -> Option<DraftLane> {
    let me = session.get("localPlayerCellId").and_then(Value::as_i64)?;
    if crate::domain::gameflow::is_blank_champ_select(session) {
        return None;
    }
    let locked = locked_picks(session);
    let id = |p: &Value| {
        let cell = p.get("cellId").and_then(Value::as_i64).unwrap_or(-1);
        match &locked {
            Some(l) => l.get(&cell).copied().unwrap_or(0),
            None => p
                .get("championId")
                .and_then(Value::as_i64)
                .filter(|&v| v > 0)
                .unwrap_or(0) as i32,
        }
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
        .map(id)
        .filter(|&c| c > 0)
        .collect();
    Some(DraftLane {
        own,
        ally_support,
        enemies,
        likely_support: None,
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
    /// Keep the notes up once the game runs, in the side panel. Off: loading screen only.
    #[serde(default)]
    in_game: bool,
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
    /// Champ select's matchup so far, for the Champion select page.
    matchup: Mutex<Option<HudCards>>,
    /// Our support's predicted pick, from Champion select; None once unknown.
    likely_support: Mutex<Option<LikelySupport>>,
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
            matchup: Mutex::new(None),
            likely_support: Mutex::new(None),
            draft_generation: AtomicU64::new(0),
        })
    }

    pub fn notes(&self) -> HudNotes {
        HudNotes::load(&self.notes_path)
    }

    fn layout_path(&self) -> PathBuf {
        self.notes_path.with_file_name("hud-layout.json")
    }

    fn layout(&self) -> HudLayout {
        std::fs::read_to_string(self.layout_path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn save_layout(&self, layout: &HudLayout) -> anyhow::Result<()> {
        std::fs::write(self.layout_path(), serde_json::to_string_pretty(layout)?)?;
        Ok(())
    }

    /// The panel's place, if the player chose one; else it goes on the left edge.
    pub fn panel_place(&self) -> Option<PanelPlace> {
        self.layout().panel
    }

    /// Whether the notes stay up in game (the side panel), or only on the loading screen.
    pub fn in_game_panel(&self) -> bool {
        self.layout().in_game
    }

    pub fn set_in_game_panel(&self, on: bool) -> anyhow::Result<()> {
        let mut layout = self.layout();
        layout.in_game = on;
        self.save_layout(&layout)
    }

    pub fn set_panel_place(&self, place: Option<PanelPlace>) -> anyhow::Result<()> {
        let place = place.filter(|p| p.width >= 200 && p.height >= 200);
        let mut layout = self.layout();
        layout.panel = place;
        self.save_layout(&layout)?;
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

    /// The matchup so far in this champ select (None outside one).
    pub fn matchup(&self) -> Option<HudCards> {
        self.matchup.lock().unwrap().clone()
    }

    fn set_matchup(&self, cards: Option<HudCards>) {
        *self.matchup.lock().unwrap() = cards.clone();
        let _ = self.app.emit(MATCHUP_EVENT, cards);
    }

    /// Keeps the draft for the loading screen, and sends the Champion select page the matchup
    /// as it builds up: a box for each bot lane pick once it is locked.
    pub fn on_champ_select(self: &Arc<Self>, session: &Value) {
        let Some(mut d) = draft_lane(session) else {
            return;
        };
        if d.ally_support == 0 {
            d.likely_support = *self.likely_support.lock().unwrap();
        }
        {
            let mut draft = self.draft.lock().unwrap();
            if draft.as_ref() == Some(&d) {
                return;
            }
            *draft = Some(d);
        }
        let generation = self.draft_generation.fetch_add(1, Ordering::SeqCst) + 1;
        let me = self.clone();
        tauri::async_runtime::spawn(async move {
            let cards = me.draft_cards(&me.notes()).await;
            // a newer pick came in meanwhile
            if me.draft_generation.load(Ordering::SeqCst) == generation {
                me.set_matchup(cards);
            }
        });
    }

    /// Our support's predicted pick, for their box until they lock (call before
    /// `on_champ_select`, which picks it up).
    pub fn set_likely_support(&self, likely: Option<LikelySupport>) {
        *self.likely_support.lock().unwrap() = likely;
    }

    /// The game is over, or no game came of the champ select: the matchup goes.
    pub fn on_phase(&self, phase: &str) {
        if !crate::domain::gameflow::game_active(phase) {
            // also a matchup still being worked out
            self.draft_generation.fetch_add(1, Ordering::SeqCst);
            *self.draft.lock().unwrap() = None;
            *self.likely_support.lock().unwrap() = None;
            if self.matchup().is_some() {
                self.set_matchup(None);
            }
        }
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
                if self.game.swap(game_id, Ordering::SeqCst) == game_id {
                    return;
                }
                let me = self.clone();
                tauri::async_runtime::spawn(async move { me.follow_game(game_id).await });
            }
            "GameStart" | "InProgress" => {}
            "ChampSelect" => {}
            _ => {
                // the game ended
                if self.game.swap(0, Ordering::SeqCst) != 0 {
                    *self.draft.lock().unwrap() = None;
                    self.hide();
                }
            }
        }
    }

    /// The matchup from champ select. Enemy positions aren't shown there, so the ADC is the
    /// enemy marksman (one with notes first), and the support an enemy with support notes, else
    /// one tagged Support.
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
        // not locked yet: their likely pick stands in, marked as such
        let likely = draft.likely_support.filter(|_| draft.ally_support == 0);
        let ally = name(likely.map_or(draft.ally_support, |l| l.champion_id)).await;

        let mut enemies = Vec::new();
        for &id in &draft.enemies {
            enemies.push((name(id).await, self.traits.traits(id).await));
        }
        let marksmen = || enemies.iter().filter(|(_, t)| t.marksman);
        let adc = marksmen()
            .find(|(n, _)| notes.has_enemy_adc(n))
            .or_else(|| marksmen().next())
            .map(|(n, _)| n.clone())
            .unwrap_or_default();
        let others = || enemies.iter().filter(|(n, t)| !t.marksman && *n != adc);
        let support = others()
            .find(|(n, _)| notes.has_enemy_support(n))
            .or_else(|| others().find(|(_, t)| t.support))
            .map(|(n, _)| n.clone())
            .unwrap_or_default();

        let mut cards = notes.cards(&own, &ally, &adc, &support);
        cards.phase = "loading".into();
        cards.lane = self.lane(&own, &ally, &adc, &support).await;
        if let (Some(l), Some(lane)) = (likely, cards.lane.as_mut()) {
            if let Some(pick) = lane.ally_support.as_mut() {
                pick.likely = Some(Likely {
                    games: l.games,
                    of: l.of,
                });
            }
        }
        Some(cards)
    }

    /// One pick's range and kind, by champion name.
    async fn lane_pick(&self, name: &str) -> Option<LanePick> {
        if name.is_empty() {
            return None;
        }
        let id = self.resolver.resolve_id(name).await?;
        let t = self.traits.traits(id).await;
        (t.attack_range > 0).then(|| LanePick::new(name, t.attack_range, t.marksman))
    }

    /// The bot lane's picks so far; None when none is known.
    async fn lane(&self, own: &str, ally: &str, adc: &str, support: &str) -> Option<Lane> {
        let lane = Lane {
            own: self.lane_pick(own).await,
            ally_support: self.lane_pick(ally).await,
            enemy_adc: self.lane_pick(adc).await,
            enemy_support: self.lane_pick(support).await,
        };
        (!lane.is_empty()).then_some(lane)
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
        cards.lane = self
            .lane(
                &lane.own,
                &lane.ally_support,
                &lane.enemy_adc,
                &lane.enemy_support,
            )
            .await;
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
        if !self.in_game_panel() {
            log::info!("HUD: game {game_id}: the game clock runs, notes off until next time");
            self.hide();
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
        let me = self.clone();
        let picks = [own, ally_support, enemy_adc, enemy_support].map(str::to_string);
        let phase = phase.to_string();
        // the ranges come from Data Dragon, so after a lookup
        tauri::async_runtime::spawn(async move {
            let [own, ally, adc, support] = &picks;
            cards.lane = me.lane(own, ally, adc, support).await;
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

    /// The client sends this as champ select closes, right after the game starts: the matchup
    /// stays as it was.
    #[test]
    fn a_blank_session_is_no_draft() {
        let blank = json!({
            "localPlayerCellId": -1, "myTeam": [], "theirTeam": [], "actions": [],
            "timer": { "phase": "" }
        });
        assert_eq!(draft_lane(&blank), None);
    }

    #[test]
    fn reads_the_draft_from_champ_select() {
        // without actions: the champions the cells show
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
                ally_support: 0,
                enemies: vec![222, 117],
                likely_support: None,
            })
        );
    }

    #[test]
    fn only_locked_picks_count() {
        let session = json!({
            "localPlayerCellId": 3,
            "myTeam": [
                { "cellId": 3, "championId": 22, "assignedPosition": "bottom" },
                { "cellId": 4, "championId": 89, "assignedPosition": "utility" }
            ],
            "theirTeam": [
                { "cellId": 5, "championId": 222 },
                { "cellId": 7, "championId": 0 }
            ],
            "actions": [
                [{ "actorCellId": 3, "championId": 22, "type": "pick", "completed": true }],
                [{ "actorCellId": 4, "championId": 89, "type": "pick", "completed": false },
                 { "actorCellId": 5, "championId": 222, "type": "pick", "completed": true }],
                [{ "actorCellId": 7, "championId": 117, "type": "ban", "completed": true }]
            ]
        });
        assert_eq!(
            draft_lane(&session),
            Some(DraftLane {
                own: 22,
                ally_support: 0,
                enemies: vec![222],
                likely_support: None,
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
