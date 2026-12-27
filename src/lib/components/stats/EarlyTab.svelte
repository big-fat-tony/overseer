<script>
    import ReviewButton from "$lib/components/review/ReviewButton.svelte"
    import { ChartColumn } from "@lucide/svelte"
    import LineChart from "./LineChart.svelte"
    import MetricChart from "./MetricChart.svelte"
    import { mean } from "$lib/stats/compute.js"
    import {
        phaseStats, phaseMetrics, firstDeath, diffAt, duoGoldDiffAt, frameAt, curve, hasOpponent, hasDuo,
    } from "$lib/stats/phases.js"
    import { C1, C2, C3, date, signed, num, clock, minutesClock } from "$lib/stats/format.js"

    /** @type {any[]} games with a timeline, oldest first */
    export let games = []
    export let champ = (/** @type {number} */ id) => `#${id}`
    export let earlyEnd = 14

    let curveField = "gold"

    $: stats = new Map(games.map((g) => [g, phaseStats(g, 0, earlyEnd)]))
    $: metrics = phaseMetrics({ earlyEnd }).early
    $: laned = games.filter(hasOpponent)
    $: bot = games.some(hasDuo)

    const avgOf = (list, f) => mean(list.map(f))
    $: cs10 = avgOf(games, (g) => frameAt(g, "me", 10)?.cs ?? null)
    $: csd10 = avgOf(laned, (g) => diffAt(g, "cs", 10))
    $: gdEndList = laned.map((g) => diffAt(g, "gold", earlyEnd)).filter((v) => v != null)
    $: gdEnd = mean(gdEndList)
    $: aheadShare = gdEndList.length ? gdEndList.filter((v) => v > 0).length / gdEndList.length : null
    $: xpdEnd = avgOf(laned, (g) => diffAt(g, "xp", earlyEnd))
    $: duoEnd = avgOf(games, (g) => duoGoldDiffAt(g, earlyEnd))
    $: deathsList = games.map((g) => stats.get(g)?.deaths).filter((v) => v != null)
    $: deaths = mean(deathsList)
    $: deathless = deathsList.length ? deathsList.filter((d) => d === 0).length / deathsList.length : null
    $: firsts = games.map(firstDeath).filter(Boolean)
    $: firstMedian = median(firsts.map((f) => f.minutes))
    $: soloShare = firsts.length ? firsts.filter((f) => f.participants === 1).length / firsts.length : null

    function median(xs) {
        if (!xs.length) return null
        const s = [...xs].sort((a, b) => a - b)
        const mid = Math.floor(s.length / 2)
        return s.length % 2 ? s[mid] : (s[mid - 1] + s[mid]) / 2
    }

    const CURVES = { gold: "Gold", cs: "CS", xp: "XP" }
    $: at = (g, m) => diffAt(g, curveField, m)
    $: curveSeries = [
        { name: "All games", color: C1, kind: "line", values: curve(laned, earlyEnd, at) },
        { name: "Wins", color: C3, kind: "dashed", values: curve(laned.filter((g) => g.win), earlyEnd, at) },
        { name: "Losses", color: C2, kind: "dashed", values: curve(laned.filter((g) => !g.win), earlyEnd, at) },
    ]

    $: recent = [...games].reverse().slice(0, 30)
    const share = (v) => (v == null ? "–" : `${Math.round(v * 100)}%`)
</script>

