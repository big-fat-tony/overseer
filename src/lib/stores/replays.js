// Whether replays can be saved: the League client writes them, and Windows or Riot can stop it.
import { writable } from "svelte/store"
import { listen } from "@tauri-apps/api/event"
import { replayTrouble } from "$lib/commands.js"

/** @typedef {{ kind: "blocked" | "limited", folder: string, retryAt: number }} Trouble */

export const trouble = writable(/** @type {Trouble | null} */ (null))

let started = false
/** Once, from the layout. */
export async function initReplayTrouble() {
    if (started) return
    started = true
    await listen("replay-trouble", (e) => trouble.set(/** @type {Trouble | null} */ (e.payload)))
    try {
        trouble.set(await replayTrouble())
    } catch (e) {
        console.warn("replay trouble:", e)
    }
}
