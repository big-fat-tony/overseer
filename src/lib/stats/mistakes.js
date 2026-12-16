// Mistakes found in a game's timeline, without watching it. Each is a moment worth reviewing,
// not a verdict: the timeline has deaths, objectives and per-minute gold/CS, not the fight.

import { zoneOf } from "./heatmap.js"

export const MISTAKES = {
    gold: {
        label: "Died with gold to spend",
        hint: "1300+ gold unspent when you died: a back's worth of items you fought without, and lost time to spend it.",
    },
    solo: {
        label: "Killed by one enemy in lane",
        hint: "Died during laning to a single enemy: a lost trade, or a gank you could have seen coming.",
    },
    caught: {
        label: "Caught in a side lane",
        hint: "Died in a side lane or the jungle after laning, to one or two enemies: alone where the enemy can collapse.",
    },
    objective: {
        label: "Died before an objective",
        hint: "The enemy took a dragon, herald, grubs, baron or Atakhan within 90 s after you died.",
    },
    cs: {
        label: "Low CS in lane",
        hint: "CS at the end of laning more than 15% below your usual for that minute.",
    },
}

const OBJECTIVES = new Set(["dragon", "herald", "grubs", "baron", "atakhan"])
const GOLD_LIMIT = 1300
const OBJECTIVE_WINDOW_MS = 90 * 1000

const mine = (g) => (g.timeline?.frames ?? []).filter((f) => f.slot === "me").sort((a, b) => a.tMs - b.tMs)

/** "water dragon", "baron", "grubs"… */
function objectiveName(o) {
    const d = (o.detail ?? "").toLowerCase().replace(/_/g, " ")
    if (o.kind === "dragon" && d) return d.includes("dragon") ? d : `${d} dragon`
    return o.kind === "herald" ? "herald" : o.kind
}

/** The last frame of yours at or before a moment. */
function frameAt(frames, tMs) {
    let best = null
    for (const f of frames) {
        if (f.tMs <= tMs) best = f
        else break
    }
    return best
}

/** CS at a minute, from your frames. */
export function csAt(g, minute) {
    const f = mine(g).find((x) => x.minute === minute)
    return f ? f.cs : null
}

function median(values) {
    const v = values.filter((x) => x != null).sort((a, b) => a - b)
    if (!v.length) return null
    const m = Math.floor(v.length / 2)
    return v.length % 2 ? v[m] : (v[m - 1] + v[m]) / 2
}

/**
 * The mistakes of one game: [{ kind, tMs, text }], in time order. `baseline` is your usual CS
 * at `earlyEnd` (see csBaseline); without it the CS check is skipped.
 */
export function findMistakes(g, { earlyEnd = 14, baseline = null } = {}) {
    const events = g.timeline?.events ?? []
    const frames = mine(g)
    const out = []
    const earlyMs = earlyEnd * 60000

    for (const e of events) {
        if (e.kind !== "death" || e.subject !== "me") continue
        const f = frameAt(frames, e.tMs)
        // only a frame from the minute before the death says what you carried into it
        if (f?.currentGold != null && e.tMs - f.tMs <= 60000 && f.currentGold >= GOLD_LIMIT) {
            out.push({ kind: "gold", tMs: e.tMs, text: `${f.currentGold} gold unspent` })
        }
        if (e.tMs < earlyMs && e.participants === 1) {
            out.push({ kind: "solo", tMs: e.tMs, text: "one enemy" })
        }
        const zone = zoneOf(e.x, e.y)
        if (e.tMs >= earlyMs && e.participants <= 2 && ["top", "bot", "jungle"].includes(zone)) {
            out.push({ kind: "caught", tMs: e.tMs, text: `${zone === "jungle" ? "jungle" : zone + " lane"}, ${e.participants} enem${e.participants === 1 ? "y" : "ies"}` })
        }
        const lost = events.find(
            (o) => OBJECTIVES.has(o.kind) && o.subject === "enemy" && o.tMs > e.tMs && o.tMs - e.tMs <= OBJECTIVE_WINDOW_MS,
        )
        if (lost) {
            out.push({ kind: "objective", tMs: e.tMs, text: `${objectiveName(lost)} ${Math.round((lost.tMs - e.tMs) / 1000)} s later` })
        }
    }

    if (baseline != null) {
        const cs = csAt(g, earlyEnd)
        if (cs != null && cs < baseline * 0.85) {
            out.push({ kind: "cs", tMs: earlyMs, text: `${cs} CS at ${earlyEnd}:00, usually ${Math.round(baseline)}` })
        }
    }
    return out.sort((a, b) => a.tMs - b.tMs)
}

/** Your usual CS at a minute: the median over games that reached it. */
export function csBaseline(games, minute) {
    return median(games.map((g) => csAt(g, minute)))
}

/**
 * Every game's mistakes and the totals per kind: { perGame: [{ game, mistakes }], counts:
 * { kind: n }, series: { kind: [count per game, oldest first] } }.
 */
export function mistakeReport(games, { earlyEnd = 14 } = {}) {
    const baseline = csBaseline(games, earlyEnd)
    const perGame = games.map((game) => ({ game, mistakes: findMistakes(game, { earlyEnd, baseline }) }))
    const counts = Object.fromEntries(Object.keys(MISTAKES).map((k) => [k, 0]))
    /** @type {Record<string, number[]>} */
    const series = Object.fromEntries(Object.keys(MISTAKES).map((k) => [k, []]))
    for (const { mistakes } of perGame) {
        for (const k of Object.keys(MISTAKES)) {
            const n = mistakes.filter((m) => m.kind === k).length
            counts[k] += n
            series[k].push(n)
        }
    }
    return { perGame, counts, series, baseline }
}
