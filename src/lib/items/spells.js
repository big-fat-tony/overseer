/** Summoner's Rift summoner spells (Data Dragon ids and image keys). */
export const SPELLS = [
    { id: 4, key: "SummonerFlash", name: "Flash" },
    { id: 21, key: "SummonerBarrier", name: "Barrier" },
    { id: 1, key: "SummonerBoost", name: "Cleanse" },
    { id: 3, key: "SummonerExhaust", name: "Exhaust" },
    { id: 7, key: "SummonerHeal", name: "Heal" },
    { id: 14, key: "SummonerDot", name: "Ignite" },
    { id: 6, key: "SummonerHaste", name: "Ghost" },
    { id: 12, key: "SummonerTeleport", name: "Teleport" },
    { id: 11, key: "SummonerSmite", name: "Smite" }
]

export const spellById = (id) => SPELLS.find(s => s.id === id)

export function spellIconUrl(version, id) {
    const spell = spellById(id)
    return spell ? `https://ddragon.leagueoflegends.com/cdn/${version}/img/spell/${spell.key}.png` : ""
}
