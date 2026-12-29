<script>
    // Home: the last game at a glance, today's session, what to review, and what's running.
    import { onMount, onDestroy } from "svelte"
    import { listMatchStats, listChampions, youtubeRecordings } from "$lib/commands.js"
    import { features } from "$lib/stores/features.js"
    import { hasTimeline } from "$lib/stats/phases.js"
    import { findMistakes, csBaseline, MISTAKES } from "$lib/stats/mistakes.js"
    import { habitHint, sessions } from "$lib/stats/sessions.js"
    import { recordingFor, videoTime } from "$lib/videos/match.js"
    import { playedAt, resultOf, opponentOf } from "$lib/videos/filter.js"
    import { clock } from "$lib/stats/format.js"
    import { NAV } from "$lib/nav.js"
    import VideoPlayer from "$lib/components/VideoPlayer.svelte"
    import ReviewButton from "$lib/components/review/ReviewButton.svelte"
    import DodgeCard from "$lib/components/dodge/DodgeCard.svelte"
    import { dodgeTimerStatus } from "$lib/commands.js"
    import { dodgeStatus } from "$lib/dodge/penalty.js"
    import { splashUrl } from "$lib/championArt.js"
    import { book } from "$lib/stores/review.js"
    import {
        Play, Crosshair, ArrowRight, Trophy, Clapperboard, CircleDot, ChartColumn, Lightbulb,
        Clock, Timer, NotebookPen,
    } from "@lucide/svelte"

    /** @type {any[]} */
    let records = []
    /** @type {any[]} */
    let recordings = []
    let champions = new Map()
    let loaded = false
    /** @type {any} */
    let playing = null

    onMount(async () => {
        features.refresh()
        const [r, c, v] = await Promise.allSettled([listMatchStats(), listChampions(), youtubeRecordings()])
        if (r.status === "fulfilled") records = r.value.filter((/** @type {any} */ g) => !g.remake).sort((a, b) => a.playedAt - b.playedAt)
        if (c.status === "fulfilled") champions = new Map(c.value.map(([name, id]) => [id, name]))
        if (v.status === "fulfilled") recordings = v.value
        loaded = true
        loadDodges()
    })

    // the signed-in account's dodge penalty, while it has one
    /** @type {any} */
    let dodge = null
    let nowMs = Date.now()
    async function loadDodges() {
        try {
            dodge = await dodgeTimerStatus()
        } catch {
            dodge = null
        }
    }
    const dodgeTick = setInterval(() => (nowMs = Date.now()), 1000)
    const dodgePoll = setInterval(loadDodges, 30000)
    onDestroy(() => {
        clearInterval(dodgeTick)
        clearInterval(dodgePoll)
    })
    $: myDodges = dodge?.current ? dodge.accounts?.[dodge.current.puuid]?.dodges ?? [] : []
    $: dodgeOn = $features.find((/** @type {any} */ f) => f.id === "DodgeTimer")?.enabled
    $: showDodge = dodgeOn && dodge?.current && dodgeStatus(myDodges, nowMs).level > 0

    $: champ = (/** @type {number} */ id) => champions.get(id) ?? `#${id}`
    $: last = records[records.length - 1]
    $: timed = records.filter(hasTimeline)
    $: baseline = csBaseline(timed, 14)
    $: lastMistakes = last && hasTimeline(last) ? findMistakes(last, { baseline }) : []
    $: lastVideo = last ? recordingFor(last, recordings, champions.get(last.me.championId)) : null

    // today's session: the most recent one, if it started today
    $: latest = sessions(records).at(-1) ?? []
    $: today = latest.length && new Date(latest[0].playedAt).toDateString() === new Date().toDateString() ? latest : []
    $: todayWins = today.filter((g) => g.win).length
    $: todayLp = today.reduce((a, g) => a + (g.lp?.delta ?? 0), 0)
    $: hint = habitHint(records)

    $: recent = [...recordings].filter((r) => (r.exists || r.url) && !r.recording).sort((a, b) => playedAt(b) - playedAt(a)).slice(0, 4)

    $: toggles = NAV.flatMap((s) => s.items).filter((i) => i.feature && !i.feature.endsWith("Log"))
    const featureOf = (/** @type {any} */ t) => /** @type {string} */ (t.feature)
    $: on = (/** @type {string} */ id) => $features.find((f) => f.id === id)?.enabled

    function openMistakes() {
        const view = JSON.parse(localStorage.getItem("matchStats.view") ?? "{}")
        localStorage.setItem("matchStats.view", JSON.stringify({ ...view, tab: "mistakes" }))
    }

    function watch(/** @type {any} */ g, /** @type {number} */ tMs) {
        if (!lastVideo) return
        playing = { gameId: g.gameId, path: lastVideo.path, start: videoTime(lastVideo, tMs), title: lastVideo.title, chapters: lastVideo.info?.chapters ?? [], info: lastVideo.info }
    }

    const kda = (/** @type {any} */ p) => `${p.kills}/${p.deaths}/${p.assists}`
    const ago = (/** @type {number} */ ms) => {
        const m = Math.round((Date.now() - ms) / 60000)
        if (m < 60) return `${m} min ago`
        if (m < 60 * 24) return `${Math.round(m / 60)} h ago`
        return new Date(ms).toLocaleDateString(undefined, { day: "numeric", month: "short" })
    }
