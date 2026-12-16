// Pure helpers that turn recorded games into the series the Match Stats page draws.

export const QUEUES = {
    420: "Ranked Solo/Duo",
    440: "Ranked Flex",
    400: "Normal Draft",
    430: "Normal Blind",
    490: "Quickplay",
    480: "Swiftplay",
    450: "ARAM",
    1700: "Arena",
    1900: "URF",
    900: "ARURF",
}

export const RANKED_QUEUES = { 420: "RANKED_SOLO_5x5", 440: "RANKED_FLEX_SR" }

export const POSITIONS = {
    TOP: "Top",
    JUNGLE: "Jungle",
    MIDDLE: "Mid",
    BOTTOM: "Bottom",
    UTILITY: "Support",
}

export const queueName = (id) => QUEUES[id] ?? `Queue ${id}`

/** Games that count: no remakes, matching the filters, oldest first. */
export function filterGames(records, { queue = "all", position = "all", last = "all" } = {}) {
    let games = records.filter((r) => !r.remake)
    if (queue !== "all") games = games.filter((r) => r.queueId === Number(queue))
    if (position !== "all") games = games.filter((r) => r.position === position)
    games.sort((a, b) => a.playedAt - b.playedAt || a.gameId - b.gameId)
    if (last !== "all") games = games.slice(-Number(last))
    return games
}

const minutes = (g) => Math.max(g.durationS, 60) / 60

export const METRICS = {
    cs: { label: "CS", get: (g) => g.me.cs, perMinute: true },
    kills: { label: "Kills", get: (g) => g.me.kills, perMinute: true },
    deaths: { label: "Deaths", get: (g) => g.me.deaths, perMinute: true },
    assists: { label: "Assists", get: (g) => g.me.assists, perMinute: true },
    kda: {
        label: "KDA",
        get: (g) => (g.me.kills + g.me.assists) / Math.max(g.me.deaths, 1),
        perMinute: false,
    },
    gold: { label: "Gold", get: (g) => g.me.gold, perMinute: true },
    goldDiff: {
        label: "Gold vs opponent",
        get: (g) => (g.opponent ? g.me.gold - g.opponent.gold : null),
        perMinute: true,
        diverging: true,
    },
    csDiff: {
        label: "CS vs opponent",
        get: (g) => (g.opponent ? g.me.cs - g.opponent.cs : null),
        perMinute: true,
        diverging: true,
    },
}

export function metricValues(games, key, perMinute) {
    const m = METRICS[key]
    return games.map((g) => {
        const v = m.get(g)
        if (v == null) return null
        return perMinute && m.perMinute ? v / minutes(g) : v
    })
}

/** Mean of the last `window` known values at each point (fewer at the start). */
export function rollingMean(values, window) {
    return values.map((_, i) => {
        const slice = values.slice(Math.max(0, i - window + 1), i + 1).filter((v) => v != null)
        return slice.length ? slice.reduce((a, b) => a + b, 0) / slice.length : null
    })
}

export function cumulativeMean(values) {
    let sum = 0
    let n = 0
    return values.map((v) => {
        if (v != null) {
            sum += v
            n += 1
        }
        return n ? sum / n : null
    })
}

/**
 * Least-squares line through the known values against their index (game number):
 * { slope per game, intercept, n known values }, or null with fewer than two.
 */
export function linearFit(values) {
    const pts = values.map((v, i) => [i, v]).filter(([, v]) => v != null && Number.isFinite(v))
    if (pts.length < 2) return null
    const n = pts.length
    const mx = pts.reduce((a, [x]) => a + x, 0) / n
    const my = pts.reduce((a, [, y]) => a + y, 0) / n
    const sxx = pts.reduce((a, [x]) => a + (x - mx) ** 2, 0)
    const sxy = pts.reduce((a, [x, y]) => a + (x - mx) * (y - my), 0)
    const slope = sxx ? sxy / sxx : 0
    return { slope, intercept: my - slope * mx, n }
}

