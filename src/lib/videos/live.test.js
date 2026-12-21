import { describe, it, expect } from "vitest"
import { createLive, applyMessage, liveOverlay, pickSource, needsRestart, statusText, covers, liveWanted, loadLiveAuto, saveLiveAuto, BEHIND_S } from "./live.js"
import { bracketStyle, bracketPaths, floatStyle, unitsAt, available } from "./overlay.js"

const hello = { type: "hello", version: 1, source: { w: 2560, h: 1440 }, ddragon: { version: "16.24.1" }, legend: [], producer: { device: "cuda" } }
const frame = (t, units = []) => ({ t, units })

describe("live stream", () => {
    it("keeps chunks of the current session and drops older ones", () => {
        const live = createLive()
        applyMessage(live, hello)
        applyMessage(live, { type: "reset", session: 1, start: 100 })
        applyMessage(live, { type: "chunk", session: 1, frames: [frame(100), frame(100.5)], rows: [], flags: [] })
        applyMessage(live, { type: "reset", session: 2, start: 300 })
        expect(applyMessage(live, { type: "chunk", session: 1, frames: [frame(101)], rows: [], flags: [] })).toBe(false)
        applyMessage(live, { type: "chunk", session: 2, frames: [frame(300)], rows: [], flags: [] })
        expect(live.frames.map((f) => f.t)).toEqual([300])
    })

    it("replaces a re-sent ability segment and warning in place", () => {
        const live = createLive()
        applyMessage(live, hello)
        applyMessage(live, { type: "reset", session: 1, start: 0 })
        const seg = (t1) => ({ champion: "Thresh", seq: 1, t0: 0, t1, level: 1, abilities: [] })
        applyMessage(live, { type: "chunk", session: 1, frames: [frame(0)], rows: [seg(0.5)], flags: [{ id: 3, t0: 0, t1: 0.75, text: "x" }] })
        applyMessage(live, { type: "chunk", session: 1, frames: [frame(0.6)], rows: [seg(1.0)], flags: [{ id: 3, t0: 0, t1: 1.2, text: "x" }] })
        const o = liveOverlay(live)
        expect(o.ability_rows[0].segments).toHaveLength(1)
        expect(o.ability_rows[0].segments[0].t1).toBe(1.0)
        expect(o.flags).toEqual([{ id: 3, t0: 0, t1: 1.2, text: "x" }])
    })

    it("keeps wave spans by id, re-sent spans replace, and no spans means no wave layer", () => {
        const live = createLive()
        applyMessage(live, hello)
        applyMessage(live, { type: "reset", session: 1, start: 0 })
        expect(liveOverlay(live).waves).toBeNull()
        const span = (id, t0, t1, text) => ({ id, t0, t1, text, color: "#c0c0c0" })
        applyMessage(live, { type: "chunk", session: 1, frames: [frame(0)], waves: [span(2, 10, 12, "Waves fighting"), span(1, 4, 9, "Your wave pushing")] })
        applyMessage(live, { type: "chunk", session: 1, frames: [frame(1)], waves: [span(2, 10, 15, "Waves fighting")] })
        expect(liveOverlay(live).waves.map((w) => [w.id, w.t1])).toEqual([[1, 9], [2, 15]])
        applyMessage(live, { type: "reset", session: 2, start: 50 })
        expect(liveOverlay(live).waves).toBeNull()
    })

    it("has no overlay before hello, and says no GPU on a CPU service", () => {
        const live = createLive()
        expect(liveOverlay(live)).toBeNull()
        applyMessage(live, { ...hello, producer: { device: "cpu" } })
        expect(statusText(live)).toBe("no GPU")
    })

    it("reports an error quietly", () => {
        const live = createLive()
        applyMessage(live, { type: "error", message: "no game details" })
        expect(statusText(live)).toBe("no game details")
    })

    it("calls a negative lead behind", () => {
        const live = createLive()
        applyMessage(live, hello)
        applyMessage(live, { type: "status", state: "analysing", lead: -2 })
        expect(statusText(live)).toBe("behind")
    })
})

describe("prepared vs live", () => {
    const prepared = { frames: [frame(110), frame(230)] }
    const live = { frames: [frame(100), frame(400)] }
    it("draws the prepared file where it has data, live elsewhere", () => {
        expect(pickSource(prepared, live, 150)).toBe(prepared)
        expect(pickSource(prepared, live, 300)).toBe(live)
        expect(pickSource(null, live, 300)).toBe(live)
        expect(covers(prepared, 230.4)).toBe(true)
    })

    it("restarts the analysis only for a jump outside what it has", () => {
        const l = createLive()
        l.start = 100
        l.frames = [frame(100), frame(130)]
        expect(needsRestart(l, 120)).toBe(false)
        expect(needsRestart(l, 131)).toBe(false)
        expect(needsRestart(l, 60)).toBe(true)
        expect(needsRestart(l, 200)).toBe(true)
    })
})

