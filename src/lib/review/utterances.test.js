import { describe, it, expect } from "vitest"
import { Utterances, toPcm16 } from "./utterances.js"

const RATE = 16000
const FRAME = 1600 // 100 ms
const quiet = () => new Float32Array(FRAME)
const loud = () => new Float32Array(FRAME).fill(0.2)

/** Feeds frames 100 ms apart from wall time 0; returns the utterances that came out. */
function feed(u, frames) {
    const out = []
    frames.forEach((f, i) => {
        const r = u.push(f, i * 100)
        if (r) out.push(r)
    })
    return out
}

describe("utterances", () => {
    it("cuts speech at a pause, with a little audio from before it", () => {
        const u = new Utterances(RATE)
        const out = feed(u, [...Array(10).fill(0).map(quiet), ...Array(8).fill(0).map(loud), ...Array(12).fill(0).map(quiet)])
        expect(out).toHaveLength(1)
        expect(out[0].startWallMs).toBe(600) // 400 ms before the first loud frame at 1000
        // 4 preroll + 8 speech + 10 quiet frames (the pause that ended it)
        expect(out[0].samples.length).toBe(22 * FRAME)
    })

    it("ignores noise and clicks", () => {
        const u = new Utterances(RATE)
        expect(feed(u, [loud(), ...Array(15).fill(0).map(quiet)])).toHaveLength(0)
        expect(feed(u, Array(30).fill(0).map(quiet))).toHaveLength(0)
    })

    it("writes a long ramble down in pieces", () => {
        const u = new Utterances(RATE, { maxMs: 2000 })
        expect(feed(u, Array(45).fill(0).map(loud))).toHaveLength(2)
    })

    it("flushes what's left", () => {
        const u = new Utterances(RATE)
        feed(u, Array(5).fill(0).map(loud))
        expect(u.flush()?.samples.length).toBe(5 * FRAME)
        expect(u.flush()).toBe(null)
    })

    it("encodes 16-bit PCM", () => {
        expect(Array.from(toPcm16(new Float32Array([0, 1, -1, 0.5])))).toEqual([0, 0, 0xff, 0x7f, 0, 0x80, 0x00, 0x40])
    })
})
