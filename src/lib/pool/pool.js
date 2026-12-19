// The champion pool: which champions it holds, your record on each, and their pick ratings.

import {
    getFeatureSettings, defaultPickConditions, listMatchStats, listChampions, listRunePages, listItemBuilds,
    youtubeRecordings,
} from "$lib/commands.js"
import { writable } from "svelte/store"
import { championKey } from "$lib/championArt.js"
import { mergeRatings, savedRatings } from "./ratings.js"

/** The roles a pool can be for, as Pick & ban names them. */
export const POOL_ROLES = ["top", "jungle", "mid", "bottom", "support"]
/** Match Stats' position for each role. */
const POSITION = { top: "TOP", jungle: "JUNGLE", mid: "MIDDLE", bottom: "BOTTOM", support: "UTILITY" }

/** The role the pool pages show, remembered between runs. */
export const poolRole = (() => {
    let start = "bottom"
    try {
        const saved = localStorage.getItem("pool.role")
        if (saved && POOL_ROLES.includes(saved)) start = saved
    } catch {}
    const store = writable(start)
    store.subscribe((r) => {
        try { localStorage.setItem("pool.role", r) } catch {}
    })
    return store
})()
/** Champions taken from Match Stats when the pick list is empty. */
const PLAYED_POOL_SIZE = 3

/**
 * Everything the pool pages read for one role, loaded at once. Each source may fail on its own.
 * @param {{ role?: string, withSetup?: boolean, withRecordings?: boolean }} [opts]
 */
export async function loadPool({ role = "bottom", withSetup = false, withRecordings = false } = {}) {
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

    const picks = settings.pickPreferences?.[role] ?? []
    const pool = picks.length ? [...picks] : mostPlayed(records, names, POSITION[role])

    // Ratings: saved champions replace their default entry, the rest keep the backend's defaults.
    const defaults = ok(d, null)
    const saved = savedRatings(settings.pickConditions?.[role])
    const ratings = mergeRatings(defaults?.[role], saved)

    return {
        role,
        pool,
        /** "picks": the role's pick list; "played": most played champions in the role; "none". */
        poolSource: picks.length ? "picks" : pool.length ? "played" : "none",
        /** Champion name -> Rating (defaults with the saved edits over them). */
        ratings,
        /** Pool champions whose rating is edited in the settings. */
        edited: pool.filter((name) => name in saved),
        /** False when the backend's defaults didn't load: only edited champions are rated. */
        hasDefaults: !!defaults,
        settings,
        records,
        names,
        runePages: ok(runes, []),
        itemBuilds: ok(items, []),
        recordings: ok(videos, []),
    }
}

/** The champions most played in a position (Match Stats' "BOTTOM"), most first. */
function mostPlayed(/** @type {any[]} */ records, /** @type {Map<number, string>} */ names, /** @type {string} */ position) {
    /** @type {Map<string, number>} */
    const counts = new Map()
    for (const g of records) {
        if (g.position !== position) continue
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
