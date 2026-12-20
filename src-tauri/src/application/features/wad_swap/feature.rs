use std::sync::Arc;

use crate::application::features::wad_swap::service::WadSwapService;
use crate::domain::events::{EventType, LeagueEvent};
use crate::domain::feature::{Feature, FeatureId};
use crate::domain::ports::{LeagueEventPublisherPort, LeagueEventSubscriber};

struct GameflowSubscriber {
    service: Arc<WadSwapService>,
}

impl LeagueEventSubscriber for GameflowSubscriber {
    fn on_event(&self, event: &LeagueEvent) {
        match event.event_type {
            EventType::GameflowSession => self.service.on_gameflow_session(&event.data),
            EventType::ChampSelectSession => self.service.on_champ_select_session(&event.data),
            _ => {}
        }
    }
}

/// Swaps whole game WADs for patched ones for each game: in during champion select, and the
/// game's own files back once the match has loaded (the running game keeps the patched ones).
/// Off unless turned on.
pub struct WadSwapFeature {
    league_pub: Arc<dyn LeagueEventPublisherPort>,
    service: Arc<WadSwapService>,
    subscriber: Arc<dyn LeagueEventSubscriber>,
}

impl WadSwapFeature {
    pub fn new(
        league_pub: Arc<dyn LeagueEventPublisherPort>,
        service: Arc<WadSwapService>,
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

impl Feature for WadSwapFeature {
    fn id(&self) -> FeatureId {
        FeatureId::WadSwap
    }

    fn display_name(&self) -> String {
        "Skins".into()
    }

    fn enable(&self) {
        self.league_pub.subscribe(self.subscriber.clone());
        // Whatever a crash or a closed Overseer left swapped in goes back first
        self.service.set_enabled(true);
        let service = self.service.clone();
        tauri::async_runtime::spawn(async move {
            service.clone().put_originals_back(true).await;
            service.prebuild().await;
        });
        log::debug!("WAD Swap enabled");
    }

    fn disable(&self) {
        self.league_pub.unsubscribe(&self.subscriber);
        self.service.set_enabled(false);
        let service = self.service.clone();
        tauri::async_runtime::spawn(async move { service.shut_down().await });
        log::debug!("WAD Swap disabled");
    }

    fn configure(&self, settings: serde_json::Value) {
        self.service.configure(&settings);
        // a skin, gear or the usual map chosen or changed: build it now, not in champion select
        if ["skinChoices", "gearChoices", "normalMap"]
            .iter()
            .any(|k| settings.get(*k).is_some())
        {
            let service = self.service.clone();
            tauri::async_runtime::spawn(async move { service.prebuild().await });
        }
    }
}
