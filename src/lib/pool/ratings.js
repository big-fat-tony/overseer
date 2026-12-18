// Pick ratings, support first: each marksman has a base rating plus an offset for each kind of
// support ("pillar") and for supports a guide names. Mirrors `Rating` and `score()` in
// src-tauri/src/application/features/auto_pick_ban/draft_pick_strategy.rs.

/** The kinds of support our pick is rated against, in the order the Rust side lists them. */
export const PILLARS = [
    { key: "engage", label: "Engage", hint: "Leona, Nautilus, Rell..." },
    { key: "enchanter", label: "Enchanter", hint: "Lulu, Janna, Milio..." },
    { key: "other", label: "Other", hint: "mages, wardens, the rest" },
]

/** Tier points, best first. */
export const TIERS = [
    { tier: "S", points: 2000 },
    { tier: "A", points: 1850 },
    { tier: "B", points: 1700 },
    { tier: "C", points: 1550 },
    { tier: "E", points: 1400 },
    { tier: "F", points: 1250 },
]

/** The rating of a pillar a champion has no tier for (a little below C). */
export const UNRATED = 1500
/** A pillar is covered when the pool has a champion rated at least this (B). */
export const COVERED = 1700
/** The most the enemy bot lane and comp move a rating, either way. */
export const ADJUST_CAP = 100

/**
 * @typedef {{ base: number, pillars: Record<string, number>, supports: Record<string, number>,
 *   vs: Record<string, number>, enemyDive: number, enemyTanks: number, sources: string[] }} Rating
 */

/** The nearest tier to a rating (a tie goes to the better tier). */
export function tierOf(/** @type {number} */ rating) {
    let best = TIERS[0]
    for (const t of TIERS) {
        if (Math.abs(rating - t.points) < Math.abs(rating - best.points)) best = t
    }
    return best.tier
}

/** The points of a tier letter, or null. */
export const tierPoints = (/** @type {string} */ tier) => TIERS.find((t) => t.tier === tier)?.points ?? null

/** True for an entry in the rating format (old "draft conditions" entries have no base). */
export const isRating = (/** @type {any} */ r) => !!r && typeof r === "object" && typeof r.base === "number"

const num = (/** @type {any} */ v, /** @type {number} */ fallback) => (typeof v === "number" && Number.isFinite(v) ? v : fallback)

/**
 * A full Rating from a possibly partial one. A champion without one is unrated: every pillar 1500.
 * @param {any} r
 * @returns {Rating}
 */
export function normalize(r) {
    return {
        base: num(r?.base, UNRATED),
        pillars: { ...(r?.pillars ?? {}) },
        supports: { ...(r?.supports ?? {}) },
        vs: { ...(r?.vs ?? {}) },
        enemyDive: num(r?.enemyDive, 0),
        enemyTanks: num(r?.enemyTanks, 0),
        sources: [...(r?.sources ?? [])],
    }
}

/** The rating with a support of this pillar: base + offset, or 1500 without one. */
export function ratingWith(/** @type {any} */ r, /** @type {string} */ pillar) {
    const offset = r?.pillars?.[pillar]
    return typeof offset === "number" && typeof r?.base === "number" ? r.base + offset : UNRATED
}

/** The rating with a named support: its own offset when a guide names it, else null. */
export function ratingWithSupport(/** @type {any} */ r, /** @type {string} */ support) {
    const offset = r?.supports?.[support]
    return typeof offset === "number" ? num(r?.base, UNRATED) + offset : null
}

/** A copy of the rating with one pillar set to a rating (stored as an offset from base). */
export function setPillar(/** @type {any} */ r, /** @type {string} */ pillar, /** @type {number} */ rating) {
    const n = normalize(r)
    return { ...n, pillars: { ...n.pillars, [pillar]: rating - n.base } }
}

/** A copy with a named support set to a rating (an offset from base), or removed when null. */
export function setSupport(/** @type {any} */ r, /** @type {string} */ support, /** @type {number | null} */ rating) {
    const n = normalize(r)
    const supports = { ...n.supports }
    if (rating == null) delete supports[support]
    else supports[support] = rating - n.base
    return { ...n, supports }
}

