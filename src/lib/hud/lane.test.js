import { describe, it, expect } from "vitest"
import { rangeGap, rangeTag, likelyTag, supportDuel, laneBox } from "./lane.js"

const pick = (champion, range) => ({ champion, range, melee: range <= 325, marksman: range >= 500 })

describe("rangeGap", () => {
    it("says who outranges whom", () => {
        expect(rangeGap(pick("Ashe", 600), pick("Twitch", 550))).toEqual({ text: "You outrange by 50", tone: "good" })
        expect(rangeGap(pick("Miss Fortune", 550), pick("Caitlyn", 650))).toEqual({ text: "They outrange by 100", tone: "bad" })
        expect(rangeGap(pick("Jinx", 525), pick("Lucian", 525))).toEqual({ text: "Even range", tone: "even" })
    })
    it("waits for both", () => {
        expect(rangeGap(pick("Ashe", 600), null)).toBe(null)
    })
})

describe("rangeTag", () => {
    it("names melee or ranged with the range", () => {
        expect(rangeTag(pick("Leona", 125))).toBe("Melee · 125")
        expect(rangeTag(pick("Lulu", 550))).toBe("Ranged · 550")
        expect(rangeTag(null)).toBe("")
    })
})

describe("supportDuel", () => {
    it("reads the lane from the supports' kinds", () => {
        const lane = (a, e) => ({ allySupport: a, enemySupport: e })
        expect(supportDuel(lane(pick("Leona", 125), pick("Lulu", 550))).title).toBe("Melee vs ranged support")
        expect(supportDuel(lane(pick("Lulu", 550), pick("Nautilus", 175))).line).toMatch(/respect Nautilus/)
        expect(supportDuel(lane(pick("Leona", 125), pick("Alistar", 125))).title).toBe("Melee vs melee support")
        expect(supportDuel(lane(pick("Lulu", 550), null))).toBe(null)
    })
})

describe("laneBox", () => {
    it("shows once we and an enemy bot laner are locked", () => {
        expect(laneBox({ own: pick("Ashe", 600) })).toBe(null)
        const box = laneBox({ own: pick("Ashe", 600), enemySupport: pick("Leona", 125) })
        expect(box).toEqual({ adc: null, support: null })
        expect(laneBox({ own: pick("Ashe", 600), enemyAdc: pick("Caitlyn", 650) }).adc.tone).toBe("bad")
    })
})

describe("predicted support", () => {
    const lulu = { ...pick("Lulu", 550), likely: { games: 11, of: 20 } }
    it("tags a likely pick with how often they played it", () => {
        expect(likelyTag(lulu)).toBe("Likely · 11 of 20")
        expect(likelyTag(pick("Lulu", 550))).toBe("")
    })
    it("marks the lane read as a prediction", () => {
        const duel = supportDuel({ allySupport: lulu, enemySupport: pick("Leona", 125) })
        expect(duel).toMatchObject({ title: "Ranged vs melee support", likely: true })
        expect(supportDuel({ allySupport: pick("Lulu", 550), enemySupport: pick("Leona", 125) }).likely).toBe(false)
    })
})
