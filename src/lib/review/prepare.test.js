import { describe, expect, it } from "vitest"
import { askAgainIn, modelsInUse, replayAsked, replayUrl, viewerOptions, wordsFor } from "./prepare.js"

describe("modelsInUse", () => {
    it("says whose they are", () => {
        expect(modelsInUse({ modelsReady: true })).toBe("League's")
        expect(modelsInUse({ modelsReady: false })).toBe("Overseer's own")
    })
})

describe("replayUrl", () => {
    it("always leads somewhere", () => {
        expect(replayUrl(5)).toBe("/review/5/replay")
        expect(replayUrl(null, { video: "A:\\v\\x y.mp4" })).toBe("/review/0/replay?video=A%3A%5Cv%5Cx+y.mp4")
        expect(replayUrl(5, { t: 61.4 })).toBe("/review/5/replay?t=61.4")
        expect(replayUrl(5, { t: -3, speed: 1, play: false })).toBe("/review/5/replay")
    })
})

describe("replayAsked", () => {
    const asked = (/** @type {string} */ address, /** @type {string} */ id) => replayAsked(new URL(address, "tauri://localhost"), id)
    it("reads what replayUrl wrote", () => {
        expect(asked(replayUrl(5, { t: 61.4 }), "5")).toMatchObject({ gameId: 5, start: 61.4, videoPath: null, speed: 1, play: false })
        expect(asked(replayUrl(5, { t: 93, speed: 0.5, play: true }), "5")).toMatchObject({ start: 93, speed: 0.5, play: true })
        expect(asked(replayUrl(null, { video: "A:\\v\\x y.mp4" }), "0")).toMatchObject({ gameId: 0, start: 0, videoPath: "A:\\v\\x y.mp4" })
        expect(asked("/review/x/replay?t=y", "x")).toMatchObject({ gameId: 0, start: 0 })
    })
    it("knows another replay by its key", () => {
        const keys = [asked(replayUrl(5), "5"), asked(replayUrl(6), "6"), asked(replayUrl(5, { t: 60 }), "5")].map((x) => x.key)
        expect(new Set(keys).size).toBe(3)
        expect(asked(replayUrl(5), "5").key).toBe(keys[0])
    })
})

describe("viewerOptions", () => {
    const at = (/** @type {string} */ path) => "viewer://localhost/" + path
    it("gives the addresses of what is there", () => {
        expect(viewerOptions({ modelsReady: true, modelsVersion: "1f", mapReady: true }, at)).toEqual({ assets: "viewer://localhost/models", pack: "1f", map: "viewer://localhost/map11.ovmap", keys: "page", rank: "", whatif: true })
        expect(viewerOptions({ modelsReady: false, mapReady: false }, at)).toEqual({ keys: "page", rank: "", whatif: true })
    })
    it("says the user's rank", () => {
        expect(viewerOptions({ modelsReady: false, mapReady: false }, at, "GOLD").rank).toBe("GOLD")
    })
    it("says how loud the game is, if that is known", () => {
        expect(viewerOptions({ modelsReady: false, mapReady: false }, at, "", null, 0.7).cursor).toBe(0.7)
        const loud = (/** @type {number | null} */ v) => viewerOptions({ modelsReady: false, mapReady: false }, at, "", v).volume
        expect([loud(0.2), loud(0), loud(null)]).toEqual([0.2, 0, undefined])
    })
})

describe("wordsFor", () => {
    const states = ["downloading", "held", "inLine", "decoding", "playing", "noClient", "otherServer", "gone", "noDecoder", "failed"]
    it("says something for every state, and what happens next", () => {
        for (const state of states) {
            const w = wordsFor({ state, part: 0.5, what: "Reading", why: "It broke", until: 0 })
            expect(w.title, state).toBeTruthy()
            expect(w.text, state).toBeTruthy()
            expect([w.busy, w.wait, w.again, w.setup].filter(Boolean), state).toHaveLength(1)
        }
    })
    it("says of a game in an old format that its replay is too old", () => {
        for (const p of [{ state: "gone", outdated: true }, { state: "otherServer", server: null, outdated: true }]) {
            expect(wordsFor(p).text).toContain("old format")
            expect(wordsFor(p).text).toContain("only for the current patch")
        }
        expect(wordsFor({ state: "gone", outdated: false }).text).not.toContain("old format")
        expect(wordsFor({ state: "otherServer", server: "EUN1", outdated: true }).text).toContain("EU Nordic & East")
    })
    it("goes forward from download to decoded", () => {
        const at = (/** @type {string} */ state, /** @type {number} */ part) => wordsFor({ state, part }).part ?? -1
        expect(at("downloading", 1)).toBeLessThanOrEqual(at("inLine", 0))
        expect(at("inLine", 0)).toBeLessThanOrEqual(at("decoding", 0))
        expect(at("decoding", 1)).toBe(1)
    })
    it("counts down to the next try", () => {
        expect(wordsFor({ state: "held", until: 125_000, limited: true }, 5_000).text).toContain("in 2 minutes")
        expect(wordsFor({ state: "held", until: 0 }, 5_000).text).toContain("in 1 minute,")
    })
    it("names the server it knows", () => {
        expect(wordsFor({ state: "otherServer", server: "EUN1" }).text).toContain("EU Nordic & East")
        expect(wordsFor({ state: "otherServer", server: null }).text).toContain("another server or account")
    })
})

describe("askAgainIn", () => {
    it("asks often while work goes on, seldom while it waits, and not when it is over", () => {
        const after = (/** @type {string[]} */ ...states) => states.map((state) => askAgainIn({ state, what: "", until: 0 }))
        expect(after("downloading", "inLine", "decoding")).toEqual([700, 700, 700])
        expect(after("held", "playing", "noClient", "otherServer", "noDecoder")).toEqual([3000, 3000, 3000, 3000, 3000])
        expect(after("ready", "gone", "failed")).toEqual([0, 0, 0])
    })
})
