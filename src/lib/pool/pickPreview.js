// The champion select pick preview: every pool champion's running score for our position, as
// the `pick-preview` event sends it (Preview in src-tauri/.../auto_pick_ban/pick_preview.rs).

import { PILLARS, UNRATED } from "./ratings.js"

/** The score range the bars cover (a little past F to a little past S). */
export const BAR_MIN = 1250
export const BAR_MAX = 2050

const UNAVAILABLE = /** @type {Record<string, string>} */ ({
    banned: "Banned",
    taken: "Taken",
    notOwned: "Not owned",
})

/** "Banned" / "Taken" / "Not owned", or "" when the champion can be picked. */
export const unavailableLabel = (/** @type {string | null | undefined} */ why) =>
    why ? (UNAVAILABLE[why] ?? "Unavailable") : ""

/**
 * The candidates best first: available ones by score, then tie break, then pool order;
 * unavailable ones after, in the same order.
 * @param {any[]} candidates
 */
export function sortCandidates(candidates) {
    return (candidates ?? [])
        .map((c, i) => ({ c, i }))
        .sort((a, b) =>
            (a.c.unavailable ? 1 : 0) - (b.c.unavailable ? 1 : 0)
            || b.c.score - a.c.score
            || b.c.tieBreak - a.c.tieBreak
            || a.i - b.i)
        .map(({ c }) => c)
}

/** How far a score fills its bar, 0..100. */
export function barPercent(/** @type {number} */ score) {
    const p = ((score - BAR_MIN) / (BAR_MAX - BAR_MIN)) * 100
    return Math.max(0, Math.min(100, p))
}

/** A whole number with a real minus sign and a plus for positives: "+30", "−150", "0". */
export function signed(/** @type {number} */ n) {
    const r = Math.round(n)
    return r > 0 ? `+${r}` : r < 0 ? `\u2212${-r}` : "0"
}

/** True when the rating means "no tier for this support". */
export const isUnrated = (/** @type {number} */ rating) => Math.round(rating) === UNRATED

const pillarLabel = (/** @type {string} */ key) => PILLARS.find((p) => p.key === key)?.label ?? key

/**
 * The support read in words.
 * @param {any} preview
 * @param {(id: number) => string | undefined} nameOf
 */
export function supportText(preview, nameOf) {
    const pillars = /** @type {[string, number][]} */ (preview?.supportPillars ?? [])
    if (preview?.supportRead === "sure" && pillars.length) {
        const name = preview.supportChampion != null ? nameOf(preview.supportChampion) : undefined
        return `Support: ${pillarLabel(pillars[0][0])}${name ? ` (${name})` : ""}`
    }
    if (preview?.supportRead === "odds" && pillars.length) {
        const odds = [...pillars]
            .sort((a, b) => b[1] - a[1])
            .map(([p, share]) => `${Math.round(share * 100)}% ${pillarLabel(p).toLowerCase()}`)
            .join(", ")
        return `Support unsure: ${odds} — picking the safest`
    }
    return "Support unknown — picking the safest"
}
