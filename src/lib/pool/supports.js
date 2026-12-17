// Supports to have with you and to face, per pool champion, from We Teach League's champion guide
// videos. Tier reasons are paraphrased.
//
// - Yunara "with": her support synergy tier list (S/A/B/C/F), read off the tier list image and its
//   transcript. "Against": what the guide says hurts her (poke she has to dodge, an enchanter
//   pocketing a longer-range marksman); it has no enemy-support tier list.
// - Miss Fortune: the video's tier list is a lane (enemy marksman) list, not a support list. The
//   only support on it is Seraphine, in the hard tier. No "with" list.
// - Ashe: no tier list; the guide names Lulu and Milio as the partners that let her carry, CC
//   supports to chain her arrow with at 6, and an engage like Leona as the level 3 all-in to respect.
//
// tone: "good" | "ok" | "bad", for colour; the tier label says it in words too.

/**
 * @typedef {{ tier: string, tone: "good" | "ok" | "bad", reason: string, champions: string[] }} Tier
 * @typedef {{ source: string, with: Tier[], against: Tier[] }} SupportGuide
 */

/** @type {Record<string, SupportGuide>} */
export const SUPPORT_GUIDES = {
    "Yunara": {
        source: "We Teach League: Yunara support tier list",
        with: [
            {
                tier: "S",
                tone: "good",
                reason: "Braum follows you in and protects you; Lulu turns you into a one-man army with speed, shields and attack speed.",
                champions: ["Braum", "Lulu"],
            },
            {
                tier: "A",
                tone: "good",
                reason: "Engage that goes forward for you to follow, or enchanters with speed and slows that keep you in the fight.",
                champions: ["Blitzcrank", "Nautilus", "Rell", "Renata Glasc", "Nami", "Zilean", "Rakan", "Leona", "Milio", "Pyke"],
            },
            {
                tier: "B",
                tone: "ok",
                reason: "Fine for team fights, but they peel or poke rather than help you all in during lane.",
                champions: ["Maokai", "Thresh", "Janna", "Sona", "Seraphine", "Soraka", "Karma", "Taric"],
            },
            {
                tier: "C",
                tone: "bad",
                reason: "Peel or solo-lane-style supports: weak level 1 or a different game plan from yours.",
                champions: ["Alistar", "Morgana", "Neeko", "Poppy", "Yuumi", "Pantheon"],
            },
            {
                tier: "F",
                tone: "bad",
                reason: "Mages and roamers: they poke instead of letting you go forward and leave you alone in lane.",
                champions: ["Bard", "Brand", "Lux", "Senna", "Xerath", "Swain", "Tahm Kench", "Vel'Koz", "Zyra"],
            },
        ],
        against: [
            {
                tier: "Tough",
                tone: "bad",
                reason: "Poke you walk into on the way forward; save E to dodge it, not to engage.",
                champions: ["Karma", "Seraphine", "Thresh"],
            },
            {
                tier: "Tough",
                tone: "bad",
                reason: "An enchanter on a longer-range marksman keeps them out of your reach all game.",
                champions: ["Lulu"],
            },
        ],
    },
    "Miss Fortune": {
        source: "We Teach League: Miss Fortune lane tier list",
        with: [],
        against: [
            {
                tier: "Hard",
                tone: "bad",
                reason: "Can cast her ult while you stand still channelling yours.",
                champions: ["Seraphine"],
            },
        ],
    },
    "Ashe": {
        source: "We Teach League: Ashe guide (no tier list)",
        with: [
            {
                tier: "Best",
                tone: "good",
                reason: "Enchanters that let her stand and attack: with a frontline she can carry the game.",
                champions: ["Lulu", "Milio"],
            },
            {
                tier: "Good",
                tone: "good",
                reason: "CC to chain with her arrow at 6 for free kills.",
                champions: ["Zyra"],
            },
        ],
        against: [
            {
                tier: "Respect",
                tone: "bad",
                reason: "Strong level 3 all-in: don't fist fight it, play for your range.",
                champions: ["Leona"],
            },
        ],
    },
}

/** The guide for a champion, or null. */
export const supportGuide = (/** @type {string} */ champion) => SUPPORT_GUIDES[champion] ?? null
