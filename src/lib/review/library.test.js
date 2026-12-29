import { describe, expect, it } from "vitest"
import { byOwner, choices, lanes, ownGames, pick, rows } from "./library.js"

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

describe("ownGames", () => {
    it("lists the user's last games, the newest first", () => {
        const all = [game(3, "own"), game(5, "own"), game(4, "other"), game(6, "own")]
        expect(ownGames(all, [head(5)], 2).map((g) => [g.gameId, g.title])).toEqual([[6, "Game 6"], [5, "Ashe and Braum vs Jinx and Lux, 30 min"]])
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
    it("looks at each of 400 games once, not at all of them for each", () => {
        const many = Array.from({ length: 400 }, (_, i) => game(i + 1, "other", i % 2 ? "Gold" : "Iron"))
        // (counted, not timed: a busy computer is no fault of the list)
        let ids = 0
        let teams = 0
        const heads = many.map((g) => ({
            ...head(g.gameId),
            get gameId() {
                ids++
                return g.gameId
            },
            get champions() {
                teams++
                return TEN
            },
        }))
        const list = rows(many, heads)
        expect([ids, teams]).toEqual([400, 400])
        for (const champion of ["a", "as", "ash", "ashe"]) expect(pick(list, { champion })).toHaveLength(400)
        expect(teams).toBe(5 * 400)
    })
})
