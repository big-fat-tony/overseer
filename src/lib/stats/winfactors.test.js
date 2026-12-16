import { describe, it, expect } from "vitest"
import { winFactors, FACTORS } from "./winfactors.js"

// a game of 25 minutes where you end laning `lead` gold ahead of your opponent
const frames = (lead) =>
    Array.from({ length: 26 }, (_, m) => [
        { slot: "me", minute: m, tMs: m * 60000, gold: 500 + m * 400 + (m >= 14 ? lead : 0), cs: m * 7, xp: m * 500, level: 1 },
        { slot: "opp", minute: m, tMs: m * 60000, gold: 500 + m * 400, cs: m * 7, xp: m * 500, level: 1 },
    ]).flat()
const game = (lead, win, events = []) => ({ win, durationS: 1500, timeline: { frames: frames(lead), events } })

describe("what wins your games", () => {
    it("compares win rates on each side of a factor", () => {
        const games = [
            ...Array.from({ length: 12 }, () => game(800, true)),
            ...Array.from({ length: 3 }, () => game(800, false)),
            ...Array.from({ length: 3 }, () => game(-800, true)),
            ...Array.from({ length: 12 }, () => game(-800, false)),
        ]
        const gold = winFactors(games).find((r) => r.factor.key === "gold14")
        expect(gold.good.n).toBe(15)
        expect(gold.good.rate).toBeCloseTo(0.8)
        expect(gold.bad.rate).toBeCloseTo(0.2)
        expect(gold.gap).toBeCloseTo(0.6)
        expect(gold.clear).toBe(true)
        // the clearest factor comes first
        expect(winFactors(games)[0].factor.key).toBe("gold14")
    })
    it("is unclear on a handful of games and empty without data", () => {
        const few = [game(800, true), game(-800, false), game(800, false), game(-800, true)]
        expect(winFactors(few).find((r) => r.factor.key === "gold14").clear).toBe(false)
        const none = winFactors([{ win: true }])
        expect(none.every((r) => r.gap === null)).toBe(true)
        expect(none.length).toBe(FACTORS.length)
    })
    it("reads deaths and objectives from events", () => {
        const g = game(0, true, [
            { kind: "death", subject: "me", tMs: 5 * 60000, participants: 1 },
            { kind: "dragon", subject: "enemy", tMs: 8 * 60000 },
            { kind: "tower", subject: "ally", tMs: 12 * 60000 },
        ])
        const of = (k) => FACTORS.find((f) => f.key === k).of(g)
        expect(of("deaths14")).toBe(false)
        expect(of("firstBlood")).toBe(false)
        expect(of("dragons20")).toBe(false)
        expect(of("firstTower")).toBe(true)
        expect(of("gold14")).toBeNull()
    })
})
