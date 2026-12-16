// What wins your games: for each early-game factor, your win rate when it went your way and
// when it didn't, and whether the gap is clear given how many games there are. One factor at
// a time on purpose: with a few dozen games, fitting them together would mostly fit noise.

import { diffAt, duoGoldDiffAt } from "./phases.js"
import { winRate } from "./sessions.js"

const events = (g) => g.timeline?.events ?? []
const before = (g, kind, subject, minute) =>
    events(g).filter((e) => e.kind === kind && e.subject === subject && e.tMs < minute * 60000).length

/**
 * Each factor: label, the side that is "good", and per game `true` (went your way), `false`
 * or `null` (unknown, e.g. no opponent or the game ended first).
 */
export const FACTORS = [
    {
        key: "gold14",
        label: "Ahead in gold at 14:00",
        good: "Ahead",
        bad: "Behind",
        of: (g) => sign(diffAt(g, "gold", 14)),
    },
    {
        key: "cs10",
        label: "Ahead in CS at 10:00",
        good: "Ahead",
        bad: "Behind",
        of: (g) => sign(diffAt(g, "cs", 10)),
    },
    {
        key: "xp14",
        label: "Ahead in XP at 14:00",
        good: "Ahead",
        bad: "Behind",
        of: (g) => sign(diffAt(g, "xp", 14)),
    },
    {
        key: "duo14",
        label: "Bot lane ahead in gold at 14:00",
        good: "Ahead",
        bad: "Behind",
        of: (g) => sign(duoGoldDiffAt(g, 14)),
    },
    {
        key: "deaths14",
        label: "No deaths before 14:00",
        good: "0 deaths",
        bad: "1 or more",
        of: (g) => (reached(g, 14) ? before(g, "death", "me", 14) === 0 : null),
    },
    {
        key: "firstBlood",
        label: "Your first death after 6:00",
        good: "Later or never",
        bad: "Before 6:00",
        of: (g) => (reached(g, 6) ? before(g, "death", "me", 6) === 0 : null),
    },
    {
        key: "dragons20",
        label: "At least as many dragons by 20:00",
        good: "Even or more",
        bad: "Fewer",
        of: (g) => (reached(g, 20) ? before(g, "dragon", "ally", 20) >= before(g, "dragon", "enemy", 20) : null),
    },
    {
        key: "firstTower",
        label: "Your team took the first tower",
        good: "Yes",
        bad: "No",
        of: (g) => {
            const t = events(g).find((e) => e.kind === "tower")
            return t ? t.subject === "ally" : null
        },
    },
]

function sign(v) {
    return v == null || v === 0 ? null : v > 0
}

function reached(g, minute) {
    return (g.durationS ?? 0) >= minute * 60 && (g.timeline?.frames?.length ?? 0) > 0
}

/**
 * Per factor: { factor, good: winRate, bad: winRate, gap, lo, hi, clear }. The gap is the win
 * rate difference (good minus bad) with a 95% range (normal approximation); clear when the
 * range excludes 0. Sorted with the clearest, largest gaps first.
 */
export function winFactors(games) {
    const rows = FACTORS.map((factor) => {
        const g = games.filter((x) => factor.of(x) === true)
        const b = games.filter((x) => factor.of(x) === false)
        const good = winRate(g.filter((x) => x.win).length, g.length)
        const bad = winRate(b.filter((x) => x.win).length, b.length)
        if (!good || !bad) return { factor, good, bad, gap: null, lo: null, hi: null, clear: false }
        const gap = good.rate - bad.rate
        const se = Math.sqrt((good.rate * (1 - good.rate)) / good.n + (bad.rate * (1 - bad.rate)) / bad.n)
        // with every game a win (or loss) on one side the normal range collapses; widen it
        const half = Math.max(1.96 * se, 1 / Math.sqrt(Math.min(good.n, bad.n)) / 2)
        const lo = gap - half
        const hi = gap + half
        return { factor, good, bad, gap, lo, hi, clear: lo > 0 || hi < 0 }
    })
    return rows.sort((a, b) => Number(b.clear) - Number(a.clear) || (b.gap ?? -2) - (a.gap ?? -2))
}
