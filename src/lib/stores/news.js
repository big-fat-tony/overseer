import { writable } from "svelte/store"
import { invoke } from "@tauri-apps/api/core"

/** @typedef {import("$lib/news.js").Release} Release */

/** What is built into this version: every version told of, and what to show once after an update.
 * @type {import("svelte/store").Writable<{ versions: Release[], fresh: Release[] } | null>} */
export const news = writable(null)

export async function loadNews() {
    news.set(await invoke("get_news"))
}

export async function newsSeen() {
    news.update((n) => n && { ...n, fresh: [] })
    await invoke("news_seen")
}
