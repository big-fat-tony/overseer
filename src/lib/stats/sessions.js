// Habits: how results depend on when and in which state you queue. Sessions are games with
// less than an hour between one ending and the next starting.

export const SESSION_GAP_MS = 60 * 60 * 1000

/** Groups games (any order) into sessions, oldest first; each game in order of play. */
export function sessions(games, gap = SESSION_GAP_MS) {
    const sorted = [...games].sort((a, b) => a.playedAt - b.playedAt)
    /** @type {any[][]} */
    const out = []
    /** @type {any[]} */
    let cur = []
    let lastEnd = -Infinity
    for (const g of sorted) {
        if (g.playedAt - lastEnd > gap && cur.length) {
            out.push(cur)
            cur = []
        }
        cur.push(g)
        lastEnd = g.playedAt + (g.durationS ?? 0) * 1000
    }
    if (cur.length) out.push(cur)
    return out
}

/**
 * Wilson score interval for a win rate: { rate, lo, hi } in 0..1 (95%), or null without games.
 * Honest about small samples: 2 wins of 2 is "somewhere between 34% and 100%".
 */
export function winRate(wins, n, z = 1.96) {
    if (!n) return null
    const p = wins / n
    const d = 1 + (z * z) / n
    const centre = (p + (z * z) / (2 * n)) / d
    const half = (z * Math.sqrt((p * (1 - p)) / n + (z * z) / (4 * n * n))) / d
    return { rate: p, lo: Math.max(0, centre - half), hi: Math.min(1, centre + half), wins, n }
}

/** @param {any[]} games */
const rateOf = (games) => winRate(games.filter((g) => g.win).length, games.length) ?? { rate: 0, lo: 0, hi: 0, wins: 0, n: 0 }

/** Win rate by the game's place in its session: 1st, 2nd, 3rd, 4th, 5th and later. */
export function byGameInSession(games, cap = 5) {
    /** @type {any[][]} */
    const buckets = Array.from({ length: cap }, () => [])
    for (const s of sessions(games)) s.forEach((g, i) => buckets[Math.min(i, cap - 1)].push(g))
    return buckets.map((b, i) => ({ label: i === cap - 1 ? `${cap}th+` : ordinal(i + 1), ...rateOf(b), games: b.length }))
}

/** Win rate of the next game in the same session after a win, one loss, two or more losses. */
export function afterResults(games) {
    /** @type {{ win: any[], loss1: any[], loss2: any[] }} */
    const after = { win: [], loss1: [], loss2: [] }
    for (const s of sessions(games)) {
        let streak = 0 // losses in a row before this game; -1 after a win
        for (let i = 0; i < s.length; i++) {
            if (i > 0) {
                if (streak < 0) after.win.push(s[i])
                else if (streak === 1) after.loss1.push(s[i])
                else if (streak >= 2) after.loss2.push(s[i])
            }
            streak = s[i].win ? -1 : Math.max(0, streak) + 1
        }
    }
    return [
        { label: "After a win", ...rateOf(after.win), games: after.win.length },
        { label: "After a loss", ...rateOf(after.loss1), games: after.loss1.length },
        { label: "After 2+ losses", ...rateOf(after.loss2), games: after.loss2.length },
    ]
}

export const DAYPARTS = [
    { label: "Night (0–6)", from: 0, to: 6 },
    { label: "Morning (6–12)", from: 6, to: 12 },
    { label: "Afternoon (12–18)", from: 12, to: 18 },
    { label: "Evening (18–24)", from: 18, to: 24 },
]

/** Win rate by local hour the game started. */
export function byTimeOfDay(games) {
    return DAYPARTS.map((d) => {
        const b = games.filter((g) => {
            const h = new Date(g.playedAt).getHours()
            return h >= d.from && h < d.to
        })
        return { label: d.label, ...rateOf(b), games: b.length }
    })
}

/** Win rate by session length, judged on whole sessions: 1–2, 3–4, 5+ games. */
export function bySessionLength(games) {
    /** @type {{ short: any[], mid: any[], long: any[] }} */
    const b = { short: [], mid: [], long: [] }
    for (const s of sessions(games)) (s.length <= 2 ? b.short : s.length <= 4 ? b.mid : b.long).push(...s)
    return [
        { label: "1–2 game sessions", ...rateOf(b.short), games: b.short.length },
        { label: "3–4 game sessions", ...rateOf(b.mid), games: b.mid.length },
        { label: "5+ game sessions", ...rateOf(b.long), games: b.long.length },
    ]
}

function ordinal(n) {
    return n === 1 ? "1st" : n === 2 ? "2nd" : n === 3 ? "3rd" : `${n}th`
}

/**
 * One plain sentence when the data says something, else null: losing more after losses, or
 * late in long sessions, with intervals that don't overlap the rest.
 */
export function habitHint(games) {
    const after = afterResults(games)
    const [w, , l2] = after
    if (l2.n >= 5 && w.n >= 5 && l2.hi < w.lo) {
        return `After two losses in a row you win ${Math.round(l2.rate * 100)}% of the next games, against ${Math.round(w.rate * 100)}% after a win: consider stopping after two losses.`
    }
    const pos = byGameInSession(games)
    const first = pos[0]
    const late = pos[pos.length - 1]
    if (late.n >= 5 && first.n >= 5 && late.hi < first.lo) {
        return `Your ${late.label} game of a session wins ${Math.round(late.rate * 100)}%, against ${Math.round(first.rate * 100)}% for the first: shorter sessions may pay off.`
    }
    return null
}
