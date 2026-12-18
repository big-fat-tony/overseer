import { describe, it, expect } from "vitest"
import { rangeGap } from "./range.js"

describe("rangeGap", () => {
    const duel = (own, enemy) => ({ own: { champion: "A", range: own }, enemy: enemy == null ? null : { champion: "B", range: enemy } })
    it("says who outranges whom", () => {
        expect(rangeGap(duel(600, 550))).toEqual({ text: "You outrange by 50", tone: "good" })
        expect(rangeGap(duel(500, 650))).toEqual({ text: "They outrange by 150", tone: "bad" })
        expect(rangeGap(duel(550, 550))).toEqual({ text: "Even range", tone: "even" })
    })
    it("waits for the enemy marksman", () => {
        expect(rangeGap(duel(600, null))).toBe(null)
        expect(rangeGap(null)).toBe(null)
    })
})
