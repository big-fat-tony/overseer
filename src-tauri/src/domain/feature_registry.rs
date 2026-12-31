use std::collections::HashMap;
use std::sync::Arc;

use crate::domain::feature::{Feature, FeatureId};
use crate::domain::item_build_manager::ItemBuildManager;
use crate::domain::ports::{
    BannerPort, ChampionResolverPort, ChampionTraitsPort, DataDragonApiPort, HovererPort,
    IngameEventPublisherPort, LcuApiPort, LeagueEventPublisherPort, LogPublisherPort, PickerPort,
};
use crate::domain::rune_page_manager::RunePageManager;

use crate::application::features::auto_pick_ban::champion_preferences::ChampionPreferences;
use crate::application::features::auto_pick_ban::draft_pick_strategy::{
    DraftPickStrategy, PickConditions,
};
use crate::application::features::auto_pick_ban::feature::AutoPickBanFeature;
use crate::application::features::auto_pick_ban::pick_preview::PickPreview;
use crate::application::features::auto_pick_ban::priority_ban_strategy::PriorityBanStrategy;
use crate::application::features::dodge_timer::feature::DodgeTimerFeature;
use crate::application::features::dodge_timer::service::DodgeTimerService;
use crate::application::features::hud::feature::HudFeature;
use crate::application::features::hud::service::HudService;
use crate::application::features::ingame_log::feature::IngameEventLogFeature;
use crate::application::features::item_sets::feature::ItemSetsFeature;
use crate::application::features::league_log::feature::LeagueEventLogFeature;
use crate::application::features::lobby_reveal::feature::LobbyRevealFeature;
use crate::application::features::lobby_reveal::service::LobbyRevealService;
use crate::application::features::match_ready::feature::MatchReadyFeature;
use crate::application::features::match_stats::feature::MatchStatsFeature;
use crate::application::features::match_stats::service::MatchStatsService;
use crate::application::features::recorder::feature::RecorderFeature;
use crate::application::features::recorder::status::RecorderStatus;
use crate::application::features::review::feature::ReviewFeature;
use crate::application::features::review::service::ReviewService;
use crate::application::features::rune_picker::feature::RunePickerFeature;
use crate::application::features::wad_swap::feature::WadSwapFeature;
use crate::application::features::wad_swap::service::WadSwapService;
use crate::application::features::wad_swap::swap::IN_GAMES;
use crate::application::features::youtube::feature::YouTubeFeature;
use crate::application::features::youtube::service::YouTubeService;

use crate::adapters::outbound::data_dragon_champion_resolver::DataDragonChampionResolver;
use crate::adapters::outbound::lcu_champion_banner::ChampionBanner;
use crate::adapters::outbound::lcu_champion_hoverer::ChampionHoverer;
use crate::adapters::outbound::lcu_champion_picker::ChampionPicker;

use crate::domain::champ_select::ban_preferences::BanPreferences;
use crate::domain::delay_state::DelayState;

pub struct FeatureRegistry {
    map: HashMap<FeatureId, Arc<dyn Feature>>,
}

