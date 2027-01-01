pub mod adapters;
pub mod application;
pub mod domain;

use crate::application::dev_flag::DevFlag;
use crate::application::dodge_commands::*;
use crate::application::features::auto_pick_ban::pick_preview::PickPreview;
use crate::application::features::cursor::service::{folder as mouse_folder, MouseService};
use crate::application::features::dodge_timer::service::DodgeTimerService;
use crate::application::features::hud::service::HudService;
use crate::application::features::lobby_reveal::service::LobbyRevealService;
use crate::application::features::match_stats::service::MatchStatsService;
use crate::application::features::recorder::status::RecorderStatus;
use crate::application::features::replays::decode::Decoder;
use crate::application::features::replays::decoder_update::DecoderUpdater;
use crate::application::features::replays::service::{ReplayService, ReplaySubscriber};
use crate::application::features::review::service::ReviewService;
use crate::application::features::wad_swap::service::WadSwapService;
use crate::application::features::youtube::service::YouTubeService;
use crate::application::hud_commands::*;
use crate::application::league_lifetime_manager::LeagueLifetimeManager;
use crate::application::live_overlay_commands::{
    live_overlay_ready, live_overlay_send, live_overlay_start, live_overlay_stop, LiveOverlay,
};
use crate::application::lobby_reveal_commands::*;
use crate::application::log_commands::*;
use crate::application::match_stats_commands::*;
use crate::application::news_commands::*;
use crate::application::recorder_commands::*;
use crate::application::replay_commands::*;
use crate::application::replay_viewer::{
    self, viewer_before, viewer_choose, viewer_decode_new, viewer_decoder_update,
    viewer_file_server, viewer_heads, viewer_link_video, viewer_mouse, viewer_prepare,
    viewer_set_file_server, viewer_sounds, viewer_state, viewer_update_decoder, AppDecodeHost,
    AppUpdateHost, ViewerFiles,
};
use crate::application::review_commands::*;
use crate::application::support_pillar_commands::*;
use crate::application::tauri_commands::*;
use crate::application::wad_swap_commands::{
    wad_swap_game_skin, wad_swap_league_folder, wad_swap_set_game_skin, wad_swap_skins,
};
use crate::application::youtube_commands::*;
use crate::domain::feature_manager::FeatureManager;
use crate::domain::feature_registry::FeatureRegistry;
use crate::domain::item_build_manager::ItemBuildManager;
use crate::domain::item_catalog::ItemCatalog;
use crate::domain::match_stats_store::MatchStatsStore;
use crate::domain::ports::LeagueEventPublisherPort;
use crate::domain::rune_page_manager::RunePageManager;
use std::sync::Arc;
use tauri::Manager;
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use tauri_plugin_log::{Target, TargetKind};
use tauri_plugin_store::StoreExt;

use crate::domain::ingame_event_publisher::IngameEventPublisher;
use crate::domain::league_event_publisher::LeagueEventPublisher;

use crate::adapters::outbound::data_dragon_api::DataDragonApiAdapter;
use crate::adapters::outbound::data_dragon_champion_resolver::DataDragonChampionResolver;
use crate::adapters::outbound::jsonl_log_writer::JsonlLogWriter;
use crate::adapters::outbound::lcu_api::LcuApiAdapter;
use crate::adapters::outbound::league_lockfile_reader::LeagueLockfileReader;
use crate::adapters::outbound::log_feed::LogFeed;
use crate::adapters::outbound::tauri_log_publisher::TauriLogPublisherAdapter;

use crate::adapters::inbound::league_lockfile_provider::LeagueLockfileProvider;
use crate::domain::delay_state::DelayState;
use crate::domain::ports::LockfilePort;

/// The settings store, in the app's data folder (tauri-plugin-store resolves relative paths
/// against `BaseDirectory::AppData`).
pub(crate) const SETTINGS_STORE: &str = "overseer.json";
/// What the settings store was called before; copied to `SETTINGS_STORE` once, then left alone.
const LEGACY_SETTINGS_STORE: &str = "overseer-test.json";

fn init_core() -> (Arc<LeagueEventPublisher>, Arc<IngameEventPublisher>) {
    let league_pub = Arc::new(LeagueEventPublisher::new());
    let ingame_pub = IngameEventPublisher::new();
    league_pub.subscribe(ingame_pub.clone());
    (league_pub, ingame_pub)
}

