import { expect, test, vi } from "vitest"
import { mouseKeeper } from "./mouse.js"

test("the last word counts, also when the first takes longer", async () => {
    let held = false
    const slow = (/** @type {boolean} */ on) => new Promise((done) => setTimeout(done, on ? 5 : 0)).then(() => void (held = on))
    const keep = mouseKeeper({ setCursorGrab: slow })
    keep(true)
    await keep(false)
    expect(held).toBe(false)
})
test("it still lets go after a failure", async () => {
    const quiet = vi.spyOn(console, "error").mockImplementation(() => {})
    const setCursorGrab = vi.fn().mockRejectedValueOnce("no").mockResolvedValue(undefined)
    const keep = mouseKeeper({ setCursorGrab })
    keep(true)
    await keep(false)
    expect(setCursorGrab.mock.calls).toEqual([[true], [false]])
    quiet.mockRestore()
})
