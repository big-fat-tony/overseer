import { get } from "svelte/store"
import { beforeEach, describe, expect, it, vi } from "vitest"
// exactly what the backend sends: its tests read the same file
import sent from "./updateProgress.example.json"
import { progressView } from "./updateProgress.js"

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }))
vi.mock("@tauri-apps/api/core", () => ({ invoke, Channel: class {} }))
import { update } from "./stores/update.js"

describe("the progress of an update", () => {
    it("reads what the backend sends", () => {
        expect(sent.map((/** @type {any} */ p) => progressView(p))).toEqual([
            { title: "Downloading update…", detail: "12.3 of 33.5 MB", percent: 36 },
            { title: "Downloading update…", detail: "12.3 MB", percent: null },
            { title: "Installing update…", detail: "Overseer closes and opens again by itself.", percent: null },
        ])
    })
    it("names no numbers before the download starts", () => {
        expect(progressView(null)).toEqual({ title: "Downloading update…", detail: "", percent: null })
    })
})

describe("installing an update", () => {
    beforeEach(() => {
        invoke.mockReset()
    })

    it("shows each step as it comes", async () => {
        /** @type {any[]} */
        const seen = []
        const stop = update.progress.subscribe((p) => seen.push(p))
        invoke.mockImplementation(async (_, { onEvent }) => sent.forEach((p) => onEvent.onmessage(p)))
        await update.install()
        stop()
        expect(seen.slice(-3)).toEqual(sent)
        expect(get(update.installing)).toBe(true)
    })
    it("says why it failed, and starts from nothing on a new try", async () => {
        invoke.mockImplementationOnce(async (_, { onEvent }) => {
            onEvent.onmessage(sent[0])
            throw "no network"
        })
        await update.install()
        expect([get(update.installing), get(update.problem)]).toEqual([false, "no network"])

        invoke.mockImplementationOnce(() => new Promise(() => {}))
        update.install()
        expect([get(update.installing), get(update.problem), get(update.progress)]).toEqual([true, null, null])
    })
})
