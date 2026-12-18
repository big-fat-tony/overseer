/**
 * The difference between our attack range and the enemy marksman's, as the HUD labels it.
 * Null until the enemy marksman is known.
 * @param {{ own: { range: number }, enemy: { range: number } | null } | null | undefined} range
 * @returns {{ text: string, tone: "good" | "bad" | "even" } | null}
 */
export function rangeGap(range) {
    if (!range?.enemy) return null
    const d = range.own.range - range.enemy.range
    if (d > 0) return { text: `You outrange by ${d}`, tone: "good" }
    if (d < 0) return { text: `They outrange by ${-d}`, tone: "bad" }
    return { text: "Even range", tone: "even" }
}
