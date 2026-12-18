<script>
    // Dev-only preview of the Champion select layout with a made-up lobby (no League needed).
    import ChampSelectBoard from "$lib/components/champSelect/ChampSelectBoard.svelte"
    import MatchupBoard from "$lib/components/champSelect/MatchupBoard.svelte"

    const champions = new Map([
        [22, "Ashe"], [89, "Leona"], [64, "Lee Sin"], [103, "Ahri"], [24, "Jax"],
        [29, "Twitch"], [44, "Taric"], [238, "Zed"], [55, "Katarina"], [157, "Yasuo"],
        [350, "Yuumi"], [254, "Vi"], [21, "Miss Fortune"], [412, "Thresh"], [86, "Garen"],
        [134, "Syndra"], [117, "Lulu"], [61, "Orianna"], [7, "LeBlanc"], [4, "Twisted Fate"], [122, "Darius"],
    ])
    const now = Date.now()
    const board = {
        active: true, localPlayerCellId: 3, queueId: 420, phase: "BAN_PICK",
        timeLeftMs: 21000, totalMs: 30000, at: now,
        myTeam: [
            { cellId: 0, assignedPosition: "top", championId: 24, championPickIntent: 0 },
            { cellId: 1, assignedPosition: "jungle", championId: 64, championPickIntent: 0 },
            { cellId: 2, assignedPosition: "middle", championId: 0, championPickIntent: 103, likely: { championId: 134, games: 9, of: 20 } },
            { cellId: 3, assignedPosition: "bottom", championId: 0, championPickIntent: 22 },
            { cellId: 4, assignedPosition: "utility", championId: 0, championPickIntent: 0, likely: { championId: 117, games: 11, of: 20 } },
        ],
        theirTeam: [
            { cellId: 5, assignedPosition: "", championId: 29, championPickIntent: 0 },
            { cellId: 6, assignedPosition: "", championId: 44, championPickIntent: 0 },
            { cellId: 7, assignedPosition: "", championId: 0, championPickIntent: 0 },
            { cellId: 8, assignedPosition: "", championId: 0, championPickIntent: 0 },
            { cellId: 9, assignedPosition: "", championId: 0, championPickIntent: 0 },
        ],
        actions: [
            ...[0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map((c, i) => ({
                actorCellId: c, championId: [157, 350, 254, 21, 412, 238, 55, 86, 0, 0][i], type: "ban",
                completed: i < 8, isInProgress: false, turn: 0,
            })),
            { actorCellId: 0, championId: 24, type: "pick", completed: true, isInProgress: false, turn: 2 },
            { actorCellId: 5, championId: 29, type: "pick", completed: true, isInProgress: false, turn: 3 },
            { actorCellId: 6, championId: 44, type: "pick", completed: true, isInProgress: false, turn: 3 },
            { actorCellId: 1, championId: 64, type: "pick", completed: true, isInProgress: false, turn: 4 },
            { actorCellId: 3, championId: 22, type: "pick", completed: false, isInProgress: true, turn: 4 },
            { actorCellId: 7, championId: 0, type: "pick", completed: false, isInProgress: false, turn: 5 },
            { actorCellId: 8, championId: 0, type: "pick", completed: false, isInProgress: false, turn: 5 },
            { actorCellId: 2, championId: 0, type: "pick", completed: false, isInProgress: false, turn: 6 },
            { actorCellId: 4, championId: 0, type: "pick", completed: false, isInProgress: false, turn: 6 },
            { actorCellId: 9, championId: 0, type: "pick", completed: false, isInProgress: false, turn: 7 },
        ],
    }
    const rank = (tier, division) => ({ tier, division, lp: 40, wins: 30, losses: 25, queue: "Solo/Duo" })
    const recent = (w, pool = []) => ({ games: 10, wins: w, results: Array.from({ length: 10 }, (_, i) => i < w), pool })
    const plays = (role, list) => ({ role, champions: list.map(([championId, games, wins]) => ({ championId, games, wins })) })
    const pillarLists = [["Leona", "engage"], ["Lulu", "enchanter"], ["Thresh", "engage"]]
    const players = [
        { isMe: false, gameName: "TopGap", position: "TOP", rank: rank("EMERALD", "II"), recent: recent(6, [plays("TOP", [[24, 7, 5], [122, 4, 1]])]) },
        { isMe: false, gameName: "JungleDiff", position: "JUNGLE", rank: rank("DIAMOND", "IV"), recent: recent(4) },
        { isMe: false, gameName: "MidOrFeed", position: "MIDDLE", rank: rank("EMERALD", "I"), recent: recent(7, [plays("MIDDLE", [[134, 9, 6], [103, 5, 2], [61, 3, 2], [7, 2, 1], [4, 1, 0]]), plays("TOP", [[24, 2, 1]])]) },
        { isMe: true, gameName: "Big Fat Tony", position: "BOTTOM", rank: rank("DIAMOND", "III"), recent: recent(5) },
        { isMe: false, gameName: "HookCity", position: "UTILITY", rank: rank("EMERALD", "III"), recent: recent(3) },
    ]

    // the matchup partway: us, the enemy ADC and support locked; our support not yet, Lulu likely
    const lanePick = (champion, range, marksman = false) => ({ champion, range, melee: range <= 325, marksman })
    const matchup = {
        own: { champion: "Ashe", lane: ["Slow them with every auto: walk them down", "Volley the wave and the ADC together", "Arrow to start the fight your support wants"], mid: [] },
        allySupport: { champion: "Lulu", wants: ["Poke with Q", "Shield your all-ins"], playWith: ["Trade when she can W you", "Fight around her E + Q poke"] },
        enemyAdc: null,
        enemySupport: { champion: "Leona", wants: ["Level 2 all-in", "You in E range"], playAround: ["Stay out of E range before level 2", "Walk behind your minions when she has E"] },
        plan: {
            blueprint: { name: "Ranged vs melee", goal: "Their Leona wants to walk at you: keep the wave on your side and punish every step forward.", points: ["Poke when Leona walks up without E", "Stay behind minions before level 2"] },
            winCons: [
                { who: "you", champion: "Ashe", text: "Long trades at max range", trade: "extended" },
                { who: "enemySupport", champion: "Leona", text: "Level 2 all-in", trade: "" },
            ],
            level1: ["Their Leona threatens from level 1: respect E"],
            allIn: "Leona lands E: Lulu polymorphs her, you kite back.",
        },
        phase: "loading",
        lane: { own: lanePick("Ashe", 600, true), allySupport: { ...lanePick("Lulu", 550), likely: { games: 11, of: 20 } }, enemyAdc: lanePick("Caitlyn", 650, true), enemySupport: lanePick("Leona", 125) },
    }
</script>

<div class="page">
    <ChampSelectBoard {board} {players} {champions} {pillarLists}>
        <div class="card" style="padding: 16px; min-height: 280px">
            <strong>Your pick right now</strong>
            <p class="muted">(The live pick panel and the support override go here.)</p>
        </div>
    </ChampSelectBoard>
    <div style="margin-top: 24px"><MatchupBoard cards={matchup} /></div>
</div>
