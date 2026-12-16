import { describe, it, expect } from "vitest"
import { NAV, isActive } from "./nav.js"

describe("nav", () => {
    it("marks the current page and its parents", () => {
        expect(isActive("/", "/")).toBe(true)
        expect(isActive("/", "/videos")).toBe(false)
        expect(isActive("/features/RunePicker", "/features/RunePicker/abc")).toBe(true)
        expect(isActive("/features", "/features/RunePicker")).toBe(false)
        expect(isActive("/features/Recorder", "/features/RecorderX")).toBe(false)
    })
    it("lists every page once", () => {
        const hrefs = NAV.flatMap((s) => s.items.map((i) => i.href))
        expect(new Set(hrefs).size).toBe(hrefs.length)
    })
})
