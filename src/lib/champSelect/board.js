// Pure helpers for the Champion select page: reads the trimmed `champ-select` board
// (see src-tauri/src/application/features/lobby_reveal/board.rs) the way the client lays it out.

const POSITIONS = /** @type {Record<string, string>} */ ({
    top: "Top", jungle: "Jungle", middle: "Mid", mid: "Mid", bottom: "Bot", bot: "Bot",
    utility: "Support", support: "Support",
})
const POSITION_ORDER = ["top", "jungle", "middle", "bottom", "utility"]

/** "middle" -> "Mid"; "" when unknown. @param {string | null | undefined} pos */
export function positionLabel(pos) {
    if (!pos) return ""
    return POSITIONS[String(pos).toLowerCase()] ?? pos
}

/** Top to support; unknown positions last. @param {string | null | undefined} pos */
export function positionRank(pos) {
    const i = POSITION_ORDER.indexOf(String(pos ?? "").toLowerCase())
    return i < 0 ? POSITION_ORDER.length : i
}

/**
 * The phase as the client names it: Planning, Bans, Picks, Finalization, Game starting.
 * @param {any} board
 */
export function phaseLabel(board) {
    const phase = String(board?.phase ?? "").toUpperCase()
    if (phase === "PLANNING") return "Planning"
    if (phase === "FINALIZATION") return "Finalization"
    if (phase === "GAME_STARTING") return "Game starting"
    if (phase === "BAN_PICK") {
        const now = (board.actions ?? []).find((/** @type {any} */ a) => a.isInProgress && !a.completed)
        if (now) return now.type === "ban" ? "Bans" : "Picks"
        const banLeft = (board.actions ?? []).some((/** @type {any} */ a) => a.type === "ban" && !a.completed)
        return banLeft ? "Bans" : "Picks"
    }
    return ""
}

/**
 * Whole seconds left in the phase at `now`, counting down from when the board was read.
 * Null when the board has no timer.
 * @param {any} board
 * @param {number} now ms since the epoch
 */
export function secondsLeft(board, now) {
    if (board?.timeLeftMs == null || !board.active) return null
    const left = board.timeLeftMs - Math.max(0, now - (board.at ?? now))
    return Math.max(0, Math.ceil(left / 1000))
}

/**
 * The team's cells in pick order: by the turn of each cell's first pick action, then cell id.
 * @param {any[] | undefined} team
 * @param {any[] | undefined} actions
 */
export function pickOrder(team, actions) {
    /** @type {Map<number, number>} */
    const first = new Map()
    for (const a of actions ?? []) {
        if (a.type !== "pick") continue
        const t = first.get(a.actorCellId)
        if (t == null || a.turn < t) first.set(a.actorCellId, a.turn)
    }
    const turnOf = (/** @type {any} */ c) => first.get(c.cellId) ?? Infinity
    return [...(team ?? [])].sort((a, b) => turnOf(a) - turnOf(b) || a.cellId - b.cellId)
}

/**
 * What a slot shows. Our team: locked, else hovered champion. Enemy team: locked only, as the
 * client never shows their hovers.
 * @param {any} cell
 * @param {any[] | undefined} actions
 * @param {boolean} ally
 * @returns {{ championId: number, locked: boolean, hovered: boolean, picking: boolean }}
 */
export function slotState(cell, actions, ally) {
    const picks = (actions ?? []).filter((a) => a.type === "pick" && a.actorCellId === cell.cellId)
    const done = picks.find((a) => a.completed && a.championId)
    const picking = picks.some((a) => a.isInProgress && !a.completed)
    if (done) return { championId: done.championId, locked: true, hovered: false, picking }
    if (!ally) {
        // with no pick actions (all random and the like) the cell's champion is all there is
        const id = !picks.length ? cell.championId || 0 : 0
        return { championId: id, locked: id > 0, hovered: false, picking }
    }
    const inProgress = picks.find((a) => !a.completed && a.championId)
    const hover = cell.championPickIntent || inProgress?.championId || (picks.length ? 0 : cell.championId) || 0
    // no pick actions to go by: a champion on the cell after the picks counts as locked
    const locked = !picks.length && !!cell.championId && !cell.championPickIntent
    return { championId: hover, locked, hovered: hover > 0 && !locked, picking }
}

