<script>
    import { onMount, onDestroy } from "svelte"
    import EarlyTab from "$lib/components/stats/EarlyTab.svelte"
    import PhaseTab from "$lib/components/stats/PhaseTab.svelte"
    import OverallTab from "$lib/components/stats/OverallTab.svelte"
    import PowerTab from "$lib/components/stats/PowerTab.svelte"
    import MapTab from "$lib/components/stats/MapTab.svelte"
    import HabitsTab from "$lib/components/stats/HabitsTab.svelte"
    import MistakesTab from "$lib/components/stats/MistakesTab.svelte"
    import WinFactorsTab from "$lib/components/stats/WinFactorsTab.svelte"
    import { loadItemCatalog } from "$lib/items/catalog.js"
    import { hasTimeline, DEFAULT_PHASES } from "$lib/stats/phases.js"
    import "$lib/stats/stats.css"
    import { features } from "$lib/stores/features.js"
    import { listMatchStats, importMatchHistory, deleteMatchStat, listChampions, youtubeRecordings } from "$lib/commands.js"
    import VideoPlayer from "$lib/components/VideoPlayer.svelte"
    import { recordingFor, videoTime } from "$lib/videos/match.js"
    import { POSITIONS, queueName, filterGames } from "$lib/stats/compute.js"

    let records = []
    /** recordings on disk, to watch a game's moments; loaded when first needed */
    /** @type {any[] | null} */
    let recordings = null
    /** @type {{ path: string, start: number, title: string, chapters: any[] } | null} */
    let playing = null
    let champions = new Map()
    /** @type {any} */
    let catalog = null
    let loaded = false
    let importing = false
    let importMessage = ""
    let timer

    let queue = "all"
    let position = "all"
    let last = "all"
    // Filters, tab and phase boundaries are remembered between visits.
    const saved = JSON.parse(localStorage.getItem("matchStats.view") ?? "{}")
    queue = saved.queue ?? queue
    position = saved.position ?? position
    last = saved.last ?? last
    let tab = saved.tab ?? "early"
    let earlyEnd = saved.earlyEnd ?? DEFAULT_PHASES.earlyEnd
    let midEnd = saved.midEnd ?? DEFAULT_PHASES.midEnd
    $: localStorage.setItem(
        "matchStats.view",
        JSON.stringify({ queue, position, last, tab, earlyEnd, midEnd }),
    )
    $: if (midEnd <= earlyEnd) midEnd = earlyEnd + 1

    const TABS = {
        early: "Early game",
        power: "Stronger or weaker",
        mid: "Mid game",
        late: "Late game",
        wins: "What wins",
        mistakes: "Mistakes",
        map: "Map",
        habits: "Habits",
        overall: "Overall",
    }

    $: enabled = $features.find((f) => f.id === "MatchStats")?.enabled ?? false

    async function load() {
        records = await listMatchStats()
        loaded = true
    }

    onMount(async () => {
        features.refresh()
        await load()
        timer = setInterval(load, 30000)
        try {
            champions = new Map((await listChampions()).map(([name, id]) => [id, name]))
        } catch {
            // names are a nicety; ids still show
        }
        // Without the item list (Data Dragon unreachable), strength goes by level and gold only.
        catalog = await loadItemCatalog().catch(() => null)
    })

    onDestroy(() => clearInterval(timer))

    async function runImport() {
        importing = true
        importMessage = ""
        try {
            const n = await importMatchHistory()
            importMessage = n
                ? `Imported or completed ${n} game${n === 1 ? "" : "s"}.`
                : "Nothing new in match history."
            await load()
        } catch (e) {
            importMessage = `Import failed: ${e}. Is the League client open?`
        } finally {
            importing = false
        }
    }

    async function remove(gameId) {
        await deleteMatchStat(gameId)
        await load()
    }

    $: champ = (id) => champions.get(id) ?? `#${id}`

    $: if (tab === "mistakes" && recordings == null) {
        recordings = []
        youtubeRecordings().then((r) => (recordings = r)).catch(() => {})
    }
    $: videoOf = (g) => recordingFor(g, recordings ?? [], champions.get(g.me.championId))

    function watch(g, tMs) {
        const r = videoOf(g)
        if (!r) return
        const vs = g.opponent ? ` vs ${champ(g.opponent.championId)}` : ""
        playing = {
            path: r.path,
            start: videoTime(r, tMs),
            title: `${champ(g.me.championId)}${vs} · ${g.win ? "Win" : "Loss"}`,
            chapters: r.info?.chapters ?? [],
        }
    }

    $: queuesPresent = [...new Set(records.map((r) => r.queueId))].sort((a, b) => a - b)
    $: positionsPresent = Object.keys(POSITIONS).filter((p) => records.some((r) => r.position === p))
    $: games = filterGames(records, { queue, position, last })
    $: timed = games.filter(hasTimeline)
