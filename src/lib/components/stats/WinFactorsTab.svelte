<script>
    // What wins your games: win rate with and without each early-game factor, most telling first.
    import { Trophy, Lightbulb } from "@lucide/svelte"
    import { winFactors } from "$lib/stats/winfactors.js"

    /** @type {any[]} games with a timeline */
    export let games = []

    $: rows = winFactors(games)
    $: clear = rows.filter((r) => r.clear)
    const pct = (/** @type {number} */ v) => `${Math.round(v * 100)}%`
    const pts = (/** @type {number} */ v) => `${v > 0 ? "+" : ""}${Math.round(v * 100)}`
</script>

{#if !games.length}
    <div class="empty">
        <div class="empty-icon"><Trophy size={28} strokeWidth={1.5} aria-hidden="true" /></div>
        <div class="empty-title">No games with a timeline yet</div>
        <p>What wins your games is read from each game's timeline; it fills in shortly after the game.</p>
    </div>
{:else}
    <p class="muted small lead">
        Your win rate when each thing went your way, and when it didn't, over {games.length} games. The gap's range
        is where the real difference likely lies (95%); <b>clear</b> means the range stays on one side of zero.
        These show what goes together with your wins, not what causes them.
    </p>
    {#if clear.length}
        <div class="notice">
            <Lightbulb size={16} strokeWidth={1.75} aria-hidden="true" />
            <span>
                Clearest: <b>{clear[0].factor.label.toLowerCase()}</b>: you win {pct(clear[0].good.rate)} of those games,
                {pct(clear[0].bad.rate)} otherwise.
            </span>
        </div>
    {/if}

    <div class="factors">
        {#each rows as r}
            <section class="card compact factor" class:clear={r.clear}>
                <div class="head">
                    <h3>{r.factor.label}</h3>
                    {#if r.gap != null}
                        <span class="gap" class:pos={r.clear && r.gap > 0} class:neg={r.clear && r.gap < 0}
                              title="Range {pts(r.lo)} to {pts(r.hi)} points">
                            {pts(r.gap)} pts{#if r.clear} · clear{/if}
                        </span>
                    {/if}
                </div>
                <div class="sides">
                    {#each [[r.factor.good, r.good], [r.factor.bad, r.bad]] as [label, w]}
                        <div class="side">
                            <span class="label">{label}</span>
                            <span class="track">
                                {#if w}
                                    <span class="fill" style="width:{w.rate * 100}%"></span>
                                    <span class="range" style="left:{w.lo * 100}%; width:{(w.hi - w.lo) * 100}%"></span>
                                {/if}
                            </span>
                            <span class="value">{#if w}{pct(w.rate)} <span class="muted">of {w.n}</span>{:else}<span class="muted">no games</span>{/if}</span>
                        </div>
                    {/each}
                </div>
                {#if r.gap != null}
                    <div class="muted small">
                        Gap {pts(r.lo)} to {pts(r.hi)} points
                    </div>
                {/if}
            </section>
        {/each}
    </div>
{/if}

<style>
    .lead {
        margin: 0;
    }
    .factors {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(330px, 1fr));
        gap: var(--sp-3);
    }
    /* "clear" is the one thing worth looking at: a gold edge marks it */
    .factor.clear {
        border-color: var(--accent-line);
    }
    .head {
        display: flex;
        justify-content: space-between;
        align-items: baseline;
        gap: var(--sp-2);
    }
    .gap {
        font-family: var(--font-display);
        font-size: var(--fs-md);
        font-weight: 700;
        white-space: nowrap;
        color: var(--text-muted);
        font-variant-numeric: tabular-nums;
    }
    .sides {
        display: flex;
        flex-direction: column;
        gap: var(--sp-2);
    }
    .side {
        display: grid;
        grid-template-columns: 110px 1fr 90px;
        gap: var(--sp-3);
        align-items: center;
        font-size: var(--fs-sm);
    }
    .track {
        position: relative;
        height: 12px;
        background: var(--surface-3);
        border-radius: 2px;
    }
    .fill {
        position: absolute;
        left: 0;
        top: 0;
        bottom: 0;
        border-radius: 2px;
        background: var(--text-faint);
    }
    .range {
        position: absolute;
        top: 5px;
        height: 2px;
        background: var(--bg);
        opacity: 0.7;
    }
    .value {
        text-align: right;
        white-space: nowrap;
        font-variant-numeric: tabular-nums;
    }
</style>
