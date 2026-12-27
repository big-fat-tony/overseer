<script>
    // Whole-game numbers: win rate, end-of-game stats, rank and MMR, recent games.
    import ReviewButton from "$lib/components/review/ReviewButton.svelte"
    import { ChartColumn, Trash2, TrendingUp } from "@lucide/svelte"
    import LineChart from "./LineChart.svelte"
    import {
        METRICS, MMR_WINDOW, MMR_FACTOR, queueName, metricValues, rollingMean, cumulativeMean,
        linearTrend, linearFit, trendSeries, mean, rankSeries, rankLabel, rankTicks, POSITIONS,
    } from "$lib/stats/compute.js"
    import { C1, C2, C3, ROLLING, date, pct, signed, num, trendText } from "$lib/stats/format.js"

    /** @type {any[]} filtered games, oldest first */
    export let games = []
    /** @type {any[]} every recorded game */
    export let records = []
    export let last = "all"
    export let champ = (/** @type {number} */ id) => `#${id}`
    export let remove = (/** @type {number} */ gameId) => {}

    let metric = "cs"
    let perMinute = false
    let rankQueue = 420

    $: title = (i) => {
        const g = games[i]
        return g ? `Game ${i + 1} · ${date(g.playedAt)} · ${champ(g.me.championId)} · ${g.win ? "Win" : "Loss"}` : ""
    }

    // Win rate
    $: outcomes = games.map((g) => (g.win ? 100 : 0))
    $: winSeries = [
        { name: "Cumulative", color: C1, kind: "line", values: cumulativeMean(outcomes) },
        { name: `Last ${ROLLING} games`, color: C2, kind: "line", values: rollingMean(outcomes, ROLLING) },
        {
            name: "Trend",
            color: C3,
            kind: "dashed",
            values: linearTrend(outcomes).map((v) => (v == null ? null : Math.max(0, Math.min(100, v)))),
        },
    ]
    $: wins = games.filter((g) => g.win).length
    $: trendValues = winSeries[2].values
    $: trendDelta = games.length >= 2 ? trendValues[trendValues.length - 1] - trendValues[0] : null

    // Per-game stat
    $: m = METRICS[metric]
    $: values = metricValues(games, metric, perMinute)
    $: statDigits = metric === "kda" ? 2 : perMinute && m.perMinute && !metric.startsWith("gold") ? 1 : 0
    $: statFormat = (v) => (m.diverging ? signed(v, statDigits) : v.toFixed(statDigits))
    $: statSeries = [
        { name: "Each game", color: C1, kind: "dots", values },
        { name: `Average of last ${ROLLING}`, color: C2, kind: "line", values: rollingMean(values, ROLLING) },
        trendSeries(values, C3),
    ]
    $: statFit = linearFit(values)
    $: withOpponent = games.filter((g) => g.opponent).length

    // Tiles
    $: avg = (k) => mean(metricValues(games, k, false))
    $: csPerMin = mean(metricValues(games, "cs", true))
    $: goldDiff = mean(metricValues(games, "goldDiff", false))

    // Rank and MMR
    $: rankRows = rankSeries(records, rankQueue)
    $: rankShown = last === "all" ? rankRows : rankRows.slice(-Number(last))
    $: rankValues = rankShown.flatMap((r) => [r.rank, r.mmr]).filter((v) => v != null)
    $: rankDomain = rankValues.length
        ? [Math.min(...rankValues) - 30, Math.max(...rankValues) + 30]
        : null
    $: rankChart = [
        { name: "Rank", color: C1, kind: "line", values: rankShown.map((r) => r.rank) },
        { name: "MMR guess", color: C2, kind: "dashed", values: rankShown.map((r) => r.mmr) },
        trendSeries(rankShown.map((r) => r.rank), C3, "Rank trend"),
    ]
    $: rankFit = linearFit(rankShown.map((r) => r.rank))
    $: latestRank = rankShown[rankShown.length - 1]
    $: lpNet = rankShown.reduce((a, r) => a + r.game.lp.delta, 0)
    $: rankTitle = (i) => {
        const r = rankShown[i]
        return r ? `${date(r.game.playedAt)} · ${champ(r.game.me.championId)} · ${signed(r.game.lp.delta)} LP` : ""
    }

    $: recent = [...games].reverse().slice(0, 25)
