import { describe, it, expect } from "vitest"
import { mapPoints, zoneOf, zoneCounts, heatGrid, toImage, phaseOf } from "./heatmap.js"

const ev = (kind, tMin, x, y, participants = 1, subject = "me") => ({ kind, subject, tMs: tMin * 60000, x, y, participants })
const games = [
    { win: false, timeline: { events: [ev("death", 5, 13000, 1000), ev("death", 20, 7400, 7400, 3), ev("kill", 6, 12000, 1500)] } },
    { win: true, timeline: { events: [ev("death", 30, 4000, 10500, 4), ev("death", 8, 0, 0), ev("death", 9, 500, 500, 1, "opp")] } },
    { win: true },
]

describe("heatmap", () => {
    it("collects your events of one kind, skipping unplaced ones", () => {
        expect(mapPoints(games).length).toBe(3)
        expect(mapPoints(games, { kind: "kill" }).length).toBe(1)
    })
    it("filters by phase and fight size", () => {
        expect(mapPoints(games, { phase: "early" }).map((p) => p.tMs / 60000)).toEqual([5])
        expect(mapPoints(games, { phase: "late" }).map((p) => p.tMs / 60000)).toEqual([30])
        expect(mapPoints(games, { fight: "solo" }).length).toBe(1)
        expect(mapPoints(games, { fight: "group" }).length).toBe(2)
    })
    it("names rough zones", () => {
        expect(zoneOf(13000, 1000)).toBe("bot")
        expect(zoneOf(1000, 13000)).toBe("top")
        expect(zoneOf(7400, 7400)).toBe("mid")
        expect(zoneOf(1000, 1000)).toBe("base")
        expect(zoneOf(4000, 10500)).toBe("river")
        expect(zoneOf(4000, 7000)).toBe("jungle")
        expect(zoneCounts(mapPoints(games))).toEqual([["bot", 1], ["mid", 1], ["river", 1]])
    })
    it("puts points on the image and a grid", () => {
        const [u, v] = toImage(-120, -120)
        expect([u, v]).toEqual([0, 1])
        const g = heatGrid(mapPoints(games), 10)
        expect(g.max).toBe(1)
        expect(g.cells.length).toBe(3)
        expect(phaseOf(14 * 60000, 14, 25)).toBe("mid")
    })
})
