<script>
    // Find a recording: one search box, a row of quick filters, and the matching games.
    import { onMount } from "svelte"
    import { openUrl } from "@tauri-apps/plugin-opener"
    import { youtubeRecordings, youtubePlay, revealInExplorer } from "$lib/commands.js"
    import VideoPlayer from "$lib/components/VideoPlayer.svelte"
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
    })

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

    async function act(fn) {
        error = ""
        try {
            await fn()
        } catch (e) {
            error = String(e)
        }
    }
</script>

<div class="page videos">
    <div class="search">
        <input bind:this={search} bind:value={filters.q} type="search" spellcheck="false"
               placeholder={'Search champions, accounts… e.g. "vs kaisa", "with nami", "as ashe"'} />
        {#if active}
            <button class="link" on:click={clear}>Clear filters</button>
        {/if}
    </div>

    <div class="chips">
        <div class="group">
            {#each [["win", "Wins"], ["loss", "Losses"]] as [v, label]}
                <button class="chip" class:on={filters.result === v} on:click={() => set("result", v)}>{label}</button>
            {/each}
        </div>
        <div class="group">
            {#each Object.entries(DATE_RANGES).filter(([k]) => k !== "all") as [k, d]}
                <button class="chip" class:on={filters.when === k} on:click={() => set("when", k)}>{d.label}</button>
            {/each}
        </div>
        <div class="group">
            <button class="chip" class:on={filters.queue === "ranked"} on:click={() => set("queue", "ranked")}>Ranked</button>
            {#if queues.length > 1}
                <select value={filters.queue === "ranked" ? "all" : filters.queue}
                        on:change={(e) => set("queue", e.currentTarget.value)}>
                    <option value="all">Any queue</option>
                    {#each queues as q}<option value={q}>{q}</option>{/each}
                </select>
            {/if}
        </div>
        {#if positions.length > 1}
            <div class="group">
                {#each positions as p}
                    <button class="chip" class:on={filters.position === p} on:click={() => set("position", p)}>{POSITION_LABELS[p]}</button>
                {/each}
            </div>
        {/if}
        <div class="group">
            {#each [["uploaded", "On YouTube"], ["local", "Not uploaded"], ["failed", "Failed"]] as [v, label]}
                <button class="chip" class:on={filters.upload === v} on:click={() => set("upload", v)}>{label}</button>
            {/each}
        </div>
        <label class="sort">
            Sort
            <select bind:value={filters.sort}>
                {#each Object.entries(SORTS) as [k, s]}<option value={k}>{s.label}</option>{/each}
            </select>
        </label>
    </div>

    {#if champs.length > 1}
        <div class="chips champs">
            <span class="muted small">Played as</span>
            {#each champs as [c, n]}
                <button class="chip"
                        class:on={filters.q.toLowerCase().split(/\s+/).includes(champWord(c).toLowerCase())}
                        on:click={() => toggleWord(champWord(c))}>{c} <span class="count">{n}</span></button>
            {/each}
        </div>
    {/if}

    {#if error}<div class="notice error">{error}</div>{/if}

    {#if !loaded}
        <p class="muted">Loading recordings…</p>
    {:else if !rows.length}
        <p class="muted">No recordings yet. Turn on the Recorder and play a game.</p>
    {:else}
        <p class="muted small summary">
            {shown.length} of {rows.length} video{rows.length === 1 ? "" : "s"}
            {#if wins + losses}· {wins}W {losses}L ({Math.round((wins / (wins + losses)) * 100)}%){/if}
        </p>

        {#if !shown.length}
            <p class="muted">Nothing matches. <button class="link" on:click={clear}>Clear filters</button></p>
        {/if}

        <ul class="list">
            {#each shown as r (r.path)}
                {@const res = resultOf(r)}
                {@const info = r.info ?? {}}
                {@const opp = opponentOf(r)}
                {@const k = kda(r)}
                <li class="item" class:win={res === "win"} class:loss={res === "loss"}>
                    <div class="bar"></div>
                    <div class="main">
                        <div class="title">
                            {#if info.champion}
                                <b>{info.champion}</b>{#if opp}<span class="muted"> vs </span><b>{opp}</b>{/if}
                            {:else}
                                <b>{r.title || r.name}</b>
                            {/if}
                            {#if res}<span class="result">{res === "win" ? "Victory" : "Defeat"}</span>{/if}
                            {#if info.lpDelta != null}<span class="lp" class:neg={info.lpDelta < 0}>{info.lpDelta > 0 ? "+" : ""}{info.lpDelta} LP</span>{/if}
                            {#if info.placement}<span class="tag">{info.placement}</span>{/if}
                            {#if r.recording}<span class="tag live">Recording</span>{/if}
                        </div>
                        <div class="meta muted small">
                            <span>{dateText(r)}</span>
                            <span>{queueOf(r)}</span>
                            {#if info.position}<span>{POSITION_LABELS[info.position] ?? info.position}</span>{/if}
                            {#if info.kills != null}<span>{info.kills}/{info.deaths}/{info.assists}{#if k != null}&nbsp;· {k.toFixed(1)} KDA{/if}</span>{/if}
                            {#if info.cs != null}<span>{info.cs} CS</span>{/if}
                            {#if info.durationS}<span>{duration(info.durationS)}</span>{/if}
                            {#if info.account}<span title="Account">{info.account}</span>{/if}
                            <span>{gb(r.size)}</span>
                        </div>
                    </div>
                    <div class="actions">
                        {#if r.exists}
                            <button disabled={r.recording} on:click={() => (playing = r)}
                                    title="Watch here, with chapters">Play</button>
                            <button class="ghost" disabled={r.recording} on:click={() => act(() => youtubePlay(r.path))}
                                    title="Open in your usual video player">Open</button>
                            <button class="ghost" on:click={() => act(() => revealInExplorer(r.path))}>Folder</button>
                        {/if}
                        {#if r.url}
                            <button class="ghost" on:click={() => act(() => openUrl(r.url))}>YouTube</button>
                        {:else if uploadState(r) === "failed"}
                            <span class="tag bad" title={r.upload?.message ?? ""}>Upload failed</span>
                        {:else if uploadState(r) === "queued"}
                            <span class="tag">Queued</span>
                        {/if}
                    </div>
                </li>
            {/each}
        </ul>
    {/if}
</div>

{#if playing}
    <VideoPlayer path={playing.path} title={playing.title || playing.name} chapters={playing.info?.chapters ?? []}
                 on:close={() => (playing = null)} />
{/if}

<style>
    .videos {
        display: flex;
        flex-direction: column;
        gap: 12px;
        padding: 0 4px 24px;
    }
    .search {
        display: flex;
        gap: 10px;
        align-items: center;
    }
    .search input {
        flex: 1;
        font-size: 1.05rem;
        padding: 10px 14px;
        border-radius: var(--radius);
        border: 1px solid var(--border);
        background: var(--surface);
        color: var(--text);
    }
    .chips {
        display: flex;
        flex-wrap: wrap;
        gap: 8px 16px;
        align-items: center;
    }
    .group {
        display: flex;
        gap: 4px;
        align-items: center;
    }
    .chip {
        border: 1px solid var(--border-strong);
        background: rgba(255, 255, 255, 0.03);
        color: var(--text);
        border-radius: 999px;
        padding: 3px 11px;
        font-size: 0.85rem;
        cursor: pointer;
    }
    .chip.on {
        background: var(--accent, #338ced);
        border-color: var(--accent, #338ced);
        color: #fff;
    }
    .count {
        opacity: 0.6;
        margin-left: 2px;
    }
    .sort {
        margin-left: auto;
        display: flex;
        gap: 6px;
        align-items: center;
        font-size: 0.85rem;
    }
    select {
        font: inherit;
        font-size: 0.85rem;
        color: var(--text);
        background: var(--surface);
        border: 1px solid var(--border);
        border-radius: 6px;
        padding: 2px 6px;
    }
    .summary {
        margin: 0;
    }
    .list {
        list-style: none;
        margin: 0;
        padding: 0;
        display: flex;
        flex-direction: column;
        gap: 6px;
    }
    .item {
        display: grid;
        grid-template-columns: 4px 1fr auto;
        gap: 12px;
        align-items: center;
        background: var(--surface);
        border: 1px solid var(--border);
        border-radius: var(--radius);
        padding: 8px 12px 8px 0;
        overflow: hidden;
    }
    .bar {
        align-self: stretch;
        background: var(--border);
    }
    .win .bar {
        background: #2f9e6e;
    }
    .loss .bar {
        background: #d0505a;
    }
    .title {
        display: flex;
        gap: 8px;
        align-items: baseline;
        flex-wrap: wrap;
    }
    .result {
        font-size: 0.8rem;
        font-weight: 600;
    }
    .win .result {
        color: #2f9e6e;
    }
    .loss .result {
        color: #d0505a;
    }
    .lp {
        font-size: 0.8rem;
        color: #2f9e6e;
    }
    .lp.neg {
        color: #d0505a;
    }
    .meta {
        display: flex;
        flex-wrap: wrap;
        gap: 4px 12px;
        margin-top: 2px;
    }
    .tag {
        font-size: 0.75rem;
        border: 1px solid var(--border);
        border-radius: 4px;
        padding: 0 5px;
    }
    .tag.live {
        color: #d0505a;
        border-color: #d0505a;
    }
    .tag.bad {
        color: #d0505a;
    }
    .actions {
        display: flex;
        gap: 6px;
        align-items: center;
    }
    .ghost {
        background: transparent;
        color: var(--text);
        border: 1px solid var(--border-strong);
    }
    .ghost:hover:not(:disabled) {
        border-color: var(--accent);
    }
    .actions button {
        font-size: 0.85rem;
        padding: 3px 10px;
        border-radius: 6px;
        cursor: pointer;
    }
    .link {
        background: none;
        border: none;
        padding: 0;
        color: var(--accent, #338ced);
        cursor: pointer;
    }
    .notice.error {
        color: #d0505a;
    }
</style>
