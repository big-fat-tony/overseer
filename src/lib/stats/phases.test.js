// @ts-nocheck -- test fixtures are deliberately partial
import { describe, expect, it } from "vitest"
import {
    curve,
    deathKind,
    diffAt,
    duoGoldDiffAt,
    firstDeath,
    frameAt,
    hasDuo,
    hasOpponent,
    hasTimeline,
    objectiveAverages,
    phaseMetrics,
    phaseStats,
} from "./phases.js"

const MIN = 60000

/**
 * A game with one frame per minute for each slot, 0..`length` minutes, the last frame
 * `endMs` into the game. `me` gains 10 CS and 400 gold a minute, `opp` 8 and 350.
 */
function makeGame({ length = 30, endMs, slots = ["me", "opp"], events = [] } = {}) {
    const rates = {
        me: { cs: 10, gold: 400, xp: 500 },
        opp: { cs: 8, gold: 350, xp: 450 },
        allyDuo: { cs: 1, gold: 250, xp: 300 },
        enemyDuo: { cs: 1, gold: 200, xp: 300 },
    }
    const frames = []
    for (const slot of slots) {
        for (let m = 0; m <= length; m++) {
            const r = rates[slot]
            frames.push({
                slot,
                minute: m,
                tMs: m === length && endMs != null ? endMs : m * MIN,
                cs: r.cs * m,
                gold: 500 + r.gold * m,
                xp: r.xp * m,
            })
        }
    }
    return { timeline: { frames, events } }
}

describe("timeline presence", () => {
    it("handles games without a timeline", () => {
        const g = {}
        expect(hasTimeline(g)).toBe(false)
        expect(hasOpponent(g)).toBe(false)
        expect(hasDuo(g)).toBe(false)
        expect(frameAt(g, "me", 0)).toBeNull()
        expect(diffAt(g, "gold", 0)).toBeNull()
        expect(duoGoldDiffAt(g, 0)).toBeNull()
        expect(firstDeath(g)).toBeNull()
        expect(phaseStats(g, 0, 14)).toBeNull()
    })

    it("detects opponent and duo frames", () => {
        expect(hasOpponent(makeGame({ slots: ["me"] }))).toBe(false)
        expect(hasOpponent(makeGame())).toBe(true)
        expect(hasDuo(makeGame())).toBe(false)
        expect(hasDuo(makeGame({ slots: ["me", "opp", "allyDuo"] }))).toBe(false)
        expect(hasDuo(makeGame({ slots: ["me", "opp", "allyDuo", "enemyDuo"] }))).toBe(true)
    })
})

describe("frameAt / diffAt / duoGoldDiffAt", () => {
    const g = makeGame({ length: 20, slots: ["me", "opp", "allyDuo", "enemyDuo"] })

    it("reads frames by minute and null past the end", () => {
        expect(frameAt(g, "me", 10).cs).toBe(100)
        expect(frameAt(g, "me", 21)).toBeNull()
    })

    it("diffs you against your opponent", () => {
        expect(diffAt(g, "cs", 10)).toBe(20)
        expect(diffAt(g, "gold", 10)).toBe(500)
        expect(diffAt(g, "gold", 25)).toBeNull()
    })

    it("diffs the bot lane 2v2", () => {
        // (400 + 250) - (350 + 200) = 100 a minute
        expect(duoGoldDiffAt(g, 10)).toBe(1000)
        expect(duoGoldDiffAt(makeGame(), 10)).toBeNull()
    })
})

describe("deathKind", () => {
    it("names deaths by the number of champions credited", () => {
        expect(deathKind(0)).toBe("Executed")
        expect(deathKind(1)).toBe("Solo")
        expect(deathKind(2)).toBe("2v1")
        expect(deathKind(4)).toBe("4 enemies")
    })
})

describe("firstDeath", () => {
    it("finds your first death and the lane state that minute", () => {
        const g = makeGame({
            events: [
                { kind: "death", subject: "opp", tMs: 3 * MIN, participants: 1 },
                { kind: "death", subject: "me", tMs: 6.5 * MIN, participants: 2 },
                { kind: "death", subject: "me", tMs: 9 * MIN, participants: 1 },
            ],
        })
        expect(firstDeath(g)).toEqual({
            tMs: 6.5 * MIN,
            minutes: 6.5,
            kind: "2v1",
            participants: 2,
            csDiff: 12,
            goldDiff: 300,
        })
    })

    it("is null when you never died", () => {
        expect(firstDeath(makeGame())).toBeNull()
    })
})

