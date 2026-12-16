<script>
    // Mistakes found in the timelines: how often each happens, whether it's going down, and
    // the moments in recent games, each a link to the video when the game was recorded.
    import LineChart from "./LineChart.svelte"
    import { MISTAKES, mistakeReport } from "$lib/stats/mistakes.js"
    import { rollingMean, linearFit, trendSeries, mean } from "$lib/stats/compute.js"
    import { C1, C2, C3, ROLLING, date, clock, signed } from "$lib/stats/format.js"

    /** @type {any[]} games with a timeline, oldest first */
    export let games = []
    export let champ = (/** @type {number} */ id) => `#${id}`
    export let earlyEnd = 14
    /**
     * Opens the recording at a moment (ms into the game). Null hides the buttons.
     * @type {((game: any, tMs: number) => void) | null}
     */
    export let watch = null
    /** game => whether a recording of it is on disk */
    export let hasVideo = (/** @type {any} */ g) => false

    let selected = "gold"

    $: report = mistakeReport(games, { earlyEnd })
    $: kinds = Object.keys(MISTAKES)
    $: per = (k) => (games.length ? report.counts[k] / games.length : 0)
    $: fits = Object.fromEntries(kinds.map((k) => [k, linearFit(report.series[k])]))
    /** @type {number[]} */
    let values = []
    $: values = report.series[selected] ?? []
    $: series = [
        { name: "Each game", color: C1, kind: "dots", values },
        { name: `Average of last ${ROLLING}`, color: C2, kind: "line", values: rollingMean(values, ROLLING) },
        trendSeries(values, C3),
    ]
    $: title = (i) => {
        const g = games[i]
        return g ? `${date(g.playedAt)} · ${champ(g.me.championId)} · ${g.win ? "Win" : "Loss"}` : ""
    }
    $: recent = [...report.perGame].reverse().slice(0, 15)
    // per 10 games, negative is good
    const trendWord = (fit) => {
        if (!fit) return ""
        const d = fit.slope * 10
        if (Math.abs(d) < 0.05) return "steady"
        return `${d < 0 ? "down" : "up"} ${Math.abs(d).toFixed(1)} per 10 games`
    }
</script>

{#if !games.length}
    <div class="card"><p class="muted">No games with a timeline yet.</p></div>
{:else}
    <p class="muted small">
        Moments worth a look, found in the timelines of {games.length} games. They are leads, not verdicts: the
        timeline knows deaths, objectives and gold, not what happened in the fight.
    </p>

    <div class="tiles mistakes">
        {#each kinds as k}
            {@const fit = fits[k]}
            <button class="tile pick" class:selected={selected === k} on:click={() => (selected = k)} title={MISTAKES[k].hint}>
                <span class="tile-label">{MISTAKES[k].label}</span>
                <span class="tile-value">{per(k).toFixed(1)}</span>
                <span class="tile-sub">
                    per game ·
                    <span class:good={fit && fit.slope < -0.005} class:bad={fit && fit.slope > 0.005}>{trendWord(fit)}</span>
                </span>
            </button>
        {/each}
    </div>

    <section class="card">
        <h3>{MISTAKES[selected].label}</h3>
        <p class="muted small">{MISTAKES[selected].hint} Average {mean(values)?.toFixed(2) ?? "–"} per game.</p>
        <LineChart {series} yFormat={(v) => v.toFixed(1)} tooltipTitle={title} />
    </section>

    <section class="card">
        <h3>Recent games</h3>
        <ul class="games">
            {#each recent as { game, mistakes }}
                <li>
                    <div class="head">
                        <span class="result" class:win={game.win}>{game.win ? "W" : "L"}</span>
                        <b>{champ(game.me.championId)}</b>
                        {#if game.opponent}<span class="muted">vs {champ(game.opponent.championId)}</span>{/if}
                        <span class="muted small">{date(game.playedAt)}</span>
                        <span class="muted small count">{mistakes.length || "no"} moment{mistakes.length === 1 ? "" : "s"}</span>
                    </div>
                    {#if mistakes.length}
                        <div class="moments">
                            {#each mistakes as m}
                                {#if watch && hasVideo(game)}
                                    <button class="moment link" title="Watch from just before this moment"
                                            on:click={() => watch(game, m.tMs)}>
                                        <span class="t">{clock(m.tMs)}</span> {MISTAKES[m.kind].label.toLowerCase()} <span class="muted">· {m.text}</span> ▶
                                    </button>
                                {:else}
                                    <span class="moment">
                                        <span class="t">{clock(m.tMs)}</span> {MISTAKES[m.kind].label.toLowerCase()} <span class="muted">· {m.text}</span>
                                    </span>
                                {/if}
                            {/each}
                        </div>
                    {/if}
                </li>
            {/each}
        </ul>
    </section>
{/if}

<style>
    .mistakes {
        grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    }
    .pick {
        text-align: left;
        cursor: pointer;
        font: inherit;
        color: inherit;
    }
    .pick.selected {
        outline: 2px solid #338ced;
    }
    .good {
        color: #2f9e6e;
    }
    .bad {
        color: #d0505a;
    }
    .games {
        list-style: none;
        margin: 0;
        padding: 0;
        display: flex;
        flex-direction: column;
        gap: 10px;
    }
    .head {
        display: flex;
        gap: 8px;
        align-items: baseline;
    }
    .count {
        margin-left: auto;
    }
    .result {
        font-weight: 700;
        color: #d0505a;
        width: 1.2em;
    }
    .result.win {
        color: #2f9e6e;
    }
    .moments {
        display: flex;
        flex-wrap: wrap;
        gap: 6px;
        margin: 4px 0 0 1.7em;
    }
    .moment {
        font-size: 0.82rem;
        border: 1px solid var(--border);
        border-radius: 6px;
        padding: 2px 8px;
        background: var(--surface);
    }
    button.moment {
        cursor: pointer;
        color: inherit;
        font: inherit;
        font-size: 0.82rem;
    }
    button.moment:hover {
        border-color: #338ced;
    }
    .t {
        font-variant-numeric: tabular-nums;
        font-weight: 600;
    }
</style>
