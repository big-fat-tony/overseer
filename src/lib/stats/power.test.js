// @ts-nocheck -- test fixtures are deliberately partial
import { describe, expect, it } from "vitest"
import { SPENT_EDGE, powerTimeline, shares, stateAt, stateCurve, stateOf } from "./power.js"

const MIN = 60000

/**
 * Frames for `me` and `opp` at minutes 0..length (levels per minute given as arrays), plus
 * events. `spent` optionally gives [me, opp] gold spent per minute.
 */
function makeGame({ levels, events = [], spent, slots = ["me", "opp"] }) {
    const frames = []
    for (const slot of slots) {
        levels[slot].forEach((level, m) => {
            const f = { slot, minute: m, tMs: m * MIN, level, gold: 1000 * m, cs: 0, xp: 0 }
            if (spent) f.currentGold = f.gold - spent[slot][m]
            frames.push(f)
        })
    }
    return { timeline: { frames, events } }
}

const flatLevels = { me: [1, 1, 2, 2], opp: [1, 1, 2, 2] }

describe("stateOf", () => {
    it("is ahead when up on level or items and down on neither", () => {
        expect(stateOf(1, 0, null)).toBe("ahead")
        expect(stateOf(0, 1, null)).toBe("ahead")
        expect(stateOf(2, 1, -5000)).toBe("ahead")
    })

    it("is behind in the mirror case", () => {
        expect(stateOf(-1, 0, null)).toBe("behind")
        expect(stateOf(0, -1, 5000)).toBe("behind")
    })

    it("is even when up on one and down on the other", () => {
        expect(stateOf(1, -1, 5000)).toBe("even")
    })

    it("uses gold spent on items only when level and items are even", () => {
        expect(stateOf(0, 0, SPENT_EDGE)).toBe("ahead")
        expect(stateOf(0, 0, -SPENT_EDGE)).toBe("behind")
        expect(stateOf(0, 0, SPENT_EDGE - 1)).toBe("even")
        expect(stateOf(0, 0, null)).toBe("even")
    })
})

describe("powerTimeline", () => {
    it("is null without an opponent", () => {
        expect(powerTimeline({}, null)).toBeNull()
        expect(powerTimeline(makeGame({ levels: { me: [1, 2] }, slots: ["me"] }), null)).toBeNull()
    })

    it("cuts the game where the level difference changes", () => {
        const g = makeGame({
            levels: flatLevels,
            events: [
                { kind: "level", subject: "me", tMs: 1.5 * MIN, detail: "2" },
                { kind: "level", subject: "opp", tMs: 2 * MIN, detail: "2" },
            ],
        })
        const p = powerTimeline(g, null)
        expect(p.end).toBe(3 * MIN)
        expect(p.stretches.map(({ from, to, state, levelDiff }) => ({ from, to, state, levelDiff }))).toEqual([
            { from: 0, to: 1.5 * MIN, state: "even", levelDiff: 0 },
            { from: 1.5 * MIN, to: 2 * MIN, state: "ahead", levelDiff: 1 },
            { from: 2 * MIN, to: 3 * MIN, state: "even", levelDiff: 0 },
        ])
        expect(p.level[2]).toEqual({ me: 1.5 * MIN, opp: 2 * MIN })
        expect(p.level[6]).toEqual({ me: null, opp: null })
        expect(p.exactLevels).toBe(true)
        expect(p.items).toEqual({ me: [], opp: [] })
    })

    it("counts levels from skill points when level events are missing, ignoring evolutions", () => {
        const g = makeGame({
            levels: flatLevels,
            events: [
                { kind: "skill", subject: "me", tMs: 0.2 * MIN, detail: "Q" },
                { kind: "skill", subject: "me", tMs: 1.2 * MIN, detail: "EVOLVE" },
                { kind: "skill", subject: "me", tMs: 1.5 * MIN, detail: "W" },
                { kind: "skill", subject: "opp", tMs: 0.3 * MIN, detail: "E" },
                { kind: "skill", subject: "opp", tMs: 2 * MIN, detail: "Q" },
            ],
        })
        const p = powerTimeline(g, null)
        expect(p.level[2]).toEqual({ me: 1.5 * MIN, opp: 2 * MIN })
        expect(stateAt(p, 1.7 * MIN).state).toBe("ahead")
    })

    it("falls back to frames for level timings without events", () => {
        const p = powerTimeline(makeGame({ levels: flatLevels }), null)
        expect(p.exactLevels).toBe(false)
        expect(p.level[2]).toEqual({ me: 2 * MIN, opp: 2 * MIN })
        expect(p.stretches.every((s) => s.state === "even")).toBe(true)
    })

    it("keeps a counted level within the minute frames around it", () => {
        // A spurious level 5 event in minute 0 is clamped to what the minute-1 frame shows.
        const g = makeGame({
            levels: flatLevels,
            events: [{ kind: "level", subject: "me", tMs: 0.5 * MIN, detail: "5" }],
        })
        const p = powerTimeline(g, null)
        expect(stateAt(p, 0.7 * MIN).levelDiff).toBe(0)
    })

    it("tracks finished items, sales and undos", () => {
        const finished = new Set(["3031", "6672"])
        const g = makeGame({
            levels: flatLevels,
            events: [
                { kind: "item_buy", subject: "me", tMs: 0.5 * MIN, detail: "1055" },
                { kind: "item_buy", subject: "opp", tMs: 1 * MIN, detail: "6672" },
                { kind: "item_undo", subject: "opp", tMs: 1.2 * MIN, detail: "6672:0" },
                { kind: "item_buy", subject: "me", tMs: 2.5 * MIN, detail: "3031" },
                { kind: "item_sell", subject: "me", tMs: 2.8 * MIN, detail: "3031" },
            ],
        })
        const p = powerTimeline(g, finished)
        expect(stateAt(p, 1.1 * MIN)).toMatchObject({ state: "behind", itemDiff: -1 })
        expect(stateAt(p, 1.5 * MIN)).toMatchObject({ state: "even", itemDiff: 0 })
        expect(stateAt(p, 2.6 * MIN)).toMatchObject({ state: "ahead", itemDiff: 1 })
        expect(stateAt(p, 2.9 * MIN)).toMatchObject({ state: "even", itemDiff: 0 })
        // The undone purchase is not a completion.
        expect(p.items).toEqual({ me: [{ tMs: 2.5 * MIN, id: "3031" }], opp: [] })
    })

    it("ignores items when the catalog is unknown", () => {
        const g = makeGame({
            levels: flatLevels,
            events: [{ kind: "item_buy", subject: "me", tMs: 0.5 * MIN, detail: "3031" }],
        })
        const p = powerTimeline(g, null)
        expect(p.items).toEqual({ me: [], opp: [] })
        expect(p.stretches.every((s) => s.itemDiff === 0)).toBe(true)
    })

    it("uses gold spent from the minute frames when level and items are even", () => {
        const g = makeGame({
            levels: flatLevels,
            spent: { me: [0, 0, 1500, 1500], opp: [0, 0, 400, 400] },
        })
        const p = powerTimeline(g, null)
        expect(stateAt(p, 0.5 * MIN).state).toBe("even")
        expect(stateAt(p, 2.5 * MIN)).toMatchObject({ state: "ahead", spentDiff: 1100 })
    })

    it("caches the result per game and catalog", () => {
        const g = makeGame({ levels: flatLevels })
        const finished = new Set(["3031"])
        expect(powerTimeline(g, finished)).toBe(powerTimeline(g, finished))
        expect(powerTimeline(g, null)).not.toBe(powerTimeline(g, finished))
    })
})

