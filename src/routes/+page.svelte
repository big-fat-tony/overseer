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
    import DodgeCard from "$lib/components/dodge/DodgeCard.svelte"
    import { dodgeTimerStatus } from "$lib/commands.js"
    import { dodgeStatus } from "$lib/dodge/penalty.js"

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

    $: recent = [...recordings].filter((r) => r.exists && !r.recording).sort((a, b) => playedAt(b) - playedAt(a)).slice(0, 4)

    $: toggles = NAV.flatMap((s) => s.items).filter((i) => i.feature && !i.feature.endsWith("Log"))
    const featureOf = (/** @type {any} */ t) => /** @type {string} */ (t.feature)
    $: on = (/** @type {string} */ id) => $features.find((f) => f.id === id)?.enabled

    function openMistakes() {
        const view = JSON.parse(localStorage.getItem("matchStats.view") ?? "{}")
        localStorage.setItem("matchStats.view", JSON.stringify({ ...view, tab: "mistakes" }))
    }

    function watch(/** @type {any} */ g, /** @type {number} */ tMs) {
        if (!lastVideo) return
        playing = { path: lastVideo.path, start: videoTime(lastVideo, tMs), title: lastVideo.title, chapters: lastVideo.info?.chapters ?? [] }
    }

    const kda = (/** @type {any} */ p) => `${p.kills}/${p.deaths}/${p.assists}`
    const ago = (/** @type {number} */ ms) => {
        const m = Math.round((Date.now() - ms) / 60000)
        if (m < 60) return `${m} min ago`
        if (m < 60 * 24) return `${Math.round(m / 60)} h ago`
        return new Date(ms).toLocaleDateString(undefined, { day: "numeric", month: "short" })
    }
</script>

