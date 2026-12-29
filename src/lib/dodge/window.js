// The dodge trainer in its own window ("dodge"), as large as the game's picture and without a title bar.
// While it is open the main window shows no trainer of its own. "dodge-closed" tells the main window that it is gone.
import { WebviewWindow } from "@tauri-apps/api/webviewWindow"
import { availableMonitors, currentMonitor } from "@tauri-apps/api/window"
import { dodgeScreen } from "$lib/commands.js"
import { place } from "$lib/review/layout.js"

export const DODGE_LABEL = "dodge"

/** @returns {Promise<any>} the window, or null */
export const dodgeWindow = () => WebviewWindow.getByLabel(DODGE_LABEL)

/**
 * Where the window goes: over the whole screen as the game does, or in its middle as large as the game's own window.
 * All in pixels of the screen. `game` is null when League is not found.
 */
export function dodgePlace(/** @type {{ width: number, height: number, windowed: boolean } | null} */ game, /** @type {{ position: { x: number, y: number }, size: { width: number, height: number } }} */ { position: p, size: s }) {
    // (a program that takes the borders off a game leaves it "in a window", as large as the screen)
    const covers = game && (!game.windowed || game.width >= s.width && game.height >= s.height)
    const same = !game || covers && game.width / game.height === s.width / s.height
    if (same) return { x: p.x, y: p.y, width: s.width, height: s.height, whole: true }
    // (the same shape as the game's picture: as it is in a window, else as large as the screen lets it be)
    const k = Math.min(s.width / game.width, s.height / game.height, game.windowed ? 1 : Infinity)
    const [width, height] = [Math.round(game.width * k), Math.round(game.height * k)]
    return { x: p.x + Math.round((s.width - width) / 2), y: p.y + Math.round((s.height - height) / 2), width, height, whole: false }
}

/** Opens the window, or brings it to the front. Throws when it can't be made. */
export async function popOutDodge() {
    const there = await dodgeWindow()
    if (there) return there.setFocus()
    const [game, monitor] = await Promise.all([
        dodgeScreen().catch(() => null),
        currentMonitor().then(async (m) => m ?? (await availableMonitors())[0]),
    ])
    const win = new WebviewWindow(DODGE_LABEL, {
        url: "/player/dodge",
        title: "Overseer dodge trainer",
        width: 1280,
        height: 720,
        visible: false,
        decorations: false,
        shadow: false,
        backgroundColor: "#0a0d11",
    })
    await new Promise((done, failed) => {
        win.once("tauri://created", done)
        win.once("tauri://error", (e) => failed(new Error(String(e.payload))))
    })
    try {
        if (monitor) {
            const at = dodgePlace(game, monitor)
            await place(win, at)
            // (also over the taskbar)
            if (at.whole) await win.setFullscreen(true)
        }
    } catch (e) {
        console.error("Placing the dodge trainer", e)
    }
    await win.show()
    await win.setFocus()
}
