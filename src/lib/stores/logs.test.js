import { beforeEach, describe, expect, it, vi } from "vitest"
import { get } from "svelte/store"

/** @type {((e: any) => void) | null} */
let send = null
const off = vi.fn()
const feed = vi.hoisted(() => ({ open: vi.fn(), close: vi.fn(async () => {}), clear: vi.fn(async () => {}) }))
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async (_, f) => ((send = f), off)) }))
vi.mock("$lib/commands.js", () => ({ logFeedOpen: feed.open, logFeedClose: feed.close, logFeedClear: feed.clear }))

import { leagueLogs, watchLogs } from "./logs.js"

const entry = (/** @type {number} */ id, source = "league") => ({ id, source, ts: id, payload: { data: id } })
const ids = () => get(leagueLogs).map((/** @type {any} */ e) => e.id)

describe("watchLogs", () => {
    beforeEach(() => {
        vi.useFakeTimers()
        vi.clearAllMocks()
    })

    it("shows what came before and what comes in, newest first, each once", async () => {
        let answer = (/** @type {any} */ _) => {}
        feed.open.mockReturnValue(new Promise((r) => (answer = r)))
        const stop = watchLogs("league")
        await vi.advanceTimersByTimeAsync(0)
        send?.({ payload: entry(2) })
        send?.({ payload: entry(3) })
        answer([entry(1), entry(2)])
        await vi.advanceTimersByTimeAsync(0)
        expect(ids()).toEqual([3, 2, 1])

        send?.({ payload: entry(4) })
        send?.({ payload: entry(5, "ingame") })
        await vi.advanceTimersByTimeAsync(200)
        expect(ids()).toEqual([4, 3, 2, 1])

        stop()
        expect(ids()).toEqual([])
        expect(off).toHaveBeenCalled()
        expect(feed.close).toHaveBeenCalledWith("league")
    })
})
