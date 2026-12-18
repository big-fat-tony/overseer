use std::sync::Arc;

use crate::application::features::lobby_reveal::service::LobbyRevealService;
use crate::domain::events::{EventType, LeagueEvent};
use crate::domain::feature::{Feature, FeatureId};
use crate::domain::ports::{LeagueEventPublisherPort, LeagueEventSubscriber};

struct GameflowSubscriber {
    service: Arc<LobbyRevealService>,
}

impl LeagueEventSubscriber for GameflowSubscriber {
    fn on_event(&self, event: &LeagueEvent) {
        if event.event_type == EventType::GameflowSession {
            self.service.on_gameflow_session(&event.data);
        }
    }
}

/// Names the players in champ select, ranked included, with their rank and recent form.
pub struct LobbyRevealFeature {
    league_pub: Arc<dyn LeagueEventPublisherPort>,
    service: Arc<LobbyRevealService>,
    subscriber: Arc<dyn LeagueEventSubscriber>,
}

impl LobbyRevealFeature {
    pub fn new(
        league_pub: Arc<dyn LeagueEventPublisherPort>,
        service: Arc<LobbyRevealService>,
    ) -> Self {
        Self {
            league_pub,
            subscriber: Arc::new(GameflowSubscriber {
                service: service.clone(),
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
        "Lobby Reveal".into()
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
