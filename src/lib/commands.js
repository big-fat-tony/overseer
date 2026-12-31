import { invoke } from "@tauri-apps/api/core";

export function listFeatures() {
    return invoke("list_features");
}

export function enableFeature(id) {
    return invoke("enable_feature", { id });
}

export function disableFeature(id) {
    return invoke("disable_feature", { id });
}

export function getFeatureSettings(id) {
    return invoke("get_feature_settings", { featureId: id });
}

export function setFeatureSetting(id, key, value) {
    return invoke("set_feature_setting", {
        featureId: id,
        key,
        value
    });
}

/** The folders of the 3D viewer and the decoded games there. */
export function viewerState() {
    return invoke("viewer_state");
}

/** How large the game's picture and cursor are and how loud it is: { width, height, windowed, volume, cursor, keys }, or null when League is not found. */
export function dodgeScreen() {
    return invoke("dodge_screen");
}

/** Whether the mouse is to stay in this window. The app lets it go by itself when it doesn't hear `true` again for two seconds. */
export function dodgeMouse(/** @type {boolean} */ hold) {
    return invoke("dodge_mouse", { hold });
}

/** Puts the list of chromas where the dodge trainer reads it. Quick, and fetches nothing. */
export function dodgeChromas() {
    return invoke("dodge_chromas");
}

/** Gets the file of one chroma for the dodge trainer ("ashe", 24), if it is not here. What it throws is a line for the player. */
export function dodgeChroma(/** @type {string} */ champion, /** @type {number} */ skin) {
    return invoke("dodge_chroma", { champion, skin });
}

/** Patch, length and champions of these decoded games. */
export function viewerHeads(games) {
    return invoke("viewer_heads", { games });
}

/** Gets League's sounds for these champions (["ashe", "flash"]), if they are not here: the names in the pack of those that are here afterwards (["sound/ashe.ova"]). Can take a while, and gets nothing during a game. */
export function viewerSounds(/** @type {string[]} */ champions) {
    return invoke("viewer_sounds", { champions });
}

/** The coach's notes in the user's own games before this one: per game, oldest first, [name, good, bad]. */
export function viewerBefore(gameId) {
    return invoke("viewer_before", { gameId });
}

/** Where the user's mouse was in this game, as Overseer saved it: the viewer reads it. Empty: it was not saved. */
export async function viewerMouse(/** @type {number} */ gameId) {
    return new Uint8Array(await invoke("viewer_mouse", { gameId }));
}

/** A fight of a decoded game once more with what was clicked in it: the answer for the viewer's `setAnswer`. */
export function viewerWhatIf(/** @type {number} */ gameId, /** @type {number} */ at, /** @type {string[]} */ clicks) {
    return invoke("viewer_what_if", { gameId, at, clicks });
}

/** Everybody's exact stats in a game that was decoded before its file had them: for the viewer's `setStats`. */
export function viewerStats(/** @type {number} */ gameId) {
    return invoke("viewer_stats", { gameId });
}

/** Makes a game ready for the 3D viewer: how far it is, or what is in the way (`state`). */
export function viewerPrepare(gameId, again = false) {
    return invoke("viewer_prepare", { gameId, again });
}

/** Chooses a folder or the decoder. `what`: games, models or decoder; null: what is found by itself. */
export function viewerChoose(what, path) {
    return invoke("viewer_choose", { what, path });
}

/** Whether new replays are decoded by themselves. */
export function viewerDecodeNew(on) {
    return invoke("viewer_decode_new", { on });
}

/** How the update of the decoder is going; null: it is the right one. */
export function viewerDecoderUpdate() {
    return invoke("viewer_decoder_update");
}

/** Updates the decoder, or tries again. */
export function viewerUpdateDecoder() {
    return invoke("viewer_update_decoder");
}

/** The user's own server for the viewer's files. null: the decoder can use none.
 * @returns {Promise<import("$lib/review/fileServer.js").FileServer>} */
export function viewerFileServer() {
    return invoke("viewer_file_server")
}

/** Another address, "" for none. `password`: for this address alone; null: the one that it has stays. */
export function viewerSetFileServer(/** @type {string} */ address, /** @type {string | null} */ password) {
    return invoke("viewer_set_file_server", { address, password })
}

/** Remembers which game a recording shows. */
export function viewerLinkVideo(path, gameId) {
    return invoke("viewer_link_video", { path, gameId });
}

export function listChampions() {
    return invoke("list_champions");
}

export function saveRunePage(page) {
    return invoke("save_rune_page", { page });
}

export function listRunePages() {
    return invoke("list_rune_pages");
}

export function deleteRunePage(id) {
    return invoke("delete_rune_page", { id });
}

export function listItemBuilds() {
    return invoke("list_item_builds");
}

