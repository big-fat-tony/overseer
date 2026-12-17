// Finding recordings: one search box plus a few quick filters, over the rows the recordings
// command returns (each with the game summary in `info`).

import { queueName } from "$lib/stats/compute.js"

export const POSITION_LABELS = { TOP: "Top", JUNGLE: "Jungle", MIDDLE: "Mid", BOTTOM: "Bot", UTILITY: "Support" }

const norm = (s) =>
    String(s ?? "")
        .normalize("NFD")
        .replace(/[̀-ͯ]/g, "")
        .replace(/['’.\s]/g, "")
        .toLowerCase()

/** When the game was played, in ms: the recording's start, else the file's time. */
export function playedAt(row) {
    const t = Date.parse(row.info?.startedAt ?? "")
    return Number.isFinite(t) ? t : (row.modified ?? 0) * 1000
}

/** "win", "loss" or null when the recording stopped before the end. */
export function resultOf(row) {
    const r = (row.info?.result ?? "").toLowerCase()
    if (r.startsWith("win") || r === "victory") return "win"
    if (r.startsWith("los") || r === "defeat") return "loss"
    return null
}

/** The enemy in your position, when positions are known. */
export function opponentOf(row) {
    const info = row.info
    if (!info?.position) return null
    return info.enemies?.find((e) => e.position === info.position)?.champion ?? null
}

export function kda(row) {
    const { kills: k, deaths: d, assists: a } = row.info ?? {}
    if (k == null || d == null || a == null) return null
    return (k + a) / Math.max(1, d)
}

export function queueOf(row) {
    const id = row.info?.queueId
    return id == null ? "Unknown" : queueName(id)
}

export function uploadState(row) {
    if (row.url) return "uploaded"
    const s = row.upload?.state
    if (s === "failed") return "failed"
    if (s) return "queued"
    return "local"
}

/** Everything the search box looks through, normalised. */
function haystack(row) {
    const info = row.info ?? {}
    return [
        info.champion,
        ...(info.allies ?? []).map((m) => m.champion),
        ...(info.enemies ?? []).map((m) => m.champion),
        info.account,
        POSITION_LABELS[info.position],
        queueOf(row),
        resultOf(row) === "win" ? "win victory" : resultOf(row) === "loss" ? "loss defeat" : "",
        row.title,
        row.name,
        info.rankAfter,
        info.placement,
    ]
        .map(norm)
        .join(" ")
}

/**
 * Search words, all must match. "vs kaisa" or "vs:kaisa" means Kai'Sa was your lane
 * opponent; "with nami" an ally; anything else matches any champion, account, queue, title…
 */
export function parseQuery(q) {
    const words = String(q ?? "").trim().split(/\s+/).filter(Boolean)
    const terms = []
    for (let i = 0; i < words.length; i++) {
        let w = words[i].toLowerCase()
        let kind = "any"
        for (const k of ["vs", "with", "as"]) {
            if (w === k && words[i + 1]) {
                kind = k
                w = words[++i]
                break
            } else if (w.startsWith(k + ":")) {
                kind = k
                w = w.slice(k.length + 1)
                break
            }
        }
        if (w) terms.push({ kind, text: norm(w) })
    }
    return terms
}

function matchesTerm(row, term, hay) {
    const info = row.info ?? {}
    switch (term.kind) {
        case "vs": {
            const opp = opponentOf(row)
            // without positions, any enemy counts
            const names = opp ? [opp] : (info.enemies ?? []).map((e) => e.champion)
            return names.some((n) => norm(n).includes(term.text))
        }
        case "with":
            return (info.allies ?? []).some((m) => m.champion !== info.champion && norm(m.champion).includes(term.text))
        case "as":
            return norm(info.champion).includes(term.text)
        default:
            return hay.includes(term.text)
    }
}

export const DATE_RANGES = {
    all: { label: "Any time", days: null },
    today: { label: "Today", days: 0 },
    week: { label: "7 days", days: 7 },
    month: { label: "30 days", days: 30 },
}

export const DEFAULT_FILTERS = {
    q: "",
    result: "all", // all | win | loss
    queue: "all", // all | ranked | <queue name>
    position: "all",
    when: "all",
    upload: "all", // all | uploaded | local | failed
    sort: "newest",
}

/** A gaming day starts at 6:00: games played after midnight belong to the evening before. */
export const DAY_STARTS_AT_HOUR = 6

function sinceFor(when, now) {
    const days = DATE_RANGES[when]?.days
    if (days == null) return null
    const d = new Date(now)
    if (d.getHours() < DAY_STARTS_AT_HOUR) d.setDate(d.getDate() - 1)
    d.setHours(DAY_STARTS_AT_HOUR, 0, 0, 0)
    return d.getTime() - days * 86400000
}

export const SORTS = {
    newest: { label: "Newest", by: (r) => -playedAt(r) },
    oldest: { label: "Oldest", by: (r) => playedAt(r) },
    kda: { label: "Best KDA", by: (r) => -(kda(r) ?? -1) },
    kills: { label: "Most kills", by: (r) => -(r.info?.kills ?? -1) },
    deaths: { label: "Most deaths", by: (r) => -(r.info?.deaths ?? -1) },
    lp: { label: "Most LP", by: (r) => -(r.info?.lpDelta ?? -999) },
    longest: { label: "Longest", by: (r) => -(r.info?.durationS ?? 0) },
}

export function filterVideos(rows, f = DEFAULT_FILTERS, now = Date.now()) {
    const terms = parseQuery(f.q)
    const since = sinceFor(f.when, now)
    const out = rows.filter((row) => {
        if (f.result !== "all" && resultOf(row) !== f.result) return false
        if (f.queue === "ranked" && ![420, 440].includes(row.info?.queueId)) return false
        if (f.queue !== "all" && f.queue !== "ranked" && queueOf(row) !== f.queue) return false
        if (f.position !== "all" && row.info?.position !== f.position) return false
        if (f.upload !== "all" && uploadState(row) !== f.upload) return false
        if (since != null && playedAt(row) < since) return false
        if (terms.length) {
            const hay = haystack(row)
            if (!terms.every((t) => matchesTerm(row, t, hay))) return false
        }
        return true
    })
    const by = (SORTS[f.sort] ?? SORTS.newest).by
    return out.sort((a, b) => by(a) - by(b))
}

/** Champions you played, most played first, for one-click filtering. */
export function topChampions(rows, limit = 8) {
    const counts = new Map()
    for (const r of rows) {
        const c = r.info?.champion
        if (c) counts.set(c, (counts.get(c) ?? 0) + 1)
    }
    return [...counts.entries()].sort((a, b) => b[1] - a[1]).slice(0, limit)
}