/** Saved entries in the rating format only; old-format entries are dropped. */
export function savedRatings(/** @type {any} */ saved) {
    /** @type {Record<string, Rating>} */
    const out = {}
    for (const [name, r] of Object.entries(saved ?? {})) {
        if (isRating(r)) out[name] = normalize(r)
    }
    return out
}

/** Saved ratings over the defaults, per champion (as the Rust side merges them). */
export function mergeRatings(/** @type {any} */ defaults, /** @type {any} */ saved) {
    /** @type {Record<string, Rating>} */
    const out = {}
    for (const [name, r] of Object.entries(defaults ?? {})) out[name] = normalize(r)
    return { ...out, ...savedRatings(saved) }
}

/** Same numbers and lists, whatever order the keys are in. */
export function sameRating(/** @type {any} */ a, /** @type {any} */ b) {
    const canon = (/** @type {any} */ r) => {
        const n = normalize(r)
        const sorted = (/** @type {Record<string, number>} */ m) => Object.entries(m).sort(([x], [y]) => x.localeCompare(y))
        return JSON.stringify([n.base, sorted(n.pillars), sorted(n.supports), sorted(n.vs), n.enemyDive, n.enemyTanks, n.sources])
    }
    return canon(a) === canon(b)
}

/**
 * The saved map after editing one champion: an edit back to the default removes the entry, as
 * does `rating` null (reset).
 * @param {Record<string, any>} saved
 * @param {Record<string, any>} defaults
 * @param {string} champion
 * @param {any} rating
 */
export function withEdit(saved, defaults, champion, rating) {
    const out = savedRatings(saved)
    const fallback = defaults?.[champion]
    if (rating == null || (fallback && sameRating(rating, fallback))) delete out[champion]
    else out[champion] = normalize(rating)
    return out
}

/** The worst and mean rating over the three pillars: how a pick does when the support is unknown. */
export function worstCase(/** @type {any} */ r) {
    const values = PILLARS.map((p) => ({ pillar: p.key, value: ratingWith(r, p.key) }))
    const worst = values.reduce((a, b) => (b.value < a.value ? b : a))
    const mean = values.reduce((s, v) => s + v.value, 0) / values.length
    return { pillar: worst.pillar, value: worst.value, mean }
}

/**
 * Who is picked while our support's pillar is unknown: the best worst case, then the best mean,
 * then pool order. Null for an empty pool.
 * @param {string[]} pool
 * @param {Record<string, any>} ratings
 */
export function pickWhenUnknown(pool, ratings) {
    let best = null
    for (const champion of pool) {
        const w = worstCase(ratings[champion])
        if (!best || w.value > best.value || (w.value === best.value && w.mean > best.mean)) {
            best = { champion, ...w }
        }
    }
    return best
}

/**
 * Per pillar: each pool champion's rating, the best (first in pool order on a tie, as the pick
 * goes) and whether the pillar is a gap (nobody rated B or better).
 * @param {string[]} pool
 * @param {Record<string, any>} ratings
 */
export function pillarCoverage(pool, ratings) {
    return PILLARS.map((pillar) => {
        const scores = pool.map((champion) => ({ champion, value: ratingWith(ratings[champion], pillar.key) }))
        const top = scores.reduce((a, b) => (b.value > a.value ? b : a), scores[0] ?? null)
        return {
            ...pillar,
            scores,
            best: top?.champion ?? null,
            value: top?.value ?? null,
            gap: !top || top.value < COVERED,
        }
    })
}

/** A champion's best and worst pillar, or null for each when they're all equal. */
export function bestWorstPillars(/** @type {any} */ r) {
    const values = PILLARS.map((p) => ({ ...p, value: ratingWith(r, p.key) }))
    const max = Math.max(...values.map((v) => v.value))
    const min = Math.min(...values.map((v) => v.value))
    if (max === min) return { best: null, worst: null }
    return { best: values.find((v) => v.value === max), worst: values.find((v) => v.value === min) }
}
