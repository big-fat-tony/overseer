// @ts-nocheck -- test fixtures are deliberately partial
import { describe, expect, it } from "vitest"
import {
    cumulativeMean,
    filterGames,
    ladderValue,
    linearTrend,
    linearFit,
    mean,
    metricValues,
    queueName,
    rankLabel,
    rankSeries,
    rankTicks,
    rollingMean,
} from "./compute.js"

const game = (over = {}) => ({
    gameId: 1,
    playedAt: 0,
    queueId: 420,
    position: "MIDDLE",
    durationS: 1800,
    me: { cs: 300, kills: 5, deaths: 2, assists: 7, gold: 12000 },
    opponent: { cs: 250, gold: 11000 },
    ...over,
})

describe("queueName", () => {
    it("names known queues and falls back for unknown ones", () => {
        expect(queueName(420)).toBe("Ranked Solo/Duo")
        expect(queueName(9999)).toBe("Queue 9999")
    })
})

describe("filterGames", () => {
    const records = [
        game({ gameId: 3, playedAt: 300, queueId: 440 }),
        game({ gameId: 1, playedAt: 100 }),
        game({ gameId: 2, playedAt: 200, remake: true }),
        game({ gameId: 4, playedAt: 100, position: "TOP" }),
        game({ gameId: 5, playedAt: 400 }),
    ]

    it("drops remakes and sorts oldest first, by gameId on ties", () => {
        expect(filterGames(records).map((g) => g.gameId)).toEqual([1, 4, 3, 5])
    })

    it("does not mutate the input", () => {
        const before = records.map((g) => g.gameId)
        filterGames(records)
        expect(records.map((g) => g.gameId)).toEqual(before)
    })

    it("filters by queue given as a string or number", () => {
        expect(filterGames(records, { queue: "440" }).map((g) => g.gameId)).toEqual([3])
        expect(filterGames(records, { queue: 420 }).map((g) => g.gameId)).toEqual([1, 4, 5])
    })

    it("filters by position", () => {
        expect(filterGames(records, { position: "TOP" }).map((g) => g.gameId)).toEqual([4])
    })

    it("keeps the most recent `last` games", () => {
        expect(filterGames(records, { last: "2" }).map((g) => g.gameId)).toEqual([3, 5])
        expect(filterGames(records, { last: 10 }).map((g) => g.gameId)).toEqual([1, 4, 3, 5])
    })

    it("handles empty input", () => {
        expect(filterGames([])).toEqual([])
    })
})

describe("metricValues", () => {
    it("returns raw values or per-minute values", () => {
        const g = game()
        expect(metricValues([g], "cs", false)).toEqual([300])
        expect(metricValues([g], "cs", true)).toEqual([10])
    })

    it("treats games shorter than a minute as one minute long", () => {
        expect(metricValues([game({ durationS: 10 })], "kills", true)).toEqual([5])
    })

    it("never divides KDA by minutes and treats zero deaths as one", () => {
        const g = game({ me: { cs: 0, kills: 4, deaths: 0, assists: 2, gold: 0 } })
        expect(metricValues([g], "kda", true)).toEqual([6])
    })

    it("returns null for opponent diffs when there is no opponent", () => {
        const g = game({ opponent: null })
        expect(metricValues([g, game()], "goldDiff", false)).toEqual([null, 1000])
        expect(metricValues([game()], "csDiff", true)).toEqual([50 / 30])
    })

    it("handles empty input", () => {
        expect(metricValues([], "cs", true)).toEqual([])
    })
})

describe("rollingMean", () => {
    it("averages the last `window` known values, with fewer at the start", () => {
        expect(rollingMean([1, 2, 3, 4], 2)).toEqual([1, 1.5, 2.5, 3.5])
    })

    it("skips nulls and yields null when the window has none", () => {
        expect(rollingMean([null, 2, null, null, 6], 2)).toEqual([null, 2, 2, null, 6])
    })

    it("handles empty input", () => {
        expect(rollingMean([], 3)).toEqual([])
    })
})

describe("cumulativeMean", () => {
    it("is the running mean of known values", () => {
        expect(cumulativeMean([null, 2, 4, null, 6])).toEqual([null, 2, 3, 3, 4])
    })

    it("handles empty input", () => {
        expect(cumulativeMean([])).toEqual([])
    })
})

describe("linearTrend", () => {
    it("fits a perfect line exactly", () => {
        expect(linearTrend([1, 3, 5, 7])).toEqual([1, 3, 5, 7])
    })

    it("ignores nulls when fitting but evaluates at every index", () => {
        expect(linearTrend([0, null, 4])).toEqual([0, 2, 4])
    })

    it("returns all nulls with fewer than two known points", () => {
        expect(linearTrend([null, 5, null])).toEqual([null, null, null])
        expect(linearTrend([])).toEqual([])
    })

    it("is flat for constant values", () => {
        expect(linearTrend([2, 2, 2])).toEqual([2, 2, 2])
    })
})

describe("mean", () => {
    it("averages known values and is null when there are none", () => {
        expect(mean([1, null, 3])).toBe(2)
        expect(mean([null])).toBeNull()
        expect(mean([])).toBeNull()
    })

    it("counts zero as a known value", () => {
        expect(mean([0, 4])).toBe(2)
    })
})

