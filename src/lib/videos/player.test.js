import { describe, it, expect } from "vitest"
import { fromStart, stepSpeed, videoSpeed, chapterAt, nextChapter, prevChapter, keyAction } from "./player.js"

const chapters = [
    { start: 0, title: "Loading" },
    { start: 60, title: "Laning" },
    { start: 600, title: "Mid game" },
]

describe("player", () => {
    it("takes the 3D replay's speed as far as a video plays it", () => {
        expect([0.25, 1, 2, 8, 16, 0].map(videoSpeed)).toEqual([0.25, 1, 2, 4, 4, 1])
    })
    it("steps the speed and stops at the ends", () => {
        expect(stepSpeed(1, 1)).toBe(1.25)
        expect(stepSpeed(1, -1)).toBe(0.75)
        expect(stepSpeed(1.1, -1)).toBe(1)
        expect(stepSpeed(1.1, 1)).toBe(1.25)
        expect(stepSpeed(4, 1)).toBe(4)
        expect(stepSpeed(0.25, -1)).toBe(0.25)
    })
    it("moves between chapters", () => {
        expect(chapterAt(chapters, 100)).toBe(1)
        expect(nextChapter(chapters, 100)).toBe(600)
        expect(nextChapter(chapters, 700)).toBeNull()
        expect(prevChapter(chapters, 100)).toBe(60)
        expect(prevChapter(chapters, 61)).toBe(0)
        expect(prevChapter([], 30)).toBe(0)
    })
    it("says which game a recording is of", () => {
        const info = { gameId: 7, gameStartS: 12, chapters: [{ start: 0, title: "Start" }] }
        expect(fromStart({ path: "a.mp4", name: "a", info })).toEqual({ path: "a.mp4", start: 0, title: "a", chapters: info.chapters, info })
        expect(fromStart({ path: "b.mp4", name: "b", title: "B" })).toMatchObject({ title: "B", chapters: [] })
    })
    it("maps keys", () => {
        expect(keyAction({ key: "ArrowRight" })).toBe("forward")
        expect(keyAction({ key: "]" })).toBe("faster")
        expect(keyAction({ key: "n" })).toBe("nextChapter")
        expect(keyAction({ key: "n", ctrlKey: true })).toBeNull()
        expect(keyAction({ key: "x" })).toBeNull()
    })
})
