import { describe, it, expect } from "vitest"
import { ageText, minutesLeft, keyStatus } from "./riotKey.js"

const set = 1_800_000_000 // seconds
const after = (h, m = 0) => (set + h * 3600 + m * 60) * 1000

describe("Riot key age", () => {
    it("counts whole hours, then hours and minutes near the end", () => {
        expect(ageText(set, after(0, 0))).toBe("just now")
        expect(ageText(set, after(0, 12))).toBe("12 min ago")
        expect(ageText(set, after(5, 40))).toBe("5 h ago")
        expect(ageText(set, after(19, 59))).toBe("19 h ago")
        expect(ageText(set, after(20, 5))).toBe("20 h 5 min ago")
        expect(ageText(set, after(23, 12))).toBe("23 h 12 min ago")
        expect(ageText(set, after(26, 30))).toBe("26 h ago")
    })
    it("says when it was set, without guessing when it runs out", () => {
        expect(minutesLeft(set, after(23, 12))).toBe(48)
        expect(keyStatus(set, after(23, 12))).toMatch(/^set .+ · 23 h 12 min ago$/)
        expect(keyStatus(set, after(30))).toMatch(/^set .+ · 30 h ago$/)
        expect(keyStatus(set, after(1))).toMatch(/^set .+ · 1 h ago$/)
    })
})
