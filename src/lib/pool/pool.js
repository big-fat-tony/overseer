// The champion pool: which champions it holds, your record on each, and how they cover the four
// lane types.

import {
    getFeatureSettings, defaultPickConditions, listMatchStats, listChampions, listRunePages, listItemBuilds,
    youtubeRecordings,
} from "$lib/commands.js"
import { championKey } from "$lib/championArt.js"
import { LANES, DEFAULT_LANE_SCORES } from "./lanes.js"

/** The pick list the pool is: AutoPickBan's bottom role. */
export const POOL_ROLE = "bottom"
/** Champions taken from Match Stats when the pick list is empty. */
const PLAYED_POOL_SIZE = 3

/**
 * Everything the pool pages read, loaded at once. Each source may fail on its own.
 * @param {{ withSetup?: boolean, withRecordings?: boolean }} [opts]
 */
export async function loadPool({ withSetup = false, withRecordings = false } = {}) {
    const [s, d, r, c, runes, items, videos] = await Promise.allSettled([
        getFeatureSettings("AutoPickBan"),
        defaultPickConditions(),
        listMatchStats(),
        listChampions(),
        withSetup ? listRunePages() : Promise.resolve([]),
        withSetup ? listItemBuilds() : Promise.resolve([]),
        withRecordings ? youtubeRecordings() : Promise.resolve([]),
    ])
    const ok = (/** @type {PromiseSettledResult<any>} */ p, /** @type {any} */ fallback) => (p.status === "fulfilled" && p.value != null ? p.value : fallback)

    const settings = ok(s, {})
    /** @type {Map<number, string>} */
    const names = new Map(ok(c, []).map((/** @type {[string, number]} */ [name, id]) => [id, name]))
    const records = ok(r, [])
        .filter((/** @type {any} */ g) => !g.remake)
        .sort((/** @type {any} */ a, /** @type {any} */ b) => b.playedAt - a.playedAt)

    const picks = settings.pickPreferences?.[POOL_ROLE] ?? []
    const pool = picks.length ? [...picks] : mostPlayed(records, names)

    // Lane scores: saved conditions replace the defaults as a whole (as in the Rust side); until
    // any are saved, the backend's defaults, else the JS copy of them.
    const saved = settings.pickConditions
    const defaults = ok(d, null)
    /** @type {Record<string, any> | null} */
    let conditions = null
    if (saved) conditions = saved[POOL_ROLE] ?? {}
    else if (defaults) conditions = defaults[POOL_ROLE] ?? {}
    /** @type {Record<string, Record<string, number>>} */
    const laneScores = {}
    for (const name of pool) {
        laneScores[name] = conditions ? conditions[name]?.lane ?? {} : DEFAULT_LANE_SCORES[name] ?? {}
    }

    return {
        pool,
        /** "picks": the bottom pick list; "played": most played bottom champions; "none". */
        poolSource: picks.length ? "picks" : pool.length ? "played" : "none",
        laneScores,
        /** "settings": saved draft conditions; "defaults": the backend's; "builtin": lanes.js. */
        laneSource: saved ? "settings" : defaults ? "defaults" : "builtin",
        settings,
        records,
        names,
        runePages: ok(runes, []),
        itemBuilds: ok(items, []),
        recordings: ok(videos, []),
    }
}

/** The champions most played as bottom, most first. */
function mostPlayed(/** @type {any[]} */ records, /** @type {Map<number, string>} */ names) {
    /** @type {Map<string, number>} */
    const counts = new Map()
    for (const g of records) {
        if (g.position !== "BOTTOM") continue
        const name = names.get(g.me.championId)
        if (name) counts.set(name, (counts.get(name) ?? 0) + 1)
    }
    return [...counts.entries()].sort((a, b) => b[1] - a[1]).slice(0, PLAYED_POOL_SIZE).map(([n]) => n)
}

/** The games played on a champion, newest first (as loadPool sorts them). */
export function gamesOn(/** @type {any[]} */ records, /** @type {Map<number, string>} */ names, /** @type {string} */ champion) {
    return records.filter((g) => names.get(g.me.championId) === champion)
}

/**
 * Wins, losses, win rate (0-100, null without games), KDA over all games, CS per minute.
 * @param {any[]} games
 */
