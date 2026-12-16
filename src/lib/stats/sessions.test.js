import { describe, it, expect } from "vitest"
import { sessions, winRate, byGameInSession, afterResults, byTimeOfDay, bySessionLength, habitHint } from "./sessions.js"

const H = 3600 * 1000
const day = Date.parse("2026-12-16T00:00:00")
// a game every 40 min (30 min long, 10 min gap) from `start` hours
const run = (start, results) =>
    [...results].map((r, i) => ({ playedAt: day + start * H + i * 40 * 60000, durationS: 1800, win: r === "W" }))

describe("sessions", () => {
    it("splits on an hour without play", () => {
        const g = [...run(10, "WL"), ...run(20, "LLW")]
        expect(sessions(g).map((s) => s.length)).toEqual([2, 3])
    })
    it("gives honest intervals", () => {
        const r = winRate(2, 2)
        expect(r.rate).toBe(1)
        expect(r.lo).toBeGreaterThan(0.3)
        expect(r.lo).toBeLessThan(0.4)
        expect(r.hi).toBe(1)
        expect(winRate(0, 0)).toBeNull()
    })
    it("win rate by game in session and after results", () => {
        const g = [...run(10, "WLL"), ...run(20, "LLLW")]
        const pos = byGameInSession(g, 3)
        expect(pos.map((p) => p.games)).toEqual([2, 2, 3])
        expect(pos[0].wins).toBe(1)
        const after = afterResults(g)
        // after W: L ; after one L: L, L ; after 2+ L: L, W
        expect(after.map((a) => a.games)).toEqual([1, 2, 2])
        expect(after[2].wins).toBe(1)
    })
    it("time of day and session length", () => {
        const g = [...run(1, "W"), ...run(20, "LLLLL")]
        expect(byTimeOfDay(g).map((b) => b.games)).toEqual([1, 0, 0, 5])
        expect(bySessionLength(g).map((b) => b.games)).toEqual([1, 0, 5])
    })
    it("hints only when the gap is clear", () => {
        expect(habitHint(run(10, "WL"))).toBeNull()
        // after a win: always win again; after two losses: always lose
        const tilt = [...run(0, "WWWWWW"), ...run(6, "LLLLLLLL"), ...run(12, "WWWWW")]
        expect(habitHint(tilt)).toMatch(/two losses/)
    })
})
