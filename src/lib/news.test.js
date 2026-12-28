import { describe, expect, it } from "vitest"
// what the release's tool writes; the backend's tests read the same file
import example from "../../changes/tool/example.json"
import { dateName, grouped, summary, versionName } from "./news.js"

describe("what is new", () => {
    it("reads what the release writes", () => {
        expect(grouped(example[0].entries).map((g) => [g.title, g.entries.length])).toEqual([["New", 1], ["Fixed", 1]])
        for (const e of example.flatMap((r) => r.entries)) expect(e).toMatchObject({ text: expect.any(String), where: expect.any(String), test: expect.any(String) })
        expect(summary(example)).toBe("3 changes in 2 versions to look at and test.")
    })
    it("names versions and dates", () => {
        expect(example.map((r) => versionName(r.version))).toEqual(["Nightly 10", "Nightly 9"])
        expect(versionName("0.3.0")).toBe("Version 0.3.0")
        expect(dateName("2026-12-28")).toBe("28 Dec 2026")
        expect(dateName("")).toBe("")
    })
    it("says when there are no notes", () => {
        expect(summary([])).toBe("This update came without notes.")
    })
})
