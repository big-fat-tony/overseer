<script>
    // Mistakes found in the timelines: how often each happens, whether it's going down, and
    // the moments in recent games, each a link to the video when the game was recorded.
    import { Crosshair, Play } from "@lucide/svelte"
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
    <div class="empty">
        <div class="empty-icon"><Crosshair size={28} strokeWidth={1.5} aria-hidden="true" /></div>
        <div class="empty-title">No games with a timeline yet</div>
        <p>Mistakes are found in the game's timeline; it fills in shortly after each game.</p>
    </div>
{:else}
    <p class="muted small lead">
        Moments worth a look, found in the timelines of {games.length} games. They are leads, not verdicts: the
        timeline knows deaths, objectives and gold, not what happened in the fight.
    </p>

    <div class="tiles mistakes">
        {#each kinds as k}
            {@const fit = fits[k]}
            <button class="tile pick" class:selected={selected === k} aria-pressed={selected === k}
                    on:click={() => (selected = k)} title={MISTAKES[k].hint}>
                <span class="tile-label">{MISTAKES[k].label}</span>
                <span class="tile-value">{per(k).toFixed(1)}</span>
                <span class="tile-sub">
                    per game ·
                    <span class:pos={fit && fit.slope < -0.005} class:neg={fit && fit.slope > 0.005}>{trendWord(fit)}</span>
                </span>
            </button>
        {/each}
    </div>

    <section class="section">
        <div class="section-head"><h3>{MISTAKES[selected].label}</h3></div>
        <p class="muted small">{MISTAKES[selected].hint} Average {mean(values)?.toFixed(2) ?? "–"} per game.</p>
        <LineChart {series} yFormat={(v) => v.toFixed(1)} tooltipTitle={title} />
    </section>

    <section class="section">
        <div class="section-head"><h3>Recent games</h3></div>
        <ul class="rows">
            {#each recent as { game, mistakes }}
                <li class="list-row game" class:win={game.win} class:loss={!game.win}>
                    <span class="result" class:win-text={game.win} class:loss-text={!game.win}>{game.win ? "W" : "L"}</span>
                    <div class="game-main">
                        <div class="row-main">
                            <span class="row-title">
                                {champ(game.me.championId)}{#if game.opponent}<span class="muted vs"> vs {champ(game.opponent.championId)}</span>{/if}
                            </span>
                            <span class="row-meta">{date(game.playedAt)}</span>
                        </div>
                        {#if mistakes.length}
                            <div class="moments">
                                {#each mistakes as m}
                                    {#if watch && hasVideo(game)}
                                        <button class="chip moment" title="Watch from just before this moment"
                                                on:click={() => watch(game, m.tMs)}>
                                            <Play size={14} strokeWidth={2} aria-hidden="true" />
                                            <span class="t">{clock(m.tMs)}</span> {MISTAKES[m.kind].label.toLowerCase()} <span class="muted">· {m.text}</span>
                                        </button>
                                    {:else}
                                        <span class="chip moment">
                                            <span class="t">{clock(m.tMs)}</span> {MISTAKES[m.kind].label.toLowerCase()} <span class="muted">· {m.text}</span>
                                        </span>
                                    {/if}
                                {/each}
                            </div>
                        {/if}
                    </div>
                    <span class="row-meta count">{mistakes.length || "no"} moment{mistakes.length === 1 ? "" : "s"}</span>
                </li>
            {/each}
        </ul>
    </section>
{/if}

<style>
    .lead,
    .section > p {
        margin: 0;
    }
    .mistakes {
        grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    }
    /* a tile that is also a toggle: undo the bare-button defaults */
    .pick {
        align-items: stretch;
        justify-content: flex-start;
        text-align: left;
        white-space: normal;
        font-size: inherit;
        font-weight: inherit;
        line-height: inherit;
        color: inherit;
        cursor: pointer;
        transition: border-color var(--dur-fast) var(--ease), background var(--dur-fast) var(--ease);
    }
    .pick:hover {
        background: var(--surface-2);
        border-color: var(--border-strong);
    }
    .pick.selected {
        border-color: var(--accent-line);
        box-shadow: inset 0 -2px 0 var(--accent);
    }
    .game {
        align-items: start;
    }
    .result {
        font-family: var(--font-display);
        font-weight: 700;
        font-size: var(--fs-md);
        min-width: 1.2em;
        padding-left: var(--sp-1);
    }
    .game-main {
        min-width: 0;
        display: flex;
        flex-direction: column;
        gap: var(--sp-2);
    }
    .vs {
        font-weight: 500;
    }
    .count {
        padding-top: 2px;
    }
    .moments {
        display: flex;
        flex-wrap: wrap;
        gap: 6px;
    }
    .moment {
        white-space: normal;
        font-weight: 500;
        line-height: 18px;
        padding: 3px var(--sp-2);
    }
    button.moment {
        height: auto;
        font-size: var(--fs-sm);
    }
    button.moment :global(svg) {
        color: var(--accent);
    }
    .t {
        font-variant-numeric: tabular-nums;
        font-weight: 700;
    }
</style>
