// The 3D replay popped out into its own window ("replay"), on top of the others, so that Overseer or a game
// can be used beside it. There is one: while it is open the main window has no 3D picture of its own.
//   main -> replay: "replay-load" (what to show: { gameId, start, videoPath, state }), "replay-back" (close, and hand it over),
//     "replay-ask" (stop, and say where it is)
//   replay -> main: "replay-closed" ({ gameId, state }: where it was, or null), "replay-now" ({ gameId, time, speed })
import { IS_MAC } from "$lib/platform.js"
import { WebviewWindow } from "@tauri-apps/api/webviewWindow"
import { emitTo, listen } from "@tauri-apps/api/event"
import { availableMonitors } from "@tauri-apps/api/window"
import { place } from "$lib/review/layout.js"

export const REPLAY_LABEL = "replay"
const ARGS_KEY = "popout.replay"
const PLACE_KEY = "popout.replay.place"

const read = (/** @type {string} */ key) => {
    try {
        return JSON.parse(localStorage.getItem(key) ?? "null")
    } catch {
        return null
    }
}
/** What the window shows when it opens. */
export const poppedReplay = () => read(ARGS_KEY)

/** @returns {Promise<any>} the window, or null */
export const replayWindow = () => WebviewWindow.getByLabel(REPLAY_LABEL)

/** Loads a replay into the window that is open; false when there is none. */
export async function loadPopped(/** @type {any} */ args) {
    const win = await replayWindow()
    if (!win) return false
    await emitTo(REPLAY_LABEL, "replay-load", args)
    await win.setFocus()
    return true
}

/**
 * Stops the replay in the window, and says where it is. Null: there is no window, it shows another game, or it doesn't answer.
 * @returns {Promise<{ time: number, speed: number } | null>}
 */
export async function askPopped(/** @type {number} */ gameId, wait = 1000) {
    if (!(await replayWindow())) return null
    /** @type {(now: any) => void} */
    let answer = () => {}
    const answered = new Promise((done) => (answer = done))
    const end = await listen("replay-now", (e) => answer(e.payload))
    const timer = setTimeout(answer, wait, null)
    try {
        await emitTo(REPLAY_LABEL, "replay-ask", null)
        const now = await answered
        return now?.gameId === gameId ? { time: now.time, speed: now.speed } : null
    } finally {
        clearTimeout(timer)
        end()
    }
}

/** Opens the window with a replay. Throws when it can't be made. */
export async function popOutReplay(/** @type {any} */ args) {
    if (await loadPopped(args)) return
    localStorage.setItem(ARGS_KEY, JSON.stringify(args))
    const was = usablePlace(read(PLACE_KEY), await availableMonitors().catch(() => []))
    const win = new WebviewWindow(REPLAY_LABEL, {
        url: "/player/replay",
        title: "Overseer 3D replay",
        width: 1100,
        height: 680,
        minWidth: 480,
        minHeight: 300,
        center: true,
        alwaysOnTop: true,
        // shown once it is where it was the last time
        visible: false,
        // the native title bar on macOS; on Windows the window draws its own
        decorations: IS_MAC,
        backgroundColor: "#0a0d11",
        shadow: true,
    })
    await new Promise((done, failed) => {
        win.once("tauri://created", done)
        win.once("tauri://error", (e) => failed(new Error(String(e.payload))))
    })
    try {
        if (was) await place(win, was)
        if (was?.maximized) await win.maximize()
    } catch (e) {
        console.error("Placing the pop-out", e)
    }
    await win.show()
    await win.setFocus()
}

/** Of the title bar so much has to be on a screen, in pixels, or nobody could move the window. */
const HANDLE = 120

/**
 * The place the window had, if it can still be reached there: a screen may be gone since.
 * @returns {{ x: number, y: number, width: number, height: number, maximized: boolean } | null}
 */
export function usablePlace(/** @type {any} */ was, /** @type {{ position: { x: number, y: number }, size: { width: number, height: number } }[]} */ monitors) {
    const n = [was?.x, was?.y, was?.width, was?.height]
    if (!n.every(Number.isFinite) || was.width < 200 || was.height < 200) return null
    const seen = monitors.some(({ position: p, size: s }) => {
        const wide = Math.min(was.x + was.width, p.x + s.width) - Math.max(was.x, p.x)
        return wide >= HANDLE && was.y >= p.y - 10 && was.y < p.y + s.height - 40
    })
    return seen ? { x: was.x, y: was.y, width: was.width, height: was.height, maximized: !!was.maximized } : null
}

/** What to remember of a window: maximized or full screen it keeps the place that it goes back to. */
export function placeAfter(/** @type {any} */ was, /** @type {any} */ now) {
    if (now.fullscreen || now.minimized) return was
    if (now.maximized) return was && { ...was, maximized: true }
    return { x: now.x, y: now.y, width: now.width, height: now.height, maximized: false }
}

/** Remembers where the window is, from now on, and holds it on top. @returns {Promise<() => void>} ends it */
export async function keepPlace(/** @type {any} */ win) {
    /** @type {any} */
    let timer = null
    let last = ""
    // (once it has settled, and only if something changed: on macOS asking for `isMaximized` can move the window)
    const look = async () => {
        const [at, size] = await Promise.all([win.outerPosition(), win.innerSize()])
        const key = [at.x, at.y, size.width, size.height].join()
        if (key === last) return
        last = key
        const [fullscreen, maximized, minimized] = await Promise.all([win.isFullscreen(), win.isMaximized(), win.isMinimized()])
        const place = placeAfter(read(PLACE_KEY), { x: at.x, y: at.y, width: size.width, height: size.height, fullscreen, maximized, minimized })
        if (place) localStorage.setItem(PLACE_KEY, JSON.stringify(place))
        // (macOS lets go of it on the way out of full screen, however one leaves)
        if (!fullscreen) await win.setAlwaysOnTop(true)
    }
    const soon = () => {
        clearTimeout(timer)
        timer = setTimeout(() => look().catch(() => {}), 300)
    }
    const ends = await Promise.all([win.onMoved(soon), win.onResized(soon)])
    return () => {
        clearTimeout(timer)
        ends.forEach((/** @type {() => void} */ end) => end())
    }
}
