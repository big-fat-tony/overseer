// Who is stronger, you or your lane opponent, moment by moment: levels and finished items from
// the timeline's events (to the second), gold spent on items from its minute frames.
//
// Ahead: at least even on level and finished items and up on one of them, or even on both with
// SPENT_EDGE more gold in items (a big component). Behind is the mirror. Anything else is even,
// including up a level but down an item.

import { frameAt, hasOpponent } from "./phases.js"

export const SPENT_EDGE = 1000

const MINUTE = 60000

/** @param {any} g @param {"me"|"opp"} who */
const eventsOf = (g, who) => (g.timeline?.events ?? []).filter((e) => e.subject === who)

/**
 * Level changes of `who` as [tMs, level], read from level events, or else counted from skill
 * points (Kai'Sa-style evolutions don't count), kept within the levels of the minute frames
 * around each change so a miscount can't drift.
 */
function levelSteps(g, who) {
    const evs = eventsOf(g, who)
    let raw = evs.filter((e) => e.kind === "level" && e.detail).map((e) => [e.tMs, Number(e.detail)])
    if (!raw.length) {
        raw = evs
            .filter((e) => e.kind === "skill" && e.detail !== "EVOLVE")
            .map((e, i) => [e.tMs, i + 1])
    }
    return raw.map(([t, level]) => {
        const m = Math.floor(t / MINUTE)
        const lo = frameAt(g, who, m)?.level ?? 1
        const hi = frameAt(g, who, m + 1)?.level ?? Math.max(lo, level)
        return [t, Math.min(Math.max(level, lo), hi)]
    })
}

/** Finished items held by `who` over time, as [tMs, item ids held] after each change. */
function itemSteps(g, who, finished) {
    if (!finished) return []
    const held = []
    const out = []
    const remove = (id) => {
        const i = held.lastIndexOf(id)
        if (i < 0) return false
        held.splice(i, 1)
        return true
    }
    for (const e of eventsOf(g, who)) {
        let changed = false
        if (e.kind === "item_buy" && finished.has(e.detail)) {
            held.push(e.detail)
            changed = true
        } else if ((e.kind === "item_sell" || e.kind === "item_destroy") && finished.has(e.detail)) {
            changed = remove(e.detail)
        } else if (e.kind === "item_undo" && e.detail) {
            const [before, after] = e.detail.split(":")
            if (finished.has(before)) changed = remove(before) || changed
            if (finished.has(after)) {
                held.push(after)
                changed = true
            }
        }
        if (changed) out.push([e.tMs, [...held]])
    }
    return out
}

/** The value of the last step at or before `t`. */
function at(steps, t, initial) {
    let v = initial
    for (const [st, sv] of steps) {
        if (st > t) break
        v = sv
    }
    return v
}

/** Gold spent so far (earned minus in pocket) at `minute`, or null on older timelines. */
function spentAt(g, who, minute) {
    const f = frameAt(g, who, minute)
    return f && f.currentGold != null ? f.gold - f.currentGold : null
}

export function stateOf(levelDiff, itemDiff, spentDiff) {
    const up = levelDiff > 0 || itemDiff > 0
    const down = levelDiff < 0 || itemDiff < 0
    if (up && !down) return "ahead"
    if (down && !up) return "behind"
    if (!up && !down && spentDiff != null) {
        if (spentDiff >= SPENT_EDGE) return "ahead"
        if (spentDiff <= -SPENT_EDGE) return "behind"
    }
    return "even"
}

const cache = new WeakMap()

/**
 * The game cut into stretches where the state holds: { from, to (ms), state, levelDiff,
 * itemDiff, spentDiff }, plus every finished item each side completed and level timings.
 * Null without an opponent. `finished` is a Set of finished item ids (null: items unknown).
 */