{#if !games.length}
    <div class="empty">
        <div class="empty-icon"><ChartColumn size={28} strokeWidth={1.5} aria-hidden="true" /></div>
        <div class="empty-title">No games with a timeline</div>
        <p>None match these filters. Press <b>Import recent games</b> to read timelines
            from the client's match history.</p>
    </div>
{:else}
    <div class="tiles">
        <div class="tile">
            <span class="tile-label">CS at 10</span>
            <span class="tile-value">{num(cs10, 0)}</span>
            <span class="tile-sub">{signed(csd10, 1)} vs opponent</span>
        </div>
        <div class="tile">
            <span class="tile-label">Gold diff at {earlyEnd}</span>
            <span class="tile-value">{signed(gdEnd)}</span>
            <span class="tile-sub">ahead in {share(aheadShare)} of games</span>
        </div>
        <div class="tile">
            <span class="tile-label">XP diff at {earlyEnd}</span>
            <span class="tile-value">{signed(xpdEnd)}</span>
            <span class="tile-sub">vs opponent</span>
        </div>
        {#if bot}
            <div class="tile">
                <span class="tile-label">2v2 gold at {earlyEnd}</span>
                <span class="tile-value">{signed(duoEnd)}</span>
                <span class="tile-sub">you + support vs their duo</span>
            </div>
        {/if}
        <div class="tile">
            <span class="tile-label">Deaths before {earlyEnd}</span>
            <span class="tile-value">{num(deaths)}</span>
            <span class="tile-sub">none in {share(deathless)} of games</span>
        </div>
        <div class="tile">
            <span class="tile-label">First death</span>
            <span class="tile-value">{minutesClock(firstMedian)}</span>
            <span class="tile-sub">median · {share(soloShare)} solo</span>
        </div>
    </div>

    <section class="section">
        <div class="section-head">
            <h3>{CURVES[curveField]} lead by minute</h3>
            <div class="segmented">
                {#each Object.entries(CURVES) as [key, label]}
                    <button class:active={curveField === key} aria-pressed={curveField === key}
                            on:click={() => (curveField = key)}>{label}</button>
                {/each}
            </div>
        </div>
        <p class="muted small">
            Average difference to your opponent at each minute of the early game, over {laned.length}
            game{laned.length === 1 ? "" : "s"}. Where Wins and Losses split is where your lanes are decided.
        </p>
        <LineChart series={curveSeries} zeroLine yFormat={(v) => signed(v)}
                   xLabel={(i) => `${i}`} tooltipTitle={(i) => `Minute ${i}`} />
    </section>

    <section class="section">
        <div class="section-head"><h3>Early game per game</h3></div>
        <MetricChart {games} {metrics} {champ} statsFor={(g) => stats.get(g)} showBotOnly={bot} />
    </section>

    <section class="section">
        <div class="section-head"><h3>Review: until the first death</h3></div>
        <p class="muted small">
            The lane up to your first death, newest game first. "Then" is the start of the minute
            you died in. How: Solo is one enemy, 2v1 two, Executed is a tower, minions or a monster.
        </p>
        <div class="table-wrap">
            <table class="table">
                <thead>
                <tr>
                    <th>Date</th><th>Matchup</th><th>Result</th>
                    <th class="num">First death</th><th>How</th>
                    <th class="num">CS diff then</th><th class="num">Gold diff then</th>
                    <th class="num">CS diff 10</th><th class="num">Gold diff {earlyEnd}</th>
                    <th class="num">Deaths &lt; {earlyEnd}</th>
                    <th><span class="sr-only">Actions</span></th>
                </tr>
                </thead>
                <tbody>
                {#each recent as g (g.gameId)}
                    {@const f = firstDeath(g)}
                    {@const early = f && f.minutes < earlyEnd}
                    <tr>
                        <td class="muted">{date(g.playedAt)}</td>
                        <td>
                            {champ(g.me.championId)}
                            {#if g.opponent}<span class="muted"> vs {champ(g.opponent.championId)}</span>{/if}
                        </td>
                        <td><span class="result" class:win-text={g.win} class:loss-text={!g.win}>{g.win ? "Win" : "Loss"}</span></td>
                        <td class="num" class:early>{f ? clock(f.tMs) : "none"}</td>
                        <td>{f ? f.kind : "–"}</td>
                        <td class="num">{f ? signed(f.csDiff) : "–"}</td>
                        <td class="num">{f ? signed(f.goldDiff) : "–"}</td>
                        <td class="num">{signed(diffAt(g, "cs", 10))}</td>
                        <td class="num">{signed(diffAt(g, "gold", earlyEnd))}</td>
                        <td class="num">{stats.get(g)?.deaths ?? "–"}</td>
                        <td class="action"><ReviewButton gameId={g.gameId} /></td>
                    </tr>
                {/each}
                </tbody>
            </table>
        </div>
    </section>
{/if}

<style>
    .tiles {
        grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
    }
    .section > p {
        margin: 0;
    }
    .table-wrap {
        overflow-x: auto;
    }
    .table td {
        white-space: nowrap;
    }
    .result {
        font-weight: 600;
    }
    /* died before the early game ended */
    .early {
        color: var(--neg);
        font-weight: 600;
    }
</style>