/// Copies the settings from the old store file when the new one doesn't exist yet. The old
/// file is kept, so going back to an older build still finds its settings.
fn migrate_settings_store(app: &tauri::AppHandle) {
    let (Ok(new), Ok(old)) = (
        tauri_plugin_store::resolve_store_path(app, SETTINGS_STORE),
        tauri_plugin_store::resolve_store_path(app, LEGACY_SETTINGS_STORE),
    ) else {
        return;
    };
    if new.exists() || !old.exists() {
        return;
    }
    match std::fs::copy(&old, &new) {
        Ok(_) => log::info!("settings: copied {} to {}", old.display(), new.display()),
        Err(e) => log::error!(
            "settings: could not copy {} to {}: {e}",
            old.display(),
            new.display()
        ),
    }
}

/// Builds the services and hands them to Tauri. Without an LCU client nothing works, so if it
/// can't be made, say so in a dialog and exit once it is closed instead of panicking.
fn setup_services(
    app: &mut tauri::App,
    league_pub: Arc<LeagueEventPublisher>,
    ingame_pub: Arc<IngameEventPublisher>,
) -> Result<(), Box<dyn std::error::Error>> {
    let lockfile: Arc<dyn LockfilePort> = Arc::new(LeagueLockfileProvider::new(None));
    let lcu_api: Arc<dyn domain::ports::LcuApiPort> = match LcuApiAdapter::new(lockfile) {
        Ok(api) => Arc::new(api),
        Err(e) => {
            log::error!("could not create the League client connection: {e:#}");
            let handle = app.handle().clone();
            app.dialog()
                .message(format!(
                    "Overseer could not set up its connection to the League client and has to close.\n\n{e:#}"
                ))
                .title("Overseer")
                .kind(MessageDialogKind::Error)
                .show(move |_| handle.exit(1));
            return Ok(());
        }
    };

    app.manage(application::dodge_mouse::keeper(app.handle()));
    let lifetime = Arc::new(LeagueLifetimeManager::new(league_pub.clone()));
    app.manage(lifetime.clone());
    let is_dev = cfg!(debug_assertions);
    app.manage(DevFlag { is_dev });

    tauri::async_runtime::spawn({
        let lm = lifetime.clone();
        async move { lm.run().await }
    });

    ingame_pub.clone().start();

    migrate_settings_store(app.handle());
    let in_use = tauri_plugin_store::resolve_store_path(app.handle(), SETTINGS_STORE)
        .is_ok_and(|p| p.exists());
    app.manage(InUse(in_use));
    let store = app.store(SETTINGS_STORE)?;
    let rpm = Arc::new(RunePageManager::new(store.clone()));
    let ibm = Arc::new(ItemBuildManager::new(store.clone()));
    let delay = Arc::new(DelayState::new());
    let dd_api = Arc::new(DataDragonApiAdapter::new());
    let dd_api_for_items: Arc<dyn domain::ports::DataDragonApiPort> = dd_api.clone();
    let resolver = DataDragonChampionResolver::new(dd_api.clone());
    let log_feed = Arc::new(LogFeed::default());
    let log_pub = TauriLogPublisherAdapter::new(
        app.handle().clone(),
        JsonlLogWriter::start(app.path().app_data_dir()?.join("logs")),
        log_feed.clone(),
    );
    let recorder_status = Arc::new(RecorderStatus::new());
    let match_stats = MatchStatsService::new(
        lcu_api.clone(),
        Arc::new(MatchStatsStore::open(
            &app.path().app_data_dir()?.join("match-stats.db"),
        )?),
    );

    // Every own game's replay, by itself; the switch is the one on the Game Recorder page.
    let replays = ReplayService::new(
        lcu_api.clone(),
        match_stats.store().clone(),
        Box::new(AppReplayHost {
            app: app.handle().clone(),
            settings: store.clone(),
            folder: app.path().app_data_dir()?.join("replays"),
        }),
        &crate::application::features::recorder::replay::REQUESTS,
    );
    app.manage(replays.clone());
    league_pub.subscribe(Arc::new(ReplaySubscriber(replays.clone())));
    tauri::async_runtime::spawn(replays.run());

    let viewer_files =
        ViewerFiles::new(store.clone(), app.path().app_data_dir()?.join("replays-3d"));
    app.manage(viewer_files.clone());
    let decoder_updater = DecoderUpdater::new(Box::new(AppUpdateHost {
        files: viewer_files.clone(),
        recorder: recorder_status.clone(),
    }));
    app.manage(decoder_updater.clone());
    app.manage(application::features::replays::fetched::Fetched::default());
    decoder_updater.start(false);
    tauri::async_runtime::spawn(decoder_updater.clone().keep_asking());
    app.manage(match_stats.store().clone());
    let decoder = Decoder::new(Box::new(AppDecodeHost {
        files: viewer_files,
        store: match_stats.store().clone(),
        updater: decoder_updater,
        recorder: recorder_status.clone(),
    }));
    app.manage(decoder.clone());
    app.manage(application::viewer_whatif::Newest::default());
    tauri::async_runtime::spawn(decoder.run());

    let youtube = YouTubeService::new(
        &app.path().app_data_dir()?,
        store.clone(),
        recorder_status.clone(),
        match_stats.store().clone(),
        Arc::new(DataDragonChampionResolver::new(dd_api.clone())),
        lcu_api.clone(),
    );

    let dodge_timer = DodgeTimerService::new(lcu_api.clone(), store.clone());
    let hud_champions = Arc::new(resolver.clone());
    let hud = HudService::new(
        app.handle().clone(),
        app.path().app_data_dir()?.join("hud-notes.json"),
        hud_champions.clone(),
        hud_champions,
    );

    let review = ReviewService::new(
        app.handle().clone(),
        lcu_api.clone(),
        app.path().app_data_dir()?.join("reviews.json"),
    );

    // The Riot Client's own API, for the champ select chat room's members.
    #[cfg(windows)]
    let riot_client_lockfile = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_default()
        .join("Riot Games/Riot Client/Config/lockfile");
    #[cfg(not(windows))]
    let riot_client_lockfile = dirs::home_dir()
        .unwrap_or_default()
        .join("Library/Application Support/Riot Games/Riot Client/Config/lockfile");
    let riot_client_api = Arc::new(LcuApiAdapter::new(Arc::new(LeagueLockfileReader::new(
        Some(riot_client_lockfile),
    )))?);
    let lobby_reveal =
        LobbyRevealService::new(app.handle().clone(), lcu_api.clone(), riot_client_api);

    let pick_preview =
        PickPreview::new(app.handle().clone(), lcu_api.clone(), lobby_reveal.clone());

    let wad_swap = WadSwapService::new(
        app.path().app_data_dir()?.join("wad-swap.json"),
        lcu_api.clone(),
    );

    // Off until its switch on the Game Recorder page is on; the Recorder itself may be off.
    let mouse = MouseService::new(
        Box::new({
            let store = store.clone();
            move || recorder_mouse_wanted(&store)
        }),
        mouse_folder(&app.path().app_data_dir()?),
        lcu_api.clone(),
        wad_swap.clone(),
    );
    app.manage(mouse.clone());
    tauri::async_runtime::spawn(mouse.run());

    let registry = FeatureRegistry::new(
        league_pub.clone(),
        ingame_pub.clone(),
        log_pub.clone(),
        lcu_api.clone(),
        dd_api.clone(),
        delay.clone(),
        rpm.clone(),
        ibm.clone(),
        recorder_status.clone(),
        match_stats.clone(),
        youtube.clone(),
        dodge_timer.clone(),
        hud.clone(),
        review.clone(),
        lobby_reveal.clone(),
        pick_preview.clone(),
        wad_swap.clone(),
    );

    let feature_manager = Arc::new(FeatureManager::new(registry, store.clone()));

    app.manage(log_pub);
    app.manage(log_feed);
    app.manage(feature_manager);
    app.manage(league_pub);
    app.manage(ingame_pub);
    app.manage(delay);
    app.manage(dd_api);
    app.manage(resolver);
    app.manage(rpm);
    app.manage(ibm);
    app.manage(recorder_status);
    app.manage(match_stats);
    app.manage(youtube);
    app.manage(LiveOverlay::default());
    app.manage(dodge_timer);
    app.manage(hud);
    app.manage(review);
    app.manage(lobby_reveal);
    app.manage(pick_preview);
    app.manage(wad_swap);
    app.manage(ItemCatalog::new(dd_api_for_items));

    Ok(())
}

