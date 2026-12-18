//! What Overseer would pick right now: every champion in the pool for our position with its
//! score, worked out on each champ select update and sent to the Champion select page.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter};

use crate::application::features::auto_pick_ban::ban_pick_request::BanPickRequest;
use crate::application::features::auto_pick_ban::draft_pick_strategy::{
    Candidate, DraftPickStrategy, SupportRead,
};
use crate::domain::champ_select::models::ChampSelectSessionPayload;
use crate::domain::ports::{AllyPredictionPort, LcuApiPort};

pub const EVENT: &str = "pick-preview";

/// The pick as it stands, for the page.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub role: String,
    /// "sure", "odds" or "unknown".
    pub support_read: String,
    /// The support's pillar when sure, else the pillars they may play with their shares.
    pub support_pillars: Vec<(String, f64)>,
    pub support_champion: Option<i32>,
    pub candidates: Vec<Candidate>,
    pub pick: Option<i32>,
    /// Ratings ignored: the pick goes by pool order.
    pub ignored: bool,
    /// Our own pick is locked; the preview no longer changes anything.
    pub locked: bool,
}

pub struct PickPreview {
    app: AppHandle,
    api: Arc<dyn LcuApiPort>,
    predictor: Arc<dyn AllyPredictionPort>,
    strategy: OnceLock<Arc<DraftPickStrategy>>,
    latest: Mutex<Option<Preview>>,
    busy: AtomicBool,
    /// A session that came in while busy; worked out once the current one is done.
    queued: Mutex<Option<Value>>,
}

impl PickPreview {
    pub fn new(
        app: AppHandle,
        api: Arc<dyn LcuApiPort>,
        predictor: Arc<dyn AllyPredictionPort>,
    ) -> Arc<Self> {
        Arc::new(Self {
            app,
            api,
            predictor,
            strategy: OnceLock::new(),
            latest: Mutex::new(None),
            busy: AtomicBool::new(false),
            queued: Mutex::new(None),
        })
    }

    /// The strategy the real pick uses, so the preview always agrees with it.
    pub fn attach(&self, strategy: Arc<DraftPickStrategy>) {
        let _ = self.strategy.set(strategy);
    }

    pub fn current(&self) -> Option<Preview> {
        self.latest.lock().unwrap().clone()
    }

    pub fn clear(&self) {
        *self.latest.lock().unwrap() = None;
        let _ = self.app.emit(EVENT, Option::<Preview>::None);
    }

    /// A champ select update: works the preview out again, one at a time, newest last.
    pub fn on_champ_select(self: &Arc<Self>, data: &Value) {
        *self.queued.lock().unwrap() = Some(data.clone());
        if self.busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let me = self.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                let next = me.queued.lock().unwrap().take();
                let Some(data) = next else { break };
                me.work_out(&data).await;
            }
            me.busy.store(false, Ordering::SeqCst);
            // one may have come in between the last take and the store
            let late = me.queued.lock().unwrap().take();
            if let Some(d) = late {
                me.on_champ_select(&d);
            }
        });
    }

    async fn work_out(&self, data: &Value) {
        let Some(strategy) = self.strategy.get() else {
            return;
        };
        let Ok(session) = serde_json::from_value::<ChampSelectSessionPayload>(data.clone()) else {
            return;
        };
        let Some(me) = session
            .myTeam
            .iter()
            .find(|p| p.cellId == session.localPlayerCellId)
        else {
            return;
        };
        let role = match me.assignedPosition.as_deref().map(str::to_lowercase) {
            Some(r) if !r.is_empty() => r,
            // blind pick and the like: no position, so no pool to show
            _ => {
                self.clear();
                return;
            }
        };
        let locked = session.actions.iter().flatten().any(|a| {
            a.action_type == "pick" && a.actorCellId == session.localPlayerCellId && a.completed
        });
        let req = BanPickRequest::from_session(&session, &role)
            .with_predicted(&session, self.predictor.as_ref())
            .with_support_said()
            .with_pickable(self.api.as_ref())
            .await;
        let e = strategy.evaluate(&req).await;
        let (support_read, support_pillars, support_champion) = match &e.read {
            SupportRead::Sure { pillar, champion } => {
                ("sure", vec![(pillar.name().to_string(), 1.0)], *champion)
            }
            SupportRead::Odds(odds) => (
                "odds",
                odds.iter()
                    .map(|(p, s)| (p.name().to_string(), *s))
                    .collect(),
                None,
            ),
            SupportRead::Unknown => ("unknown", Vec::new(), None),
        };
        let preview = Preview {
            role,
            support_read: support_read.into(),
            support_pillars,
            support_champion,
            candidates: e.candidates,
            pick: e.pick,
            ignored: e.ignored,
            locked,
        };
        *self.latest.lock().unwrap() = Some(preview.clone());
        let _ = self.app.emit(EVENT, Some(&preview));
    }
}
