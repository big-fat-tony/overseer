import { describe, it, expect } from "vitest"
import {
    OBJECT_GROUPS,
    frameIndex, unitsAt, spanAt, spansAt, pictureRect, toDisplay, ellipseToDisplay, ringStyle, abilityStyle,
    parseOverlay, available, loadLayers, saveLayers, DEFAULT_LAYERS, abilityIconUrl, RING_COLORS, TEAM_COLORS, MAX_GAP_S,
} from "./overlay.js"

const unit = (id, x, extra = {}) => ({
    id, name: `c${id}`, team: "enemy", feet: [x, 100], box: [x - 50, 0, x + 50, 120],
    ring: { cx: x, cy: 110, rx: 400, ry: 280, rot: 0.1 }, state: null, ...extra,
})

describe("frameIndex", () => {
    const frames = [{ t: 10 }, { t: 10.5 }, { t: 11 }]
    it("finds the last frame at or before t", () => {
        expect(frameIndex(frames, 9.9)).toBe(-1)
        expect(frameIndex(frames, 10)).toBe(0)
        expect(frameIndex(frames, 10.49)).toBe(0)
        expect(frameIndex(frames, 10.5)).toBe(1)
        expect(frameIndex(frames, 99)).toBe(2)
        expect(frameIndex([], 1)).toBe(-1)
    })
})

describe("unitsAt", () => {
    const frames = [
        { t: 10, units: [unit(1, 100), unit(2, 500)] },
        { t: 10.1, units: [unit(1, 200), unit(3, 900)] },
    ]
    it("interpolates matched units between frames", () => {
        const us = unitsAt(frames, 10.05)
        const u1 = us.find((u) => u.id === 1)
        expect(u1.feet[0]).toBeCloseTo(150)
        expect(u1.ring.cx).toBeCloseTo(150)
        expect(u1.box[0]).toBeCloseTo(100)
    })
    it("shows a unit in one frame only while t is nearer that frame", () => {
        expect(unitsAt(frames, 10.02).map((u) => u.id).sort()).toEqual([1, 2])
        expect(unitsAt(frames, 10.08).map((u) => u.id).sort()).toEqual([1, 3])
    })
    it("draws nothing before the data or past a hole", () => {
        expect(unitsAt(frames, 9)).toEqual([])
        expect(unitsAt(frames, 10.1 + MAX_GAP_S + 0.1)).toEqual([])
        const holed = [{ t: 0, units: [unit(1, 0)] }, { t: 5, units: [unit(1, 500)] }]
        expect(unitsAt(holed, 0.1)[0].feet[0]).toBe(0)       // not dragged toward the far frame
        expect(unitsAt(holed, 3)).toEqual([])
    })
    it("lands on the data exactly at a frame's time", () => {
        expect(unitsAt(frames, 10.1).find((u) => u.id === 1).feet[0]).toBeCloseTo(200)
    })
})

describe("spans", () => {
    const spans = [{ t0: 1, t1: 2, n: "a" }, { t0: 1.5, t1: 3, n: "b" }, { t0: 5, t1: 6, n: "c" }]
    it("finds the span covering t", () => {
        expect(spanAt(spans, 0.5)).toBe(null)
        expect(spanAt(spans, 1).n).toBe("a")
        expect(spanAt(spans, 2.5).n).toBe("b")
        expect(spanAt(spans, 4)).toBe(null)
        expect(spanAt(spans, 6)).toBe(null)
    })
    it("lists overlapping spans", () => {
        expect(spansAt(spans, 1.7).map((s) => s.n)).toEqual(["a", "b"])
    })
})

describe("pictureRect", () => {
    it("pillarboxes a 16:9 video in a 4:3 box", () => {
        expect(pictureRect(800, 600, 2560, 1440)).toEqual({ x: 0, y: 75, w: 800, h: 450 })
    })
    it("letterboxes a 16:9 video in a tall narrow box", () => {
        const r = pictureRect(400, 1000, 1920, 1080)
        expect(r.w).toBe(400)
        expect(r.h).toBeCloseTo(225)
        expect(r.y).toBeCloseTo(387.5)
        expect(r.x).toBe(0)
    })
    it("is empty before the box has a size", () => {
        expect(pictureRect(0, 0, 16, 9).w).toBe(0)
    })
})

describe("toDisplay / ellipseToDisplay", () => {
    const source = { w: 2560, h: 1440 }
    const rect = { x: 10, y: 20, w: 1280, h: 720 }
    // points of an ellipse, to compare two descriptions of the same ellipse
    const on = (e, x, y) => {
        const c = Math.cos(e.rot), s = Math.sin(e.rot)
        const dx = x - e.cx, dy = y - e.cy
        const u = dx * c + dy * s, v = -dx * s + dy * c
        return (u / e.rx) ** 2 + (v / e.ry) ** 2
    }
    const points = (e, n = 24) => Array.from({ length: n }, (_, i) => {
        const a = (2 * Math.PI * i) / n, c = Math.cos(e.rot), s = Math.sin(e.rot)
        const x = e.rx * Math.cos(a), y = e.ry * Math.sin(a)
        return [e.cx + x * c - y * s, e.cy + x * s + y * c]
    })

    it("maps source pixels into the picture rect", () => {
        expect(toDisplay([0, 0], rect, source)).toEqual([10, 20])
        expect(toDisplay([2560, 1440], rect, source)).toEqual([1290, 740])
        expect(toDisplay([1280, 720], rect, source)).toEqual([650, 380])
    })
    it("halves a ring with the picture and keeps its rotation", () => {
        const d = ellipseToDisplay({ cx: 1000, cy: 600, rx: 476, ry: 328, rot: 0.09 }, rect, source)
        expect(d.cx).toBeCloseTo(510)
        expect(d.cy).toBeCloseTo(320)
        expect(d.rx).toBeCloseTo(238)
        expect(d.ry).toBeCloseTo(164)
        expect(d.rot).toBeCloseTo(0.09)
    })
    it("stays exact when x and y scale differently", () => {
        const e = { cx: 1000, cy: 600, rx: 476, ry: 328, rot: 0.5 }
        const squash = { x: 0, y: 0, w: 1280, h: 1440 }          // x halved, y kept
        const d = ellipseToDisplay(e, squash, source)
        for (const [x, y] of points(e)) expect(on(d, x / 2, y)).toBeCloseTo(1, 6)
    })
})

