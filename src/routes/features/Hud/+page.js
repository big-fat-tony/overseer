// HUD notes became part of the Champion select page (its "Loading screen" section).
import { redirect } from "@sveltejs/kit"

export function load() {
    redirect(307, "/features/LobbyReveal")
}
