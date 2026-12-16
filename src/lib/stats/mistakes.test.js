import { describe, it, expect } from "vitest"
import { findMistakes, csBaseline, mistakeReport } from "./mistakes.js"

const M = 60000
const frame = (minute, cs, currentGold = 0) => ({ slot: "me", minute, tMs: minute * M, cs, gold: 0, xp: 0, level: 1, currentGold })
const death = (min, x, y, participants) => ({ kind: "death", subject: "me", tMs: min * M, x, y, participants })

const game = (frames, events) => ({ timeline: { frames, events } })

describe("mistakes", () => {
    it("finds unspent gold, lane 1v1s, side-lane catches and lost objectives", () => {
        const g = game(
            [frame(4, 30, 200), frame(19, 150, 1500), frame(14, 100)],
            [
                death(4.5, 13000, 1000, 1), // bot lane, 1v1 in laning
                death(19.5, 1000, 13000, 2), // top lane after laning, 1500 gold
                { kind: "baron", subject: "enemy", tMs: 20.5 * M, x: 0, y: 0, participants: 0 },
                death(25, 7400, 7400, 4), // mid, 4 enemies: nothing
            ],
        )
        const found = findMistakes(g).map((m) => m.kind)
        expect(found).toEqual(["solo", "gold", "caught", "objective"])
    })
    it("ignores objectives your team took or long after", () => {
        const g = game([], [death(20, 7400, 7400, 3), { kind: "dragon", subject: "ally", tMs: 20.5 * M }, { kind: "dragon", subject: "enemy", tMs: 23 * M }])
        expect(findMistakes(g)).toEqual([])
    })
    it("flags low CS against your own median", () => {
        const games = [100, 110, 120, 80].map((cs) => game([frame(14, cs)], []))
        expect(csBaseline(games, 14)).toBe(105)
        const report = mistakeReport(games)
        expect(report.counts.cs).toBe(1)
        expect(report.series.cs).toEqual([0, 0, 0, 1])
    })
    it("copes with games without a timeline", () => {
        expect(findMistakes({})).toEqual([])
        expect(mistakeReport([{}]).counts.gold).toBe(0)
    })
})
