// The in-app player's keys and the small sums behind them.

export const SKIP_S = 5
export const SPEEDS = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 1.75, 2, 3, 4]

/** `speed` as near as a video plays it: the 3D replay goes slower and faster than that. */
export const videoSpeed = (/** @type {number} */ speed) => Math.min(SPEEDS[SPEEDS.length - 1], Math.max(SPEEDS[0], speed || 1))

/** What the player is given for a whole recording. Its `info` says which game it is: without it the 3D replay has to ask. */
export const fromStart = (/** @type {any} */ row) => ({ path: row.path, start: 0, title: row.title || row.name, chapters: row.info?.chapters ?? [], info: row.info })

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
        case " ": return "toggle"
        case "c": case "C": return "list:chapters"
        case "d": case "D": return "list:deaths"
        case "k": case "K": return "list:kills"
        case "o": case "O": return "list:objectives"
        case "h": case "H": return "notes"
        case "]": case ">": case "+": case "=": return "faster"
        case "[": case "<": case "-": return "slower"
        case "\\": case "0": return "normalSpeed"
        case "n": case "N": case "PageDown": return "nextChapter"
        case "p": case "P": case "PageUp": return "prevChapter"
        case "f": case "F": return "fullscreen"
        case "m": case "M": return "mute"
        case "b": case "B": return "mark"
        case "v": case "V": return "overlay"
        case "r": case "R": return "replay"
        case "Escape": return "close"
        default: return null
    }
}

/**
 * The jump lists: chapters filtered by what the recorder titled them ("Death: Jinx",
 * "Kill: Thresh", "Double kill: Jinx", "Assist: Lee Sin > Jinx", "Enemy Baron", "Took turret"…).
 * `lead` is how many seconds before the moment a jump lands, so the build-up shows.
 */
export const LISTS = {
    chapters: { key: "C", label: "Chapters", empty: "No chapters in this recording.", lead: 0, match: () => true },
    deaths: { key: "D", label: "Deaths", empty: "No deaths in this recording.", lead: 10, match: (/** @type {string} */ t) => /^Death:/.test(t) },
    kills: {
        key: "K",
        label: "Kills & assists",
        empty: "No kills or assists in this recording.",
        lead: 10,
        match: (/** @type {string} */ t) => /^(Kill|Assist):|^(Double|Triple|Quadra|Penta|Multi)\s?kill/i.test(t),
    },
    objectives: {
        key: "O",
        label: "Objectives",
        empty: "No objectives in this recording.",
        lead: 15,
        match: (/** @type {string} */ t) => /dragon|herald|baron|atakhan|voidgrubs|turret|inhibitor/i.test(t),
    },
}

/** A list's entries: [{ start, title, index }] (index into the chapters). */
export function listEntries(/** @type {Chapter[]} */ chapters, /** @type {keyof typeof LISTS} */ which) {
    const l = LISTS[which]
    return chapters.map((c, index) => ({ ...c, index })).filter((c) => l.match(c.title))
}

export const KEY_HELP = [
    ["← →", `±${SKIP_S} s`],
    ["Space", "play / pause"],
    ["C", "chapters"],
    ["D", "deaths"],
    ["K", "kills & assists"],
    ["O", "objectives"],
    ["H", "HUD notes for the lane"],
    ["↑ ↓ Enter, 1–9", "pick in a list"],
    ["[ ]", "speed"],
    ["\\", "normal speed"],
    ["N / P", "next / previous chapter"],
    ["F", "full screen"],
    ["M", "mute"],
    ["B", "add a moment here (in a review)"],
    ["V", "review overlay on / off"],
    ["R", "this moment in the 3D replay"],
    ["Esc", "close"],
]
