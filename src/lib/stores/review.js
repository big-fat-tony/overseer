// The review book (games due, the learning objective, past reviews), kept in step with the app:
// it changes on every save, and a finished game opens its review.
import { writable } from "svelte/store"
import { listen } from "@tauri-apps/api/event"
import { goto } from "$app/navigation"
import { reviewBook } from "$lib/commands.js"

/** The queue was just cancelled for this game's review (a game id), or null. */
export const queueHeld = writable(/** @type {number | null} */ (null))
let heldTimer = 0

/** @type {import("svelte/store").Writable<any>} */
export const book = writable({ pending: [], reminded: [], objective: null, pastObjectives: [], reviews: [], blockQueue: true })

export async function refreshBook() {
    try {
        book.set(await reviewBook())
    } catch (e) {
        console.warn("review book:", e)
    }
}

let started = false
/** Once, from the layout: follow the book and open a game's review when it's due. */
export function initReviewListener() {
    if (started) return
    started = true
    refreshBook()
    listen("review-book", (e) => book.update((b) => ({ ...b, ...(/** @type {any} */ (e.payload)) })))
    listen("review-queue-held", (e) => {
        queueHeld.set(/** @type {number} */ (e.payload))
        clearTimeout(heldTimer)
        heldTimer = setTimeout(() => queueHeld.set(null), 15000)
    })
    listen("review-due", (e) => {
        refreshBook()
        goto(`/review/${e.payload}`)
    })
}
