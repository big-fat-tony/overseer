/** Whether skins go into real games: the same as `IN_GAMES` in the app (wad_swap/swap.rs), which decides. */
export const IN_GAMES = false

/** What to do about League's files that Overseer could not put back; "" when all are. */
export function notPutBackLine(/** @type {number} */ n) {
    if (!n) return ""
    return `${n} of League's files could not be put back. Close League, then run the repair in the Riot client.`
}
