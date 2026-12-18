import { describe, it, expect } from "vitest"
import { sortCandidates, barPercent, signed, unavailableLabel, supportText, isUnrated } from "./pickPreview.js"

const c = (championId, score, extra = {}) => ({ championId, unavailable: null, rating: score, adjust: 0, score, tieBreak: score, ...extra })

describe("sortCandidates", () => {
    it("puts available ones first, best score first, ties by tie break then pool order", () => {
        const list = [
            c(1, 1700),
            c(2, 2000, { unavailable: "banned" }),
            c(3, 1850),
            c(4, 1850, { tieBreak: 1900 }),
            c(5, 1700),
        ]
        expect(sortCandidates(list).map((x) => x.championId)).toEqual([4, 3, 1, 5, 2])
    })
    it("handles a missing list", () => {
        expect(sortCandidates(undefined)).toEqual([])
    })
})

describe("labels", () => {
    it("fills bars within 1250..2050", () => {
        expect(barPercent(1250)).toBe(0)
        expect(barPercent(2050)).toBe(100)
        expect(barPercent(1650)).toBe(50)
        expect(barPercent(900)).toBe(0)
        expect(barPercent(2300)).toBe(100)
    })
    it("signs numbers", () => {
        expect(signed(30)).toBe("+30")
        expect(signed(-150)).toBe("\u2212150")
        expect(signed(0.2)).toBe("0")
    })
    it("names why a champion can't be picked", () => {
        expect(unavailableLabel("notOwned")).toBe("Not owned")
        expect(unavailableLabel("taken")).toBe("Taken")
        expect(unavailableLabel(null)).toBe("")
    })
    it("knows the unrated value", () => {
        expect(isUnrated(1500)).toBe(true)
        expect(isUnrated(1550)).toBe(false)
    })
})

describe("supportText", () => {
    const names = new Map([[89, "Leona"]])
    const nameOf = (id) => names.get(id)
    it("names a sure support", () => {
        expect(supportText({ supportRead: "sure", supportPillars: [["engage", 1]], supportChampion: 89 }, nameOf))
            .toBe("Support: Engage (Leona)")
        expect(supportText({ supportRead: "sure", supportPillars: [["enchanter", 1]], supportChampion: null }, nameOf))
            .toBe("Support: Enchanter")
    })
    it("gives the odds when unsure", () => {
        expect(supportText({ supportRead: "odds", supportPillars: [["enchanter", 0.4], ["engage", 0.6]] }, nameOf))
            .toBe("Support unsure: 60% engage, 40% enchanter — picking the safest")
    })
    it("says when it's unknown", () => {
        expect(supportText({ supportRead: "unknown", supportPillars: [] }, nameOf)).toBe("Support unknown — picking the safest")
    })
})