/// What is new in every version. src/main.rs brings it, so that this library stays the same if nothing else changed.
pub struct Version {
    pub number: &'static str,
    /// news.json, written by `overseer-news` when a release is built; empty in a build from source
    pub news: &'static str,
    /// decoder.json
    pub decoder: &'static str,
}

static VERSION: std::sync::OnceLock<Version> = std::sync::OnceLock::new();

fn version() -> &'static Version {
    #[cfg(test)]
    return VERSION.get_or_init(|| Version {
        number: "0.0.1",
        news: include_str!("../news.json"),
        decoder: include_str!("../decoder.json"),
    });
    #[cfg(not(test))]
    VERSION.get().expect("run() sets it before all else")
}

/// What stays in Overseer's log file (`overseer.log` in its log folder, begun anew once it is over a
/// megabyte): the messages of the recorder, of its process, of the skins
/// and of older games that are made again. None names a player or a game.
fn kept_in_file(target: &str) -> bool {
    let part = target.split_once("::features::").map(|(_, part)| part);
    let recorder = ["session", "session::obs", "keeper", "worker"];
    part.is_some_and(|p| match p.split_once("::") {
        Some(("recorder", part)) => recorder.contains(&part),
        Some(("wad_swap", _)) => true,
        Some(("replays", part)) => part == "made",
        _ => false,
    })
}