/** Least-squares line through the known values, evaluated at every index. */
export function linearTrend(values) {
    const fit = linearFit(values)
    if (!fit) return values.map(() => null)
    return values.map((_, i) => fit.intercept + fit.slope * i)
}

/** A trend line as a chart series, dashed. */
export function trendSeries(values, color, name = "Trend") {
    return { name, color, kind: "dashed", values: linearTrend(values) }
}

export const mean = (values) => {
    const known = values.filter((v) => v != null)
    return known.length ? known.reduce((a, b) => a + b, 0) / known.length : null
}

// ---- Rank and MMR ----

const TIERS = ["IRON", "BRONZE", "SILVER", "GOLD", "PLATINUM", "EMERALD", "DIAMOND"]
const APEX = ["MASTER", "GRANDMASTER", "CHALLENGER"]
const DIVISIONS = ["IV", "III", "II", "I"]
const APEX_BASE = TIERS.length * 400

export function ladderValue(rank) {
    if (!rank) return null
    const tier = rank.tier?.toUpperCase()
    if (APEX.includes(tier)) return APEX_BASE + rank.lp
    const t = TIERS.indexOf(tier)
    const d = DIVISIONS.indexOf(rank.division)
    if (t < 0 || d < 0) return null
    return t * 400 + d * 100 + rank.lp
}

const title = (s) => s.charAt(0) + s.slice(1).toLowerCase()

/** "Gold IV 60 LP" for a ladder value. */
export function rankLabel(value, withLp = true) {
    if (value == null) return "–"
    const v = Math.round(value)
    if (v >= APEX_BASE) return withLp ? `Master+ ${v - APEX_BASE} LP` : "Master+"
    const clamped = Math.max(0, v)
    const t = Math.floor(clamped / 400)
    const d = Math.floor((clamped % 400) / 100)
    const lp = clamped % 100
    const name = `${title(TIERS[t])} ${DIVISIONS[d]}`
    return withLp ? `${name} ${lp} LP` : name
}

/** Axis ticks at division boundaries within [min, max], thinned to at most `max` ticks. */
export function rankTicks(min, max, maxTicks = 6) {
    const limit = Math.max(1, Math.floor(maxTicks))
    const count = (step) => Math.floor(max / step) - Math.ceil(min / step) + 1
    let step = 100
    while (count(step) > limit) step *= 2
    const ticks = []
    for (let v = Math.ceil(min / step) * step; v <= max; v += step) ticks.push(v)
    return ticks
}

export const MMR_WINDOW = 10
/** Ladder points of MMR per LP of difference between average gain and average loss. */
export const MMR_FACTOR = 5
/** What a win and a loss are worth when MMR matches rank. */
const NEUTRAL_LP = 25

/**
 * Rank after each ranked game of `queueId` with a known LP change, plus a guess at the hidden
 * MMR: when wins pay more than losses cost, MMR sits above the rank, and the reverse.
 */
export function rankSeries(records, queueId) {
    const games = filterGames(records, { queue: queueId }).filter((g) => g.lp)
    return games.map((g, i) => {
        const recent = games.slice(Math.max(0, i - MMR_WINDOW + 1), i + 1)
        const gains = recent.filter((r) => r.lp.delta > 0).map((r) => r.lp.delta)
        const losses = recent.filter((r) => r.lp.delta < 0).map((r) => -r.lp.delta)
        const avgGain = mean(gains) ?? NEUTRAL_LP
        const avgLoss = mean(losses) ?? NEUTRAL_LP
        const offset = Math.max(-400, Math.min(400, (avgGain - avgLoss) * MMR_FACTOR))
        const rank = ladderValue(g.lp.after)
        return {
            game: g,
            rank,
            mmr: rank == null ? null : rank + offset,
            avgGain: mean(gains),
            avgLoss: mean(losses),
        }
    })
}