describe("phaseStats", () => {
    it("summarises a full phase", () => {
        const g = makeGame({
            events: [
                { kind: "kill", subject: "me", tMs: 2 * MIN },
                { kind: "death", subject: "me", tMs: 5 * MIN },
                { kind: "assist", subject: "me", tMs: 13 * MIN },
                // At the phase's end: belongs to the next phase.
                { kind: "kill", subject: "me", tMs: 14 * MIN },
                { kind: "dragon", subject: "ally", tMs: 6 * MIN },
                { kind: "dragon", subject: "ally", tMs: 12 * MIN },
                { kind: "grubs", subject: "enemy", tMs: 7 * MIN },
            ],
        })
        const s = phaseStats(g, 0, 14)
        expect(s).toMatchObject({
            minutes: 14,
            partial: false,
            cs: 140,
            csPerMin: 10,
            goldPerMin: 400,
            goldDiffEnd: 700,
            goldDiffChange: 700,
            csDiffEnd: 28,
            csDiffChange: 28,
            xpDiffEnd: 700,
            duoGoldDiffEnd: null,
            kills: 1,
            deaths: 1,
            assists: 1,
        })
        expect(s.objectives).toEqual({ ally: { dragon: 2 }, enemy: { grubs: 1 } })
    })

    it("runs to the end of the game when `to` is null, including events at the final frame", () => {
        const g = makeGame({
            length: 30,
            endMs: 29.5 * MIN,
            events: [{ kind: "tower", subject: "ally", tMs: 29.5 * MIN }],
        })
        const s = phaseStats(g, 25, null)
        expect(s.minutes).toBe(4.5)
        expect(s.partial).toBe(false)
        expect(s.objectives.ally.tower).toBe(1)
    })

    it("marks a phase cut short by the game ending as partial", () => {
        const g = makeGame({ length: 20, endMs: 19.5 * MIN })
        const s = phaseStats(g, 14, 25)
        expect(s.partial).toBe(true)
        expect(s.minutes).toBe(5.5)
    })

    it("is null when the game ended before the phase", () => {
        expect(phaseStats(makeGame({ length: 20 }), 25, null)).toBeNull()
        expect(phaseStats(makeGame({ length: 14 }), 14, 25)).toBeNull()
    })

    it("has null diffs without an opponent", () => {
        const s = phaseStats(makeGame({ slots: ["me"] }), 0, 14)
        expect(s.cs).toBe(140)
        expect(s.goldDiffEnd).toBeNull()
        expect(s.goldDiffChange).toBeNull()
    })
})

describe("objectiveAverages", () => {
    it("averages per game and drops kinds nobody took, in a fixed order", () => {
        const stats = [
            { objectives: { ally: { tower: 3, dragon: 1 }, enemy: {} } },
            { objectives: { ally: { tower: 1 }, enemy: { dragon: 2 } } },
        ]
        expect(objectiveAverages(stats)).toEqual([
            { kind: "dragon", label: "Dragons", ally: 0.5, enemy: 1 },
            { kind: "tower", label: "Towers", ally: 2, enemy: 0 },
        ])
    })

    it("handles empty input", () => {
        expect(objectiveAverages([])).toEqual([])
    })
})

describe("curve", () => {
    it("averages over the games that have a value each minute", () => {
        const games = [makeGame({ length: 2 }), makeGame({ length: 1 })]
        expect(curve(games, 3, (g, m) => frameAt(g, "me", m)?.cs ?? null)).toEqual([0, 10, 20, null])
    })

    it("handles no games", () => {
        expect(curve([], 2, () => 1)).toEqual([null, null, null])
    })
})

describe("phaseMetrics", () => {
    it("labels early metrics with the early phase end", () => {
        const m = phaseMetrics({ earlyEnd: 15 })
        expect(m.early.csEnd.label).toBe("CS at 15")
        expect(m.early.duoEnd.botOnly).toBe(true)
    })

    it("reads metrics from the game and phase stats, null when missing", () => {
        const g = makeGame({ events: [{ kind: "death", subject: "me", tMs: 4.5 * MIN, participants: 1 }] })
        const { early, later } = phaseMetrics({ earlyEnd: 14 })
        expect(early.cs10.get(g)).toBe(100)
        expect(early.gdEnd.get(g)).toBe(700)
        expect(early.firstDeath.get(g)).toBe(4.5)
        expect(early.cs10.get(makeGame({ length: 5 }))).toBeNull()
        expect(early.deaths.get(g, null)).toBeNull()
        expect(later.ka.get(g, { kills: 2, assists: 3 })).toBe(5)
        expect(later.ka.get(g, null)).toBeNull()
        expect(later.csPerMin.get(g, phaseStats(g, 14, null))).toBe(10)
    })
})
