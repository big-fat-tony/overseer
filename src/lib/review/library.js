// The decoded games in two parts: the user's own, and those of other players.

/** From the highest down. */
export const RANKS = ["Challenger", "Grandmaster", "Master", "Diamond", "Emerald", "Platinum", "Gold", "Silver", "Bronze", "Iron"]

/**
 * @typedef {{ gameId: number, whose?: "own" | "other" | "unknown" | null, rank?: string | null }} Game
 * @typedef {{ gameId: number, patch: string, seconds: number, champions: string[], blueWon: boolean | null }} Head
 * @typedef {Game & { head: Head | undefined, title: string, about: string }} Row
 */

/** Without anything that says whose they are, all are the user's own, as in a folder with nobody else's. */
export function byOwner(/** @type {Game[]} */ games) {
    const others = games.filter((g) => g.whose === "other" || g.whose === "unknown")
    return { own: others.length ? games.filter((g) => !others.includes(g)) : games, others }
}

/** The user's last games for a list to choose from, the newest first: "Ashe and Braum vs Jinx and Lux, 31 min". */
export function ownGames(/** @type {Game[]} */ games, /** @type {Head[]} */ heads, most = 20) {
    const known = new Map(heads.map((h) => [h.gameId, h]))
    const title = (/** @type {Head | undefined} */ h) => h && [lanes(h.champions), `${Math.round(h.seconds / 60)} min`].filter(Boolean).join(", ")
    return [...byOwner(games).own]
        .sort((a, b) => b.gameId - a.gameId)
        .slice(0, most)
        .map((g) => ({ ...g, title: title(known.get(g.gameId)) || `Game ${g.gameId}` }))
}

/** The bottom lanes, which is what overseer is about: "Ashe and Braum vs Jinx and Lux". */
export function lanes(/** @type {string[]} */ champions) {
    if (champions.length !== 10) return ""
    return [champions.slice(3, 5), champions.slice(8, 10)].map((x) => x.join(" and ")).join(" vs ")
}

const place = (/** @type {string | null | undefined} */ rank) => {
    const i = RANKS.indexOf(rank ?? "")
    return i < 0 ? RANKS.length : i
}
const newer = (/** @type {string} */ a, /** @type {string} */ b) => b.localeCompare(a, "en", { numeric: true })

/** Other players' games by rank, then patch, then time, the highest and newest first. */
export function rows(/** @type {Game[]} */ games, /** @type {Head[]} */ heads) {
    const known = new Map(heads.map((h) => [h.gameId, h]))
    /** @type {Row[]} */
    const all = games.map((g) => {
        const head = known.get(g.gameId)
        const about = [g.rank ?? (g.whose === "unknown" ? "Not known whose" : "Rank not known"), head && `Patch ${head.patch}`, head && `${Math.round(head.seconds / 60)} min`]
        return { ...g, head, title: lanes(head?.champions ?? []) || `Game ${g.gameId}`, about: about.filter(Boolean).join(" · ") }
    })
    return all.sort((a, b) => place(a.rank) - place(b.rank) || newer(a.head?.patch ?? "", b.head?.patch ?? "") || b.gameId - a.gameId)
}

/** The ranks and patches there are to choose from. */
export function choices(/** @type {Row[]} */ all) {
    const ranks = RANKS.filter((r) => all.some((x) => x.rank === r))
    const patches = [...new Set(all.map((x) => x.head?.patch ?? "").filter(Boolean))].sort(newer)
    return { ranks, patches, noRank: all.some((x) => place(x.rank) === RANKS.length) }
}

const plain = (/** @type {string} */ s) => s.normalize("NFD").toLowerCase().replace(/[^a-z0-9]/g, "")

/** `rank` "none": without one. `champion`: a part of a name; several with commas must all have played. */
export function pick(/** @type {Row[]} */ all, { rank = "", patch = "", champion = "" } = {}) {
    const wanted = champion.split(",").map(plain).filter(Boolean)
    return all.filter((x) => {
        if (rank && (rank === "none" ? place(x.rank) < RANKS.length : x.rank !== rank)) return false
        if (patch && x.head?.patch !== patch) return false
        const played = wanted.length ? (x.head?.champions ?? []).map(plain) : []
        return wanted.every((w) => played.some((p) => p.includes(w)))
    })
}