/// The user's own folder is often named after them, so messages say `~` for it.
fn without_home(message: &str, home: &str) -> String {
    if home.len() < 4 {
        return message.into();
    }
    // (as `{:?}` writes it, as it is, and with the other slashes)
    let forms = [
        home.replace('\\', "\\\\"),
        home.into(),
        home.replace('\\', "/"),
    ];
    (forms.iter()).fold(message.into(), |said: String, form| said.replace(form, "~"))
}

pub fn run(context: tauri::Context, version: Version) {
    let _ = VERSION.set(version);
    let (league_pub, ingame_pub) = init_core();
    let home = dirs::home_dir().unwrap_or_default().display().to_string();

    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_log::Builder::new()
                .targets([
                    Target::new(TargetKind::Stdout),
                    Target::new(TargetKind::Webview),
                    Target::new(TargetKind::LogDir {
                        file_name: Some("overseer".into()),
                    })
                    .filter(|line| kept_in_file(line.target())),
                ])
                .max_file_size(1_000_000)
                .format(move |out, message, line| {
                    let at = chrono::Local::now().format("[%Y-%m-%d][%H:%M:%S]");
                    let said = without_home(&message.to_string(), &home);
                    let (target, level) = (line.target(), line.level());
                    out.finish(format_args!("{at}[{level}][{target}] {said}"))
                })
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol(replay_viewer::SCHEME, replay_viewer::serve)
        .invoke_handler(tauri::generate_handler![
            list_features,
            enable_feature,
            disable_feature,
            get_feature_settings,
            set_feature_setting,
            list_champions,
            wad_swap_skins,
            wad_swap_league_folder,
            wad_swap_game_skin,
            wad_swap_set_game_skin,
            save_rune_page,
            list_rune_pages,
            delete_rune_page,
            list_item_builds,
            save_item_build,
            delete_item_build,
            list_items,
            check_update,
            install_update,
            get_current_version,
            get_news,
            news_seen,
            get_update_channel,
            set_update_channel,
            recorder_status,
            recorder_default_folder,
            recorder_mouse_trouble,
            recorder_mouse_keys_trouble,
            reveal_in_explorer,
            replay_trouble,
            replay_retry,
            application::dodge_trainer::dodge_screen,
            application::dodge_mouse::dodge_mouse,
            application::dodge_trainer::dodge_chroma,
            application::dodge_trainer::dodge_chromas,
            viewer_state,
            viewer_heads,
            viewer_before,
            viewer_mouse,
            viewer_sounds,
            viewer_file_server,
            viewer_set_file_server,
            application::viewer_whatif::viewer_what_if,
            application::viewer_whatif::viewer_stats,
            viewer_choose,
            viewer_decode_new,
            viewer_decoder_update,
            viewer_update_decoder,
            viewer_link_video,
            viewer_prepare,
            open_log_folder,
            log_feed_open,
            log_feed_close,
            log_feed_clear,
            default_pick_conditions,
            list_match_stats,
            my_tier,
            import_match_history,
            delete_match_stat,
            youtube_status,
            youtube_add_review,
            youtube_save_client,
            youtube_save_riot_key,
            youtube_sign_in,
            youtube_sign_out,
            youtube_recordings,
            youtube_upload,
            youtube_play,
            youtube_check_uploads,
            allow_video,
            youtube_cleanup_preview,
            youtube_cleanup,
            youtube_retry,
            youtube_retry_all,
            youtube_upload_notes,
            youtube_reupload,
            youtube_edit_locally,
            youtube_video_source,
            review_overlay,
            live_overlay_ready,
            live_overlay_start,
            live_overlay_send,
            live_overlay_stop,
            youtube_rebuild_details,
            youtube_remove,
            dodge_timer_status,
            dodge_timer_add,
            dodge_timer_remove,
            hud_notes_names,
            hud_current,
            hud_matchup,
            hud_in_game_panel,
            hud_set_in_game_panel,
            hud_cards_for,
            hud_dry_run,
            hud_hide,
            hud_panel_place,
            hud_set_panel_place,
            review_book,
            review_save,
            application::review_dictate::review_dictate_fill,
            application::review_dictate::dictation_start,
            application::speech::review_speech_transcribe,
            review_set_objective,
            lobby_reveal_current,
            lobby_reveal_refresh,
            champ_select_current,
            set_support_pillar,
            get_support_pillar,
            pick_preview_current,
            support_pillar_lists
        ])
        .on_page_load(|page, load| {
            // (a page that is loaded anew can't let the mouse go any more)
            if load.event() == tauri::webview::PageLoadEvent::Started {
                application::dodge_mouse::gone(page.app_handle(), page.label());
            }
        })
        .setup(move |app| setup_services(app, league_pub, ingame_pub))
        .build(context)
        .expect("error while building overseer")
        .run(|app, event| {
            // (also when the page hangs and can't do it itself)
            if let tauri::RunEvent::WindowEvent {
                label,
                event: tauri::WindowEvent::Focused(false),
                ..
            } = &event
            {
                application::dodge_mouse::gone(app, label);
            }
            // The pop-out video and replay belong to the main window: they go when it does.
            if let tauri::RunEvent::WindowEvent {
                label,
                event: tauri::WindowEvent::Destroyed,
                ..
            } = &event
            {
                application::dodge_mouse::gone(app, label);
                if label == "main" {
                    for label in ["player", "replay", "dodge"] {
                        if let Some(popped) = app.get_webview_window(label) {
                            let _ = popped.destroy();
                        }
                    }
                }
            }
            // A recording cut off by closing overseer would be unplayable: finish it first.
            if let tauri::RunEvent::ExitRequested { api, .. } = event {
                let Some(status) = app
                    .try_state::<Arc<RecorderStatus>>()
                    .map(|s| s.inner().clone())
                else {
                    return;
                };
                if status.busy() && !status.exiting() {
                    api.prevent_exit();
                    status.request_exit();
                    log::info!("recorder: saving the recording before exiting");
                    let app = app.clone();
                    std::thread::spawn(move || {
                        let deadline =
                            std::time::Instant::now() + std::time::Duration::from_secs(120);
                        while status.busy() && std::time::Instant::now() < deadline {
                            std::thread::sleep(std::time::Duration::from_millis(250));
                        }
                        app.exit(0);
                    });
                }
            }
        });
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_recorder_and_the_skins_write_into_the_log_file() {
        use super::kept_in_file;
        let at = |module: &str| {
            let here = module_path!().trim_end_matches("::tests");
            format!("{here}::application::features::{module}")
        };
        let kept = [
            &at("recorder::session"),
            &at("recorder::session::obs"),
            &at("wad_swap::service"),
            &at("wad_swap::swap"),
            &at("wad_swap::skins::builder"),
            &at("replays::made"),
        ];
        assert!(kept.iter().all(|t| kept_in_file(t)));
        let others = [
            &at("recorder::replay"),
            &at("replays::decode"),
            &at("youtube::service"),
            "webview",
        ];
        assert!(!others.iter().any(|t| kept_in_file(t)));
    }

    #[test]
    fn the_log_does_not_say_whose_computer_it_is() {
        let home = r"C:\Users\Ann";
        for said in [
            r"no C:\Users\Ann\a.mp4",
            "no C:/Users/Ann/a.mp4",
            r#"no "C:\\Users\\Ann\\a.mp4""#,
        ] {
            let kept = super::without_home(said, home);
            assert!(!kept.contains("Ann") && kept.contains('~'), "{kept}");
        }
        assert_eq!(super::without_home("a/b", "/"), "a/b");
    }

    /// Nightlies are built with a patched Tauri (`.github/boxed-tauri.sh`). With another version of it somebody has to look first
    /// whether the patch is still right, and then name it after that version.
    #[test]
    fn the_patch_is_for_the_tauri_in_use() {
        let lock = include_str!("../Cargo.lock").replace('\r', "");
        let (_, tauri) = lock.split_once("\nname = \"tauri\"\nversion = \"").unwrap();
        let version = tauri.split('"').next().unwrap();
        let patches: Vec<_> = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../patches"))
            .unwrap()
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(patches, [format!("tauri-{version}.patch")]);
    }
}
