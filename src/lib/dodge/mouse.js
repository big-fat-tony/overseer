/** Without a new picture for so long the trainer hangs, and the mouse is let go. */
export const STILL_MS = 2000
/** So often the app is told that the mouse is still to be held: it lets go by itself when it hears nothing for a while. */
export const AGAIN_MS = 500

/**
 * Keeps the mouse inside the window while a round runs, so that a click never lands on another screen.
 * It is let go whenever the round doesn't run, the window is not in front, the page goes, or the trainer fails or hangs.
 * Then it stays let go until the trainer begins to run again, and after a failure until a new round.
 * @param {(on: boolean) => Promise<unknown>} hold tells the app
 */
export function mouseKeeper(hold) {
    let runs = false
    let broken = false
    /** It was not let go yet since the trainer began to run. */
    let may = false
    let closed = false
    let inFront = false
    let drawn = 0
    let held = false
    /** @type {ReturnType<typeof setInterval> | undefined} */
    let timer
    /** One after the other: the last word counts. */
    let last = Promise.resolve()

    const say = (/** @type {boolean} */ on) => {
        last = last.then(() => hold(on)).then(() => {}, (e) => console.error("Keeping the mouse in the window", e))
    }
    const hangs = () => held && performance.now() - drawn >= STILL_MS
    function look() {
        if (hangs()) broken = true
        const want = runs && may && inFront && !broken && !closed && !document.hidden
        if (want || held) say(want)
        if (want && !held) timer = setInterval(look, AGAIN_MS)
        if (!want) clearInterval(timer)
        if (!want && held) may = false
        held = want
    }
    const front = (/** @type {boolean} */ is) => () => {
        inFront = is
        look()
    }
    const failed = (/** @type {Event} */ e) => {
        // (browsers tell of this one as an error, but nothing is wrong)
        if (/^ResizeObserver loop/.test(/** @type {ErrorEvent} */ (e).message ?? "")) return
        broken = true
        look()
    }
    /** @type {[EventTarget, string, (e: Event) => void][]} */
    const listeners = [
        [window, "blur", front(false)],
        [window, "focus", front(true)],
        [window, "pagehide", front(false)],
        [document, "visibilitychange", look],
        [window, "error", failed],
        [window, "unhandledrejection", failed],
    ]
    for (const [on, name, f] of listeners) on.addEventListener(name, f)

    return {
        /**
         * The trainer calls it when a round begins to run, with each picture of it, and when it no longer runs.
         * @param {boolean} on
         * @param {boolean} [fresh] a new round: what failed before no longer counts
         */
        runs(on, fresh = false) {
            // (when the whole page stood still this can be the first to notice)
            if (hangs()) look()
            if (fresh) broken = false
            if (on && !runs) [may, inFront] = [true, document.hasFocus()]
            if (on) drawn = performance.now()
            runs = on
            // (`look` also asks again by itself: not with every picture)
            if (held !== on) look()
        },
        /** The trainer goes. */
        close() {
            closed = true
            look()
            for (const [on, name, f] of listeners) on.removeEventListener(name, f)
        },
    }
}