describe("last-hit brackets", () => {
    it("colours by state, pops and fades a death, nothing without a state", () => {
        expect(bracketStyle({ kind: "minion", bar: [0, 0, 70, 4], state: null })).toBeNull()
        expect(bracketStyle({ kind: "minion", bar: [0, 0, 70, 4], state: "killable" }).color).toBe("#ffffff")
        const hit = bracketStyle({ kind: "minion", bar: [0, 0, 70, 4], state: "last_hit", since: 0 })
        expect(hit.pop).toBeGreaterThan(1)
        expect(bracketStyle({ kind: "minion", bar: [0, 0, 70, 4], state: "last_hit", since: 1 }).alpha).toBe(0)
        expect(bracketStyle({ kind: "minion", bar: [0, 0, 70, 4], state: "missed", since: 0.5, low_conf: true }).dashed).toBe(true)
    })

    it("hugs the bar ends with the gap, pointing at the bar", () => {
        const p = bracketPaths([100, 50, 170, 54], 3)
        expect(p.left[1]).toEqual([97, 52])
        expect(p.right[1]).toEqual([173, 52])
        expect(p.left[0][0]).toBeLessThan(97)
        expect(p.right[0][0]).toBeGreaterThan(173)
    })

    it("follows a minion's bar between frames (no ring needed)", () => {
        const frames = [
            frame(0, [{ id: "m1", kind: "minion", bar: [100, 50, 170, 54], state: "killable" }]),
            frame(0.1, [{ id: "m1", kind: "minion", bar: [110, 50, 180, 54], state: "killable" }]),
        ]
        expect(unitsAt(frames, 0.05)[0].bar).toEqual([105, 50, 175, 54])
        expect(available({ frames }).lasthits).toBe(true)
    })
})

describe("minion states from a prepared file", () => {
    it("draws next grey and hitnow white, alive (no fade)", () => {
        const next = bracketStyle({ kind: "minion", bar: [0, 0, 70, 4], state: "next" })
        const now = bracketStyle({ kind: "minion", bar: [0, 0, 70, 4], state: "hitnow" })
        expect(next.color).toBe("#9ca3af")
        expect(now.color).toBe("#ffffff")
        expect(now.pop).toBe(1)
    })

    it("floats +1 green and -1 red for a second", () => {
        expect(floatStyle({ bar: [0, 0, 1, 1], float: "+1", float_since: 0.5 }).color).toBe("#4ade80")
        expect(floatStyle({ bar: [0, 0, 1, 1], float: "-1" }).color).toBe("#f85a5a")
        expect(floatStyle({ bar: [0, 0, 1, 1], float: "+1", float_since: 1.2 })).toBeNull()
    })
})

describe("live auto-start", () => {
    const base = { can: true, on: true, auto: true, playing: true, prepared: null, t: 100 }
    const prepared = { frames: [frame(50), frame(200)] }

    it("runs while a local video plays with the overlay on and nothing prepared", () => {
        expect(liveWanted(base)).toBe(true)
    })

    it("stops on pause, with the overlay off, when switched off, after a failed start, or for YouTube", () => {
        expect(liveWanted({ ...base, playing: false })).toBe(false)
        expect(liveWanted({ ...base, on: false })).toBe(false)
        expect(liveWanted({ ...base, auto: false })).toBe(false)
        expect(liveWanted({ ...base, failed: true })).toBe(false)
        expect(liveWanted({ ...base, can: false })).toBe(false)
    })

    it("leaves a second a prepared file covers to the file", () => {
        expect(liveWanted({ ...base, prepared })).toBe(false)
        expect(liveWanted({ ...base, prepared, t: 250 })).toBe(true)
        // a running session at the file's edge keeps going until well inside it
        expect(liveWanted({ ...base, prepared, t: 200.3, running: true })).toBe(true)
        expect(liveWanted({ ...base, prepared, t: 150, running: true })).toBe(false)
    })

    it("remembers only the switch turned off", () => {
        const m = new Map()
        const storage = { getItem: (k) => m.get(k) ?? null, setItem: (k, v) => m.set(k, v), removeItem: (k) => m.delete(k) }
        expect(loadLiveAuto(storage)).toBe(true)
        saveLiveAuto(false, storage)
        expect(loadLiveAuto(storage)).toBe(false)
        saveLiveAuto(true, storage)
        expect(loadLiveAuto(storage)).toBe(true)
    })
})

describe("live analysis trailing the video", () => {
    it("says behind only past the slack, not for jitter around level", () => {
        const live = createLive()
        live.status = { state: "analysing", fps: 40, t: 10, lead: -0.4 }
        expect(statusText(live)).toBe("analysing")
        live.status.lead = -(BEHIND_S + 0.5)
        expect(statusText(live)).toBe("behind")
    })

    it("never draws live units older than the age limit", () => {
        const frames = [{ t: 1, units: [{ id: 1, name: "Ashe" }] }]
        // a prepared file: a short tail
        expect(unitsAt(frames, 1.4)).toHaveLength(1)
        // live: at most one analysed frame old, then nothing until fresh frames come
        expect(unitsAt(frames, 1.05, 0.08)).toHaveLength(1)
        expect(unitsAt(frames, 1.2, 0.08)).toEqual([])
        // a hole (a catch-up jump): the old side isn't carried into it
        const hole = [frames[0], { t: 3, units: [{ id: 2, name: "Ashe" }] }]
        expect(unitsAt(hole, 1.5, 0.08)).toEqual([])
        expect(unitsAt(hole, 3.02, 0.08)[0].id).toBe(2)
    })
})
