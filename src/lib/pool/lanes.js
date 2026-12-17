// The four 2v2 lane types and the pool's built-in lane scores.

/**
 * Lane types as "our support - their support": engage ("melee") or poke and sustain ("ranged").
 * Same keys and order as LANES in
 * src-tauri/src/application/features/auto_pick_ban/draft_pick_strategy.rs.
 */
export const LANES = [
    { key: "ranged-ranged", label: "Ranged vs ranged", hint: "win the push, bait spells" },
    { key: "ranged-melee", label: "Ranged vs melee", hint: "poke and short trades" },
    { key: "melee-melee", label: "Melee vs melee", hint: "all-in windows" },
    { key: "melee-ranged", label: "Melee vs ranged", hint: "stay healthy, then all in" },
]

/** Scores in LANES order -> { laneKey: score }. */
const lanes = (/** @type {number[]} */ values) => Object.fromEntries(LANES.map((l, i) => [l.key, values[i]]))

/**
 * Copied from `default_conditions()` in
 * src-tauri/src/application/features/auto_pick_ban/draft_pick_strategy.rs (the `lane: lanes([...])`
 * of each champion). Only used when neither the AutoPickBan settings nor the
 * `default_pick_conditions` command give lane scores. Keep in step with the Rust file.
 * @type {Record<string, Record<string, number>>}
 */
export const DEFAULT_LANE_SCORES = {
    "Miss Fortune": lanes([1, 2, 0, 0]),
    "Ashe": lanes([0, -1, 1, 1]),
    "Yunara": lanes([-1, -1, 2, 1]),
}

/**
 * How each pool champion likes to trade. From the comments on the defaults in
 * draft_pick_strategy.rs ("a short trader", "wins extended trades and all-ins", "long trades").
 * The HUD notes (hud-notes.json, `self.<name>.trade`) hold the same, but the frontend can only
 * list their names.
 * @type {Record<string, string>}
 */
export const TRADE_STYLE = {
    "Miss Fortune": "Short trades",
    "Ashe": "Extended trades",
    "Yunara": "Extended trades",
}
