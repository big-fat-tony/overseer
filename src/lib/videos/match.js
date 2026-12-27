// Which recording shows a Match Stats game, and where in it a game moment is.

import { playedAt } from "./filter.js"

/** A recording starts with the loading screen, a minute or two after the game is created. */
const WINDOW_MS = 15 * 60 * 1000

const norm = (s) => String(s ?? "").replace(/[^a-z]/gi, "").toLowerCase()

/**
 * The recording of a game: the one that says it is of this game, else started within 15 minutes after the game's creation, of the same
 * champion when both are known; the closest one wins.
 * @param {any} game a Match Stats record
 * @param {any[]} rows recordings (with `info`)
 * @param {string} [champion] the game's champion name
 */
export function recordingFor(game, rows, champion) {
    let best = null
    let bestGap = Infinity
    for (const r of rows) {
        const id = r.info?.gameId
        if (id && id !== game.gameId) continue
        // on disk, or uploaded (it plays from YouTube)
        if ((!r.exists && !r.url) || r.recording) continue
        if (id) return r
        const gap = playedAt(r) - game.playedAt
        if (gap < -2 * 60 * 1000 || gap > WINDOW_MS) continue
        if (champion && r.info?.champion && norm(r.info.champion) !== norm(champion)) continue
        if (Math.abs(gap) < bestGap) {
            best = r
            bestGap = Math.abs(gap)
        }
    }
    return best
}

/**
 * Seconds into a recording for a moment `tMs` into the game, `lead` seconds early so the
 * build-up shows. Without the game start in the summary, the moment itself is guessed from
 * the recording's start.
 */
export function videoTime(row, tMs, lead = 15) {
    const start = row.info?.gameStartS ?? 0
    return Math.max(0, start + tMs / 1000 - lead)
}
