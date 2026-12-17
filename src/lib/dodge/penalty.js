// Riot's queue-dodge penalty, worked out from an account's dodges (Riot support, "Queue
// Dodging"): the 1st dodge locks the queue for 6 min and costs 5 LP, the 2nd 30 min and
// 15 LP, the 3rd and later 12 h and 15 LP. Each dodge adds 24 h to a timer and moves the
// account up a level; the level drops by one for every 24 h of it that runs out. LP is only
// lost in ranked queues. In Master and above a dodge costs more (and counts as a loss).

export const HOUR = 3600 * 1000
export const DAY = 24 * HOUR
export const LEVELS = [
    { lockoutMin: 6, lp: 5 },
    { lockoutMin: 30, lp: 15 },
    { lockoutMin: 720, lp: 15 },
]
export const RANKED_QUEUES = new Set([420, 440])

/** @param {number} level 1 or more */
export const penaltyFor = (level) => LEVELS[Math.min(Math.max(level, 1), LEVELS.length) - 1]

/**
 * @typedef {{ at: number, queueId?: number, lockoutS?: number, manual?: boolean }} Dodge
 * @typedef {Dodge & { level: number, lockoutEnd: number, lp: number }} CountedDodge
 */

/** Each dodge with the level it was at, its lockout and LP; and when the timer ends. */
export function replay(/** @type {Dodge[]} */ dodges) {
    let timerEnd = 0
    /** @type {CountedDodge[]} */
    const counted = []
    for (const d of [...dodges].sort((a, b) => a.at - b.at)) {
        const remaining = Math.max(0, timerEnd - d.at)
        const level = Math.ceil(remaining / DAY) + 1
        const p = penaltyFor(level)
        // the client's own lockout, when overseer read it, beats the rule
        const lockoutMs = d.lockoutS ? d.lockoutS * 1000 : p.lockoutMin * 60000
        counted.push({ ...d, level, lockoutEnd: d.at + lockoutMs, lp: RANKED_QUEUES.has(d.queueId ?? 420) ? p.lp : 0 })
        timerEnd = d.at + remaining + DAY
    }
    return { counted, timerEnd }
}

/**
 * Where an account stands at `now`.
 * @returns {{ level: number, dropsAt: number|null, cleanAt: number|null, lockedUntil: number|null,
 *   next: {lockoutMin:number, lp:number}, nextLevel: number, lastDay: { count: number, lp: number },
 *   counted: CountedDodge[] }}
 */
export function dodgeStatus(/** @type {Dodge[]} */ dodges, now = Date.now()) {
    const { counted, timerEnd } = replay(dodges)
    const remaining = Math.max(0, timerEnd - now)
    const level = Math.ceil(remaining / DAY)
    const last = counted.at(-1)
    const recent = counted.filter((d) => d.at > now - DAY)
    return {
        level,
        dropsAt: level ? timerEnd - (level - 1) * DAY : null,
        cleanAt: level ? timerEnd : null,
        lockedUntil: last && last.lockoutEnd > now ? last.lockoutEnd : null,
        nextLevel: level + 1,
        next: penaltyFor(level + 1),
        lastDay: { count: recent.length, lp: recent.reduce((s, d) => s + d.lp, 0) },
        counted,
    }
}

/** "6 min", "12 h", "1 h 30 min". */
export function minutesText(/** @type {number} */ min) {
    if (min < 60) return `${min} min`
    const h = Math.floor(min / 60)
    const m = min % 60
    return m ? `${h} h ${m} min` : `${h} h`
}

/** Time left as "4:05", "1 h 12 min", "23 h". */
export function leftText(/** @type {number} */ ms) {
    const s = Math.max(0, Math.ceil(ms / 1000))
    if (s < 3600) return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`
    const min = Math.ceil(s / 60)
    return min >= 20 * 60 ? `${Math.floor(min / 60)} h` : minutesText(min)
}
