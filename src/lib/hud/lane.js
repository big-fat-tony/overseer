// The bot lane matchup from its four picks (`lane` from the backend: own, allySupport,
// enemyAdc, enemySupport, each { champion, range, melee, marksman } once known).

/**
 * Who outranges whom, as the boxes label it; null until both are known.
 * @param {{ range: number } | null | undefined} own
 * @param {{ range: number } | null | undefined} enemy
 * @returns {{ text: string, tone: "good" | "bad" | "even" } | null}
 */
export function rangeGap(own, enemy) {
    if (!own || !enemy) return null
    const d = own.range - enemy.range
    if (d > 0) return { text: `You outrange by ${d}`, tone: "good" }
    if (d < 0) return { text: `They outrange by ${-d}`, tone: "bad" }
    return { text: "Even range", tone: "even" }
}

/**
 * "Likely · 11 of 20" for a predicted pick, "" for a locked one.
 * @param {{ likely?: { games: number, of: number } } | null | undefined} pick
 */
export function likelyTag(pick) {
    return pick?.likely ? `Likely · ${pick.likely.games} of ${pick.likely.of}` : ""
}

/**
 * "Ranged · 600" for a box's tag.
 * @param {{ range: number, melee: boolean } | null | undefined} pick
 */
export function rangeTag(pick) {
    return pick ? `${pick.melee ? "Melee" : "Ranged"} · ${pick.range}` : ""
}

/**
 * What the supports' kinds say about the lane, once both supports are locked.
 * @param {any} lane
 * `likely` when our support hasn't locked and their predicted pick stands in.
 * @returns {{ title: string, line: string, likely: boolean } | null}
 */
export function supportDuel(lane) {
    const ours = lane?.allySupport
    const theirs = lane?.enemySupport
    if (!ours || !theirs) return null
    const kind = (/** @type {any} */ p) => (p.melee ? "melee" : "ranged")
    const title = `${cap(kind(ours))} vs ${kind(theirs)} support`
    const line =
        ours.melee && !theirs.melee ? "You have the engage, they poke: play for all-ins when your support goes in."
        : !ours.melee && theirs.melee ? `They have the engage, you poke: trade from range and respect ${theirs.champion}.`
        : ours.melee ? "Both supports engage: whoever lands theirs first wins the fight."
        : "A poke lane: range and HP bars decide who takes space."
    return { title, line, likely: !!ours.likely }
}

/**
 * The lane box's lines, from whatever is locked so far; null until we and an enemy bot
 * laner are known.
 * @param {any} lane
 */
export function laneBox(lane) {
    if (!lane?.own || !(lane.enemyAdc || lane.enemySupport)) return null
    return {
        adc: rangeGap(lane.own, lane.enemyAdc),
        support: supportDuel(lane),
    }
}

/** @param {string} s */
const cap = (s) => s.charAt(0).toUpperCase() + s.slice(1)
