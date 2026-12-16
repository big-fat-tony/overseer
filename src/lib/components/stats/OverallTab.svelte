<script>
    // Whole-game numbers: win rate, end-of-game stats, rank and MMR, recent games.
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
    <div class="card empty"><p>No games match these filters.</p></div>
{:else}
    <div class="tiles">
        <div class="tile">
            <span class="tile-label">Games</span>
            <span class="tile-value">{games.length}</span>
            <span class="tile-sub">{wins}W {games.length - wins}L</span>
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
            <span class="tile-value">{num(avg("kills"))} / {num(avg("deaths"))} / {num(avg("assists"))}</span>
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

    <section class="card">
        <h3>Win rate</h3>
        <LineChart series={winSeries} yDomain={[0, 100]} yTicks={() => [0, 25, 50, 75, 100]}
                   yFormat={pct} tooltipTitle={title} />
    </section>

    <section class="card">
        <div class="card-head">
            <h3>{m.label}{perMinute && m.perMinute ? " per minute" : ""}</h3>
            <label class="check">
                <input type="checkbox" bind:checked={perMinute} />
                Per minute
            </label>
        </div>
        <div class="segmented">
            {#each Object.entries(METRICS) as [key, def]}
                <button class:selected={metric === key} on:click={() => (metric = key)}>{def.label}</button>
            {/each}
        </div>
        {#if m.diverging && !values.some((v) => v != null)}
            <p class="muted">
                No opponent known for these games. The opponent is the enemy in the same position,
                which is known for games recorded live in ranked and draft queues.
            </p>
        {:else}
            {#if statFit}
                <p class="muted small trend">Average {statFormat(mean(values))}, {trendText(statFit, (v) => signed(v, statDigits || 1))}</p>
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

<section class="card">
    <div class="card-head">
        <h3>Rank and MMR guess</h3>
        <div class="segmented">
            <button class:selected={rankQueue === 420} on:click={() => (rankQueue = 420)}>Solo/Duo</button>
            <button class:selected={rankQueue === 440} on:click={() => (rankQueue = 440)}>Flex</button>
        </div>
    </div>
    {#if !rankShown.length}
        <p class="muted">
            No {queueName(rankQueue)} games with an LP change yet. LP is read before and after each
            game while Match Stats is on; imported games have none.
        </p>
    {:else}
        <div class="tiles inline">
            <div class="tile">
                <span class="tile-label">Rank now</span>
                <span class="tile-value small-value">{rankLabel(latestRank.rank)}</span>
                <span class="tile-sub">{signed(lpNet)} LP over {rankShown.length} games</span>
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
                    +{num(latestRank.avgGain, 0)} / −{num(latestRank.avgLoss, 0)}
                </span>
                <span class="tile-sub">last {MMR_WINDOW} games</span>
            </div>
        </div>
        {#if rankFit}
            <p class="muted small trend">Rank {trendText(rankFit, (v) => `${signed(v, 0)} LP`)}</p>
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
    <section class="card">
        <h3>Recent games</h3>
        <div class="table-wrap">
            <table>
                <thead>
                <tr>
                    <th>Date</th><th>Queue</th><th>Position</th><th>Champion</th><th>Result</th>
                    <th class="n">K / D / A</th><th class="n">CS</th><th class="n">Gold</th>
                    <th class="n">vs opp.</th><th class="n">LP</th><th></th>
                </tr>
                </thead>
                <tbody>
                {#each recent as g (g.gameId)}
                    <tr>
                        <td>{date(g.playedAt)}</td>
                        <td>{queueName(g.queueId)}</td>
                        <td>{g.position ? POSITIONS[g.position] : "–"}</td>
                        <td>
                            {champ(g.me.championId)}
                            {#if g.opponent}<span class="muted"> vs {champ(g.opponent.championId)}</span>{/if}
                        </td>
                        <td><span class="result" class:win={g.win}>{g.win ? "Win" : "Loss"}</span></td>
                        <td class="n">{g.me.kills} / {g.me.deaths} / {g.me.assists}</td>
                        <td class="n">{g.me.cs}</td>
                        <td class="n">{g.me.gold.toLocaleString()}</td>
                        <td class="n">{g.opponent ? signed(g.me.gold - g.opponent.gold) : "–"}</td>
                        <td class="n">{g.lp ? signed(g.lp.delta) : "–"}</td>
                        <td><button class="link" title="Remove this game from the stats"
                                    on:click={() => remove(g.gameId)}>×</button></td>
                    </tr>
                {/each}
                </tbody>
            </table>
        </div>
    </section>
{/if}
