<script>
    // A metric picker over one chart: each game as a dot, the average of the last 10 and a
    // least-squares trend line.
    import LineChart from "./LineChart.svelte"
    import { rollingMean, mean, linearFit, trendSeries } from "$lib/stats/compute.js"
    import { C1, C2, C3, ROLLING, signed, date, minutesClock, trendText } from "$lib/stats/format.js"

    /** @type {any[]} */
    export let games = []
    /** key => { label, get(game, stats), diverging?, digits?, botOnly? } */
    export let metrics = {}
    /** game => phase stats handed to each metric's get */
    export let statsFor = (/** @type {any} */ g) => null
    export let champ = (/** @type {number} */ id) => `#${id}`
    export let selected = Object.keys(metrics)[0]
    export let showBotOnly = false

    $: keys = Object.keys(metrics).filter((k) => showBotOnly || !metrics[k].botOnly)
    $: if (!keys.includes(selected)) selected = keys[0]
    $: m = metrics[selected]
    $: values = games.map((g) => m.get(g, statsFor(g)))
    $: known = values.filter((v) => v != null).length
    $: digits = m.digits ?? 0
    $: isClock = selected === "firstDeath"
    $: format = (v) => (isClock ? minutesClock(v) : m.diverging ? signed(v, digits) : v.toFixed(digits))
    $: series = [
        { name: "Each game", color: C1, kind: "dots", values },
        { name: `Average of last ${ROLLING}`, color: C2, kind: "line", values: rollingMean(values, ROLLING) },
        trendSeries(values, C3),
    ]
    $: fit = linearFit(values)
    // a clock metric changes by seconds, the rest in their own unit
    $: delta = (v) => (isClock ? `${signed(v * 60, 0)} s` : signed(v, digits || 1))
    $: title = (i) => {
        const g = games[i]
        if (!g) return ""
        const vs = g.opponent ? ` vs ${champ(g.opponent.championId)}` : ""
        return `${date(g.playedAt)} · ${champ(g.me.championId)}${vs} · ${g.win ? "Win" : "Loss"}`
    }
    $: average = mean(values)
</script>

<div class="segmented metrics">
    {#each keys as key}
        <button class:active={selected === key} aria-pressed={selected === key}
                on:click={() => (selected = key)}>{metrics[key].label}</button>
    {/each}
</div>

{#if !known}
    <p class="muted empty-note">No games with this number yet.</p>
{:else}
    <p class="muted small summary">
        Average {format(average)} over {known} game{known === 1 ? "" : "s"}{#if fit}, {trendText(fit, delta)}{/if}
    </p>
    <LineChart {series} yFormat={format} zeroLine={!!m.diverging} tooltipTitle={title} />
{/if}

<style>
    /* many metrics: wrap instead of overflowing */
    .metrics {
        flex-wrap: wrap;
        align-self: flex-start;
    }
    .summary,
    .empty-note {
        margin: 0;
    }
</style>
