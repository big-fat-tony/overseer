use std::sync::Arc;

use crate::application::features::dodge_timer::service::DodgeTimerService;
use crate::domain::events::{EventType, LeagueEvent};
use crate::domain::feature::{Feature, FeatureId};
use crate::domain::ports::{LeagueEventPublisherPort, LeagueEventSubscriber};

struct GameflowSubscriber {
    service: Arc<DodgeTimerService>,
}

impl LeagueEventSubscriber for GameflowSubscriber {
    fn on_event(&self, event: &LeagueEvent) {
        if event.event_type == EventType::GameflowSession {
            self.service.on_gameflow_session(&event.data);
        }
    }
}

/// Keeps track of each account's dodges, for its queue lockout and LP penalty.
pub struct DodgeTimerFeature {
    league_pub: Arc<dyn LeagueEventPublisherPort>,
    subscriber: Arc<dyn LeagueEventSubscriber>,
}

impl DodgeTimerFeature {
    pub fn new(
        league_pub: Arc<dyn LeagueEventPublisherPort>,
        service: Arc<DodgeTimerService>,
    ) -> Self {
        Self {
            league_pub,
            subscriber: Arc::new(GameflowSubscriber { service }),
        }
    }
}

impl Feature for DodgeTimerFeature {
    fn id(&self) -> FeatureId {
        FeatureId::DodgeTimer
    }

    fn display_name(&self) -> String {
        "Dodge Timer".into()
    }

    fn enable(&self) {
        self.league_pub.subscribe(self.subscriber.clone());
    }

    fn disable(&self) {
        self.league_pub.unsubscribe(&self.subscriber);
    }
}
