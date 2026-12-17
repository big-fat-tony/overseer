import { describe, it, expect } from "vitest"
import { filterVideos, parseQuery, opponentOf, resultOf, DEFAULT_FILTERS, topChampions } from "./filter.js"

const row = (name, info, extra = {}) => ({ name, path: name, modified: 0, title: name, info, ...extra })

const mfVsKaisa = row("a.mp4", {
    champion: "Miss Fortune",
    position: "BOTTOM",
    allies: [{ champion: "Miss Fortune", position: "BOTTOM" }, { champion: "Nami", position: "UTILITY" }],
    enemies: [{ champion: "Kai'Sa", position: "BOTTOM" }, { champion: "Jinx", position: "MIDDLE" }],
    result: "Lose",
    kills: 10, deaths: 10, assists: 5,
    queueId: 420,
    startedAt: "2026-12-16T19:56:00+01:00",
})
const asheVsJinx = row("b.mp4", {
    champion: "Ashe",
    position: "BOTTOM",
    allies: [{ champion: "Ashe", position: "BOTTOM" }, { champion: "Thresh", position: "UTILITY" }],
    enemies: [{ champion: "Jinx", position: "BOTTOM" }, { champion: "Kai'Sa", position: "MIDDLE" }],
    result: "Win",
    kills: 1, deaths: 0, assists: 5,
    queueId: 400,
    startedAt: "2026-12-14T23:20:00+01:00",
}, { url: "https://youtu.be/x" })
const rows = [asheVsJinx, mfVsKaisa]
const f = (over) => ({ ...DEFAULT_FILTERS, ...over })
const names = (list) => list.map((r) => r.name)

describe("video filter", () => {
    it("searches champions ignoring case, accents and apostrophes", () => {
        expect(names(filterVideos(rows, f({ q: "kaisa" })))).toEqual(["a.mp4", "b.mp4"])
        expect(names(filterVideos(rows, f({ q: "MISS fortune" })))).toEqual(["a.mp4"])
    })
    it("vs means the lane opponent, with an ally, as your champion", () => {
        expect(names(filterVideos(rows, f({ q: "vs kaisa" })))).toEqual(["a.mp4"])
        expect(names(filterVideos(rows, f({ q: "vs:jinx" })))).toEqual(["b.mp4"])
        expect(names(filterVideos(rows, f({ q: "with nami" })))).toEqual(["a.mp4"])
        expect(names(filterVideos(rows, f({ q: "as ashe vs jinx" })))).toEqual(["b.mp4"])
    })
    it("filters by result, queue and upload", () => {
        expect(names(filterVideos(rows, f({ result: "win" })))).toEqual(["b.mp4"])
        expect(names(filterVideos(rows, f({ queue: "ranked" })))).toEqual(["a.mp4"])
        expect(names(filterVideos(rows, f({ upload: "uploaded" })))).toEqual(["b.mp4"])
        expect(names(filterVideos(rows, f({ upload: "local" })))).toEqual(["a.mp4"])
    })
    it("filters by date and sorts", () => {
        const now = Date.parse("2026-12-16T22:00:00+01:00")
        expect(names(filterVideos(rows, f({ when: "today" }), now))).toEqual(["a.mp4"])
        // just after midnight, the evening's games are still today's
        const late = [row("late.mp4", { startedAt: "2026-12-17T23:01:00" }), row("early.mp4", { startedAt: "2026-12-17T05:00:00" })]
        expect(names(filterVideos(late, f({ when: "today" }), new Date("2026-12-18T00:30:00").getTime()))).toEqual(["late.mp4"])
        expect(names(filterVideos(late, f({ when: "today" }), new Date("2026-12-18T07:00:00").getTime()))).toEqual([])
        expect(names(filterVideos(rows, f({ sort: "oldest" })))).toEqual(["b.mp4", "a.mp4"])
        expect(names(filterVideos(rows, f({ sort: "kda" })))).toEqual(["b.mp4", "a.mp4"])
    })
    it("reads results, opponents and the query", () => {
        expect(resultOf(mfVsKaisa)).toBe("loss")
        expect(resultOf(row("c", { result: null }))).toBeNull()
        expect(opponentOf(mfVsKaisa)).toBe("Kai'Sa")
        expect(parseQuery("vs Kai'Sa  nami")).toEqual([{ kind: "vs", text: "kaisa" }, { kind: "any", text: "nami" }])
        expect(topChampions(rows)).toEqual([["Ashe", 1], ["Miss Fortune", 1]])
    })
    it("copes with rows without a summary", () => {
        expect(filterVideos([row("d.mp4", undefined)], f({ q: "d" })).length).toBe(1)
    })
})
