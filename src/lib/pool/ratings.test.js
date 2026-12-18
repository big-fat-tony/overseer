import { describe, it, expect } from "vitest"
import {
    UNRATED, tierOf, tierPoints, isRating, normalize, ratingWith, ratingWithSupport, setPillar, setSupport,
    savedRatings, mergeRatings, withEdit, worstCase, pickWhenUnknown, pillarCoverage, bestWorstPillars,
} from "./ratings.js"

const ashe = { base: 1800, pillars: { engage: -250, enchanter: 200, other: 50 }, supports: {}, vs: { Draven: -30 }, enemyDive: 0, enemyTanks: 0, sources: ["ashe_identity"] }
const mf = { base: 1670, pillars: { engage: 330, enchanter: -170, other: -170 }, supports: {}, vs: {}, enemyDive: -30, enemyTanks: -15, sources: [] }
const trist = { base: 1750, pillars: { engage: 100, enchanter: -50, other: -50 }, supports: { Leona: 250 }, vs: {}, enemyDive: 0, enemyTanks: 0, sources: [] }

describe("tiers", () => {
    it("maps ratings to the nearest tier", () => {
        expect(tierOf(2000)).toBe("S")
        expect(tierOf(1850)).toBe("A")
        expect(tierOf(1670)).toBe("B")
        expect(tierOf(1500)).toBe("C")
        expect(tierOf(1100)).toBe("F")
        expect(tierOf(1625)).toBe("B") // a tie goes to the better tier
        expect(tierPoints("E")).toBe(1400)
        expect(tierPoints("X")).toBeNull()
    })
})

describe("ratings", () => {
    it("is base plus the pillar offset, 1500 without one", () => {
        expect(ratingWith(ashe, "enchanter")).toBe(2000)
        expect(ratingWith(ashe, "engage")).toBe(1550)
        expect(ratingWith({ base: 1800, pillars: {} }, "engage")).toBe(UNRATED)
        expect(ratingWith(undefined, "other")).toBe(UNRATED)
        expect(ratingWithSupport(trist, "Leona")).toBe(2000)
        expect(ratingWithSupport(trist, "Lulu")).toBeNull()
    })

    it("stores edits as offsets from base", () => {
        expect(setPillar(ashe, "engage", 1850).pillars).toEqual({ engage: 50, enchanter: 200, other: 50 })
        expect(setSupport(ashe, "Lulu", 2000).supports).toEqual({ Lulu: 200 })
        expect(setSupport(trist, "Leona", null).supports).toEqual({})
        expect(ashe.pillars.engage).toBe(-250)
    })

    it("tells the rating format from old draft conditions", () => {
        expect(isRating(ashe)).toBe(true)
        expect(isRating({ allyCcSupport: 1, vs: {} })).toBe(false)
        expect(savedRatings({ Ashe: ashe, Jinx: { blind: 1 } })).toEqual({ Ashe: normalize(ashe) })
    })

    it("merges saved champions over the defaults one by one", () => {
        const edited = setPillar(ashe, "engage", 2000)
        const merged = mergeRatings({ Ashe: ashe, "Miss Fortune": mf }, { Ashe: edited, Jinx: { lane: {} } })
        expect(merged.Ashe).toEqual(normalize(edited))
        expect(merged["Miss Fortune"]).toEqual(normalize(mf))
        expect(merged.Jinx).toBeUndefined()
    })

    it("saves only champions that differ from their default", () => {
        const defaults = { Ashe: ashe }
        let saved = withEdit({}, defaults, "Ashe", setPillar(ashe, "engage", 1700))
        expect(Object.keys(saved)).toEqual(["Ashe"])
        saved = withEdit(saved, defaults, "Ashe", setPillar(saved.Ashe, "engage", 1550))
        expect(saved).toEqual({})
        saved = withEdit({ Ashe: setPillar(ashe, "other", 2000), Old: { blind: 1 } }, defaults, "Ashe", null)
        expect(saved).toEqual({})
        expect(withEdit({}, defaults, "Kennen", setPillar(null, "engage", 1850))).toEqual({
            Kennen: normalize({ base: UNRATED, pillars: { engage: 350 } }),
        })
    })
})

describe("support unknown", () => {
    it("takes the worst pillar", () => {
        expect(worstCase(ashe)).toEqual({ pillar: "engage", value: 1550, mean: (1550 + 2000 + 1850) / 3 })
    })

    it("picks the best worst case, then the best mean, then pool order", () => {
        const ratings = { Ashe: ashe, "Miss Fortune": mf, Tristana: trist }
        expect(pickWhenUnknown(["Miss Fortune", "Ashe", "Tristana"], ratings).champion).toBe("Tristana")
        expect(pickWhenUnknown(["Miss Fortune", "Ashe"], ratings).champion).toBe("Ashe")
        expect(pickWhenUnknown(["X", "Y"], {}).champion).toBe("X")
        expect(pickWhenUnknown([], ratings)).toBeNull()
    })
})

describe("coverage", () => {
    it("finds the best per pillar and flags pillars without a B", () => {
        const grid = pillarCoverage(["Miss Fortune", "Ashe"], { Ashe: ashe, "Miss Fortune": mf })
        expect(grid.map((p) => [p.key, p.best, p.value, p.gap])).toEqual([
            ["engage", "Miss Fortune", 2000, false],
            ["enchanter", "Ashe", 2000, false],
            ["other", "Ashe", 1850, false],
        ])
        const gaps = pillarCoverage(["Miss Fortune"], { "Miss Fortune": mf })
        expect(gaps.filter((p) => p.gap).map((p) => p.key)).toEqual(["enchanter", "other"])
        expect(pillarCoverage([], {}).every((p) => p.gap && p.best === null)).toBe(true)
    })

    it("ties go to pool order", () => {
        const grid = pillarCoverage(["X", "Y"], {})
        expect(grid[0].best).toBe("X")
        expect(grid[0].gap).toBe(true)
    })

    it("names a champion's best and worst pillar", () => {
        const bw = bestWorstPillars(ashe)
        expect(bw.best?.key).toBe("enchanter")
        expect(bw.worst?.key).toBe("engage")
        expect(bestWorstPillars(undefined)).toEqual({ best: null, worst: null })
    })
})
