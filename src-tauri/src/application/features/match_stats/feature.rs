use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::application::features::match_stats::service::MatchStatsService;
use crate::domain::events::{EventType, LeagueEvent};
use crate::domain::feature::{Feature, FeatureId};
use crate::domain::ports::{LeagueEventPublisherPort, LeagueEventSubscriber};

struct GameflowSubscriber {
    service: Arc<MatchStatsService>,
}

impl LeagueEventSubscriber for GameflowSubscriber {
    fn on_event(&self, event: &LeagueEvent) {
        if event.event_type == EventType::GameflowSession {
            self.service.on_gameflow_session(&event.data);
        }
    }
}

/// Records every game played on this computer, whichever account plays it.
pub struct MatchStatsFeature {
    league_pub: Arc<dyn LeagueEventPublisherPort>,
    subscriber: Arc<dyn LeagueEventSubscriber>,
    service: Arc<MatchStatsService>,
    /// Stops the running background import.
    import_stop: Mutex<Option<Arc<AtomicBool>>>,
}

impl MatchStatsFeature {
    pub fn new(
        league_pub: Arc<dyn LeagueEventPublisherPort>,
        service: Arc<MatchStatsService>,
    ) -> Self {
        Self {
            league_pub,
            subscriber: Arc::new(GameflowSubscriber {
                service: service.clone(),
            }),
            service,
            import_stop: Mutex::new(None),
        }
    }
}

impl Feature for MatchStatsFeature {
    fn id(&self) -> FeatureId {
        FeatureId::MatchStats
    }

    fn display_name(&self) -> String {
        "Match Stats".into()
    }

    fn enable(&self) {
        self.league_pub.subscribe(self.subscriber.clone());
        let stop = Arc::new(AtomicBool::new(false));
        if let Some(old) = self.import_stop.lock().unwrap().replace(stop.clone()) {
            old.store(true, Ordering::SeqCst);
        }
        tauri::async_runtime::spawn(self.service.clone().auto_import(stop));
    }

    fn disable(&self) {
        self.league_pub.unsubscribe(&self.subscriber);
        if let Some(stop) = self.import_stop.lock().unwrap().take() {
            stop.store(true, Ordering::SeqCst);
        }
    }
}
