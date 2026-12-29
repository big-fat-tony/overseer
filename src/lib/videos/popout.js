// The video popped out into its own window ("player"), so it can sit on another screen while a
// review is written in the main window. The two talk through events:
//   main -> player: "player-load" (a new video), "player-seek" (a second to jump to)
//   player -> main: "player-moment" ({ videoS }: Add moment pressed), "player-closed",
//     "player-replay" (the address of the 3D replay at the video's moment)
import { IS_MAC } from "$lib/platform.js"
import { WebviewWindow } from "@tauri-apps/api/webviewWindow"
import { emitTo } from "@tauri-apps/api/event"
import { place } from "$lib/review/layout.js"

export const PLAYER_LABEL = "player"
const ARGS_KEY = "popout.player"

/** What the pop-out plays: { path, start, title, chapters, info, gameId, canMark }. */
export function poppedArgs() {
    try {
        return JSON.parse(localStorage.getItem(ARGS_KEY) ?? "null")
    } catch {
        return null
    }
}

/**
 * Open the pop-out window on a video, or load it into the one already open. `at`: where a new
 * window goes, in screen pixels (else centred, 1100 × 680).
 */
export async function popOut(/** @type {any} */ args, /** @type {any} */ at = null) {
    localStorage.setItem(ARGS_KEY, JSON.stringify(args))
    const open = await WebviewWindow.getByLabel(PLAYER_LABEL)
    if (open) {
        await emitTo(PLAYER_LABEL, "player-load", args)
        await open.setFocus()
        return
    }
    const win = new WebviewWindow(PLAYER_LABEL, {
        url: "/player",
        title: args.title || "Overseer video",
        width: 1100,
        height: 680,
        minWidth: 480,
        minHeight: 300,
        center: true,
        // the native title bar on macOS; on Windows the player draws its own
        decorations: IS_MAC,
        backgroundColor: "#0a0d11",
        shadow: true,
    })
    win.once("tauri://error", (e) => console.error("Pop-out window failed", e))
    if (at) win.once("tauri://created", () => place(win, at).catch((e) => console.error("Placing the pop-out", e)))
}

/** Jump the pop-out to a second of its video; false when no pop-out is open. */
export async function seekPopOut(/** @type {number} */ s) {
    const open = await WebviewWindow.getByLabel(PLAYER_LABEL)
    if (!open) return false
    await emitTo(PLAYER_LABEL, "player-seek", s)
    await open.setFocus()
    return true
}
