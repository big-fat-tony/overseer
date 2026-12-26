use crate::application::features::auto_pick_ban::champion_preferences::ChampionPreferences;
use crate::application::features::auto_pick_ban::draft_pick_strategy::{
    ConditionNames, PickConditions,
};
use crate::domain::feature::{Feature, FeatureId};
use crate::domain::ports::{
    BannerPort, ChampionResolverPort, HovererPort, LcuApiPort, LeagueEventPublisherPort,
    LeagueEventSubscriber, PickerPort,
};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

use crate::application::features::auto_pick_ban::secondary_role::SecondaryRole;
use crate::application::features::auto_pick_ban::subscriber::{
    AutoPickBanSubscriber, PickBanDelays,
};
use crate::domain::champ_select::ban_preferences::BanPreferences;
use std::sync::atomic::Ordering;

pub struct AutoPickBanFeature {
    league_pub: Arc<dyn LeagueEventPublisherPort>,
    subscriber: Arc<dyn LeagueEventSubscriber>,

    pick_prefs: Arc<ChampionPreferences>,
    pick_conditions: Arc<PickConditions>,
    ban_prefs: Arc<BanPreferences>,
    resolver: Arc<dyn ChampionResolverPort>,
    delays: Arc<PickBanDelays>,
}

impl AutoPickBanFeature {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        league_pub: Arc<dyn LeagueEventPublisherPort>,
        hoverer: Arc<dyn HovererPort>,
        picker: Arc<dyn PickerPort>,
        banner: Arc<dyn BannerPort>,
        pick_prefs: Arc<ChampionPreferences>,
        pick_conditions: Arc<PickConditions>,
        ban_prefs: Arc<BanPreferences>,
        resolver: Arc<dyn ChampionResolverPort>,
        lcu: Arc<dyn LcuApiPort>,
    ) -> Self {
        let delays = Arc::new(PickBanDelays::default());
        let subscriber = AutoPickBanSubscriber::new(
            hoverer.clone(),
            picker.clone(),
            banner.clone(),
            delays.clone(),
            SecondaryRole::new(lcu.clone(), pick_conditions.clone()),
            lcu,
        );

        tauri::async_runtime::spawn({
            let conditions = pick_conditions.clone();
            let resolver = resolver.clone();
            async move { conditions.use_defaults(resolver).await }
        });

        Self {
            league_pub,
            subscriber,
            pick_prefs,
            pick_conditions,
            ban_prefs,
            resolver,
            delays,
        }
    }

    fn apply_pick_settings(&self, val: &Value) {
        let Some(obj) = val.as_object() else {
            return;
        };

        let mut role_to_names = HashMap::<String, Vec<String>>::new();

        for (role, arr) in obj {
            let names = arr
                .as_array()
                .unwrap_or(&vec![])
                .iter()
                .filter_map(|v| v.as_str().map(|x| x.to_string()))
                .collect::<Vec<_>>();

            role_to_names.insert(role.clone(), names);
        }

        let prefs = self.pick_prefs.clone();
        let resolver = self.resolver.clone();

        tauri::async_runtime::spawn(async move {
            prefs.resolve_from_names(role_to_names, resolver).await;
        });
    }

    fn apply_ban_settings(&self, val: &Value) {
        let Some(obj) = val.as_object() else {
            return;
        };

        let mut role_to_names = HashMap::<String, Vec<String>>::new();

        for (role, arr) in obj {
            let names = arr
                .as_array()
                .unwrap_or(&vec![])
                .iter()
                .filter_map(|v| v.as_str().map(|x| x.to_string()))
                .collect::<Vec<_>>();

            role_to_names.insert(role.clone(), names);
        }

        let prefs = self.ban_prefs.clone();
        let resolver = self.resolver.clone();

        tauri::async_runtime::spawn(async move {
            prefs.resolve_from_names(role_to_names, resolver).await;
        });
    }
}

impl AutoPickBanFeature {
    /// `{ role: { champion: { allyCcSupport, allyFrontline, enemyDive, enemyTanks } } }`: how
    /// the draft counts for or against each champion in the pool. Until the settings have it,
    /// the built-in defaults (Miss Fortune, Ashe and Yunara in bottom) apply.
    fn apply_pick_conditions(&self, val: &Value) {
        let names = match serde_json::from_value::<ConditionNames>(val.clone()) {
            Ok(n) => n,
            Err(e) => {
                return log::warn!("[AutoPickBan] pickConditions has the wrong shape ({e}): {val}")
            }
        };

        let conditions = self.pick_conditions.clone();
        let resolver = self.resolver.clone();

        tauri::async_runtime::spawn(async move {
            conditions.resolve_from_names(names, resolver).await;
        });
    }

    /// `{ role: { pick: [bans] } }`: bans to try first when that pick is the planned one.
    fn apply_ban_by_pick_settings(&self, val: &Value) {
        let Ok(map) =
            serde_json::from_value::<HashMap<String, HashMap<String, Vec<String>>>>(val.clone())
        else {
            log::warn!("[AutoPickBan] banByPick has the wrong shape: {val}");
            return;
        };

        let prefs = self.ban_prefs.clone();
        let resolver = self.resolver.clone();

        tauri::async_runtime::spawn(async move {
            prefs.resolve_by_pick_from_names(map, resolver).await;
        });
    }
}

impl Feature for AutoPickBanFeature {
    fn id(&self) -> FeatureId {
        FeatureId::AutoPickBan
    }

    fn display_name(&self) -> String {
        "Auto Pick/Ban".into()
    }

    fn enable(&self) {
        self.league_pub.subscribe(self.subscriber.clone());
    }

    fn disable(&self) {
        self.league_pub.unsubscribe(&self.subscriber);
    }

    fn configure(&self, settings: Value) {
        if let Some(p) = settings.get("pickPreferences") {
            self.apply_pick_settings(p);
        }

        if let Some(c) = settings.get("pickConditions") {
            self.apply_pick_conditions(c);
        }

        if let Some(on) = settings
            .get("ignorePickConditions")
            .and_then(Value::as_bool)
        {
            self.pick_conditions.set_ignored(on);
        }

        if let Some(b) = settings.get("banPreferences") {
            self.apply_ban_settings(b);
        }

        if let Some(b) = settings.get("banByPick") {
            self.apply_ban_by_pick_settings(b);
        }

        if let Some(ms) = settings.get("hoverDelayMs").and_then(Value::as_u64) {
            self.delays.hover_ms.store(ms, Ordering::SeqCst);
        }
        if let Some(ms) = settings.get("pickDelayMs").and_then(Value::as_u64) {
            self.delays.pick_ms.store(ms, Ordering::SeqCst);
        }
        if let Some(ms) = settings.get("banDelayMs").and_then(Value::as_u64) {
            self.delays.ban_ms.store(ms, Ordering::SeqCst);
        }
    }
}
