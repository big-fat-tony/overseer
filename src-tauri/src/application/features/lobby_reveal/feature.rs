use std::sync::Arc;

use crate::application::features::auto_pick_ban::pick_preview::PickPreview;
use crate::application::features::hud::service::{HudService, LikelySupport};
use crate::application::features::lobby_reveal::service::LobbyRevealService;
use crate::domain::events::{EventType, LeagueEvent};
use crate::domain::feature::{Feature, FeatureId};
use crate::domain::ports::{LeagueEventPublisherPort, LeagueEventSubscriber};

struct GameflowSubscriber {
    service: Arc<LobbyRevealService>,
    preview: Arc<PickPreview>,
    /// The bot lane matchup, built up as picks lock.
    hud: Arc<HudService>,
}

impl LeagueEventSubscriber for GameflowSubscriber {
    fn on_event(&self, event: &LeagueEvent) {
        match event.event_type {
            EventType::GameflowSession => {
                let phase = event.data.get("phase").and_then(|p| p.as_str());
                // keep champ select up through the game; a new queue clears it
                if matches!(
                    phase,
                    None | Some("None" | "Lobby" | "Matchmaking" | "ReadyCheck")
                ) {
                    self.preview.clear();
                }
                self.hud.on_phase(phase.unwrap_or(""));
                self.service.on_gameflow_session(&event.data)
            }
            EventType::ChampSelectSession => {
                self.service.on_champ_select(&event.data);
                self.preview.on_champ_select(&event.data);
                // our support's predicted pick fills their box until they lock
                let likely = self.service.board().and_then(|b| {
                    b.likely_support().map(|l| LikelySupport {
                        champion_id: l.champion_id as i32,
                        games: l.games,
                        of: l.of,
                    })
                });
                self.hud.set_likely_support(likely);
                self.hud.on_champ_select(&event.data);
            }
            _ => {}
        }
    }
}

/// Champ select at a glance: the players, ranked included, with their rank and recent form,
/// and what Overseer would pick for us right now.
pub struct LobbyRevealFeature {
    league_pub: Arc<dyn LeagueEventPublisherPort>,
    service: Arc<LobbyRevealService>,
    subscriber: Arc<dyn LeagueEventSubscriber>,
}

impl LobbyRevealFeature {
    pub fn new(
        league_pub: Arc<dyn LeagueEventPublisherPort>,
        service: Arc<LobbyRevealService>,
        preview: Arc<PickPreview>,
        hud: Arc<HudService>,
    ) -> Self {
        Self {
            league_pub,
            subscriber: Arc::new(GameflowSubscriber {
                service: service.clone(),
                preview,
                hud,
            }),
            service,
        }
    }
}

impl Feature for LobbyRevealFeature {
    fn id(&self) -> FeatureId {
        FeatureId::LobbyReveal
    }

    fn display_name(&self) -> String {
        "Champion Select".into()
    }

    fn enable(&self) {
        self.league_pub.subscribe(self.subscriber.clone());
    }

    fn disable(&self) {
        self.league_pub.unsubscribe(&self.subscriber);
    }

    fn configure(&self, settings: serde_json::Value) {
        if let Some(on) = settings.get("postToChat").and_then(|v| v.as_bool()) {
            self.service.set_post_to_chat(on);
        }
    }
}