describe("ladderValue", () => {
    it("maps tier, division and LP onto one scale", () => {
        expect(ladderValue({ tier: "IRON", division: "IV", lp: 0 })).toBe(0)
        expect(ladderValue({ tier: "gold", division: "II", lp: 40 })).toBe(3 * 400 + 2 * 100 + 40)
    })

    it("puts all apex tiers on the same base plus LP", () => {
        expect(ladderValue({ tier: "MASTER", lp: 50 })).toBe(2800 + 50)
        expect(ladderValue({ tier: "CHALLENGER", division: "I", lp: 900 })).toBe(2800 + 900)
    })

    it("returns null for missing or unknown ranks", () => {
        expect(ladderValue(null)).toBeNull()
        expect(ladderValue({})).toBeNull()
        expect(ladderValue({ tier: "UNRANKED", division: "IV", lp: 0 })).toBeNull()
        expect(ladderValue({ tier: "GOLD", division: "V", lp: 0 })).toBeNull()
    })
})

describe("rankLabel", () => {
    it("round-trips ladder values", () => {
        expect(rankLabel(ladderValue({ tier: "GOLD", division: "IV", lp: 60 }))).toBe("Gold IV 60 LP")
        expect(rankLabel(ladderValue({ tier: "EMERALD", division: "I", lp: 99 }), false)).toBe("Emerald I")
    })

    it("labels apex values as Master+", () => {
        expect(rankLabel(2800 + 123)).toBe("Master+ 123 LP")
        expect(rankLabel(2800, false)).toBe("Master+")
    })

    it("rounds fractional values and clamps negatives to Iron IV", () => {
        expect(rankLabel(1234.6)).toBe("Gold IV 35 LP")
        expect(rankLabel(-50)).toBe("Iron IV 0 LP")
    })

    it("shows a dash for missing values", () => {
        expect(rankLabel(null)).toBe("–")
        expect(rankLabel(undefined)).toBe("–")
    })
})

describe("rankTicks", () => {
    it("puts ticks on division boundaries", () => {
        expect(rankTicks(150, 420)).toEqual([200, 300, 400])
    })

    it("widens the step for large ranges", () => {
        const ticks = rankTicks(0, 2800)
        expect(ticks[1] - ticks[0]).toBe(800)
        expect(ticks).toEqual([0, 800, 1600, 2400])
    })

    it("is empty when no boundary falls in range", () => {
        expect(rankTicks(110, 190)).toEqual([])
        expect(rankTicks(500, 100)).toEqual([])
    })

    it("never returns more than maxTicks", () => {
        expect(rankTicks(0, 600)).toHaveLength(4)
        for (let max = 100; max <= 5000; max += 100) {
            expect(rankTicks(0, max).length).toBeLessThanOrEqual(6)
        }
    })

    it("terminates with a non-positive maxTicks", () => {
        expect(rankTicks(0, 600, 0)).toHaveLength(1)
    })
})

describe("rankSeries", () => {
    const ranked = (id, delta, after, over = {}) =>
        game({
            gameId: id,
            playedAt: id,
            lp: { delta, after: { tier: "GOLD", division: "IV", lp: after } },
            ...over,
        })

    it("only uses games of the queue with LP data", () => {
        const records = [
            ranked(1, 20, 20),
            ranked(2, -15, 5, { queueId: 440 }),
            game({ gameId: 3, playedAt: 3 }),
            ranked(4, 20, 25, { remake: true }),
        ]
        const s = rankSeries(records, 420)
        expect(s.map((p) => p.game.gameId)).toEqual([1])
    })

    it("places MMR above rank when wins pay more than losses cost", () => {
        const s = rankSeries([ranked(1, 28, 28), ranked(2, -18, 10)], 420)
        expect(s[0].avgGain).toBe(28)
        expect(s[0].avgLoss).toBeNull()
        // No losses yet: loss counts as neutral 25 LP.
        expect(s[0].mmr - s[0].rank).toBe((28 - 25) * 5)
        expect(s[1].rank).toBe(1200 + 10)
        expect(s[1].mmr - s[1].rank).toBe((28 - 18) * 5)
    })

    it("clamps the MMR offset to one tier", () => {
        const s = rankSeries([ranked(1, 200, 0)], 420)
        expect(s[0].mmr - s[0].rank).toBe(400)
    })

    it("only looks at the last MMR_WINDOW games", () => {
        const records = [ranked(1, 50, 0)]
        for (let i = 2; i <= 11; i++) records.push(ranked(i, 25, 0))
        const s = rankSeries(records, 420)
        expect(s[9].avgGain).toBe((50 + 25 * 9) / 10)
        expect(s[10].avgGain).toBe(25)
    })

    it("has a null MMR when the rank is unknown", () => {
        const s = rankSeries([game({ lp: { delta: 10, after: null } })], 420)
        expect(s[0].rank).toBeNull()
        expect(s[0].mmr).toBeNull()
    })

    it("handles empty input", () => {
        expect(rankSeries([], 420)).toEqual([])
    })
})

describe("linearFit", () => {
    it("gives slope per game and intercept, skipping gaps", () => {
        expect(linearFit([1, null, 5])).toEqual({ slope: 2, intercept: 1, n: 2 })
    })
    it("needs two known values", () => {
        expect(linearFit([null, 3])).toBeNull()
        expect(linearFit([])).toBeNull()
    })
})
