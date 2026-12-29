import { expect, test, vi } from "vitest"

vi.mock("@tauri-apps/api/webviewWindow", () => ({ WebviewWindow: class {} }))
vi.mock("@tauri-apps/api/window", () => ({}))
vi.mock("$lib/review/layout.js", () => ({}))
vi.mock("$lib/commands.js", () => ({}))
const { dodgePlace } = await import("./window.js")

const second = { position: { x: 1920, y: 0 }, size: { width: 2560, height: 1440 } }

test("it covers the screen as a borderless game does", () => {
    const whole = { x: 1920, y: 0, width: 2560, height: 1440, whole: true }
    expect(dodgePlace({ width: 2560, height: 1440, windowed: false }, second)).toEqual(whole)
    expect(dodgePlace({ width: 1920, height: 1080, windowed: false }, second)).toEqual(whole)
    expect(dodgePlace(null, second)).toEqual(whole)
})
test("a game in a window as large as the screen has had its borders taken off", () => {
    const whole = { x: 1920, y: 0, width: 2560, height: 1440, whole: true }
    expect(dodgePlace({ width: 2560, height: 1440, windowed: true }, second)).toEqual(whole)
    expect(dodgePlace({ width: 2560, height: 1400, windowed: true }, second).whole).toBe(false)
})
test("a game in a window gives its size, in the middle", () => {
    expect(dodgePlace({ width: 1600, height: 900, windowed: true }, second)).toEqual({ x: 2400, y: 270, width: 1600, height: 900, whole: false })
})
test("another shape than the screen stays that shape and fits", () => {
    expect(dodgePlace({ width: 1280, height: 960, windowed: false }, second)).toEqual({ x: 2240, y: 0, width: 1920, height: 1440, whole: false })
    expect(dodgePlace({ width: 5120, height: 1440, windowed: true }, second)).toEqual({ x: 1920, y: 360, width: 2560, height: 720, whole: false })
})