export function saveItemBuild(build) {
    return invoke("save_item_build", { build });
}

export function deleteItemBuild(id) {
    return invoke("delete_item_build", { id });
}

export function listItems() {
    return invoke("list_items");
}

export function recorderStatus() {
    return invoke("recorder_status");
}

/** Why the last game's mouse was not saved, or null. */
export function recorderMouseTrouble() {
    return invoke("recorder_mouse_trouble");
}

/** Why some of the camera's keys were not saved in the last game, or null. */
export function recorderMouseKeysTrouble() {
    return invoke("recorder_mouse_keys_trouble");
}

/** Why replays aren't being saved ({ kind, folder, retryAt }), or null. */
export function replayTrouble() {
    return invoke("replay_trouble");
}

export function replayRetry() {
    return invoke("replay_retry");
}

export function recorderDefaultFolder() {
    return invoke("recorder_default_folder");
}

export function revealInExplorer(path) {
    return invoke("reveal_in_explorer", { path });
}

/** The user's tier ("GOLD"), solo queue's or else flex's; "" while unranked. Without the client the last one known. */
export function myTier() {
    return invoke("my_tier");
}

export function listMatchStats() {
    return invoke("list_match_stats");
}

export function importMatchHistory() {
    return invoke("import_match_history");
}

export function deleteMatchStat(gameId) {
    return invoke("delete_match_stat", { gameId });
}

/** A finished review onto the recording's YouTube video: { kind, detail }. */
export function youtubeAddReview(path, review) {
    return invoke("youtube_add_review", { path, review });
}

export function youtubeStatus() {
    return invoke("youtube_status");
}

export function youtubeSaveClient(clientId, clientSecret) {
    return invoke("youtube_save_client", { clientId, clientSecret });
}

export function youtubeSaveRiotKey(key) {
    return invoke("youtube_save_riot_key", { key });
}

export function youtubeSignIn() {
    return invoke("youtube_sign_in");
}

export function youtubeSignOut() {
    return invoke("youtube_sign_out");
}

export function youtubeRecordings() {
    return invoke("youtube_recordings");
}

export function youtubeUpload(path) {
    return invoke("youtube_upload", { path });
}

export function youtubePlay(path) {
    return invoke("youtube_play", { path });
}

export function youtubeCheckUploads() {
    return invoke("youtube_check_uploads");
}

export function youtubeCleanupPreview() {
    return invoke("youtube_cleanup_preview");
}

export function youtubeCleanup(paths) {
    return invoke("youtube_cleanup", { paths });
}

export function youtubeReupload(path) {
    return invoke("youtube_reupload", { path });
}

/** `anyway`: the user's yes to what the row asked. */
export function youtubeRetry(path, anyway = false) {
    return invoke("youtube_retry", { path, anyway });
}

export function youtubeRetryAll() {
    return invoke("youtube_retry_all");
}

/** What each upload that is not done says: [{ path, kind, label, why, question, all }]. */
export function youtubeUploadNotes() {
    return invoke("youtube_upload_notes");
}

export function youtubeRemove(path) {
    return invoke("youtube_remove", { path });
}

export function youtubeEditLocally(path) {
    return invoke("youtube_edit_locally", { path });
}

export function allowVideo(path) {
    return invoke("allow_video", { path });
}

/**
 * Where a recording plays from: `{kind: "file"}`, or once the file is gone
 * `{kind: "youTube", links: {video, audio, height}, shift}` (streamed with yt-dlp).
 * @returns {Promise<any>}
 */
export function youtubeVideoSource(path) {
    return invoke("youtube_video_source", { path });
}

/** A recording's review overlay file (`<name>.overlay.json` beside it) as text, or null. */
export function reviewOverlay(path) {
    return invoke("review_overlay", { path });
}

/** Whether the models of the live overlay are on this computer; they are not part of Overseer. */
export function liveOverlayReady() {
    return invoke("live_overlay_ready");
}

/** Start the live overlay analysis of a recording from `start` seconds; its lines come as `live-overlay` events tagged with `run`. */
export function liveOverlayStart(path, start, run = 0) {
    return invoke("live_overlay_start", { path, start, run });
}

/** Tell the live analysis where the video is (`playhead`) or to start over from there (`seek`). */
export function liveOverlaySend(path, cmd, t) {
    return invoke("live_overlay_send", { path, cmd, t });
}

/** Stop the live analysis of a recording. */
export function liveOverlayStop(path) {
    return invoke("live_overlay_stop", { path });
}

/** Rebuild a recording's missing game details (chapters) from the League client; resolves to the chapter count. */
export function youtubeRebuildDetails(path) {
    return invoke("youtube_rebuild_details", { path });
}

export function dodgeTimerStatus() {
    return invoke("dodge_timer_status");
}

