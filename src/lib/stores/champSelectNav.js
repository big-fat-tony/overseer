// Opens the Champion select page when a champ select starts, where the pick and the bot lane
// matchup build up. Only on the start: moving away during champ select is left alone.
import { listen } from "@tauri-apps/api/event"
import { goto } from "$app/navigation"

export const CHAMP_SELECT_PAGE = "/features/LobbyReveal"

let started = false
/** Once, from the layout. */
export function initChampSelectNav() {
    if (started) return
    started = true
    let active = false
    listen("champ-select", (e) => {
        const now = !!(/** @type {any} */ (e.payload))?.active
        if (now && !active && location.pathname !== CHAMP_SELECT_PAGE) goto(CHAMP_SELECT_PAGE)
        active = now
    }).catch(() => {})
}
