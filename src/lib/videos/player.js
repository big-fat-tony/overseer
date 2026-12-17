// The in-app player's keys and the small sums behind them.

export const SKIP_S = 5
export const SPEEDS = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 1.75, 2, 3, 4]

/** One step faster (dir 1) or slower (dir -1) than `speed`, staying within SPEEDS. */
export function stepSpeed(/** @type {number} */ speed, /** @type {number} */ dir) {
    if (dir > 0) return SPEEDS.find((s) => s > speed + 1e-6) ?? SPEEDS[SPEEDS.length - 1]
    return [...SPEEDS].reverse().find((s) => s < speed - 1e-6) ?? SPEEDS[0]
}

/** @typedef {{ start: number, title: string }} Chapter */

/** Index of the chapter playing at `t`, -1 before the first. */
export function chapterAt(/** @type {Chapter[]} */ chapters, /** @type {number} */ t) {
    return chapters.reduce((c, ch, i) => (ch.start <= t + 0.5 ? i : c), -1)
}

/** Where "next chapter" goes from `t`; null after the last. */
export function nextChapter(/** @type {Chapter[]} */ chapters, /** @type {number} */ t) {
    return chapters.find((ch) => ch.start > t + 0.5)?.start ?? null
}

/** Where "previous chapter" goes: this chapter's start, or the one before when just past it. */
export function prevChapter(/** @type {Chapter[]} */ chapters, /** @type {number} */ t) {
    const i = chapterAt(chapters, t)
    if (i < 0) return 0
    if (t - chapters[i].start > 3 || i === 0) return chapters[i].start
    return chapters[i - 1].start
}

/**
 * What a key does, or null for keys the player leaves alone.
 * @param {{ key: string, ctrlKey?: boolean, altKey?: boolean, metaKey?: boolean }} e
 */
export function keyAction(e) {
    if (e.ctrlKey || e.altKey || e.metaKey) return null
    switch (e.key) {
        case "ArrowRight": case "l": case "L": return "forward"
        case "ArrowLeft": case "j": case "J": return "back"
        case " ": case "k": case "K": return "toggle"
        case "]": case ">": case "+": case "=": return "faster"
        case "[": case "<": case "-": return "slower"
        case "\\": case "0": return "normalSpeed"
        case "n": case "N": case "PageDown": return "nextChapter"
        case "p": case "P": case "PageUp": return "prevChapter"
        case "f": case "F": return "fullscreen"
        case "m": case "M": return "mute"
        case "b": case "B": return "mark"
        case "Escape": return "close"
        default: return null
    }
}

export const KEY_HELP = [
    ["← →", `±${SKIP_S} s`],
    ["Space", "play / pause"],
    ["[ ]", "speed"],
    ["\\", "normal speed"],
    ["N / P", "next / previous chapter"],
    ["F", "full screen"],
    ["M", "mute"],
    ["B", "add a moment here (in a review)"],
    ["Esc", "close"],
]