<div class="home">
    {#if !loaded}
        <p class="muted">Loading…</p>
    {:else}
        <div class="grid">
            <section class="card last" class:win={last?.win} class:loss={last && !last.win}>
                <h3>Last game</h3>
                {#if last}
                    <div class="matchup">
                        <span class="champ">{champ(last.me.championId)}</span>
                        {#if last.opponent}<span class="vs">vs</span><span class="champ">{champ(last.opponent.championId)}</span>{/if}
                    </div>
                    <div class="line">
                        <span class="result">{last.win ? "Victory" : "Defeat"}</span>
                        <span>{kda(last.me)}</span>
                        <span>{last.me.cs} CS</span>
                        {#if last.lp}<span class:pos={last.lp.delta > 0} class:neg={last.lp.delta < 0}>{last.lp.delta > 0 ? "+" : ""}{last.lp.delta} LP</span>{/if}
                        <span class="muted">{ago(last.playedAt)}</span>
                    </div>
                    <div class="actions">
                        {#if lastVideo}<button on:click={() => (playing = { path: lastVideo.path, start: 0, title: lastVideo.title, chapters: lastVideo.info?.chapters ?? [] })}>Watch</button>{/if}
                        <a class="button ghost" href="/features/MatchStats" on:click={openMistakes}>Review in Match Stats</a>
                    </div>
                {:else}
                    <p class="muted">No games recorded yet. Turn on Match Stats and play one.</p>
                {/if}
            </section>

            <section class="card">
                <h3>Today</h3>
                {#if today.length}
                    <div class="big">{todayWins}W {today.length - todayWins}L</div>
                    <p class="muted small">
                        {today.length} game{today.length === 1 ? "" : "s"} this session
                        {#if todayLp}· <span class:pos={todayLp > 0} class:neg={todayLp < 0}>{todayLp > 0 ? "+" : ""}{todayLp} LP</span>{/if}
                    </p>
                    <div class="streak">
                        {#each today as g}<span class="pip" class:win={g.win} title="{champ(g.me.championId)} · {g.win ? 'Win' : 'Loss'}"></span>{/each}
                    </div>
                {:else}
                    <p class="muted">No games yet today.</p>
                {/if}
                {#if hint}<p class="hint">{hint}</p>{/if}
            </section>

            {#if showDodge}
                <section class="card wide">
                    <h3><a href="/features/DodgeTimer">Dodge timer</a> · {dodge.current.name}</h3>
                    <DodgeCard dodges={myDodges} now={nowMs} compact />
                </section>
            {/if}

            <section class="card wide">
                <h3>Worth reviewing from the last game</h3>
                {#if !last}
                    <p class="muted">–</p>
                {:else if !hasTimeline(last)}
                    <p class="muted">Its timeline isn't in yet; it's filled in by itself shortly after the game.</p>
                {:else if !lastMistakes.length}
                    <p class="muted">Nothing stood out in the timeline. Nice.</p>
                {:else}
                    <ul class="moments">
                        {#each lastMistakes as m}
                            <li>
                                <span class="t">{clock(m.tMs)}</span>
                                <span>{MISTAKES[m.kind].label}</span>
                                <span class="muted">{m.text}</span>
                                {#if lastVideo}<button class="small-btn" on:click={() => watch(last, m.tMs)}>Watch ▶</button>{/if}
                            </li>
                        {/each}
                    </ul>
                {/if}
            </section>

            <section class="card wide">
                <div class="head"><h3>Recent videos</h3><a href="/videos">All videos →</a></div>
                {#if recent.length}
                    <ul class="videos">
                        {#each recent as r}
                            {@const res = resultOf(r)}
                            <li>
                                <span class="bar" class:win={res === "win"} class:loss={res === "loss"}></span>
                                <span class="name">
                                    {#if r.info?.champion}<b>{r.info.champion}</b>{#if opponentOf(r)} <span class="muted">vs</span> {opponentOf(r)}{/if}{:else}{r.title || r.name}{/if}
                                </span>
                                <span class="muted small">{ago(playedAt(r))}</span>
                                <button class="small-btn" on:click={() => (playing = { path: r.path, start: 0, title: r.title || r.name, chapters: r.info?.chapters ?? [] })}>Play</button>
                            </li>
                        {/each}
                    </ul>
                {:else}
                    <p class="muted">No recordings yet. Turn on the Recorder.</p>
                {/if}
            </section>

            <section class="card wide">
                <div class="head"><h3>Running</h3><a href="/features">All features →</a></div>
                <div class="toggles">
                    {#each toggles as t}
                        <a class="toggle" class:enabled={on(featureOf(t))} href={t.href}>
                            <span class="dot"></span>{t.label}
                        </a>
                    {/each}
                </div>
            </section>
        </div>
    {/if}
</div>

{#if playing}
    <VideoPlayer path={playing.path} start={playing.start} title={playing.title} chapters={playing.chapters}
                 on:close={() => (playing = null)} />
{/if}

<style>
    .grid {
        display: grid;
        grid-template-columns: 2fr 1fr;
        gap: 16px;
    }
    .wide {
        grid-column: 1 / -1;
    }
    .card {
        background: var(--surface);
        border: 1px solid var(--border);
        border-radius: var(--radius);
        padding: 16px 18px;
    }
    h3 {
        margin: 0 0 10px;
        font-size: 0.8rem;
        text-transform: uppercase;
        letter-spacing: 1px;
        color: var(--text-muted);
    }
    .last {
        border-left: 4px solid var(--border-strong);
    }
    .last.win {
        border-left-color: #2f9e6e;
    }
    .last.loss {
        border-left-color: #d0505a;
    }
    .matchup {
        display: flex;
        gap: 10px;
        align-items: baseline;
        font-size: 1.6rem;
        font-weight: 700;
    }
    .vs {
        font-size: 1rem;
        color: var(--text-muted);
        font-weight: 400;
    }
    .line {
        display: flex;
        gap: 14px;
        flex-wrap: wrap;
        margin: 6px 0 12px;
    }
    .win .result {
        color: #2f9e6e;
        font-weight: 700;
    }
    .loss .result {
        color: #d0505a;
        font-weight: 700;
    }
    .pos {
        color: #2f9e6e;
    }
    .neg {
        color: #d0505a;
    }
    .actions {
        display: flex;
        gap: 8px;
        align-items: center;
    }
    .button {
        display: inline-block;
        padding: 5px 12px;
        border: 1px solid var(--border-strong);
        border-radius: 6px;
        color: var(--text);
    }
    .big {
        font-size: 1.8rem;
        font-weight: 700;
    }
    .streak {
        display: flex;
        gap: 4px;
        flex-wrap: wrap;
    }
    .pip {
        width: 14px;
        height: 14px;
        border-radius: 3px;
        background: #d0505a;
    }
    .pip.win {
        background: #2f9e6e;
    }
    .hint {
        margin: 12px 0 0;
        font-size: 0.88rem;
        color: var(--accent-glow);
    }
    .moments,
    .videos {
        list-style: none;
        margin: 0;
        padding: 0;
        display: flex;
        flex-direction: column;
        gap: 6px;
    }
    .moments li {
        display: grid;
        grid-template-columns: 50px 220px 1fr auto;
        gap: 10px;
        align-items: center;
    }
    .t {
        font-variant-numeric: tabular-nums;
        font-weight: 600;
    }
    .videos li {
        display: grid;
        grid-template-columns: 4px 1fr auto auto;
        gap: 12px;
        align-items: center;
    }
    .videos .bar {
        align-self: stretch;
        border-radius: 2px;
        background: var(--border-strong);
    }
    .videos .bar.win {
        background: #2f9e6e;
    }
    .videos .bar.loss {
        background: #d0505a;
    }
    .small-btn {
        font-size: 0.8rem;
        padding: 2px 10px;
    }
    .head {
        display: flex;
        justify-content: space-between;
        align-items: baseline;
    }
    .toggles {
        display: flex;
        flex-wrap: wrap;
        gap: 8px;
    }
    .toggle {
        display: flex;
        align-items: center;
        gap: 6px;
        padding: 4px 12px;
        border: 1px solid var(--border);
        border-radius: 999px;
        color: var(--text-muted);
        font-size: 0.85rem;
    }
    .toggle.enabled {
        color: var(--text);
        border-color: rgba(47, 158, 110, 0.5);
    }
    .toggle .dot {
        width: 7px;
        height: 7px;
        border-radius: 50%;
        background: var(--border-strong);
    }
    .toggle.enabled .dot {
        background: #2f9e6e;
    }
    .muted {
        color: var(--text-muted);
    }
    .small {
        font-size: 0.85rem;
    }
    @media (max-width: 900px) {
        .grid {
            grid-template-columns: 1fr;
        }
    }
</style>
