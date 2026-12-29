import { describe, expect, it, vi } from "vitest"

vi.mock("@tauri-apps/api/webviewWindow", () => ({ WebviewWindow: {} }))
vi.mock("@tauri-apps/api/event", () => ({ emitTo: () => {} }))
vi.mock("@tauri-apps/api/window", () => ({ availableMonitors: () => [] }))
const { placeAfter, usablePlace } = await import("./popout.js")

const screen = (/** @type {number} */ x, /** @type {number} */ y) => ({ position: { x, y }, size: { width: 1920, height: 1080 } })
const at = (/** @type {number} */ x, /** @type {number} */ y) => ({ x, y, width: 1000, height: 600, maximized: false })

describe("usablePlace", () => {
    it("is the last one while its title bar can be reached", () => {
        const both = [screen(0, 0), screen(-1920, 0)]
        expect(usablePlace(at(-1500, 100), both)).toEqual(at(-1500, 100))
        expect(usablePlace(at(-1500, 100), [screen(0, 0)])).toBeNull()
        expect(usablePlace(at(-900, 100), [screen(0, 0)])).toBeNull()
        expect(usablePlace(at(1700, 100), [screen(0, 0)])).toEqual(at(1700, 100))
        for (const y of [-200, 1070]) expect(usablePlace(at(0, y), both)).toBeNull()
    })
    it("is none when nothing useful was kept", () => {
        for (const was of [null, {}, "x", { ...at(0, 0), width: 5 }, { ...at(0, 0), x: null }]) expect(usablePlace(was, [screen(0, 0)])).toBeNull()
    })
})

describe("placeAfter", () => {
    const was = at(10, 20)
    it("keeps the place to go back to", () => {
        expect(placeAfter(was, { ...at(0, 0), maximized: true })).toEqual({ ...was, maximized: true })
        expect(placeAfter(was, { ...at(0, 0), fullscreen: true })).toBe(was)
        expect(placeAfter(was, { ...at(-32000, -32000), minimized: true })).toBe(was)
        expect(placeAfter({ ...was, maximized: true }, at(5, 6))).toEqual(at(5, 6))
        expect(placeAfter(null, { ...at(0, 0), maximized: true })).toBeNull()
    })
})