</script>

<div class="page match-stats">
    <header>
        <div>
            <h2>Match Stats</h2>
            <p class="muted">
                Every game played on this computer, whichever account plays it. Remakes are left out.
            </p>
        </div>
        <div class="actions">
            <button on:click={runImport} disabled={importing}
                    title="Match history is also looked through by itself: when the client opens, after each game and every half hour">
                {importing ? "Checking…" : "Check match history now"}
            </button>
        </div>
    </header>

    {#if !enabled}
        <div class="notice">
            Match Stats is off, so new games aren't recorded. Turn it on in <a href="/features">Features</a>.
        </div>
    {/if}
    {#if importMessage}
        <div class="notice">{importMessage}</div>
    {/if}

    {#if loaded && !records.length}
        <div class="card empty">
            <p>No games yet. Games are recorded when they end, and the client's match history is pulled in
                by itself while the League client is open (no LP changes for those).</p>
        </div>
    {:else if loaded}
        <div class="filters">
            <label>
                Queue
                <select bind:value={queue}>
                    <option value="all">All queues</option>
                    {#each queuesPresent as q}
                        <option value={String(q)}>{queueName(q)}</option>
                    {/each}
                </select>
            </label>
            <label>
                Position
                <select bind:value={position}>
                    <option value="all">All positions</option>
                    {#each positionsPresent as p}
                        <option value={p}>{POSITIONS[p]}</option>
                    {/each}
                </select>
            </label>
            <label>
                Games
                <select bind:value={last}>
                    <option value="20">Last 20</option>
                    <option value="50">Last 50</option>
                    <option value="100">Last 100</option>
                    <option value="all">All</option>
                </select>
            </label>
            <label>
                Early game ends
                <span class="minutes"><input type="number" min="5" max="30" bind:value={earlyEnd} /> min</span>
            </label>
            <label>
                Mid game ends
                <span class="minutes"><input type="number" min="6" max="45" bind:value={midEnd} /> min</span>
            </label>
        </div>

        <nav class="tabs">
            {#each Object.entries(TABS) as [key, label]}
                <button class:selected={tab === key} on:click={() => (tab = key)}>{label}</button>
            {/each}
        </nav>

        {#if !["overall", "habits"].includes(tab) && timed.length < games.length}
            <p class="muted small">
                {games.length - timed.length} of {games.length} games have no timeline and are left out here.
                Timelines still in the client's match history are filled in by themselves.
            </p>
        {/if}


        {#if tab === "early"}
            <EarlyTab games={timed} {champ} {earlyEnd} />
        {:else if tab === "power"}
            <PowerTab games={timed} {champ} {earlyEnd} {midEnd} {catalog} {position} />
        {:else if tab === "mid"}
            <PhaseTab games={timed} {champ} from={earlyEnd} to={midEnd} {earlyEnd} />
        {:else if tab === "late"}
            <PhaseTab games={timed} {champ} from={midEnd} to={null} {earlyEnd} />
        {:else if tab === "map"}
            <MapTab games={timed} {champ} version={catalog?.version} {earlyEnd} {midEnd} />
        {:else if tab === "wins"}
            <WinFactorsTab games={timed} />
        {:else if tab === "mistakes"}
            <MistakesTab games={timed} {champ} {earlyEnd} {watch} hasVideo={(g) => !!videoOf(g)} />
        {:else if tab === "habits"}
            <HabitsTab {games} />
        {:else}
            <OverallTab {games} {records} {last} {champ} {remove} />
        {/if}
    {/if}
</div>

{#if playing}
    <VideoPlayer path={playing.path} start={playing.start} title={playing.title} chapters={playing.chapters}
                 on:close={() => (playing = null)} />
{/if}
