import { describe, it, expect } from "vitest"
import { bracketState, bracketStyle, jungleMark, castsAt, castFade, statsLine, playerAt, available, DEFAULT_LAYERS, LAYERS } from "./overlay.js"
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
    it("new layers have switches, debug ones off", () => {
        const ids = LAYERS.map((l) => l.id)
        for (const id of ["hitnow", "diesnext", "hooks", "jungle", "miniontypes", "playerstats"]) expect(ids).toContain(id)
        expect(DEFAULT_LAYERS.hitnow && DEFAULT_LAYERS.diesnext && DEFAULT_LAYERS.hooks).toBe(true)
        expect(DEFAULT_LAYERS.miniontypes || DEFAULT_LAYERS.playerstats).toBe(false)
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
