import { describe, expect, it } from "vitest"
import { replayUrl, viewerOptions, wordsFor } from "./prepare.js"

describe("replayUrl", () => {
    it("always leads somewhere", () => {
        expect(replayUrl(5)).toBe("/review/5/replay")
        expect(replayUrl(null, { video: "A:\\v\\x y.mp4" })).toBe("/review/0/replay?video=A%3A%5Cv%5Cx+y.mp4")
        expect(replayUrl(5, { t: 61.4 })).toBe("/review/5/replay?t=61")
    })
})

describe("viewerOptions", () => {
    const at = (/** @type {string} */ path) => "viewer://localhost/" + path
    it("gives the addresses of what is there", () => {
        expect(viewerOptions({ modelsReady: true, mapReady: true }, at)).toEqual({ assets: "viewer://localhost/models", map: "viewer://localhost/map11.ovmap", keys: "page" })
        expect(viewerOptions({ modelsReady: false, mapReady: false }, at)).toEqual({ keys: "page" })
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
