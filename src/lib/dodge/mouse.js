/**
 * Keeps the mouse inside the window while a round runs, so that a click never lands on another screen.
 * The system lets it go by itself when another window comes to the front; the trainer pauses then.
 * @param {{ setCursorGrab: (on: boolean) => Promise<void> }} win
 */
export function mouseKeeper(win) {
    /** One after the other: the last word counts. */
    let last = Promise.resolve()
    return (/** @type {boolean} */ on) =>
        (last = last.then(() => win.setCursorGrab(on)).catch((e) => console.error("Keeping the mouse in the window", e)))
}
