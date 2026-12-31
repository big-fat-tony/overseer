// Left over from 141 and not used any more: can be deleted, together with its test.
/** What to do about League's files that Overseer could not put back; "" when all are. */
export function notPutBackLine(/** @type {number} */ n) {
    if (!n) return ""
    return `${n} of League's files could not be put back. Close League, then run the repair in the Riot client.`
}