/**
 * Each team's bans, one entry per ban action in order: the champion once banned (0 before),
 * and whether it is being banned now.
 * @param {any} board
 * @returns {{ ours: { championId: number, active: boolean }[], theirs: { championId: number, active: boolean }[] }}
 */
export function bansOf(board) {
    const ours = new Set((board?.myTeam ?? []).map((/** @type {any} */ c) => c.cellId))
    /** @type {{ ours: { championId: number, active: boolean }[], theirs: { championId: number, active: boolean }[] }} */
    const out = { ours: [], theirs: [] }
    for (const a of board?.actions ?? []) {
        if (a.type !== "ban") continue
        const entry = { championId: a.completed ? a.championId || 0 : 0, active: a.isInProgress && !a.completed }
        ;(ours.has(a.actorCellId) ? out.ours : out.theirs).push(entry)
    }
    return out
}

/**
 * The revealed player in a cell of our team: us in our own cell, else the one whose position
 * matches the cell's.
 * @param {any[] | undefined} players lobby-reveal players
 * @param {any} cell
 * @param {number} localCellId
 */
export function playerFor(players, cell, localCellId) {
    const list = players ?? []
    if (cell.cellId === localCellId) return list.find((p) => p.isMe) ?? null
    const pos = String(cell.assignedPosition ?? "").toLowerCase()
    if (!pos) return null
    return list.find((p) => !p.isMe && String(p.position ?? "").toLowerCase() === pos) ?? null
}

/**
 * Pads a list to `n` with nulls, for empty slots.
 * @template T
 * @param {T[]} list
 * @param {number} n
 * @returns {(T | null)[]}
 */
export function padTo(list, n) {
    return [...list, ...Array(Math.max(0, n - list.length)).fill(null)]
}

/**
 * How one of our teammates' slots looks:
 * - "locked": their locked champion, full width;
 * - "hover": their hover, full width (also when it is the champion we guessed);
 * - "split": hover on the left, our guess on the right, a slash between ("hover / likely");
 *   the hover side is empty when they haven't hovered;
 * - "empty": nothing to show.
 * @param {any} cell a board cell (`likely` set for open teammates)
 * @param {any[] | undefined} actions
 * @returns {{ mode: "locked" | "hover" | "split" | "empty", championId: number, likely: any, picking: boolean }}
 */
export function allySlot(cell, actions) {
    const s = slotState(cell, actions, true)
    const likely = cell.likely?.championId ? cell.likely : null
    if (s.locked) return { mode: "locked", championId: s.championId, likely: null, picking: s.picking }
    if (likely && likely.championId !== s.championId) {
        return { mode: "split", championId: s.championId, likely, picking: s.picking }
    }
    if (s.championId) return { mode: "hover", championId: s.championId, likely, picking: s.picking }
    return { mode: "empty", championId: 0, likely: null, picking: s.picking }
}

/**
 * A support's pillar by name: "engage" or "enchanter" when listed, else "other".
 * @param {string} name
 * @param {[string, string][]} lists (name, pillar) pairs from `support_pillar_lists`
 */
export function pillarOf(name, lists) {
    const key = (/** @type {string} */ s) => s.toLowerCase().replace(/[^a-z0-9]/g, "")
    const k = key(name ?? "")
    if (!k) return ""
    return lists.find(([n]) => key(n) === k)?.[1] ?? "other"
}

/**
 * A player's champions lately in one position ("middle", "utility", ...), most played first:
 * their pool for the role they were given. Empty when they haven't played it.
 * @param {any} player a lobby player, with `recent.pool`
 * @param {string} position the cell's assigned position
 * @returns {{ championId: number, games: number, wins: number }[]}
 */
export function rolePool(player, position) {
    const role = String(position ?? "").toUpperCase()
    if (!role) return []
    return player?.recent?.pool?.find((/** @type {any} */ p) => p.role === role)?.champions ?? []
}