</script>

{#if !games.length}
    <div class="empty">
        <div class="empty-icon"><ChartColumn size={28} strokeWidth={1.5} aria-hidden="true" /></div>
        <div class="empty-title">No games match these filters</div>
        <p>Widen the queue, position or game count above.</p>
    </div>
{:else}
    <div class="tiles">
        <div class="tile">
            <span class="tile-label">Games</span>
            <span class="tile-value">{games.length}</span>
            <span class="tile-sub"><span class="win-text">{wins}W</span> <span class="loss-text">{games.length - wins}L</span></span>
        </div>
        <div class="tile">
            <span class="tile-label">Win rate</span>
            <span class="tile-value">{pct((wins / games.length) * 100)}</span>
            <span class="tile-sub">
                {#if trendDelta != null}trend {signed(trendDelta)} pts over these games{/if}
            </span>
        </div>
        <div class="tile">
            <span class="tile-label">K / D / A</span>
            <span class="tile-value small-value">{num(avg("kills"))} / {num(avg("deaths"))} / {num(avg("assists"))}</span>
            <span class="tile-sub">KDA {num(avg("kda"), 2)}</span>
        </div>
        <div class="tile">
            <span class="tile-label">CS</span>
            <span class="tile-value">{num(avg("cs"), 0)}</span>
            <span class="tile-sub">{num(csPerMin)} per minute</span>
        </div>
        <div class="tile">
            <span class="tile-label">Gold vs opponent</span>
            <span class="tile-value">{goldDiff == null ? "–" : signed(goldDiff)}</span>
            <span class="tile-sub">{withOpponent} of {games.length} games with a known opponent</span>
        </div>
    </div>

    <section class="section">
        <div class="section-head"><h3>Win rate</h3></div>
        <LineChart series={winSeries} yDomain={[0, 100]} yTicks={() => [0, 25, 50, 75, 100]}
                   yFormat={pct} tooltipTitle={title} />
    </section>

    <section class="section">
        <div class="section-head">
            <h3>{m.label}{perMinute && m.perMinute ? " per minute" : ""}</h3>
            <label class="check small">
                <input type="checkbox" bind:checked={perMinute} />
                Per minute
            </label>
        </div>
        <div class="segmented metrics">
            {#each Object.entries(METRICS) as [key, def]}
                <button class:active={metric === key} aria-pressed={metric === key}
                        on:click={() => (metric = key)}>{def.label}</button>
            {/each}
        </div>
        {#if m.diverging && !values.some((v) => v != null)}
            <p class="muted">
                No opponent known for these games. The opponent is the enemy in the same position,
                which is known for games recorded live in ranked and draft queues.
            </p>
        {:else}
            {#if statFit}
                <p class="muted small">Average {statFormat(mean(values))}, {trendText(statFit, (v) => signed(v, statDigits || 1))}</p>
            {/if}
            <LineChart series={statSeries} yFormat={statFormat} zeroLine={m.diverging} tooltipTitle={title} />
            {#if m.diverging}
                <p class="muted small">
                    Above zero: you ended ahead of the enemy in your position. {withOpponent} of
                    {games.length} games have a known opponent.
                </p>
            {/if}
        {/if}
    </section>
{/if}

<section class="section">
    <div class="section-head">
        <h3>Rank and MMR guess</h3>
        <div class="segmented">
            <button class:active={rankQueue === 420} aria-pressed={rankQueue === 420} on:click={() => (rankQueue = 420)}>Solo/Duo</button>
            <button class:active={rankQueue === 440} aria-pressed={rankQueue === 440} on:click={() => (rankQueue = 440)}>Flex</button>
        </div>
    </div>
    {#if !rankShown.length}
        <div class="empty inline">
            <div class="empty-icon"><TrendingUp size={16} aria-hidden="true" /></div>
            <p>
                No {queueName(rankQueue)} games with an LP change yet. LP is read before and after each
                game while Match Stats is on; imported games have none.
            </p>
        </div>
    {:else}
        <div class="tiles">
            <div class="tile">
                <span class="tile-label">Rank now</span>
                <span class="tile-value small-value">{rankLabel(latestRank.rank)}</span>
                <span class="tile-sub"><span class:pos={lpNet > 0} class:neg={lpNet < 0}>{signed(lpNet)} LP</span> over {rankShown.length} games</span>
            </div>
            <div class="tile">
                <span class="tile-label">MMR guess</span>
                <span class="tile-value small-value">{rankLabel(latestRank.mmr, false)}</span>
                <span class="tile-sub">
                    {signed(latestRank.mmr - latestRank.rank)} LP from rank
                </span>
            </div>
            <div class="tile">
                <span class="tile-label">LP per win / loss</span>
                <span class="tile-value small-value">
                    <span class="win-text">+{num(latestRank.avgGain, 0)}</span> / <span class="loss-text">−{num(latestRank.avgLoss, 0)}</span>
                </span>
                <span class="tile-sub">last {MMR_WINDOW} games</span>
            </div>
        </div>
        {#if rankFit}
            <p class="muted small">Rank {trendText(rankFit, (v) => `${signed(v, 0)} LP`)}</p>
        {/if}
        <LineChart series={rankChart} yDomain={rankDomain} left={92}
                   yTicks={(lo, hi) => rankTicks(lo, hi)} yFormat={(v) => rankLabel(v, false)}
                   tooltipTitle={rankTitle} />
        <p class="muted small">
            The guess is rank + {MMR_FACTOR} × (average LP won − average LP lost) over the last
            {MMR_WINDOW} games: wins paying more than losses cost means your hidden MMR sits above your
            rank. It is an estimate; Riot does not show MMR.
        </p>
    {/if}
</section>

{#if games.length}
    <section class="section">
        <div class="section-head"><h3>Recent games</h3></div>
        <div class="table-wrap">
            <table class="table">
                <thead>
                <tr>
                    <th>Date</th><th>Queue</th><th>Position</th><th>Champion</th><th>Result</th>
                    <th class="num">K / D / A</th><th class="num">CS</th><th class="num">Gold</th>
                    <th class="num">vs opp.</th><th class="num">LP</th><th><span class="sr-only">Actions</span></th>
                </tr>
                </thead>
                <tbody>
                {#each recent as g (g.gameId)}
                    {@const gd = g.opponent ? g.me.gold - g.opponent.gold : null}
                    <tr>
                        <td class="muted">{date(g.playedAt)}</td>
                        <td>{queueName(g.queueId)}</td>
                        <td>{g.position ? POSITIONS[g.position] : "–"}</td>
                        <td>
                            {champ(g.me.championId)}
                            {#if g.opponent}<span class="muted"> vs {champ(g.opponent.championId)}</span>{/if}
                        </td>
                        <td><span class="result" class:win-text={g.win} class:loss-text={!g.win}>{g.win ? "Win" : "Loss"}</span></td>
                        <td class="num">{g.me.kills} / {g.me.deaths} / {g.me.assists}</td>
                        <td class="num">{g.me.cs}</td>
                        <td class="num">{g.me.gold.toLocaleString()}</td>
                        <td class="num" class:pos={gd > 0} class:neg={gd < 0}>{gd == null ? "–" : signed(gd)}</td>
                        <td class="num" class:pos={g.lp?.delta > 0} class:neg={g.lp?.delta < 0}>{g.lp ? signed(g.lp.delta) : "–"}</td>
                        <td class="action">
                            <ReviewButton gameId={g.gameId} />
                            <button class="btn btn-ghost btn-icon btn-sm" title="Remove this game from the stats"
                                    aria-label="Remove this game from the stats"
                                    on:click={() => remove(g.gameId)}><Trash2 size={14} strokeWidth={2} aria-hidden="true" /></button>
                        </td>
                    </tr>
                {/each}
                </tbody>
            </table>
        </div>
    </section>
{/if}

<style>
    .tiles {
        grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    }
    /* long values (rank names, K / D / A) one step down so they fit a tile */
    .tile-value.small-value {
        font-size: var(--fs-h2);
        line-height: 1.2;
    }
    .section > p {
        margin: 0;
    }
    .metrics {
        flex-wrap: wrap;
        align-self: flex-start;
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
    .action {
        width: 1%;
        text-align: right;
        padding-top: 0;
        padding-bottom: 0;
    }
    .action .btn {
        opacity: 0.6;
    }
    tr:hover .action .btn,
    .action .btn:focus-visible {
        opacity: 1;
    }
</style>
