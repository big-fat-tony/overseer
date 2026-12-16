<script>
    // Mid or late game: what changed between two minutes, for games that got there.
    import MetricChart from "./MetricChart.svelte"
    import { mean } from "$lib/stats/compute.js"
    import { phaseStats, phaseMetrics, objectiveAverages } from "$lib/stats/phases.js"
    import { signed, num, pct } from "$lib/stats/format.js"

    /** @type {any[]} games with a timeline, oldest first */
    export let games = []
    export let champ = (/** @type {number} */ id) => `#${id}`
    export let from = 14
    /** @type {number | null} null: to the end of the game */
    export let to = null
    export let earlyEnd = 14

    $: all = new Map(games.map((g) => [g, phaseStats(g, from, to)]))
    $: reached = games.filter((g) => all.get(g))
    $: stats = reached.map((g) => all.get(g))
    $: wins = reached.filter((g) => g.win).length
    $: metrics = phaseMetrics({ earlyEnd }).later
    $: objectives = objectiveAverages(stats)
    const avg = (f) => mean(stats.map(f))
    $: span = to == null ? `from ${from}:00 to the end` : `from ${from}:00 to ${to}:00`
</script>

{#if !reached.length}
    <div class="card"><p class="muted">No games with a timeline lasted past {from}:00 with these filters.</p></div>
{:else}
    <p class="muted small">
        {span}, in the {reached.length} of {games.length} games that got there.
        {#if to != null}Games that ended inside it count up to their end.{/if}
    </p>
    <div class="tiles">
        <div class="tile">
            <span class="tile-label">Win rate</span>
            <span class="tile-value">{pct((wins / reached.length) * 100)}</span>
            <span class="tile-sub">{wins}W {reached.length - wins}L in games that got here</span>
        </div>
        <div class="tile">
            <span class="tile-label">CS per minute</span>
            <span class="tile-value">{num(avg((s) => s.csPerMin))}</span>
            <span class="tile-sub">{num(avg((s) => s.goldPerMin), 0)} gold per minute</span>
        </div>
        <div class="tile">
            <span class="tile-label">Gold diff gained</span>
            <span class="tile-value">{signed(avg((s) => s.goldDiffChange))}</span>
            <span class="tile-sub">vs opponent, during this phase</span>
        </div>
        <div class="tile">
            <span class="tile-label">Deaths</span>
            <span class="tile-value">{num(avg((s) => s.deaths))}</span>
            <span class="tile-sub">{num(avg((s) => s.kills + s.assists))} kills + assists</span>
        </div>
    </div>

    {#if objectives.length}
        <section class="card">
            <h3>Objectives per game</h3>
            <table class="objectives">
                <thead><tr><th></th><th class="n">Your team</th><th class="n">Enemy team</th></tr></thead>
                <tbody>
                {#each objectives as o}
                    <tr>
                        <td>{o.label}</td>
                        <td class="n">{o.ally.toFixed(1)}</td>
                        <td class="n">{o.enemy.toFixed(1)}</td>
                    </tr>
                {/each}
                </tbody>
            </table>
        </section>
    {/if}

    <section class="card">
        <h3>Per game</h3>
        <MetricChart games={reached} {metrics} {champ} statsFor={(g) => all.get(g)} />
    </section>
{/if}

<style>
    .objectives {
        max-width: 420px;
    }
</style>
