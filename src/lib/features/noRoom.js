// When the warning that the next recording may not fit is shown.

/** `closed`: by the user, until the next game or until the video itself no longer fits.
 * @typedef {{ text: string, closed: boolean, playing: boolean, lost: boolean }} Shown */

/** @param {Shown | null} before
 * @param {{ state: string, room: string | null } | null} status what the recorder says
 * @returns {Shown} */
export function noRoom(before, status) {
    const room = status?.room ?? ""
    const playing = status?.state === "recording"
    const lost = room.includes("stop in the middle")
    const again = (playing && !before?.playing) || (lost && !before?.lost)
    const closed = !!room && !!before?.closed && !again
    return { text: closed ? "" : room, closed, playing, lost }
}
