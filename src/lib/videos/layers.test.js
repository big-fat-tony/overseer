import { describe, it, expect } from "vitest"
import { bracketState, bracketStyle, jungleMark, heatAt, badgeAt, campsAt, campMarks, castsAt, castFade, statsLine, playerAt, available, DEFAULT_LAYERS, LAYERS, RETIRED_LAYERS, loadLayers, OBJECT_GROUPS, objectsAt, visibleObjects, objectColor, objectLabel } from "./overlay.js"
import { createLive, applyMessage, liveOverlay, ratesText } from "./live.js"

const bar = [100, 50, 170, 56]
const all = { lasthits: true, hitnow: true, diesnext: true }

describe("bracket layers", () => {
    it("white wins over grey, each only with its layer on", () => {
        const u = { kind: "minion", bar, state: "hitnow", next: true }
        expect(bracketState(u, all)).toBe("hitnow")
        expect(bracketState(u, { ...all, hitnow: false })).toBe("next")
        expect(bracketState(u, { ...all, hitnow: false, diesnext: false })).toBe(null)
    })
    it("grey from next: true or the old state name", () => {
        expect(bracketState({ bar, state: null, next: true }, all)).toBe("next")
        expect(bracketState({ bar, state: "next" }, all)).toBe("next")
        expect(bracketStyle({ bar, state: bracketState({ bar, next: true }, all) }).color).toBe("#9ca3af")
    })
    it("death colours belong to Last hits", () => {
        expect(bracketState({ bar, state: "last_hit" }, all)).toBe("last_hit")
        expect(bracketState({ bar, state: "missed" }, { ...all, lasthits: false })).toBe(null)
    })
    it("no bar, nothing", () => {
        expect(bracketState({ state: "hitnow" }, all)).toBe(null)
    })
    it("the first demo's layers are retired: no switch, off even when saved on", () => {
        const ids = LAYERS.map((l) => l.id)
        for (const id of ["ranges", "warnings", "jungle", "camps", "legend"]) expect(ids).toContain(id)
        for (const id of RETIRED_LAYERS) {
            expect(ids).not.toContain(id)
            expect(DEFAULT_LAYERS[id]).toBe(false)
        }
        const storage = { getItem: () => JSON.stringify({ hitnow: true, hooks: true }) }
        expect(loadLayers(storage).hitnow || loadLayers(storage).hooks).toBe(false)
    })
})

describe("jungle heat", () => {
    const heat = (t0) => ({ id: 1e9 + t0, t0, t1: t0 + 1, kind: "heat", cells: [[2300, 1100, 100]], cell: 9, risk: 0.3, warn: true })
    it("the newest second covering t, held 1 s over a skipped read", () => {
        const spans = [heat(10), heat(11)]
        expect(heatAt(spans, 11.5).t0).toBe(11)
        expect(heatAt(spans, 12.9).t0).toBe(11)
        expect(heatAt(spans, 13.1)).toBe(null)
    })
    it("heat spans draw no jungle mark", () => {
        expect(jungleMark(heat(10), 10.5)).toBe(null)
    })
})

describe("lane badge", () => {
    const badge = (t0) => ({ id: 2e9 + t0, t0, t1: t0 + 1, kind: "badge", badge: "2v3", text: "2v3: Lee Sin 25 s away, Ekko unseen", color: "#e5484d" })
    it("the newest second covering t, held 1 s over a skipped read, and no jungle mark", () => {
        const spans = [badge(10), badge(11)]
        expect(badgeAt(spans, 11.5).t0).toBe(11)
        expect(badgeAt(spans, 13.1)).toBe(null)
        expect(heatAt(spans, 11.5)).toBe(null)
        expect(jungleMark(badge(10), 10.5)).toBe(null)
    })
})

describe("jungle marks", () => {
    const span = { id: 1, t0: 10, t1: 20, champion: "Ekko", pos: [2300, 1100], seen_t: 10, r0: 10, grow: 11, warn: true, text: "Ekko could be near", color: "#ff8c00" }
    it("the reach circle grows from the sighting", () => {
        expect(jungleMark(span, 10).radius).toBe(10)
        expect(jungleMark(span, 14).radius).toBeCloseTo(54)
        expect(jungleMark(span, 14).label).toBe("Ekko 4s")
        expect(jungleMark(span, 14).warn).toBe("Ekko could be near")
    })
    it("outside the span, or a plain sighting, says nothing", () => {
        expect(jungleMark(span, 20)).toBe(null)
        expect(jungleMark({ ...span, warn: false, text: undefined }, 12).warn).toBe("")
    })
    it("a prepared file's span (text, pos) still draws", () => {
        const m = jungleMark({ t0: 0, t1: 5, text: "top side", pos: [1, 2] }, 1)
        expect(m.pos).toEqual([1, 2])
        expect(m.radius).toBe(null)
    })
})

