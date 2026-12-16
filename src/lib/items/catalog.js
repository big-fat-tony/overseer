import { listItems } from "$lib/commands.js"

let pending = null

/**
 * Summoner's Rift shop items from the latest patch: { version, items, byId, finished,
 * finishedById }. finished is the Set of legendary item ids (every id, for match timelines).
 * Fetched once.
 */
export function loadItemCatalog() {
    pending ??= listItems().then(({ version, items, finished = [] }) => ({
        version,
        items,
        byId: new Map(items.map(i => [i.id, i])),
        finished: new Set(finished.map(i => i.id)),
        finishedById: new Map(finished.map(i => [i.id, i]))
    }))
    pending.catch(() => (pending = null))
    return pending
}

export function itemIconUrl(version, id) {
    return `https://ddragon.leagueoflegends.com/cdn/${version}/img/item/${id}.png`
}
