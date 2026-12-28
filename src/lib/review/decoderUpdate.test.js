import { expect, it } from "vitest"
// exactly what the backend sends: its tests read the same file
import sent from "./decoderUpdate.example.json"
import { decoderLine } from "./decoderUpdate.js"

it("says in one line how the decoder's update is going", () => {
    expect(sent.map((/** @type {any} */ u) => decoderLine(u))).toEqual([
        null,
        { text: "Updating the decoder: Building the new decoder, 1 of 9 (25%). You can go on as usual.", busy: true, button: "" },
        { text: "The new decoder goes on being made after your game.", busy: true, button: "" },
        { text: "The decoder was not updated, the old one still works. Rust is missing on this PC, so the new decoder can't be built.", busy: false, button: "Try again" },
        { text: "The decoder on this PC is another one than this Overseer was made with.", busy: false, button: "Update it" },
    ])
})