describe("stateAt", () => {
    const p = {
        end: 3 * MIN,
        stretches: [
            { from: 0, to: MIN, state: "even" },
            { from: MIN, to: 3 * MIN, state: "ahead" },
        ],
    }

    it("finds the stretch holding the time", () => {
        expect(stateAt(p, 0).state).toBe("even")
        expect(stateAt(p, MIN).state).toBe("ahead")
    })

    it("falls back to the last stretch past the end", () => {
        expect(stateAt(p, 10 * MIN).state).toBe("ahead")
    })

    it("is null without a timeline or stretches", () => {
        expect(stateAt(null, 0)).toBeNull()
        expect(stateAt({ end: 0, stretches: [] }, 0)).toBeNull()
    })
})

describe("shares", () => {
    const p = {
        end: 10 * MIN,
        stretches: [
            { from: 0, to: 4 * MIN, state: "even" },
            { from: 4 * MIN, to: 6 * MIN, state: "behind" },
            { from: 6 * MIN, to: 10 * MIN, state: "ahead" },
        ],
    }

    it("splits a window into time per state", () => {
        expect(shares(p, 3, 7)).toEqual({ ahead: MIN, even: MIN, behind: 2 * MIN, total: 4 * MIN })
    })

    it("runs to the end of the game when `to` is null or past it", () => {
        expect(shares(p, 5, null)).toEqual({ ahead: 4 * MIN, even: 0, behind: MIN, total: 5 * MIN })
        expect(shares(p, 5, 30)).toEqual(shares(p, 5, null))
    })

    it("is all zero without a timeline or past the end", () => {
        const zero = { ahead: 0, even: 0, behind: 0, total: 0 }
        expect(shares(null, 0, 14)).toEqual(zero)
        expect(shares(p, 20, 30)).toEqual(zero)
    })
})

describe("stateCurve", () => {
    const short = { end: 1.5 * MIN, stretches: [{ from: 0, to: 1.5 * MIN, state: "behind" }] }
    const long = {
        end: 3 * MIN,
        stretches: [
            { from: 0, to: MIN, state: "ahead" },
            { from: MIN, to: 3 * MIN, state: "even" },
        ],
    }

    it("gives the share ahead and behind among games still running each minute", () => {
        expect(stateCurve([short, long, null], 3)).toEqual({
            ahead: [0.5, 0, 0, null],
            behind: [0.5, 0, 0, null],
            games: [2, 1, 1, 0],
        })
    })

    it("handles no games", () => {
        expect(stateCurve([], 1)).toEqual({ ahead: [null, null], behind: [null, null], games: [0, 0] })
    })
})