describe("hooks and player stats", () => {
    const casts = [{ id: 1, t0: 5, t1: 6.5, champion: "Thresh", key: "Q" }, { id: 2, t0: 6, t1: 7.5, champion: "Thresh", key: "Q" }]
    it("casts in their span, newest first, fading", () => {
        expect(castsAt(casts, 6.2).map((c) => c.id)).toEqual([2, 1])
        expect(castsAt(casts, 8)).toEqual([])
        expect(castFade(casts[0], 5)).toBe(1)
        expect(castFade(casts[0], 6.5)).toBe(0)
    })
    it("the stats line, with the panel only when it disagrees", () => {
        expect(statsLine({ level: 9, ad: 99.6, as: 1.054, crit: 0.2, panel_ad: 100 })).toBe("Lv 9  ·  AD 100  ·  AS 1.05  ·  crit 20%")
        expect(statsLine({ ad: 80, as: 0.7, crit: 0, panel_ad: 90 })).toContain("panel AD 90")
        expect(statsLine(null)).toBe("")
    })
    it("the last readout within 3 s", () => {
        const frames = [{ t: 1, player: { ad: 1 } }, { t: 2 }, { t: 3.5 }, { t: 5 }]
        expect(playerAt(frames, 3.6)?.ad).toBe(1)
        expect(playerAt(frames, 5)).toBe(null)
    })
})

describe("live jungle and casts", () => {
    it("are kept by id and drawn from the live overlay", () => {
        const live = createLive()
        applyMessage(live, { type: "hello", version: 1, source: { w: 2560, h: 1440 } })
        applyMessage(live, { type: "reset", session: 1, start: 0 })
        applyMessage(live, { type: "chunk", session: 1, frames: [{ t: 1, units: [] }], jungle: [{ id: 1, t0: 1, t1: 1.2 }], casts: [{ id: 1, t0: 1, t1: 2.5, champion: "Thresh", key: "Q" }] })
        applyMessage(live, { type: "chunk", session: 1, frames: [], jungle: [{ id: 1, t0: 1, t1: 3 }] })
        const o = liveOverlay(live)
        expect(o.jungle).toEqual([{ id: 1, t0: 1, t1: 3 }])
        expect(o.casts).toHaveLength(1)
        const a = available(o)
        expect(a.jungle && a.hooks && a.hitnow && a.diesnext).toBe(true)
        applyMessage(live, { type: "reset", session: 2, start: 50 })
        expect(liveOverlay(live).casts).toEqual([])
    })
    it("rates for the tooltip", () => {
        const live = createLive()
        applyMessage(live, { type: "status", state: "analysing", fps: 30, rates: { minions: 15, jungle: 5 } })
        expect(ratesText(live)).toBe("30 fps · minions 15 Hz · jungle 5 Hz")
    })
})

describe("jungle camps route and hints", () => {
    it("draws his route from the camps he took to where he is, and passes the missed-Tab hint", () => {
        const m = campMarks({ t0: 0, camps: [], jungler: { champion: "Ekko", pos: [5, 5], p: 0.6 },
            route: [{ id: "b_blue", p: 0.9, pos: [1, 1] }, { id: "b_gromp", p: 0.7, pos: [2, 2] }], tab_hint: "Ekko showed at 2:40" }, 0)
        expect(m.route.points).toEqual([[1, 1], [2, 2], [5, 5]])
        expect(m.route.alpha).toBeCloseTo(0.7)
        expect(m.hint).toBe("Ekko showed at 2:40")
        expect(campMarks({ t0: 0, camps: [] }, 0).route).toBeNull()
    })
})

describe("jungle camps", () => {
    const span = (t0, extra = {}) => ({
        id: 2000000000 + t0, kind: "camps", t0, t1: t0 + 1.05,
        camps: [{ id: "r_blue", pos: [1700, 900], text: "1:40", alpha: 0.8 }, { id: "r_red", pos: [1800, 950], text: "up", alpha: 0.9 },
            { id: "r_gromp", pos: [1750, 920], text: "up?", alpha: 0.4 }],
        jungler: { champion: "Ekko", pos: [1720, 910], place: "r_wolves", p: 0.55 },
        next: [{ label: "lane_bot", p: 0.4, pos: [1900, 1050] }, { label: "base", p: 0.3, pos: null }],
        ...extra,
    })
    it("picks the newest camps span covering the second, ignoring the jungle layer's own", () => {
        const spans = [{ id: 1, t0: 0, t1: 100 }, span(10), span(11)]
        expect(campsAt(spans, 11.5).t0).toBe(11)
        expect(campsAt(spans, 10.5).t0).toBe(10)
        expect(campsAt(spans, 30)).toBe(null)
    })
    it("counts timers down within the span and marks the jungler and his next target", () => {
        const m = campMarks(span(10), 10.6)
        expect(m.camps.map((c) => c.text)).toEqual(["1:40", "up", "up?"])
        expect(campMarks(span(10), 11.02).camps[0].text).toBe("1:39")
        expect(m.camps[1].up).toBe(true)
        expect(m.jungler.label).toBe("Ekko 55%")
        expect(m.next.to).toEqual([1900, 1050])
        expect(m.next.label).toBe("40%")
        expect(campMarks(null, 1)).toBe(null)
        expect(campMarks(span(10, { jungler: null }), 10).next).toBe(null)
    })
    it("is a layer that live analysis offers", () => {
        expect(LAYERS.map((l) => l.id)).toContain("camps")
        expect(DEFAULT_LAYERS.camps).toBe(true)
        expect(available({ live: true }).camps).toBe(true)
        expect(available({ jungle: [span(1)] }).camps).toBe(true)
        expect(available({ jungle: [{ id: 1, t0: 0, t1: 1 }] }).camps).toBe(false)
    })
})

