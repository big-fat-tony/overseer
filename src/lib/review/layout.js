// Where the windows go while reviewing: the video popped out in one place (the middle screen,
// say) and Overseer with the review notes in another. Screen pixels, as Windows' display
// settings count them, from the top left of the main screen.
import { getCurrentWindow, PhysicalPosition, PhysicalSize } from "@tauri-apps/api/window"

/** @typedef {{ x: number, y: number, width: number, height: number }} Place */

export const DEFAULT_LAYOUT = {
    /** open the video popped out when a review opens, and place both windows */
    enabled: true,
    /** @type {Place} */
    video: { x: 1280, y: 0, width: 2560, height: 1440 },
    /** @type {Place} */
    notes: { x: 40, y: 0, width: 1240, height: 1440 },
}

/** The saved layout (the Review feature's `layout` setting) over the defaults. */
export function layoutFrom(/** @type {any} */ settings) {
    const saved = settings?.layout ?? {}
    return {
        enabled: saved.enabled ?? DEFAULT_LAYOUT.enabled,
        video: placeOr(saved.video, DEFAULT_LAYOUT.video),
        notes: placeOr(saved.notes, DEFAULT_LAYOUT.notes),
    }
}

/** Whether the video opens by itself with a review (the `openVideo` setting; on unless switched off). */
export const opensVideo = (/** @type {any} */ settings) => settings?.openVideo ?? true

/** A usable place: whole numbers, at least 200 × 200; else the fallback. */
export function placeOr(/** @type {any} */ p, /** @type {Place} */ fallback) {
    const n = (/** @type {any} */ v) => Math.round(Number(v))
    if (!p) return fallback
    const place = { x: n(p.x), y: n(p.y), width: n(p.width), height: n(p.height) }
    const ok = [place.x, place.y, place.width, place.height].every(Number.isFinite) && place.width >= 200 && place.height >= 200
    return ok ? place : fallback
}

/** Move and size a window (a maximized one is restored first, or it would not move). */
export async function place(/** @type {any} */ win, /** @type {Place} */ p) {
    if (await win.isMaximized()) await win.unmaximize()
    await win.setSize(new PhysicalSize(p.width, p.height))
    await win.setPosition(new PhysicalPosition(p.x, p.y))
}

/** Overseer's own window to the notes' place. */
export function placeNotes(/** @type {Place} */ p) {
    return place(getCurrentWindow(), p)
}