</script>

<div class="page home">
    {#if $book.pending.length}
        <div class="notice warn due">
            <NotebookPen size={16} aria-hidden="true" />
            <span>{$book.pending.length === 1 ? "Your last game is" : `${$book.pending.length} games are`} waiting for a review.</span>
            <a class="btn btn-primary btn-sm" href="/review/{$book.pending.at(-1)}">Review it<ArrowRight size={14} aria-hidden="true" /></a>
        </div>
    {/if}
    {#if !loaded}
        <div class="grid grid-2">
            <div class="skeleton" style="height: 184px"></div>
            <div class="skeleton" style="height: 184px"></div>
        </div>
    {:else}
        <div class="grid grid-2">
            {#if last}
                {@const me = champ(last.me.championId)}
                <article class="hero" class:win={last.win} class:loss={!last.win}>
                    <div class="hero-art" style="background-image: url({splashUrl(me)})"></div>
                    <div class="hero-shade"></div>
                    <div class="hero-body">
                        <div class="cluster">
                            <span class="badge" class:win={last.win} class:loss={!last.win}>{last.win ? "Victory" : "Defeat"}</span>
                            <span class="muted small cluster"><Clock size={14} aria-hidden="true" />{ago(last.playedAt)}</span>
                        </div>
                        <div class="hero-title">
                            {me}{#if last.opponent}<span class="vs">vs</span>{champ(last.opponent.championId)}{/if}
                        </div>
                        <div class="cluster">
                            <span class="chip">{kda(last.me)} KDA</span>
                            <span class="chip" title="{last.me.cs} CS in {Math.round(last.durationS / 60)} min">{last.durationS > 0 ? `${(last.me.cs / (last.durationS / 60)).toFixed(1)} CS/min` : `${last.me.cs} CS`}</span>
                            {#if last.lp}
                                <span class="chip" class:win={last.lp.delta > 0} class:loss={last.lp.delta < 0}>
                                    {last.lp.delta > 0 ? "+" : ""}{last.lp.delta} LP
                                </span>
                            {/if}
                        </div>
                        <div class="cluster">
                            {#if lastVideo}
                                <button class="btn btn-primary" on:click={() => (playing = { path: lastVideo.path, start: 0, title: lastVideo.title, chapters: lastVideo.info?.chapters ?? [], info: lastVideo.info })}>
                                    <Play size={16} strokeWidth={1.75} aria-hidden="true" />Watch
                                </button>
                            {/if}
                            <ReviewButton gameId={last.gameId} kind="" size={16} />
                            <a class="btn btn-ghost" href="/features/MatchStats" on:click={openMistakes}>
                                <Crosshair size={16} strokeWidth={1.75} aria-hidden="true" />Review mistakes
                            </a>
                        </div>
                    </div>
                </article>
            {:else}
                <div class="card">
                    <div class="empty">
                        <div class="empty-icon"><ChartColumn size={28} strokeWidth={1.5} /></div>
                        <div class="empty-title">No games yet</div>
                        <p>Turn on Match Stats and your next game shows up here.</p>
                        <a class="btn btn-primary" href="/features/MatchStats"><ChartColumn size={16} aria-hidden="true" />Open Match Stats</a>
                    </div>
                </div>
            {/if}

            <div class="tile today">
                <span class="tile-label"><Trophy size={14} aria-hidden="true" />Today</span>
                {#if today.length}
                    <span class="record"><b class="w">{todayWins}</b>W <b class="l">{today.length - todayWins}</b>L</span>
                    <span class="tile-sub">
                        {#if todayLp}<span class:pos={todayLp > 0} class:neg={todayLp < 0}>{todayLp > 0 ? "+" : ""}{todayLp} LP</span> · {/if}{today.length} game{today.length === 1 ? "" : "s"} this session
                    </span>
                    <div class="pips">
                        {#each today as g}<span class="pip" class:win={g.win} title="{champ(g.me.championId)} · {g.win ? 'Win' : 'Loss'}"></span>{/each}
                    </div>
                {:else}
                    <span class="record muted">0 games</span>
                    <span class="tile-sub">Nothing played today yet.</span>
                {/if}
                {#if hint}<p class="tip"><Lightbulb size={14} aria-hidden="true" />{hint}</p>{/if}
            </div>
        </div>

        {#if showDodge}
            <section class="section">
                <div class="section-head">
                    <h3>Dodge timer · {dodge.current.name}</h3>
                    <a class="link" href="/features/DodgeTimer">Dodge timer <ArrowRight size={14} aria-hidden="true" /></a>
                </div>
                <DodgeCard dodges={myDodges} now={nowMs} compact />
            </section>
        {/if}

        <section class="section">
            <div class="section-head">
                <h3>Worth reviewing from the last game</h3>
                {#if lastMistakes.length}<span class="muted small">{lastMistakes.length} moment{lastMistakes.length === 1 ? "" : "s"}</span>{/if}
            </div>
            {#if !last}
                <div class="empty inline"><div class="empty-icon"><Crosshair size={16} /></div><p>Play a game to see its mistakes here.</p></div>
            {:else if !hasTimeline(last)}
                <div class="empty inline"><div class="empty-icon"><Timer size={16} /></div><p>The timeline isn't in yet; it fills in shortly after the game.</p></div>
            {:else if !lastMistakes.length}
                <div class="empty inline"><div class="empty-icon"><Trophy size={16} /></div><p>Nothing stood out in the timeline. Nice.</p></div>
            {:else}
                <ul class="rows">
                    {#each lastMistakes as m}
                        <li class="list-row">
                            <span class="row-time">{clock(m.tMs)}</span>
                            <div class="row-main">
                                <span class="row-title">{MISTAKES[m.kind].label}</span>
                                <span class="row-meta">{m.text}</span>
                            </div>
                            <span class="cluster">
                                <ReviewButton gameId={last.gameId} t={m.tMs / 1000 - 10} kind="btn-sm row-action" />
                                {#if lastVideo}
                                    <button class="btn btn-sm row-action" on:click={() => watch(last, m.tMs)}>
                                        <Play size={14} aria-hidden="true" />Watch
                                    </button>
                                {/if}
                            </span>
                        </li>
                    {/each}
                </ul>
            {/if}
        </section>

        <section class="section">
            <div class="section-head">
                <h3>Recent videos</h3>
                <a class="link" href="/videos">All videos <ArrowRight size={14} aria-hidden="true" /></a>
            </div>
            {#if recent.length}
                <ul class="rows">
                    {#each recent as r}
                        {@const res = resultOf(r)}
                        <li class="list-row" class:win={res === "win"} class:loss={res === "loss"}>
                            <span class="row-lead"><Clapperboard size={16} strokeWidth={1.75} aria-hidden="true" /></span>
                            <div class="row-main">
                                <span class="row-title">
                                    {#if r.info?.champion}{r.info.champion}{#if opponentOf(r)} <span class="muted vs">vs</span> {opponentOf(r)}{/if}{:else}{r.title || r.name}{/if}
                                </span>
                                <span class="row-meta">{ago(playedAt(r))}</span>
                            </div>
                            <span class="cluster">
                                <ReviewButton gameId={r.info?.gameId} video={r.path} kind="btn-sm row-action" />
                                <button class="btn btn-sm row-action" on:click={() => (playing = { path: r.path, start: 0, title: r.title || r.name, chapters: r.info?.chapters ?? [] })}>
                                    <Play size={14} aria-hidden="true" />Play
                                </button>
                            </span>
                        </li>
                    {/each}
                </ul>
            {:else}
                <div class="empty inline">
                    <div class="empty-icon"><CircleDot size={16} /></div>
                    <p>No recordings yet. <a href="/features/Recorder">Turn on the Recorder</a> and your next game is saved here.</p>
                </div>
            {/if}
        </section>

        <section class="section">
            <div class="section-head">
                <h3>Running</h3>
                <a class="link" href="/features">All features <ArrowRight size={14} aria-hidden="true" /></a>
            </div>
            <div class="cluster">
                {#each toggles as t}
                    <a class="chip feature" class:off={!on(featureOf(t))} href={t.href}>
                        <span class="dot" class:on={on(featureOf(t))}></span>{t.label}
                    </a>
                {/each}
            </div>
        </section>
    {/if}
</div>

{#if playing}
    <VideoPlayer info={playing.info} gameId={playing.gameId} path={playing.path} start={playing.start} title={playing.title} chapters={playing.chapters}
                 on:close={() => (playing = null)} />
{/if}

<style>
    .due {
        align-items: center;
    }
    .due span {
        flex: 1;
    }
    .today {
        justify-content: flex-start;
    }
    .tip {
        display: flex;
        gap: var(--sp-2);
        align-items: flex-start;
        margin: var(--sp-3) 0 0;
        padding-top: var(--sp-3);
        border-top: 1px solid var(--border);
        font-size: var(--fs-sm);
        color: var(--text);
    }
    .tip :global(svg) {
        color: var(--accent);
        flex-shrink: 0;
        margin-top: 2px;
    }
    .small {
        font-size: var(--fs-sm);
    }
    .vs {
        font-weight: 500;
        margin: 0 2px;
    }
    .feature {
        color: var(--text);
    }
    .feature.off {
        color: var(--text-muted);
    }
    .feature:hover {
        border-color: var(--border-strong);
        background: var(--surface-3);
    }
    @media (max-width: 900px) {
        .grid-2 {
            grid-template-columns: 1fr;
        }
    }
</style>
