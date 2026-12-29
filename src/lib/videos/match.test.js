import { describe, it, expect } from "vitest"
import { gameTime, recordingFor, videoTime } from "./match.js"

const t = Date.parse("2026-12-16T19:55:00+01:00")
const rec = (name, startMin, champion, extra = {}) => ({
    name, path: name, exists: true, recording: false,
    info: { champion, startedAt: new Date(t + startMin * 60000).toISOString(), gameStartS: 80 }, ...extra,
})

describe("recording of a game", () => {
    const rows = [rec("a", 1.5, "Miss Fortune"), rec("b", 40, "Miss Fortune"), rec("c", 2, "Ashe"), rec("d", 1, "Miss Fortune", { exists: false })]
    it("picks the closest recording of the same champion", () => {
        expect(recordingFor({ playedAt: t }, rows, "Miss Fortune")?.name).toBe("a")
        expect(recordingFor({ playedAt: t }, rows, "Ashe")?.name).toBe("c")
        expect(recordingFor({ playedAt: t }, rows, "Jinx")).toBeNull()
        expect(recordingFor({ playedAt: t + 3 * 3600000 }, rows, "Miss Fortune")).toBeNull()
    })
    it("turns game time into video time", () => {
        expect(videoTime(rows[0], 60000)).toBe(125)
        expect(videoTime({ info: {} }, 5000)).toBe(0)
    })
    it("and back: the 3D replay and the video lead to the same moment", () => {
        for (const row of [rows[0], { info: { gameStartS: 12.4 } }, { info: null }]) {
            for (const s of [0, 0.4, 93, 1801.7]) expect(gameTime(row, videoTime(row, s * 1000, 0))).toBeCloseTo(s, 6)
        }
        expect(gameTime({ info: { gameStartS: 12 } }, 105)).toBe(93)
        expect(gameTime(rows[0], 30), "on the loading screen").toBe(0)
    })
})
