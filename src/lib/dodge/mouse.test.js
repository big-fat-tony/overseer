import { afterEach, beforeEach, expect, test, vi } from "vitest"
import { AGAIN_MS, STILL_MS, mouseKeeper } from "./mouse.js"

/** What the app was told. @type {boolean[]} */
let said
/** @type {ReturnType<typeof mouseKeeper>} */
let mouse
const told = async () => {
    await vi.advanceTimersByTimeAsync(0)
    return said
}
const event = (/** @type {string} */ name, more = {}) => window.dispatchEvent(Object.assign(new Event(name), more))
/** Pictures for that long. */
async function plays(/** @type {number} */ ms) {
    for (let t = 0; t < ms; t += 100) {
        mouse.runs(true)
        await vi.advanceTimersByTimeAsync(100)
    }
}

beforeEach(() => {
    vi.useFakeTimers()
    vi.stubGlobal("window", new EventTarget())
    vi.stubGlobal("document", Object.assign(new EventTarget(), { hidden: false, hasFocus: () => true }))
    said = []
    mouse = mouseKeeper(async (on) => said.push(on))
    mouse.runs(true, true)
})
afterEach(() => {
    mouse.close()
    vi.restoreAllMocks()
    vi.unstubAllGlobals()
    vi.useRealTimers()
})

test("held while the round runs, and the app hears it again and again", async () => {
    await plays(3 * AGAIN_MS)
    expect(said).toEqual([true, true, true, true])
})
test("a round that is paused or over lets go, and holds again when it goes on", async () => {
    mouse.runs(false)
    expect(await told()).toEqual([true, false])
    await vi.advanceTimersByTimeAsync(5000)
    expect(said).toEqual([true, false])
    mouse.runs(true)
    expect(await told()).toEqual([true, false, true])
})
test.each(["blur", "pagehide"])("%s lets go, and nothing but the trainer's next start holds again", async (name) => {
    event(name)
    event("focus")
    await plays(1000)
    expect(said).toEqual([true, false])
})
test("a hidden page lets go", async () => {
    Object.assign(document, { hidden: true })
    document.dispatchEvent(new Event("visibilitychange"))
    await plays(1000)
    expect(said).toEqual([true, false])
})
test("a round that begins behind another window holds only once it is in front", async () => {
    mouse.runs(false)
    Object.assign(document, { hasFocus: () => false })
    mouse.runs(true, true)
    await plays(300)
    expect(said).toEqual([true, false])
    event("focus")
    expect(await told()).toEqual([true, false, true])
})
test("leaving the page lets go, whatever the trainer still says", async () => {
    mouse.close()
    mouse.runs(true, true)
    expect(await told()).toEqual([true, false])
})
test.each(["error", "unhandledrejection"])("after an %s it stays let go until a new round", async (name) => {
    event(name, { message: "unreachable" })
    await plays(1000)
    mouse.runs(false)
    mouse.runs(true)
    expect(await told()).toEqual([true, false])
    mouse.runs(true, true)
    expect(await told()).toEqual([true, false, true])
})
test("what is no real error does not count", async () => {
    event("error", { message: "ResizeObserver loop completed with undelivered notifications." })
    expect(await told()).toEqual([true])
})
test("no pictures for two seconds let go", async () => {
    await vi.advanceTimersByTimeAsync(STILL_MS)
    expect(said.at(-1)).toBe(false)
    const n = said.length
    await plays(5000)
    expect(said.length).toBe(n)
    mouse.runs(false)
    mouse.runs(true, true)
    expect(await told()).toEqual([...said.slice(0, n), true])
})
test("a page that stood still lets go with its first picture", async () => {
    vi.spyOn(performance, "now").mockReturnValue(performance.now() + 9000)
    mouse.runs(true)
    expect(await told()).toEqual([true, false])
})
test("the last word counts, also when the first takes longer or fails", async () => {
    vi.spyOn(console, "error").mockImplementation(() => {})
    mouse.close()
    let held = false
    let n = 0
    mouse = mouseKeeper(async (on) => {
        if (on) await new Promise((done) => setTimeout(done, 50))
        held = on
        if (!n++) throw new Error("no")
    })
    mouse.runs(true, true)
    mouse.runs(false)
    await vi.advanceTimersByTimeAsync(100)
    expect([held, n]).toEqual([false, 2])
})