export function recordOf(games) {
    const wins = games.filter((g) => g.win).length
    let k = 0, d = 0, a = 0, cs = 0, minutes = 0
    for (const g of games) {
        k += g.me.kills
        d += g.me.deaths
        a += g.me.assists
        cs += g.me.cs
        minutes += (g.durationS ?? 0) / 60
    }
    return {
        games: games.length,
        wins,
        losses: games.length - wins,
        winRate: games.length ? (wins / games.length) * 100 : null,
        kda: games.length ? (k + a) / Math.max(1, d) : null,
        avg: games.length ? { kills: k / games.length, deaths: d / games.length, assists: a / games.length } : null,
        csPerMin: minutes > 0 ? cs / minutes : null,
    }
}

/**
 * The coverage grid: per lane type, each pool champion's score, the best one (only when it scores
 * above 0) and whether it's a gap (no champion above 0).
 * @param {string[]} pool
 * @param {Record<string, Record<string, number>>} laneScores
 */
export function coverage(pool, laneScores) {
    return LANES.map((lane) => {
        const scores = pool.map((champion) => ({ champion, value: laneScores[champion]?.[lane.key] ?? 0 }))
        const top = Math.max(...scores.map((s) => s.value), -Infinity)
        return {
            ...lane,
            scores,
            best: top > 0 ? scores.filter((s) => s.value === top).map((s) => s.champion) : [],
            gap: !(top > 0),
        }
    })
}

/** A champion's best and worst lane types, or null for each when all its scores are equal. */
export function bestWorstLanes(/** @type {Record<string, number>} */ scores) {
    const values = LANES.map((l) => ({ ...l, value: scores?.[l.key] ?? 0 }))
    const max = Math.max(...values.map((v) => v.value))
    const min = Math.min(...values.map((v) => v.value))
    if (max === min) return { best: null, worst: null }
    return { best: values.find((v) => v.value === max), worst: values.find((v) => v.value === min) }
}

/**
 * Your record with each ally support and against each enemy support. Match Stats records only
 * carry you and your lane opponent today; this reads `allySupport` / `enemySupport` (PlayerLine
 * shaped) if they're ever added, and returns empty lists until then.
 * @param {any[]} games
 * @param {Map<number, string>} names
 */
export function supportRecords(games, names) {
    const tally = (/** @type {"allySupport" | "enemySupport"} */ side) => {
        /** @type {Map<string, any[]>} */
        const by = new Map()
        for (const g of games) {
            const name = names.get(g[side]?.championId)
            if (!name) continue
            by.set(name, [...(by.get(name) ?? []), g])
        }
        return [...by.entries()]
            .map(([champion, gs]) => ({ champion, ...recordOf(gs) }))
            .sort((a, b) => b.games - a.games)
    }
    return { with: tally("allySupport"), against: tally("enemySupport") }
}

/** URL slug for a champion page: Data Dragon's key ("MissFortune"). */
export const championSlug = (/** @type {string} */ name) => championKey(name)

/** The champion a slug names, among the given names. */
export function championFromSlug(/** @type {string} */ slug, /** @type {Iterable<string>} */ candidates) {
    const s = String(slug ?? "").toLowerCase()
    for (const name of candidates) {
        if (championKey(name).toLowerCase() === s) return name
    }
    return null
}

/** Rune pages and item builds assigned to a champion. */
export const assignedTo = (/** @type {any[]} */ list, /** @type {string} */ champion) =>
    list.filter((x) => (x.champions ?? []).includes(champion))

/**
 * The pick/ban entries for a champion: each role it's a pick in (with its place) and the bans set
 * for when it's picked.
 * @param {any} settings AutoPickBan settings
 * @param {string} champion
 */
export function pickEntries(settings, champion) {
    const picks = settings?.pickPreferences ?? {}
    const banByPick = settings?.banByPick ?? {}
    return Object.entries(picks)
        .filter(([, list]) => Array.isArray(list) && list.includes(champion))
        .map(([role, list]) => ({
            role,
            place: list.indexOf(champion) + 1,
            of: list.length,
            bans: banByPick[role]?.[champion] ?? [],
        }))
}

export const pct = (/** @type {number | null} */ v) => (v == null ? "–" : `${Math.round(v)}%`)
export const signed = (/** @type {number} */ v) => (v > 0 ? `+${v}` : v < 0 ? `−${Math.abs(v)}` : "0")
