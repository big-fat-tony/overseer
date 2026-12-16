// Early, mid and late game, read from each game's lane timeline (frames per minute for you,
// your opponent and in bot lane both duo partners, plus kills, deaths and objectives).

export const DEFAULT_PHASES = { earlyEnd: 14, midEnd: 25 }

const lanes = new WeakMap()

/** Frames by slot, indexed by minute. The last frame of a game is its end, not a full minute. */
function lane(game) {
    let l = lanes.get(game)
    if (!l) {
        l = { me: [], opp: [], allyDuo: [], enemyDuo: [] }
        for (const f of game.timeline?.frames ?? []) l[f.slot][f.minute] = f
        lanes.set(game, l)
    }
    return l
}

export const hasTimeline = (g) => (g.timeline?.frames?.length ?? 0) > 0
export const hasOpponent = (g) => lane(g).opp.length > 0
export const hasDuo = (g) => lane(g).allyDuo.length > 0 && lane(g).enemyDuo.length > 0

/** Last minute index with a frame: the game's end. */
const lastMinute = (g) => lane(g).me.length - 1

/** Frame of `slot` at `minute`, or null when the game didn't last that long. */
export function frameAt(g, slot, minute) {
    return lane(g)[slot][minute] ?? null
}

/** Your `field` minus your opponent's at `minute`, or null. */
export function diffAt(g, field, minute) {
    const a = frameAt(g, "me", minute)
    const b = frameAt(g, "opp", minute)
    return a && b ? a[field] - b[field] : null
}

/** Bot lane 2v2 gold: you and your support minus their duo. */
export function duoGoldDiffAt(g, minute) {
    const f = (s) => frameAt(g, s, minute)
    const [me, ally, opp, enemy] = [f("me"), f("allyDuo"), f("opp"), f("enemyDuo")]
    return me && ally && opp && enemy ? me.gold + ally.gold - opp.gold - enemy.gold : null
}

const events = (g) => g.timeline?.events ?? []

/** How a death happened, from the champions credited with it. */
export function deathKind(participants) {
    if (participants === 0) return "Executed"
    if (participants === 1) return "Solo"
    if (participants === 2) return "2v1"
    return `${participants} enemies`
}

/**
 * Your first death: the usual place a lane review stops. With the state of the lane then,
 * read from the frame of the minute it happened in.
 */
export function firstDeath(g) {
    const d = events(g).find((e) => e.kind === "death" && e.subject === "me")
    if (!d) return null
    const minute = Math.floor(d.tMs / 60000)
    return {
        tMs: d.tMs,
        minutes: d.tMs / 60000,
        kind: deathKind(d.participants),
        participants: d.participants,
        csDiff: diffAt(g, "cs", minute),
        goldDiff: diffAt(g, "gold", minute),
    }
}

/**
 * What happened between `from` and `to` minutes (to: null for the end of the game).
 * Null when the game ended before `from`. A phase cut short by the game ending is `partial`.
 */
export function phaseStats(g, from, to) {
    if (!hasTimeline(g)) return null
    const end = lastMinute(g)
    if (end <= from) return null
    const stop = to == null ? end : Math.min(to, end)
    const a = frameAt(g, "me", from)
    const b = frameAt(g, "me", stop)
    if (!a || !b) return null
    const minutes = (b.tMs - a.tMs) / 60000
    if (minutes <= 0) return null

    const inPhase = events(g).filter((e) => e.tMs >= a.tMs && e.tMs < b.tMs + (stop === end ? 1 : 0))
    const mine = (kind) => inPhase.filter((e) => e.kind === kind && e.subject === "me").length
    const objectives = { ally: {}, enemy: {} }
    for (const e of inPhase) {
        if (e.subject === "ally" || e.subject === "enemy") {
            objectives[e.subject][e.kind] = (objectives[e.subject][e.kind] ?? 0) + 1
        }
    }
    const change = (field) => {
        const s = diffAt(g, field, from)
        const t = diffAt(g, field, stop)
        return s == null || t == null ? null : t - s
    }

    return {
        minutes,
        partial: to != null && end < to,
        cs: b.cs - a.cs,
        csPerMin: (b.cs - a.cs) / minutes,
        goldPerMin: (b.gold - a.gold) / minutes,
        goldDiffEnd: diffAt(g, "gold", stop),
        goldDiffChange: change("gold"),
        csDiffEnd: diffAt(g, "cs", stop),
        csDiffChange: change("cs"),
        xpDiffEnd: diffAt(g, "xp", stop),
        duoGoldDiffEnd: duoGoldDiffAt(g, stop),
        kills: mine("kill"),
        deaths: mine("death"),
        assists: mine("assist"),
        objectives,
    }
}

