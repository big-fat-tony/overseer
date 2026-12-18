// How each pool champion likes to trade, shown on the pool cards and champion pages.

/**
 * The HUD notes (hud-notes.json, `self.<name>.trade`) hold the same, but the frontend can only
 * list their names.
 * @type {Record<string, string>}
 */
export const TRADE_STYLE = {
    "Miss Fortune": "Short trades",
    "Ashe": "Extended trades",
    "Yunara": "Extended trades",
}
