use crate::application::features::ingame_log::subscriber::IngameEventLogSubscriber;
use crate::domain::feature::{Feature, FeatureId};
use crate::domain::ports::{IngameEventPublisherPort, IngameEventSubscriber, LogPublisherPort};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub struct IngameEventLogFeature {
    ingame_pub: Arc<dyn IngameEventPublisherPort>,
    subscriber: Arc<dyn IngameEventSubscriber>,
    sub_id: Mutex<Option<u64>>,
    log_pub: Arc<dyn LogPublisherPort>,
    /// bumped on each enable and disable; the scoreboard poll runs while it's unchanged
    players_generation: Arc<AtomicU64>,
}

impl IngameEventLogFeature {
    pub fn new(
        ingame_pub: Arc<dyn IngameEventPublisherPort>,
        log_pub: Arc<dyn LogPublisherPort>,
    ) -> Self {
        let subscriber: Arc<dyn IngameEventSubscriber> =
            IngameEventLogSubscriber::new(log_pub.clone());

        Self {
            ingame_pub,
            subscriber,
            sub_id: Mutex::new(None),
            log_pub,
            players_generation: Arc::new(AtomicU64::new(0)),
        }
    }
}

impl Feature for IngameEventLogFeature {
    fn id(&self) -> FeatureId {
        FeatureId::IngameLog
    }

    fn display_name(&self) -> String {
        "Ingame Event Log".to_string()
    }

    fn enable(&self) {
        let id = self.ingame_pub.subscribe(self.subscriber.clone());
        *self.sub_id.lock().unwrap() = Some(id);
        let mine = self.players_generation.fetch_add(1, Ordering::SeqCst) + 1;
        let (log_pub, generation) = (self.log_pub.clone(), self.players_generation.clone());
        tauri::async_runtime::spawn(super::players::run(log_pub, generation, mine));
        log::debug!("Ingame Event Log enabled");
    }

    fn disable(&self) {
        self.players_generation.fetch_add(1, Ordering::SeqCst);
        if let Some(id) = *self.sub_id.lock().unwrap() {
            self.ingame_pub.unsubscribe(id);
            log::debug!("Ingame Event Log disabled");
        }
    }
}
