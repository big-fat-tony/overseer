<script>
    // Find a recording: one search box, a row of quick filters, and the matching games.
    import { onDestroy, onMount } from "svelte"
    import { openUrl } from "@tauri-apps/plugin-opener"
    import {
        youtubeRecordings, youtubePlay, revealInExplorer, youtubeRebuildDetails, youtubeRetryAll, youtubeUploadNotes,
    } from "$lib/commands.js"
    import { retryUpload } from "$lib/youtube/retry.js"
    import VideoPlayer from "$lib/components/VideoPlayer.svelte"
    import PageHead from "$lib/components/PageHead.svelte"
    import ReviewButton from "$lib/components/review/ReviewButton.svelte"
    import {
        Clapperboard, Search, X, Play, ExternalLink, FolderOpen, CircleX, CircleDot, Clock, ListRestart, RotateCw, CircleCheck, LoaderCircle,
    } from "@lucide/svelte"
    import {
        filterVideos, DEFAULT_FILTERS, DATE_RANGES, SORTS, POSITION_LABELS,
        playedAt, resultOf, opponentOf, kda, queueOf, uploadState, topChampions,
    } from "$lib/videos/filter.js"

    const SAVED = "videos.filters"

    let rows = []
    let loaded = false
    let error = ""
    let filters = { ...DEFAULT_FILTERS }
    let search
    /** @type {any} the row being watched */
    let playing = null

    onMount(async () => {
        try {
            filters = { ...DEFAULT_FILTERS, ...JSON.parse(localStorage.getItem(SAVED) ?? "{}") }
        } catch {
            // a broken saved filter just starts fresh
        }
        search?.focus()
        try {
            rows = await youtubeRecordings()
        } catch (e) {
            error = String(e)
        }
        loaded = true
        look()
    })

    // what the uploads say, every 2 seconds; the list is read again when one of them gets further
    /** @type {any[]} */
    let notes = []
    /** @type {string | null} */
    let stages = null
    /** @type {any} */
    let timer
    let gone = false
    async function look() {
        clearTimeout(timer)
        try {
            notes = await youtubeUploadNotes()
            const now = notes.map((n) => n.kind + n.path).join()
            if (stages !== null && stages !== now) rows = await youtubeRecordings()
            stages = now
        } catch {
            // the next look may work
        }
        clearTimeout(timer)
        if (!gone) timer = setTimeout(look, 2000)
    }
    onDestroy(() => {
        gone = true
        clearTimeout(timer)
    })
    $: noteOf = new Map(notes.map((n) => [n.path, n]))
    $: failed = notes.filter((n) => n.all).length

    async function retry(/** @type {any} */ note) {
        await retryUpload(note)
        await look()
    }

    $: localStorage.setItem(SAVED, JSON.stringify(filters))
    $: shown = filterVideos(rows, filters)
    $: wins = shown.filter((r) => resultOf(r) === "win").length
    $: losses = shown.filter((r) => resultOf(r) === "loss").length
    $: queues = [...new Set(rows.map(queueOf))].filter((q) => q !== "Unknown").sort()
    $: positions = Object.keys(POSITION_LABELS).filter((p) => rows.some((r) => r.info?.position === p))
    $: champs = topChampions(rows)
    $: active = Object.keys(DEFAULT_FILTERS).some((k) => k !== "sort" && filters[k] !== DEFAULT_FILTERS[k])

    const set = (k, v) => (filters = { ...filters, [k]: filters[k] === v && k !== "sort" ? DEFAULT_FILTERS[k] : v })
    const clear = () => (filters = { ...DEFAULT_FILTERS, sort: filters.sort })

    function toggleWord(word) {
        const words = filters.q.split(/\s+/).filter(Boolean)
        const lower = word.toLowerCase()
        const has = words.some((w) => w.toLowerCase() === lower)
        filters = { ...filters, q: (has ? words.filter((w) => w.toLowerCase() !== lower) : [...words, word]).join(" ") }
    }
    const champWord = (c) => c.replace(/[\s'’.]/g, "")

    const dateText = (r) =>
        new Date(playedAt(r)).toLocaleString(undefined, { weekday: "short", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" })
    const duration = (s) => (s ? `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}` : "")
    const gb = (b) => `${(b / 1e9).toFixed(1)} GB`

    // a recording without its game details: rebuilt from the League client's match history
    let rebuilding = ""
    let rebuilt = ""
    async function rebuild(/** @type {any} */ r) {
        rebuilding = r.path
        rebuilt = ""
        await act(async () => {
            const n = await youtubeRebuildDetails(r.path)
            rows = await youtubeRecordings()
            rebuilt = `${r.title}: rebuilt with ${n} chapters.`
        })
        rebuilding = ""
    }

    async function act(fn) {
        error = ""
        try {
            await fn()
        } catch (e) {
            error = String(e)
        }
    }
</script>

<div class="page">
    <PageHead icon={Clapperboard} title="Videos" sub="Your recorded games: find one and watch it here, open it or see it on YouTube." />

    <div class="filters">
        <div class="search">
            <div class="input-wrap">
                <Search size={16} strokeWidth={1.75} aria-hidden="true" />
                <input class="input" bind:this={search} bind:value={filters.q} type="search" spellcheck="false"
                       aria-label="Search videos"
                       placeholder={'Search champions, accounts… e.g. "vs kaisa", "with nami", "as ashe"'} />
            </div>
            {#if active}
                <button class="btn btn-ghost" on:click={clear}><X size={16} strokeWidth={1.75} aria-hidden="true" />Clear filters</button>
            {/if}
        </div>

        <div class="chips">
            <div class="group">
                {#each [["win", "Wins"], ["loss", "Losses"]] as [v, label]}
                    <button class="chip" aria-pressed={filters.result === v} on:click={() => set("result", v)}>{label}</button>
                {/each}
            </div>
            <div class="group">
                {#each Object.entries(DATE_RANGES).filter(([k]) => k !== "all") as [k, d]}
                    <button class="chip" aria-pressed={filters.when === k} on:click={() => set("when", k)}>{d.label}</button>
                {/each}
            </div>
            <div class="group">
                <button class="chip" aria-pressed={filters.queue === "ranked"} on:click={() => set("queue", "ranked")}>Ranked</button>
                {#if queues.length > 1}
                    <select class="input-sm" aria-label="Queue" value={filters.queue === "ranked" ? "all" : filters.queue}
                            on:change={(e) => set("queue", e.currentTarget.value)}>
                        <option value="all">Any queue</option>
                        {#each queues as q}<option value={q}>{q}</option>{/each}
                    </select>
                {/if}
            </div>
            {#if positions.length > 1}
                <div class="group">
                    {#each positions as p}
                        <button class="chip" aria-pressed={filters.position === p} on:click={() => set("position", p)}>{POSITION_LABELS[p]}</button>
                    {/each}
                </div>
            {/if}
            <div class="group">
                {#each [["uploaded", "On YouTube"], ["local", "Not uploaded"], ["failed", "Failed"]] as [v, label]}
                    <button class="chip" aria-pressed={filters.upload === v} on:click={() => set("upload", v)}>{label}</button>
                {/each}
            </div>
            <label class="sort">
                Sort
                <select class="input-sm" bind:value={filters.sort}>
                    {#each Object.entries(SORTS) as [k, s]}<option value={k}>{s.label}</option>{/each}
                </select>
            </label>
        </div>

        {#if champs.length > 1}
            <div class="chips">
                <span class="eyebrow">Played as</span>
                {#each champs as [c, n]}
                    <button class="chip"
                            aria-pressed={filters.q.toLowerCase().split(/\s+/).includes(champWord(c).toLowerCase())}
                            on:click={() => toggleWord(champWord(c))}>{c} <span class="count">{n}</span></button>
                {/each}
            </div>
        {/if}
    </div>

    {#if rebuilt}
        <div class="notice"><CircleCheck size={16} strokeWidth={1.75} aria-hidden="true" /><span>{rebuilt}</span></div>
    {/if}
    {#if error}
        <div class="notice error"><CircleX size={16} strokeWidth={1.75} aria-hidden="true" /><span>{error}</span></div>
    {/if}

    {#if !loaded}
        <div class="stack" aria-busy="true">
            {#each Array(5) as _}<div class="skeleton row-skeleton"></div>{/each}
        </div>
    {:else if !rows.length}
        <div class="empty">
            <div class="empty-icon"><Clapperboard size={28} strokeWidth={1.5} aria-hidden="true" /></div>
            <div class="empty-title">No recordings yet</div>
            <p>Turn on the Recorder and play a game.</p>
            <a class="btn btn-primary" href="/features/Recorder"><CircleDot size={16} strokeWidth={1.75} aria-hidden="true" />Open Recorder</a>
        </div>
    {:else}
        <section class="section">
            <div class="section-head">
                <h3>
                    {shown.length} of {rows.length} video{rows.length === 1 ? "" : "s"}
                </h3>
                {#if wins + losses}
                    <span class="small muted">
                        <span class="win-text">{wins}W</span> <span class="loss-text">{losses}L</span>
                        ({Math.round((wins / (wins + losses)) * 100)}%)
                    </span>
                {/if}
                {#if failed > 1}
                    <button class="btn btn-sm" on:click={() => act(async () => { await youtubeRetryAll(); await look() })}>
                        <RotateCw size={14} aria-hidden="true" />Retry all failed ({failed})</button>
                {/if}
            </div>

            {#if !shown.length}
                <div class="empty inline">
                    <div class="empty-icon"><Search size={16} aria-hidden="true" /></div>
                    <p>Nothing matches.</p>
                    <button class="btn btn-sm btn-ghost" on:click={clear}><X size={14} aria-hidden="true" />Clear filters</button>
                </div>
            {/if}

            <ul class="rows">
                {#each shown as r (r.path)}
                    {@const res = resultOf(r)}
                    {@const info = r.info ?? {}}
                    {@const opp = opponentOf(r)}
                    {@const k = kda(r)}
                    {@const note = r.upload && noteOf.get(r.upload.path)}
                    <li class="list-row video" class:win={res === "win"} class:loss={res === "loss"}>
                        <span class="row-lead"><Clapperboard size={16} strokeWidth={1.75} aria-hidden="true" /></span>
                        <div class="main">
                            <div class="title">
                                {#if info.champion}
                                    <span class="row-title">{info.champion}{#if opp}<span class="muted vs"> vs </span>{opp}{/if}</span>
                                {:else}
                                    <span class="row-title">{r.title || r.name}</span>
                                {/if}
                                {#if res}<span class="badge" class:win={res === "win"} class:loss={res === "loss"}>{res === "win" ? "Victory" : "Defeat"}</span>{/if}
                                {#if info.lpDelta != null}<span class="lp" class:pos={info.lpDelta > 0} class:neg={info.lpDelta < 0}>{info.lpDelta > 0 ? "+" : ""}{info.lpDelta} LP</span>{/if}
                                {#if info.placement}<span class="badge">{info.placement}</span>{/if}
                                {#if r.recording}<span class="badge"><span class="dot live"></span>Recording</span>{/if}
                            </div>
                            <div class="meta">
                                <span>{dateText(r)}</span>
                                <span>{queueOf(r)}</span>
                                {#if info.position}<span>{POSITION_LABELS[info.position] ?? info.position}</span>{/if}
                                {#if info.kills != null}<span>{info.kills}/{info.deaths}/{info.assists}{#if k != null}&nbsp;· {k.toFixed(1)} KDA{/if}</span>{/if}
                                {#if info.cs != null}<span>{info.cs} CS</span>{/if}
                                {#if info.durationS}<span>{duration(info.durationS)}</span>{/if}
                                {#if info.account}<span title="Account">{info.account}</span>{/if}
                                <span>{gb(r.size)}</span>
                            </div>
                            {#if note?.why}
                                <div class="why" class:bad={note.kind === "failed" || note.kind === "asks"}>{note.why}</div>
                            {/if}
                        </div>
                        <div class="actions">
                            <ReviewButton gameId={info.gameId} video={r.path} kind="btn-sm row-action" />
                            {#if !r.exists && r.url}
                                <button class="btn btn-sm row-action" on:click={() => (playing = r)}
                                        title="The file is gone: watch the uploaded video here, with chapters"><Play size={14} aria-hidden="true" />Play</button>
                            {/if}
                            {#if r.exists}
                                <button class="btn btn-sm row-action" disabled={r.recording} on:click={() => (playing = r)}
                                        title="Watch here, with chapters"><Play size={14} aria-hidden="true" />Play</button>
                                <button class="btn btn-sm btn-ghost" disabled={r.recording} on:click={() => act(() => youtubePlay(r.path))}
                                        title="Open in your usual video player"><ExternalLink size={14} aria-hidden="true" />Open</button>
                                <button class="btn btn-sm btn-ghost" on:click={() => act(() => revealInExplorer(r.path))}
                                        title="Show in the folder"><FolderOpen size={14} aria-hidden="true" />Folder</button>
                                {#if !r.hasSummary && !r.recording}
                                    <button class="btn btn-sm btn-ghost" disabled={!!rebuilding} on:click={() => rebuild(r)}
                                            title="This recording lost its chapters and game details: rebuild them from the League client's match history (the client must be open)">
                                        {#if rebuilding === r.path}<LoaderCircle size={14} class="spin" aria-hidden="true" />Rebuilding…{:else}<ListRestart size={14} aria-hidden="true" />Rebuild details{/if}
                                    </button>
                                {/if}
                            {/if}
                            {#if r.url}
                                <button class="btn btn-sm btn-ghost" on:click={() => act(() => openUrl(r.url))}
                                        title="Open on YouTube"><ExternalLink size={14} aria-hidden="true" />YouTube</button>
                            {:else if note?.kind === "failed" || note?.kind === "asks"}
                                <button class="chip upload-failed" title={note.why} on:click={() => act(() => retry(note))}>
                                    <RotateCw size={14} aria-hidden="true" />{note.label}</button>
                            {:else if note}
                                <span class="chip num" title={note.why}>
                                    {#if note.kind === "working"}<LoaderCircle size={14} class="spin" aria-hidden="true" />{:else}<Clock size={14} aria-hidden="true" />{/if}{note.label}</span>
                            {/if}
                        </div>
                    </li>
                {/each}
            </ul>
        </section>
    {/if}
</div>

{#if playing}
    <VideoPlayer info={playing.info} path={playing.path} title={playing.title || playing.name} chapters={playing.info?.chapters ?? []}
                 on:close={() => (playing = null)} />
{/if}

<style>
    .filters {
        display: flex;
        flex-direction: column;
        gap: var(--sp-3);
    }
    .search {
        display: flex;
        gap: var(--sp-3);
        align-items: center;
    }
    .search .input-wrap {
        flex: 1;
    }
    .search input {
        height: var(--h-lg);
        font-size: var(--fs-md);
    }
    .chips {
        display: flex;
        flex-wrap: wrap;
        gap: var(--sp-2) var(--sp-4);
        align-items: center;
    }
    .group {
        display: flex;
        gap: var(--sp-1);
        align-items: center;
    }
    .count {
        color: var(--text-muted);
        font-variant-numeric: tabular-nums;
    }
    .chip[aria-pressed=true] .count {
        color: inherit;
    }
    .sort {
        margin-left: auto;
        display: flex;
        gap: var(--sp-2);
        align-items: center;
        font-size: var(--fs-sm);
        color: var(--text-muted);
    }
    .row-skeleton {
        height: 56px;
    }
    /* lead icon | title + meta | actions */
    .video {
        /* in a narrow window the buttons take a second line before the words get squeezed */
        grid-template-columns: auto minmax(240px, 1fr) auto;
        min-height: 60px;
        padding-left: var(--sp-4);
    }
    .main {
        min-width: 0;
        display: flex;
        flex-direction: column;
        gap: 2px;
    }
    .title {
        display: flex;
        gap: var(--sp-2);
        align-items: center;
        flex-wrap: wrap;
    }
    .vs {
        font-weight: 500;
        margin: 0 5px;
    }
    .lp {
        font-size: var(--fs-sm);
        font-weight: 600;
    }
    .meta {
        display: flex;
        flex-wrap: wrap;
        gap: 2px var(--sp-3);
        color: var(--text-muted);
        font-size: var(--fs-sm);
    }
    .actions {
        display: flex;
        flex-wrap: wrap;
        justify-content: flex-end;
        gap: var(--sp-1);
        align-items: center;
    }
    .why {
        font-size: var(--fs-sm);
        color: var(--text-muted);
        overflow-wrap: anywhere;
    }
    .why.bad {
        color: var(--danger);
    }
    .upload-failed {
        color: var(--danger);
        border-color: var(--loss-soft);
    }
</style>
