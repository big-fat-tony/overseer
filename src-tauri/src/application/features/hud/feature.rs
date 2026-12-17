use std::sync::Arc;

use super::service::HudService;
use crate::domain::events::{EventType, LeagueEvent};
use crate::domain::feature::{Feature, FeatureId};
use crate::domain::ports::{LeagueEventPublisherPort, LeagueEventSubscriber};

struct GameflowSubscriber {
    service: Arc<HudService>,
}

impl LeagueEventSubscriber for GameflowSubscriber {
    fn on_event(&self, event: &LeagueEvent) {
        match event.event_type {
            EventType::GameflowSession => self.service.on_gameflow_session(&event.data),
            EventType::ChampSelectSession => self.service.on_champ_select(&event.data),
            _ => {}
        }
    }
}

/// Notes on screen during a game: your champion's reminders, and the enemy bot lane's plan.
pub struct HudFeature {
    league_pub: Arc<dyn LeagueEventPublisherPort>,
    subscriber: Arc<dyn LeagueEventSubscriber>,
    service: Arc<HudService>,
}

impl HudFeature {
    pub fn new(league_pub: Arc<dyn LeagueEventPublisherPort>, service: Arc<HudService>) -> Self {
        Self {
            league_pub,
            subscriber: Arc::new(GameflowSubscriber {
                service: service.clone(),
            }),
            service,
        }
    }
}

impl Feature for HudFeature {
    fn id(&self) -> FeatureId {
        FeatureId::Hud
    }

    fn display_name(&self) -> String {
        "In-game HUD".into()
    }

    fn enable(&self) {
        self.league_pub.subscribe(self.subscriber.clone());
    }

    fn disable(&self) {
        self.league_pub.unsubscribe(&self.subscriber);
        self.service.hide();
    }
}