describe("object detector layers", () => {
    const frames = [
        { t: 1, units: [], objects: [
            { cls: 0, name: "Samira", group: "champion", kind: "champion", score: 0.9, box: [10, 10, 40, 80] },
            { cls: 3, name: "minion_caster", group: "minion", kind: "minion", score: 0.7, box: [100, 100, 120, 130] },
            { cls: 5, name: "turret", group: "minimap", kind: "structure", score: 0.6, box: [2400, 1300, 2410, 1310] },
        ] },
        { t: 1.5, units: [] },
    ]

    it("one switch per group, hidden until the overlay has that group", () => {
        const ids = LAYERS.filter((l) => l.group).map((l) => l.id)
        for (const g of OBJECT_GROUPS) expect(ids).toContain(`obj_${g.group}`)
        const none = available({ frames: [{ t: 0, units: [] }] })
        expect(OBJECT_GROUPS.some((g) => none[`obj_${g.group}`])).toBe(false)
        const prepared = available({ frames })
        expect([prepared.obj_champion, prepared.obj_minion, prepared.obj_minimap, prepared.obj_ward]).toEqual([true, true, true, false])
    })

    it("live: the groups come from the header the engine sent", () => {
        const live = createLive()
        applyMessage(live, { type: "hello", source: { w: 1920, h: 1080 }, object_groups: ["ward", "structure"] })
        const a = available(liveOverlay(live))
        expect([a.obj_ward, a.obj_structure, a.obj_minion]).toEqual([true, true, false])
    })

    it("switches are on by default but 'other', and remembered", () => {
        expect(DEFAULT_LAYERS.obj_minion && DEFAULT_LAYERS.obj_minimap).toBe(true)
        expect(DEFAULT_LAYERS.obj_other).toBe(false)
        const storage = { getItem: () => JSON.stringify({ obj_minion: false }) }
        expect(loadLayers(storage).obj_minion).toBe(false)
        expect(loadLayers(storage).obj_ward).toBe(true)
    })

    it("objects at a second: the last frame's while fresh, never interpolated", () => {
        expect(objectsAt(frames, 0.5)).toEqual([])
        expect(objectsAt(frames, 1.2)).toHaveLength(3)
        expect(objectsAt(frames, 1.6)).toEqual([])
        expect(objectsAt(frames, 1.05, 0.08)).toHaveLength(3)
        expect(objectsAt(frames, 1.2, 0.08)).toEqual([])
    })

    it("only the groups switched on are drawn", () => {
        const objs = objectsAt(frames, 1)
        const shown = visibleObjects(objs, { ...DEFAULT_LAYERS, obj_minion: false })
        expect(shown.map((o) => o.name)).toEqual(["Samira", "turret"])
    })

    it("each class its own stable shade of its group's hue; minimap icons by what they are", () => {
        const hue = (/** @type {string} */ c) => Number(/hsl\((\d+)/.exec(c)?.[1])
        const caster = objectColor({ name: "minion_caster", group: "minion" })
        const melee = objectColor({ name: "minion_melee", group: "minion" })
        expect(caster).toBe(objectColor({ name: "minion_caster", group: "minion" }))
        expect(caster).not.toBe(melee)
        expect(Math.abs(hue(caster) - 275)).toBeLessThanOrEqual(12)
        const icon = objectColor({ name: "turret", group: "minimap", kind: "structure" })
        expect(Math.abs(hue(icon) - 210)).toBeLessThanOrEqual(12)
    })

    it("labels: readable class name and score", () => {
        expect(objectLabel({ name: "minion_caster", score: 0.734 })).toBe("minion caster 73%")
        expect(objectLabel({ name: "Blue Sentinel" })).toBe("Blue Sentinel")
    })
})
