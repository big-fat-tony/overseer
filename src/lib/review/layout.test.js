import { describe, expect, it, vi } from "vitest"
vi.mock("@tauri-apps/api/window", () => ({}))
import { opensVideo } from "./layout.js"

describe("the video of a review", () => {
    it("opens by itself unless that is switched off", () => {
        expect([null, {}, { openVideo: true }, { openVideo: false }].map(opensVideo)).toEqual([true, true, true, false])
    })
})