export function powerTimeline(g, finished) {
    if (!hasOpponent(g)) return null
    let byCatalog = cache.get(g)
    if (!byCatalog) cache.set(g, (byCatalog = new Map()))
    if (byCatalog.has(finished)) return byCatalog.get(finished)

    const lv = { me: levelSteps(g, "me"), opp: levelSteps(g, "opp") }
    const it = { me: itemSteps(g, "me", finished), opp: itemSteps(g, "opp", finished) }
    const frames = g.timeline.frames.filter((f) => f.slot === "me")
    const end = frames[frames.length - 1]?.tMs ?? 0

    const cuts = new Set([0, end])
    for (const f of frames) cuts.add(f.tMs)
    for (const s of [...lv.me, ...lv.opp, ...it.me, ...it.opp]) if (s[0] < end) cuts.add(s[0])
    const times = [...cuts].sort((a, b) => a - b)

    // Counted level, kept between the minute frames around `t` (a level the frames already show
    // counts even if its event is missing).
    const levelAt = (who, t) => {
        const m = Math.floor(t / MINUTE)
        const lo = frameAt(g, who, m)?.level ?? 1
        const hi = frameAt(g, who, m + 1)?.level ?? Infinity
        return Math.min(Math.max(at(lv[who], t, 1), lo), hi)
    }

    const stretches = []
    for (let i = 0; i < times.length - 1; i++) {
        const t = times[i]
        const m = Math.floor(t / MINUTE)
        const levelDiff = levelAt("me", t) - levelAt("opp", t)
        const itemDiff = finished ? at(it.me, t, []).length - at(it.opp, t, []).length : 0
        const sMe = spentAt(g, "me", m)
        const sOpp = spentAt(g, "opp", m)
        const spentDiff = sMe != null && sOpp != null ? sMe - sOpp : null
        const state = stateOf(levelDiff, itemDiff, spentDiff)
        const last = stretches[stretches.length - 1]
        if (last && last.state === state && last.levelDiff === levelDiff && last.itemDiff === itemDiff && last.spentDiff === spentDiff) {
            last.to = times[i + 1]
        } else {
            stretches.push({ from: t, to: times[i + 1], state, levelDiff, itemDiff, spentDiff })
        }
    }

    // Finished items as they were completed, leaving out a purchase undone within 30 seconds.
    const completions = (who) => {
        const count = (arr, id) => arr.filter((x) => x === id).length
        const out = []
        let prev = []
        for (const [t, held] of it[who]) {
            for (const id of new Set(held)) {
                if (count(held, id) > count(prev, id)) out.push({ tMs: t, id })
            }
            prev = held
        }
        const undone = eventsOf(g, who).filter((e) => e.kind === "item_undo")
        return out.filter(
            (c) => !undone.some((u) => u.detail?.split(":")[0] === c.id && u.tMs >= c.tMs && u.tMs - c.tMs < 30000)
        )
    }
    const reached = (who, level) => {
        const exact = lv[who].find(([, l]) => l >= level)?.[0]
        if (exact != null) return exact
        const f = g.timeline.frames.find((f) => f.slot === who && f.level >= level)
        return f ? f.tMs : null
    }

    const result = {
        end,
        stretches,
        items: { me: completions("me"), opp: completions("opp") },
        level: {
            2: { me: reached("me", 2), opp: reached("opp", 2) },
            6: { me: reached("me", 6), opp: reached("opp", 6) },
        },
        exactLevels: lv.me.length > 0 && lv.opp.length > 0,
    }
    byCatalog.set(finished, result)
    return result
}

/** The state at `tMs`, or null. */
export function stateAt(p, tMs) {
    if (!p) return null
    return p.stretches.find((s) => s.from <= tMs && tMs < s.to) ?? p.stretches[p.stretches.length - 1] ?? null
}

/** Share of [from, to) minutes spent in each state, over the part of it the game lasted. */
export function shares(p, fromMin, toMin) {
    const out = { ahead: 0, even: 0, behind: 0, total: 0 }
    if (!p) return out
    const a = fromMin * MINUTE
    const b = toMin == null ? p.end : Math.min(toMin * MINUTE, p.end)
    for (const s of p.stretches) {
        const len = Math.min(s.to, b) - Math.max(s.from, a)
        if (len > 0) {
            out[s.state] += len
            out.total += len
        }
    }
    return out
}

/**
 * For each minute 0..until: share of games (that lasted that long) where you were ahead, and
 * where you were behind, at that minute.
 */
export function stateCurve(powers, until) {
    const ahead = []
    const behind = []
    const games = []
    for (let m = 0; m <= until; m++) {
        const t = m * MINUTE + MINUTE / 2
        const live = powers.filter((p) => p && p.end > t)
        const st = live.map((p) => stateAt(p, t)?.state)
        games.push(live.length)
        ahead.push(live.length ? st.filter((s) => s === "ahead").length / live.length : null)
        behind.push(live.length ? st.filter((s) => s === "behind").length / live.length : null)
    }
    return { ahead, behind, games }
}
