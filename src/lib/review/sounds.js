// The sounds of a replay may still be on their way: their program is busy, or a game is on. So it is
// asked again until all of them are here or the replay is closed.

/** Milliseconds before the next time, after so many times in vain. It gets rare in the end, for a champion may have no sounds at all. */
export const againIn = (/** @type {number} */ times) => (times <= 1 ? 15_000 : times <= 11 ? 60_000 : 5 * 60_000)

const sleep = (/** @type {number} */ ms) => new Promise((done) => setTimeout(done, ms))

/**
 * @param {string[]} wanted names of champions, lower case, and the like
 * @param {(names: string[]) => Promise<string[]>} ask gives the files of these that are here ("sound/ashe.ova")
 * @param {(files: string[]) => void} give gets them each time
 * @param {() => boolean} over the replay is closed
 */
export async function soundsFor(wanted, ask, give, over, wait = sleep) {
    for (let times = 1; wanted.length > 0; times++) {
        const files = await ask(wanted).catch(() => /** @type {string[]} */ ([]))
        if (over()) return
        give(files)
        if (wanted.every((name) => files.includes(`sound/${name}.ova`))) return
        await wait(againIn(times))
        if (over()) return
    }
}
