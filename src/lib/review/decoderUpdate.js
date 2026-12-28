// The decoder on this computer is not the one this Overseer was made with: one line about it on the Review page.

/** What the backend says (src-tauri/src/application/features/replays/decoder_update.rs); null: the decoder is the right one.
 * @typedef {{ state: "working", part: number, what: string, waiting: boolean }
 *     | { state: "failed", why: string } | { state: "other" } | null} DecoderUpdate */

/** The line, and what the button beside it says, if there is one.
 * @param {DecoderUpdate} update
 * @returns {{ text: string, busy: boolean, button: string } | null} */
export function decoderLine(update) {
    switch (update?.state) {
        case "working":
            return update.waiting
                ? { text: "The new decoder goes on being made after your game.", busy: true, button: "" }
                : { text: `Updating the decoder: ${update.what} (${Math.round(update.part * 100)}%). You can go on as usual.`, busy: true, button: "" }
        case "failed":
            return { text: `The decoder was not updated, the old one still works. ${update.why}.`, busy: false, button: "Try again" }
        case "other":
            return { text: "The decoder on this PC is another one than this Overseer was made with.", busy: false, button: "Update it" }
    }
    return null
}
