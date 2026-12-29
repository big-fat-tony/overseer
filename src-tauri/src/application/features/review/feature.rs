use std::sync::Arc;

use super::service::ReviewService;
use crate::domain::events::{EventType, LeagueEvent};
use crate::domain::feature::{Feature, FeatureId};
use crate::domain::ports::{LeagueEventPublisherPort, LeagueEventSubscriber};

struct GameflowSubscriber {
    service: Arc<ReviewService>,
}

impl LeagueEventSubscriber for GameflowSubscriber {
    fn on_event(&self, event: &LeagueEvent) {
        if event.event_type == EventType::GameflowSession {
            self.service.on_gameflow_session(&event.data);
        }
    }
}

/// A review after every game, and no next game until it's done.
pub struct ReviewFeature {
    league_pub: Arc<dyn LeagueEventPublisherPort>,
    subscriber: Arc<dyn LeagueEventSubscriber>,
    service: Arc<ReviewService>,
}

impl ReviewFeature {
    pub fn new(league_pub: Arc<dyn LeagueEventPublisherPort>, service: Arc<ReviewService>) -> Self {
        Self {
            league_pub,
            subscriber: Arc::new(GameflowSubscriber {
                service: service.clone(),
            }),
            service,
        }
    }
}

impl Feature for ReviewFeature {
    fn id(&self) -> FeatureId {
        FeatureId::Review
    }

    fn display_name(&self) -> String {
        "Game Review".into()
    }

    fn enable(&self) {
        self.league_pub.subscribe(self.subscriber.clone());
    }

    fn disable(&self) {
        self.league_pub.unsubscribe(&self.subscriber);
        self.service.forget_reminders();
    }

    fn configure(&self, settings: serde_json::Value) {
        if let Some(v) = settings.get("blockQueue").and_then(|v| v.as_bool()) {
            self.service.set_block_queue(v);
        }
    }
}