export function dodgeTimerAdd(puuid = null, name = null, queueId = null) {
    return invoke("dodge_timer_add", { puuid, name, queueId });
}

export function dodgeTimerRemove(puuid, at) {
    return invoke("dodge_timer_remove", { puuid, at });
}

export function lobbyRevealCurrent() {
    return invoke("lobby_reveal_current");
}

export function lobbyRevealRefresh() {
    return invoke("lobby_reveal_refresh");
}

/** The last champ select session, trimmed: teams, bans, actions, timer. Updates: `champ-select`. */
export function champSelectCurrent() {
    return invoke("champ_select_current");
}

/** A log page opened: its entries so far, oldest first; new ones come as `log-entry` until closed. */
export function logFeedOpen(source) {
    return invoke("log_feed_open", { source });
}

export function logFeedClose(source) {
    return invoke("log_feed_close", { source });
}

export function logFeedClear() {
    return invoke("log_feed_clear");
}

export function openLogFolder() {
    return invoke("open_log_folder");
}

export function defaultPickConditions() {
    return invoke("default_pick_conditions");
}

export function hudNotesNames() {
    return invoke("hud_notes_names");
}

export function hudCurrent() {
    return invoke("hud_current");
}

/** The HUD notes for a bot lane, for a recording being watched. */
export function hudCardsFor(own, allySupport, enemyAdc, enemySupport) {
    return invoke("hud_cards_for", { own, allySupport, enemyAdc, enemySupport });
}

export function hudDryRun(own, allySupport, enemyAdc, enemySupport, phase) {
    return invoke("hud_dry_run", { own, allySupport, enemyAdc, enemySupport, phase });
}

export function hudHide() {
    return invoke("hud_hide");
}

/** @returns {Promise<{x: number, y: number, width: number, height: number} | null>} */
export function hudPanelPlace() {
    return invoke("hud_panel_place");
}

/** @param {{x: number, y: number, width: number, height: number} | null} place */
export function hudSetPanelPlace(place) {
    return invoke("hud_set_panel_place", { place });
}

/** { pending: gameId[], reminded: gameId[] (of those), objective, pastObjectives, reviews, blockQueue } */
export function reviewBook() {
    return invoke("review_book");
}

/** Saves a review; with `doneAt` set it's finished and the game is no longer due. */
export function reviewSave(review) {
    return invoke("review_save", { reviewData: review });
}

/** `objective`: { text, untilMin, setAt } or null to clear it. */
export function reviewSetObjective(objective) {
    return invoke("review_set_objective", { objective });
}

/** Supports each pillar lists by name, as [name, "engage" | "enchanter"][]; others are "other". */
export function supportPillarLists() {
    return invoke("support_pillar_lists")
}

/** This champ select's bot lane matchup so far (notes cards and `lane`); null outside one. */
export function hudMatchup() {
    return invoke("hud_matchup");
}

/** Whether the HUD notes stay up in game (side panel), or only on the loading screen. */
export function hudInGamePanel() {
    return invoke("hud_in_game_panel");
}

/** @param {boolean} on */
export function hudSetInGamePanel(on) {
    return invoke("hud_set_in_game_panel", { on });
}

/**
 * Transcribes a piece of the player's talk with Whisper on this PC.
 * @param {Uint8Array} pcm 16-bit mono 16 kHz PCM
 * @param {string} prompt names to prime the spelling with (the game's champions)
 * @returns {Promise<{start: number, end: number, text: string}[]>}
 */
export function reviewSpeechTranscribe(pcm, prompt) {
    return invoke("review_speech_transcribe", pcm, { headers: { "x-prompt": encodeURIComponent(prompt ?? "") } });
}

/** Claude's answer (text) to a review-filling prompt. */
export function reviewDictateFill(prompt) {
    return invoke("review_dictate_fill", { prompt });
}

/** The skins of a champion Skins can make from the game's files (chromas included):
 *  [{ id, name, chromaOf, colors, image }]; a chroma has `chromaOf` (its skin's id), `colors`
 *  and `image` (a picture of it, when known). */
export function wadSwapSkins(championId) {
    return invoke("wad_swap_skins", { championId });
}

/** The skin that goes in for a champion this game: { skinId, gear, overridden }; `overridden`
 *  when it was chosen in champ select for this game only. */
export function wadSwapGameSkin(championId) {
    return invoke("wad_swap_game_skin", { championId });
}

/** A skin (and gear) for this game only; a null skin puts the usual one back. */
export function wadSwapSetGameSkin(championId, skinId, gear) {
    return invoke("wad_swap_set_game_skin", { championId, skinId, gear });
}

/** The League install Skins uses (found by itself or set by hand), or null when none was found. */
export function wadSwapLeagueFolder() {
    return invoke("wad_swap_league_folder");
}