const OBJECTIVES = ["dragon", "grubs", "herald", "tower", "baron", "atakhan", "inhibitor"]
export const OBJECTIVE_LABELS = {
    dragon: "Dragons",
    grubs: "Voidgrubs",
    herald: "Herald",
    tower: "Towers",
    baron: "Baron",
    atakhan: "Atakhan",
    inhibitor: "Inhibitors",
}

/** Average objectives taken per game by each side, for the objective kinds that occurred. */
export function objectiveAverages(stats) {
    const n = stats.length
    if (!n) return []
    return OBJECTIVES.map((kind) => {
        const ally = stats.reduce((a, s) => a + (s.objectives.ally[kind] ?? 0), 0) / n
        const enemy = stats.reduce((a, s) => a + (s.objectives.enemy[kind] ?? 0), 0) / n
        return { kind, label: OBJECTIVE_LABELS[kind], ally, enemy }
    }).filter((o) => o.ally + o.enemy > 0)
}

/** Average of `f(game, minute)` over games, for each minute from 0 to `until`. */
export function curve(games, until, f) {
    const out = []
    for (let m = 0; m <= until; m++) {
        const vals = games.map((g) => f(g, m)).filter((v) => v != null)
        out.push(vals.length ? vals.reduce((a, b) => a + b, 0) / vals.length : null)
    }
    return out
}

/** Per-game metrics for a phase chart: each gets (game, phase stats) and returns a number or null. */
export function phaseMetrics({ earlyEnd }) {
    return {
        early: {
            cs10: { label: "CS at 10", get: (g) => frameAt(g, "me", 10)?.cs ?? null },
            csd10: { label: "CS diff at 10", get: (g) => diffAt(g, "cs", 10), diverging: true },
            gd10: { label: "Gold diff at 10", get: (g) => diffAt(g, "gold", 10), diverging: true },
            csEnd: { label: `CS at ${earlyEnd}`, get: (g) => frameAt(g, "me", earlyEnd)?.cs ?? null },
            csdEnd: { label: `CS diff at ${earlyEnd}`, get: (g) => diffAt(g, "cs", earlyEnd), diverging: true },
            gdEnd: { label: `Gold diff at ${earlyEnd}`, get: (g) => diffAt(g, "gold", earlyEnd), diverging: true },
            xpdEnd: { label: `XP diff at ${earlyEnd}`, get: (g) => diffAt(g, "xp", earlyEnd), diverging: true },
            duoEnd: {
                label: `2v2 gold diff at ${earlyEnd}`,
                get: (g) => duoGoldDiffAt(g, earlyEnd),
                diverging: true,
                botOnly: true,
            },
            deaths: { label: `Deaths before ${earlyEnd}`, get: (g, s) => s?.deaths ?? null },
            firstDeath: {
                label: "First death (minute)",
                get: (g) => firstDeath(g)?.minutes ?? null,
                digits: 1,
            },
        },
        later: {
            csPerMin: { label: "CS per minute", get: (g, s) => s?.csPerMin ?? null, digits: 1 },
            goldPerMin: { label: "Gold per minute", get: (g, s) => s?.goldPerMin ?? null },
            gdChange: { label: "Gold diff gained", get: (g, s) => s?.goldDiffChange ?? null, diverging: true },
            gdEnd: { label: "Gold diff at end of phase", get: (g, s) => s?.goldDiffEnd ?? null, diverging: true },
            csdChange: { label: "CS diff gained", get: (g, s) => s?.csDiffChange ?? null, diverging: true },
            deaths: { label: "Deaths", get: (g, s) => s?.deaths ?? null },
            ka: { label: "Kills + assists", get: (g, s) => (s ? s.kills + s.assists : null) },
        },
    }
}
