<script>
    import { onMount, onDestroy } from "svelte"
    import { listen } from "@tauri-apps/api/event"
    import { openUrl } from "@tauri-apps/plugin-opener"
    import { lobbyRevealCurrent, lobbyRevealRefresh, listChampions, enableFeature, champSelectCurrent, supportPillarLists, hudMatchup } from "$lib/commands.js"
    import ChampSelectBoard from "$lib/components/champSelect/ChampSelectBoard.svelte"
    import GameSkin from "$lib/components/champSelect/GameSkin.svelte"
    import MatchupBoard from "$lib/components/champSelect/MatchupBoard.svelte"
    import LoadingScreenSettings from "$lib/components/champSelect/LoadingScreenSettings.svelte"
    import { features } from "$lib/stores/features.js"
    import { useFeatureSettings } from "$lib/features/useFeatureSettings.js"
    import { tileUrl } from "$lib/championArt.js"
    import PageHead from "$lib/components/PageHead.svelte"
    import SupportOverride from "$lib/components/SupportOverride.svelte"
    import PickPreview from "$lib/components/PickPreview.svelte"
    import {
        UserSearch, RotateCw, ExternalLink, TriangleAlert, Power, Users, CircleX, Info, ChevronRight,
    } from "@lucide/svelte"

    const { settings, saveSetting } = useFeatureSettings("LobbyReveal")

    /** @type {any} */
    let lobby = null
    let loaded = false
    let refreshing = false
    /** @type {Map<number, string>} */
    let champions = new Map()
    /** @type {any} the trimmed champ select session: teams, bans, actions, timer */
    let board = null
    /** @type {[string, string][]} */
    let pillarLists = []
    /** @type {(() => void) | null} */
    let unlisten = null
    /** @type {(() => void) | null} */
    let unlistenBoard = null
    /** @type {any} the bot lane matchup so far */
    let matchup = null
    /** @type {(() => void) | null} */
    let unlistenMatchup = null

    onMount(async () => {
        features.refresh()
        unlisten = await listen("lobby-reveal", (e) => {
            lobby = e.payload
            refreshing = false
        })
        let boardEvent = false
        unlistenBoard = await listen("champ-select", (e) => {
            board = e.payload
            boardEvent = true
        })
        let matchupEvent = false
        unlistenMatchup = await listen("matchup", (e) => {
            matchup = e.payload
            matchupEvent = true
        })
        hudMatchup().then((m) => { if (!matchupEvent) matchup = m }).catch(() => {})
        try {
            const current = await champSelectCurrent()
            if (!boardEvent) board = current
        } catch {
            // no board yet: the layout shows empty slots
        }
        try {
            lobby = await lobbyRevealCurrent()
        } finally {
            loaded = true
        }
        try {
            pillarLists = await supportPillarLists()
        } catch {
            // a likely support then reads "other"
        }
        try {
            champions = new Map((await listChampions()).map(([name, id]) => [id, name]))
        } catch {
            // names only: the tiles stay blank
        }
    })
    onDestroy(() => {
        unlisten?.()
        unlistenBoard?.()
        unlistenMatchup?.()
    })

    async function refresh() {
        refreshing = true
        await lobbyRevealRefresh()
        // the lookup answers with an event; don't spin forever if it never does
        setTimeout(() => (refreshing = false), 20000)
    }

    $: on = $features.find((/** @type {any} */ f) => f.id === "LobbyReveal")?.enabled
    $: skinsOn = $features.find((/** @type {any} */ f) => f.id === "WadSwap")?.enabled
    $: players = [...(lobby?.players ?? [])].sort((a, b) => slotOrder(a) - slotOrder(b))
    $: riotIds = players.map((/** @type {any} */ p) => `${p.gameName}#${p.tagLine}`)
    $: opgg = lobby?.region
        ? `https://www.op.gg/multisearch/${lobby.region}?summoners=${riotIds.map(encodeURIComponent).join("%2C")}`
        : ""
    $: poro = lobby?.region
        ? `https://porofessor.gg/pregame/${lobby.region}/${riotIds.map(encodeURIComponent).join(",")}`
        : ""

    const TIERS = /** @type {Record<string, string>} */ ({
        IRON: "Iron", BRONZE: "Bronze", SILVER: "Silver", GOLD: "Gold", PLATINUM: "Platinum",
        EMERALD: "Emerald", DIAMOND: "Diamond", MASTER: "Master", GRANDMASTER: "Grandmaster",
        CHALLENGER: "Challenger",
    })
    const DIVISIONS = /** @type {Record<string, string>} */ ({ I: "1", II: "2", III: "3", IV: "4" })
    // the role champ select gave them, top to support, when known; unknown ones last
    const ORDER = ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"]
    /** @param {any} p */
    const slotOrder = (p) => (p.position ? ORDER.indexOf(p.position.toUpperCase()) : 9)
    const ROLES = /** @type {Record<string, string>} */ ({
        TOP: "Top", JUNGLE: "Jungle", MIDDLE: "Mid", BOTTOM: "Bot", UTILITY: "Support",
    })

    const rankText = (/** @type {any} */ r) =>
        `${TIERS[r.tier] ?? r.tier}${r.division ? " " + (DIVISIONS[r.division] ?? r.division) : ""}`
    const pct = (/** @type {number} */ w, /** @type {number} */ n) => (n ? Math.round((w / n) * 100) : 0)
    const kda = (/** @type {any} */ r) =>
        r.deaths ? ((r.kills + r.assists) / r.deaths).toFixed(2) : "Perfect"
    /** @param {any[]} roles [role, games][] */
    const roleText = (roles) =>
        roles.filter(([, n], i) => i === 0 || n >= 3).slice(0, 2).map(([r]) => ROLES[r] ?? r).join(" / ")
    const ago = (/** @type {number} */ ms) => {
        if (!ms) return ""
        const days = Math.floor((Date.now() - ms) / 86400000)
        return days < 1 ? "today" : days === 1 ? "yesterday" : `${days} days ago`
    }
