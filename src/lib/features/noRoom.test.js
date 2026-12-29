import { expect, it } from "vitest"
import { noRoom } from "./noRoom.js"

const copy = "Your next recording may be saved without chapters"
const lost = "Your next recording may stop in the middle and be lost"

it("warns until it is closed, and again with the next game or when it gets worse", () => {
    let s = noRoom(null, { state: "waiting", room: null })
    const now = (/** @type {string} */ state, /** @type {string | null} */ room) => (s = noRoom(s, { state, room })).text
    const close = () => (s = { ...s, text: "", closed: true })
    expect(s.text).toBe("")
    expect(now("waiting", copy)).toBe(copy)
    close()
    expect(now("waiting", copy)).toBe("")
    expect(now("recording", copy)).toBe(copy)
    close()
    expect(now("recording", copy)).toBe("")
    expect(now("waiting", lost)).toBe(lost)
    close()
    // room was made, and later there is none again
    expect(now("waiting", null)).toBe("")
    expect(now("waiting", copy)).toBe(copy)
})
