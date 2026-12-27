import { describe, expect, it } from "vitest"
import { byOwner, choices, lanes, pick, rows } from "./library.js"

const TEN = ["Riven", "Kha'Zix", "Ahri", "Ashe", "Braum", "Garen", "Vi", "Zed", "Jinx", "Lux"]
const head = (/** @type {number} */ gameId, patch = "16.24", champions = TEN) => ({ gameId, patch, seconds: 1800, champions, blueWon: true })
const game = (/** @type {number} */ gameId, /** @type {any} */ whose, /** @type {any} */ rank = null) => ({ gameId, whose, rank })

describe("byOwner", () => {
    it("leaves everything as it was when nothing says whose the games are", () => {
        const all = [game(2, null), game(1, undefined)]
        expect(byOwner(all)).toEqual({ own: all, others: [] })
    })
    it("never counts a game nobody knows as the user's own", () => {
        const { own, others } = byOwner([game(4, "own"), game(3, "unknown"), game(2, "other", "Gold"), game(1, "own")])
        expect(own.map((g) => g.gameId)).toEqual([4, 1])
        expect(others.map((g) => g.gameId)).toEqual([3, 2])
    })
})

describe("rows", () => {
    const games = [game(9, "unknown"), game(8, "other", "Gold"), game(7, "other", "Gold"), game(6, "other", "Gold"), game(5, "other", "Challenger"), game(4, "other")]
    const all = rows(games, [head(8, "16.9"), head(7, "16.24"), head(6, "16.24"), head(5, "16.20")])
    it("goes by rank, then patch as a number, then time", () => {
        expect(all.map((g) => g.gameId)).toEqual([5, 7, 6, 8, 9, 4])
    })
    it("says what is known", () => {
        expect(all[0]).toMatchObject({ title: "Ashe and Braum vs Jinx and Lux", about: "Challenger · Patch 16.20 · 30 min" })
        expect(all[4]).toMatchObject({ title: "Game 9", about: "Not known whose" })
        expect(all[5].about).toBe("Rank not known")
        expect(lanes(["Ashe"])).toBe("")
    })
    it("offers only what there is", () => {
        expect(choices(all)).toEqual({ ranks: ["Challenger", "Gold"], patches: ["16.24", "16.20", "16.9"], noRank: true })
    })
    it("finds by rank, patch and champion", () => {
        const ids = (/** @type {any} */ by) => pick(all, by).map((g) => g.gameId)
        expect(ids({})).toHaveLength(6)
        expect(ids({ rank: "Gold", patch: "16.24" })).toEqual([7, 6])
        expect(ids({ rank: "none" })).toEqual([9, 4])
        expect(ids({ champion: "khazix" })).toHaveLength(4)
        expect(ids({ champion: "kha, JIN" })).toHaveLength(4)
        expect(ids({ champion: "ashe, teemo" })).toEqual([])
    })
    it("is quick with 400 games", () => {
        const many = Array.from({ length: 400 }, (_, i) => game(i + 1, "other", i % 2 ? "Gold" : "Iron"))
        const began = performance.now()
        const list = rows(many, many.map((g) => head(g.gameId)))
        for (const champion of ["a", "as", "ash", "ashe"]) expect(pick(list, { champion }).length).toBeGreaterThan(0)
        expect(performance.now() - began).toBeLessThan(200)
    })
})
