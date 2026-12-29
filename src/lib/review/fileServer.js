// The user's server for the viewer's files: what the settings say about it.

/** What the backend says (`viewer_file_server`); null: this decoder can use no server.
 * `known`: the address that the decoder knows, offered while none is set. `missing`: "looks", "sounds", "chromas", those that the server
 * has no files of for this version.
 * @typedef {{ address: string, known: string | null, hasPassword: boolean, state: string, missing: string[] } | null} FileServer */

const GAME = "A game is running, so the files are fetched later"

const NAMES = { looks: "spell looks", sounds: "sounds", chromas: "chromas" }

/** Which parts the server lacks, "" if none.
 * @param {string[]} missing */
export function missingLine(missing) {
    const names = missing.map(m => NAMES[/** @type {keyof typeof NAMES} */ (m)] ?? m)
    const last = names.pop()
    if (!last) return ""
    const all = names.length ? `${names.join(", ")} or ${last}` : last
    return `The file server has no ${all} for this version of Overseer. They come only from GitHub, if this PC has access.`
}

/** What the settings say, and whether it changes by itself, so that it has to be asked again.
 * @param {string} state in the words of the program that asks the server, or a sentence of it
 * @returns {{ text: string, busy: boolean }} */
export function serverLine(state) {
    switch (state) {
        case "off":
            return { text: "Type the password and press Save. Sounds and spell looks then come by themselves.", busy: false }
        case "making":
            return { text: "Overseer is getting ready to use the file server. This takes a minute or two.", busy: true }
        case "reachable":
            return { text: "The password is right. Fetching starts in a moment.", busy: true }
        case "fetching":
            return { text: "The password is right. Fetching sounds and spell looks. You can go on using Overseer.", busy: true }
        case "here":
            return { text: "The password is right, and all sounds and spell looks are here.", busy: false }
        case "The file server needs a password":
            return { text: "Type the password and press Save.", busy: false }
        case "The file server did not accept the password":
            return { text: "Wrong password.", busy: false }
    }
    return { text: `${state}.`, busy: state === GAME }
}

/** Whether an address can be saved: none, or one that a password may go to. */
export function addressFits(/** @type {string} */ address) {
    return !address.trim() || /^https:\/\/[a-z0-9.-]+(:\d+)?(\/[\w./-]*)?$/i.test(address.trim())
}

/** Whether there is something to save. A first address needs its password.
 * @param {string} address @param {string} password @param {FileServer} server */
export function canSave(address, password, server) {
    if (!server || !addressFits(address)) return false
    if (address.trim() && password) return true
    return !!server.address && address.trim() !== server.address
}

/** What is saved. An empty password field changes nothing: what is kept is never shown. */
export function toSave(/** @type {string} */ address, /** @type {string} */ password) {
    return { address: address.trim(), password: password || null }
}