impl FeatureRegistry {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        league_pub: Arc<dyn LeagueEventPublisherPort>,
        ingame_pub: Arc<dyn IngameEventPublisherPort>,
        log_pub: Arc<dyn LogPublisherPort>,
        lcu_api: Arc<dyn LcuApiPort>,
        data_dragon_api: Arc<dyn DataDragonApiPort>,
        delay: Arc<DelayState>,
        rune_pages: Arc<RunePageManager>,
        item_builds: Arc<ItemBuildManager>,
        recorder_status: Arc<RecorderStatus>,
        match_stats: Arc<MatchStatsService>,
        youtube: Arc<YouTubeService>,
        dodge_timer: Arc<DodgeTimerService>,
        hud: Arc<HudService>,
        review: Arc<ReviewService>,
        lobby_reveal: Arc<LobbyRevealService>,
        pick_preview: Arc<PickPreview>,
        wad_swap: Arc<WadSwapService>,
    ) -> Self {
        let mut map = HashMap::<FeatureId, Arc<dyn Feature>>::new();

        let dd_resolver = Arc::new(DataDragonChampionResolver::new(data_dragon_api.clone()));
        let resolver: Arc<dyn ChampionResolverPort> = dd_resolver.clone();
        let traits: Arc<dyn ChampionTraitsPort> = dd_resolver;

        let pick_prefs = Arc::new(ChampionPreferences::new());
        let ban_prefs = Arc::new(BanPreferences::new());

        let pick_conditions = Arc::new(PickConditions::new());

        let pick_strategy = Arc::new(DraftPickStrategy::new(
            pick_prefs.clone(),
            pick_conditions.clone(),
            traits,
        ));
        pick_preview.attach(pick_strategy.clone());
        lobby_reveal.attach(pick_conditions.clone());
        let ban_strategy = Arc::new(PriorityBanStrategy::new(
            ban_prefs.clone(),
            pick_strategy.clone(),
            pick_prefs.clone(),
        ));

        let hoverer: Arc<dyn HovererPort> = Arc::new(ChampionHoverer::new(
            lcu_api.clone(),
            pick_strategy.clone(),
            lobby_reveal.clone(),
        ));

        let picker: Arc<dyn PickerPort> = Arc::new(ChampionPicker::new(
            lcu_api.clone(),
            pick_strategy.clone(),
            lobby_reveal.clone(),
        ));

        let banner: Arc<dyn BannerPort> =
            Arc::new(ChampionBanner::new(lcu_api.clone(), ban_strategy.clone()));

        map.insert(
            FeatureId::LeagueLog,
            Arc::new(LeagueEventLogFeature::new(
                league_pub.clone(),
                log_pub.clone(),
            )),
        );

        map.insert(
            FeatureId::IngameLog,
            Arc::new(IngameEventLogFeature::new(
                ingame_pub.clone(),
                log_pub.clone(),
            )),
        );

        map.insert(
            FeatureId::MatchReady,
            Arc::new(MatchReadyFeature::new(
                league_pub.clone(),
                lcu_api.clone(),
                delay.clone(),
            )),
        );

        map.insert(
            FeatureId::RunePicker,
            Arc::new(RunePickerFeature::new(
                league_pub.clone(),
                lcu_api.clone(),
                delay.clone(),
                rune_pages.clone(),
                resolver.clone(),
            )),
        );

        map.insert(
            FeatureId::ItemSets,
            Arc::new(ItemSetsFeature::new(
                league_pub.clone(),
                lcu_api.clone(),
                item_builds.clone(),
                resolver.clone(),
            )),
        );

        map.insert(
            FeatureId::AutoPickBan,
            Arc::new(AutoPickBanFeature::new(
                league_pub.clone(),
                hoverer.clone(),
                picker.clone(),
                banner.clone(),
                pick_prefs.clone(),
                pick_conditions.clone(),
                ban_prefs.clone(),
                resolver.clone(),
                lcu_api.clone(),
            )),
        );

        map.insert(
            FeatureId::Recorder,
            Arc::new(RecorderFeature::new(recorder_status, lcu_api.clone())),
        );

        map.insert(
            FeatureId::MatchStats,
            Arc::new(MatchStatsFeature::new(league_pub.clone(), match_stats)),
        );

        map.insert(FeatureId::YouTube, Arc::new(YouTubeFeature::new(youtube)));

        map.insert(
            FeatureId::DodgeTimer,
            Arc::new(DodgeTimerFeature::new(league_pub.clone(), dodge_timer)),
        );

        map.insert(
            FeatureId::Hud,
            Arc::new(HudFeature::new(league_pub.clone(), hud.clone())),
        );

        map.insert(
            FeatureId::Review,
            Arc::new(ReviewFeature::new(league_pub.clone(), review)),
        );

        map.insert(
            FeatureId::LobbyReveal,
            Arc::new(LobbyRevealFeature::new(
                league_pub.clone(),
                lobby_reveal,
                pick_preview,
                hud,
            )),
        );

        // (switched off: nobody can turn it on, whatever the settings say)
        if IN_GAMES {
            map.insert(
                FeatureId::WadSwap,
                Arc::new(WadSwapFeature::new(league_pub.clone(), wad_swap)),
            );
        }

        Self { map }
    }

    pub fn get(&self, id: &FeatureId) -> Option<Arc<dyn Feature>> {
        self.map.get(id).cloned()
    }

    pub fn all(&self) -> Vec<Arc<dyn Feature>> {
        let mut features: Vec<Arc<dyn Feature>> = self.map.values().cloned().collect();

        features.sort_by_key(|a| a.display_name());

        features
    }
}