</script>

<div class="page">
    <PageHead icon={UserSearch} title="Champion select" feature="LobbyReveal"
              sub="What you would pick right now, who is with you, and your bot lane matchup as picks lock.">
        <svelte:fragment slot="actions">
            {#if players.length && lobby?.region}
                <button class="btn btn-ghost" on:click={() => openUrl(opgg)}>
                    <ExternalLink size={16} strokeWidth={1.75} aria-hidden="true" />OP.GG
                </button>
                <button class="btn btn-ghost" on:click={() => openUrl(poro)}>
                    <ExternalLink size={16} strokeWidth={1.75} aria-hidden="true" />Porofessor
                </button>
            {/if}
            <button class="btn" on:click={refresh} disabled={refreshing}>
                <span class:spin={refreshing} class="icon"><RotateCw size={16} strokeWidth={1.75} aria-hidden="true" /></span>Refresh
            </button>
        </svelte:fragment>
    </PageHead>

    {#if on === false}
        <div class="notice warn">
            <TriangleAlert size={16} strokeWidth={1.75} aria-hidden="true" />
            <span class="notice-text">Champion select is off, so champ select isn't looked up by itself.</span>
            <button class="btn btn-sm" on:click={async () => { await enableFeature("LobbyReveal"); await features.refresh() }}>
                <Power size={14} strokeWidth={2} aria-hidden="true" />Turn on
            </button>
        </div>
    {/if}

    <ChampSelectBoard {board} players={lobby?.players ?? []} {champions} {pillarLists}>
        <PickPreview {champions} />
        {#if skinsOn}<GameSkin {board} {champions} />{/if}
        <SupportOverride />
    </ChampSelectBoard>

    <MatchupBoard cards={matchup} />

    <details class="section details">
        <summary class="section-head">
            <ChevronRight size={16} strokeWidth={2} aria-hidden="true" class="chev" />
            <h3>Team details</h3>
            {#if lobby?.at}<span class="muted small">{new Date(lobby.at).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })}</span>{/if}
        </summary>
        {#if !loaded}
            <div class="skeleton" style="height: 220px"></div>
        {:else if !players.length}
            <div class="empty">
                <div class="empty-icon"><Users size={28} strokeWidth={1.5} aria-hidden="true" /></div>
                <div class="empty-title">No one to show yet</div>
                <p>Your team shows here a few seconds into champ select. Already in one? Refresh.</p>
                <button class="btn btn-primary" on:click={refresh} disabled={refreshing}>
                    <RotateCw size={16} strokeWidth={1.75} aria-hidden="true" />Refresh
                </button>
            </div>
        {:else}
            <table class="table">
                <thead>
                    <tr>
                        <th>Player</th>
                        <th>Role</th>
                        <th>Rank</th>
                        <th class="num">Season</th>
                        <th>Last games</th>
                        <th class="num">KDA</th>
                        <th class="num">CS/min</th>
                        <th>Plays</th>
                        <th>Champions</th>
                    </tr>
                </thead>
                <tbody>
                    {#each players as p (p.puuid)}
                        {@const r = p.recent}
                        <tr class:me={p.isMe}>
                            <td>
                                <div class="who">
                                    <span class="name">{p.gameName}<span class="tag">#{p.tagLine}</span></span>
                                    {#if p.isMe}<span class="badge you">You</span>{/if}
                                </div>
                                {#if r?.lastPlayed}<span class="muted small">Last played {ago(r.lastPlayed)}</span>{/if}
                            </td>
                            <td class="nowrap">
                                {#if p.position}
                                    <span class="strong">{ROLES[p.position.toUpperCase()] ?? p.position}</span>
                                    {#if !p.positionSure}<span class="muted small" title="Ranked hides who is in which slot: this is the best match by their recent champions and roles."> likely</span>{/if}
                                {:else}
                                    <span class="muted">–</span>
                                {/if}
                            </td>
                            {#if !p.loaded}
                                <td colspan="7"><div class="skeleton" style="height: 18px"></div></td>
                            {:else}
                                <td class="nowrap">
                                    {#if p.rank}
                                        <span class="strong">{rankText(p.rank)}</span>
                                        <span class="muted"> · {p.rank.lp} LP</span>
                                        {#if p.rank.queue !== "Solo/Duo"}<span class="muted small"> ({p.rank.queue})</span>{/if}
                                    {:else}
                                        <span class="muted">Unranked</span>
                                    {/if}
                                </td>
                                <td class="num nowrap">
                                    {#if p.rank && !p.isMe && !p.rank.losses && p.rank.wins}
                                        <!-- the client gives other players' wins but not their losses -->
                                        <span class="muted small" title="The client doesn't show other players' losses">{p.rank.wins}W</span>
                                    {:else if p.rank && p.rank.wins + p.rank.losses}
                                        <span class="strong">{pct(p.rank.wins, p.rank.wins + p.rank.losses)}%</span>
                                        <span class="muted small">{p.rank.wins}W {p.rank.losses}L</span>
                                    {:else}
                                        <span class="muted">–</span>
                                    {/if}
                                </td>
                                <td>
                                    {#if r?.games}
                                        <div class="form">
                                            <span class="strong">{r.wins}W {r.games - r.wins}L</span>
                                            <div class="pips" aria-hidden="true">
                                                {#each r.results.slice(0, 10) as win}<span class="pip" class:win></span>{/each}
                                            </div>
                                        </div>
                                        {#if Math.abs(r.streak) >= 3}
                                            <span class="small" class:pos={r.streak > 0} class:neg={r.streak < 0}>
                                                {Math.abs(r.streak)} {r.streak > 0 ? "wins" : "losses"} in a row
                                            </span>
                                        {/if}
                                    {:else}
                                        <span class="muted">No Rift games</span>
                                    {/if}
                                </td>
                                <td class="num">{r?.games ? kda(r) : "–"}</td>
                                <td class="num">{r?.games ? r.csPerMin.toFixed(1) : "–"}</td>
                                <td class="nowrap">{r?.roles?.length ? roleText(r.roles) : "–"}</td>
                                <td>
                                    <div class="champs">
                                        {#each r?.champions ?? [] as c (c.championId)}
                                            {@const name = champions.get(c.championId)}
                                            <span class="chip" title="{name ?? `Champion ${c.championId}`}: {c.wins}W {c.games - c.wins}L">
                                                {#if name}<img src={tileUrl(name)} alt="" />{/if}{c.games}
                                            </span>
                                        {/each}
                                    </div>
                                </td>
                            {/if}
                        </tr>
                        {#if p.error}
                            <tr class="err-row">
                                <td colspan="8">
                                    <span class="err"><CircleX size={14} strokeWidth={2} aria-hidden="true" />Couldn't get everything: {p.error}</span>
                                </td>
                            </tr>
                        {/if}
                    {/each}
                </tbody>
            </table>
        {/if}
    </details>

    <details class="section details">
        <summary class="section-head">
            <ChevronRight size={16} strokeWidth={2} aria-hidden="true" class="chev" />
            <h3>Loading screen</h3>
            <span class="muted small">The matchup over the game while it loads</span>
        </summary>
        <LoadingScreenSettings />
    </details>

    <section class="section">
        <div class="section-head"><h3>Settings</h3></div>
        <div class="field">
            <label class="check">
                <input type="checkbox" class="switch" role="switch" checked={$settings.postToChat ?? false}
                       on:change={(e) => saveSetting("postToChat", e.currentTarget.checked)} />
                <span>Also write each player's line in the champ select chat</span>
            </label>
            <span class="field-help">Written as local notices, so you can read them without leaving the client.</span>
        </div>
    </section>

    <p class="hint">
        <Info size={14} strokeWidth={2} aria-hidden="true" />
        <span>Names come from the Riot Client's champ select chat room, so ranked teammates show too. Last games
        counts the last 20 Summoner's Rift games, without remakes, ARAM or Arena.</span>
    </p>
</div>

<style>
    .page { max-width: 1680px; }
    .details summary { cursor: pointer; list-style: none; justify-content: flex-start; align-items: center; }
    .details summary::-webkit-details-marker { display: none; }
    .details :global(.chev) { align-self: center; transition: transform 0.15s; color: var(--text-muted); }
    .details[open] :global(.chev) { transform: rotate(90deg); }
    .details:not([open]) summary { margin-bottom: 0; }
    .notice { align-items: center; }
    .notice-text { flex: 1; }
    .section-head { display: flex; align-items: baseline; gap: var(--sp-3); }
    .who { display: flex; align-items: center; gap: var(--sp-2); }
    .name { font-weight: 600; }
    .tag { color: var(--text-muted); font-weight: 400; }
    .strong { font-weight: 600; }
    .small { font-size: var(--fs-sm); }
    .nowrap { white-space: nowrap; }
    .form { display: flex; align-items: center; gap: var(--sp-2); }
    .form .pip { width: 6px; height: 14px; }
    .champs { display: flex; gap: var(--sp-1); flex-wrap: wrap; }
    tr.me td:first-child { box-shadow: inset 3px 0 0 var(--team-you); }
    .err-row td { padding-top: 0; }
    .err { display: inline-flex; align-items: center; gap: 6px; color: var(--danger); font-size: var(--fs-sm); }
    .icon { display: inline-flex; }
    .hint { margin: 0; max-width: 72ch; }
</style>
