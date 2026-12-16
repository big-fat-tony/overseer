use crate::application::features::item_sets::subscriber::ItemSetsSubscriber;
use crate::domain::feature::{Feature, FeatureId};
use crate::domain::item_build_manager::ItemBuildManager;
use crate::domain::ports::{
    ChampionResolverPort, LcuApiPort, LeagueEventPublisherPort, LeagueEventSubscriber,
};
use std::sync::Arc;

pub struct ItemSetsFeature {
    league_pub: Arc<dyn LeagueEventPublisherPort>,
    subscriber: Arc<dyn LeagueEventSubscriber>,
}

impl ItemSetsFeature {
    pub fn new(
        league_pub: Arc<dyn LeagueEventPublisherPort>,
        api: Arc<dyn LcuApiPort>,
        builds: Arc<ItemBuildManager>,
        resolver: Arc<dyn ChampionResolverPort>,
    ) -> Self {
        let subscriber = ItemSetsSubscriber::new(api, builds, resolver);
        Self {
            league_pub,
            subscriber,
        }
    }
}

impl Feature for ItemSetsFeature {
    fn id(&self) -> FeatureId {
        FeatureId::ItemSets
    }

    fn display_name(&self) -> String {
        "Champion Builds".into()
    }

    fn enable(&self) {
        self.league_pub.subscribe(self.subscriber.clone());
    }

    fn disable(&self) {
        self.league_pub.unsubscribe(&self.subscriber);
    }
}