describe("ringStyle", () => {
    it("colours a ring by its state, thick", () => {
        expect(ringStyle("hook", "self")).toEqual({ color: RING_COLORS.hook, width: 7, alpha: 0.9 })
        expect(ringStyle("window", "enemy").color).toBe(RING_COLORS.window)
    })
    it("falls back to a thin team ring", () => {
        expect(ringStyle(null, "ally")).toEqual({ color: TEAM_COLORS.ally, width: 2, alpha: 0.7 })
        expect(ringStyle("nonsense", "self").color).toBe(TEAM_COLORS.self)
        expect(ringStyle(undefined, "who").color).toBe(TEAM_COLORS.enemy)
    })
})

describe("abilityStyle", () => {
    const key = (state, extra = {}) => ({ key: "Q", tracked: true, seen: false, cd: 19, state, ...extra })
    it("counts a cooldown down with a sweep", () => {
        const s = abilityStyle(key("cooldown", { ready_at: 120, seen: true }), 110.5)
        expect(s.seconds).toBe("10")
        expect(s.sweep).toBeCloseTo(9.5 / 19)
        expect(s.dim).toBe(0.75)
        expect(s.border).toBe("gold")
        expect(s.mark).toBe("check")
        expect(s.size).toBe(48)
    })
    it("is up once the cooldown has run out", () => {
        const s = abilityStyle(key("cooldown", { ready_at: 120 }), 121)
        expect(s.seconds).toBe("")
        expect(s.sweep).toBe(0)
    })
    it("shows the assumed state plainly", () => {
        const s = abilityStyle(key("assumed_up"), 0)
        expect(s).toMatchObject({ grey: false, sweep: 0, mark: null, stripes: false, really: "" })
    })
    it("marks an up the player only assumes, with the real cooldown", () => {
        const s = abilityStyle(key("assumed_up_actually_cd", { really_ready_at: 50 }), 42.2)
        expect(s.stripes).toBe(true)
        expect(s.really).toBe("really 8s")
        expect(s.sweep).toBe(0)
    })
    it("greys out abilities not learned, with a lock when it's known", () => {
        expect(abilityStyle(key("not_learned"), 0)).toMatchObject({ grey: true, mark: null })
        expect(abilityStyle(key("known_not_learned"), 0)).toMatchObject({ grey: true, mark: "lock" })
        expect(abilityStyle({ key: "W", tracked: false, seen: false, state: "not_learned" }, 0)).toMatchObject({ grey: true, mark: "question", size: 40, border: "grey" })
    })
    it("tags untracked abilities with a question mark, or a check once seen", () => {
        expect(abilityStyle({ key: "E", tracked: false, seen: false, state: "not_tracked" }, 0)).toMatchObject({ grey: false, mark: "question" })
        expect(abilityStyle({ key: "E", tracked: false, seen: true, state: "not_tracked" }, 0).mark).toBe("check")
    })
})

describe("overlay file", () => {
    it("accepts version 1 and sorts its frames", () => {
        const o = parseOverlay(JSON.stringify({ version: 1, source: { w: 2560, h: 1440 }, frames: [{ t: 2 }, { t: 1 }] }))
        expect(o.frames.map((f) => f.t)).toEqual([1, 2])
        expect(parseOverlay(JSON.stringify({ version: 2, source: { w: 1 }, frames: [] }))).toBe(null)
        expect(parseOverlay(null)).toBe(null)
    })
    it("says which layers have data", () => {
        const noObjects = Object.fromEntries(OBJECT_GROUPS.map((g) => [`obj_${g.group}`, false]))
        expect(available({ frames: [{}], ability_rows: [{}], flags: [], jungle: null, waves: [], legend: [{}] }))
            .toEqual({ ranges: true, abilities: true, warnings: false, jungle: false, camps: false, waves: false, legend: true, lasthits: false, hitnow: false, diesnext: false, miniontypes: false, hooks: false, playerstats: false, ...noObjects })
    })
    it("remembers the layer switches", () => {
        const mem = new Map()
        const storage = { getItem: (k) => mem.get(k) ?? null, setItem: (k, v) => mem.set(k, v) }
        expect(loadLayers(storage)).toEqual(DEFAULT_LAYERS)
        saveLayers({ ...DEFAULT_LAYERS, ranges: false }, storage)
        expect(loadLayers(storage).ranges).toBe(false)
        expect(loadLayers({ getItem: () => "{broken" }).ranges).toBe(true)
    })
    it("builds Data Dragon ability icon links", () => {
        expect(abilityIconUrl("16.24.1", "ThreshQ.png")).toBe("https://ddragon.leagueoflegends.com/cdn/16.24.1/img/spell/ThreshQ.png")
        expect(abilityIconUrl("", "x.png")).toBe("")
    })
})
