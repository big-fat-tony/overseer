// Where things happened on Summoner's Rift: your deaths, kills and assists from the timeline
// events, with their game, minute and how many enemies were involved.

/** Summoner's Rift game units; (0,0) is the blue base corner, bottom left. */
export const MAP = { min: -120, max: 14870 }

/** 0..1 across the map image, y downwards like the image. */
export function toImage(x, y) {
    const span = MAP.max - MAP.min
    return [(x - MAP.min) / span, 1 - (y - MAP.min) / span]
}

export const PHASES = {
    all: "Whole game",
    early: "Laning",
    mid: "Mid game",
    late: "Late game",
}

export function phaseOf(tMs, earlyEnd, midEnd) {
    const m = tMs / 60000
    return m < earlyEnd ? "early" : m < midEnd ? "mid" : "late"
}

/**
 * Rough area of the map, the same for both teams (the timeline does not say which side you
 * were on): base, top/mid/bot lane, river or jungle.
 */
export function zoneOf(x, y) {
    const s = MAP.max
    if ((x < 3600 && y < 3600) || (x > s - 3600 && y > s - 3600)) return "base"
    if (x < 2200 || y > s - 2200) return "top"
    if (y < 2200 || x > s - 2200) return "bot"
    if (Math.abs(x - y) < 1400) return "mid"
    if (Math.abs(x + y - s) < 1700) return "river"
    return "jungle"
}

export const ZONES = { top: "Top lane", mid: "Mid lane", bot: "Bot lane", river: "River", jungle: "Jungle", base: "Base" }

/**
 * Map points of one kind ("death", "kill" or "assist") for you, with filters:
 * phase ("all" | "early" | "mid" | "late"), fight ("all" | "solo" | "group"; for deaths solo
 * means one enemy killed you, group three or more).
 */
export function mapPoints(games, { kind = "death", phase = "all", fight = "all", earlyEnd = 14, midEnd = 25 } = {}) {
    const out = []
    for (const g of games) {
        for (const e of g.timeline?.events ?? []) {
            if (e.kind !== kind || e.subject !== "me") continue
            if (!e.x && !e.y) continue
            const p = phaseOf(e.tMs, earlyEnd, midEnd)
            if (phase !== "all" && p !== phase) continue
            if (fight === "solo" && e.participants !== 1) continue
            if (fight === "group" && e.participants < 3) continue
            out.push({ x: e.x, y: e.y, tMs: e.tMs, phase: p, zone: zoneOf(e.x, e.y), participants: e.participants, game: g })
        }
    }
    return out
}

/** How many points fall in each zone, most first: [[zone, count]]. */
export function zoneCounts(points) {
    const c = new Map()
    for (const p of points) c.set(p.zone, (c.get(p.zone) ?? 0) + 1)
    return [...c.entries()].sort((a, b) => b[1] - a[1])
}

/**
 * Counts on a grid of `cells` x `cells` over the map image, for the heat layer:
 * [{ cx, cy (0..1 cell centre), n }], plus the largest n.
 */
export function heatGrid(points, cells = 24) {
    const grid = new Map()
    for (const p of points) {
        const [u, v] = toImage(p.x, p.y)
        const i = Math.min(cells - 1, Math.max(0, Math.floor(u * cells)))
        const j = Math.min(cells - 1, Math.max(0, Math.floor(v * cells)))
        const k = i * cells + j
        grid.set(k, (grid.get(k) ?? 0) + 1)
    }
    const out = [...grid.entries()].map(([k, n]) => ({
        cx: (Math.floor(k / cells) + 0.5) / cells,
        cy: ((k % cells) + 0.5) / cells,
        n,
    }))
    return { cells: out, max: Math.max(0, ...out.map((c) => c.n)) }
}
