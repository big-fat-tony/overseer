// The 3D viewer's page while a game is not ready yet: what `viewer_prepare` says, in words.

/** Where a game is watched again in 3D. Without a game id the page asks which game it is. */
export function replayUrl(/** @type {number | null | undefined} */ gameId, /** @type {{ video?: string, t?: number, speed?: number, play?: boolean }} */ { video, t, speed, play } = {}) {
    const q = new URLSearchParams()
    if (video) q.set("video", video)
    if (t && t > 0) q.set("t", String(Math.round(t * 10) / 10))
    if (speed && speed !== 1) q.set("speed", String(speed))
    if (play) q.set("play", "1")
    return `/review/${gameId || 0}/replay${q.size ? `?${q}` : ""}`
}

/** The other way round: what such an address asks for. `key` is another one for every other game, moment or recording. */
export function replayAsked(/** @type {URL} */ url, /** @type {string} */ gameId) {
    const q = url.searchParams
    return {
        gameId: Number(gameId) || 0, start: Number(q.get("t")) || 0, videoPath: q.get("video"),
        speed: Number(q.get("speed")) || 1, play: q.get("play") === "1", key: url.pathname + url.search,
    }
}

/** What the viewer is made with: the models and the map's ground only when they are there. `rank`: the user's tier, "" if there is none.
 * `pack`: the version of the models, so that what came since the last replay is read anew. `volume`: how loud the user's game is, 0 to 1, if that is known.
 * `cursor`: how large its cursor is, as its settings count that. */
export function viewerOptions(/** @type {{ modelsReady: boolean, modelsVersion?: string | null, mapReady: boolean }} */ files, /** @type {(path: string) => string} */ at, rank = "", /** @type {number | null | undefined} */ volume = undefined, /** @type {number | null | undefined} */ cursor = undefined) {
    return { assets: files.modelsReady ? at("models") : undefined, pack: (files.modelsReady && files.modelsVersion) || undefined, map: files.mapReady ? at("map11.ovmap") : undefined, keys: "page", rank, whatif: true, volume: volume ?? undefined, cursor: cursor ?? undefined }
}

/** Whose models the trainers and the replay show, for people. */
export const modelsInUse = (/** @type {{ modelsReady: boolean }} */ files) => (files.modelsReady ? "League's" : "Overseer's own")

const SERVERS = /** @type {Record<string, string>} */ ({
    EUW1: "EU West", EUN1: "EU Nordic & East", NA1: "North America", KR: "Korea", TR1: "Türkiye", BR1: "Brazil",
    OC1: "Oceania", JP1: "Japan", LA1: "Latin America North", LA2: "Latin America South", RU: "Russia", ME1: "Middle East",
})

/**
 * @typedef {{ title: string, text: string, busy: boolean, part?: number, wait?: boolean, again?: boolean, setup?: boolean }} Words
 * busy: work goes on by itself, `part` of it (0 to 1) done. wait: it goes on as soon as what the text asks for is done.
 * again: offer another try. setup: offer to choose the decoder.
 */

/** @returns {Words} */
export function wordsFor(/** @type {any} */ p, /** @type {number} */ now = Date.now()) {
    const pct = (/** @type {number} */ from, /** @type {number} */ to) => from + (to - from) * (p.part ?? 0)
    switch (p?.state) {
        case "downloading":
            return { title: "Downloading the replay", text: "The League client is getting it from Riot.", busy: true, part: pct(0, 0.3) }
        case "inLine":
            return { title: "Next in line", text: "It starts as soon as the decoder is free.", busy: true, part: 0.3 }
        case "decoding":
            return { title: "Decoding the replay", text: `${p.what}. It takes about half a minute.`, busy: true, part: pct(0.3, 1) }
        case "held": {
            const min = Math.max(1, Math.ceil((p.until - now) / 60000))
            const when = `The next try is in ${min} minute${min === 1 ? "" : "s"}, by itself.`
            return p.limited
                ? { title: "Riot's download limit", text: `Riot only allows a few replay downloads an hour. ${when}`, busy: false, wait: true }
                : { title: "The replay can't be saved", text: `The League client could not save the last replay. ${when}`, busy: false, wait: true }
        }
        case "playing":
            return { title: "After your game", text: "League is running, and preparing a replay would slow it down. It starts by itself when the game is over.", busy: false, wait: true }
        case "noClient":
            return { title: "Open the League client", text: "This game's replay isn't on this computer yet. Sign in to the account you played it on, and it downloads by itself.", busy: false, wait: true }
        case "otherServer":
            if (p.outdated && !p.server) {
                return {
                    title: "This game has to be decoded again",
                    text: "Its 3D file is in an old format, and this League account doesn't know the game. If you played it on another account, sign in to that one. Otherwise its replay is too old: Riot keeps replays for a short time, and only for the current patch.",
                    busy: false, wait: true,
                }
            }
            return {
                title: "Sign in to the other account",
                text: `This game was played on ${p.server ? SERVERS[p.server] ?? p.server : "another server or account"}. Sign in to that account in the League client, and the replay downloads by itself.`,
                busy: false, wait: true,
            }
        case "gone":
            if (p.outdated) return { title: "This game can't be decoded again", text: "Its 3D file is in an old format, and Riot no longer has the replay: replays are kept for a short time, and only for the current patch. It can't be watched in 3D any more.", busy: false, again: true }
            return { title: "This replay is gone", text: "Riot no longer has it: replays are kept for a short time, and only for the current patch. It can't be watched in 3D any more.", busy: false, again: true }
        case "noDecoder":
            return { title: "The decoder is missing", text: "The replay is here, but the program that turns it into a 3D game is not on this computer. It isn't part of Overseer.", busy: false, setup: true }
        case "failed":
            return { title: "The replay could not be decoded", text: p.why, busy: false, again: true }
        default:
            return { title: "Looking for the replay", text: "", busy: true, part: 0 }
    }
}

/** After how many milliseconds the page asks again; 0: not, what has failed stays so until the user wants another try. */
export function askAgainIn(/** @type {any} */ p) {
    if (["ready", "gone", "failed"].includes(p.state)) return 0
    return wordsFor(p).busy ? 700 : 3000
}
