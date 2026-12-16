<script>
    // What wins your games: win rate with and without each early-game factor, most telling first.
    import { winFactors } from "$lib/stats/winfactors.js"

    /** @type {any[]} games with a timeline */
    export let games = []

    $: rows = winFactors(games)
    $: clear = rows.filter((r) => r.clear)
    const pct = (/** @type {number} */ v) => `${Math.round(v * 100)}%`
    const pts = (/** @type {number} */ v) => `${v > 0 ? "+" : ""}${Math.round(v * 100)}`
</script>

{#if !games.length}
    <div class="card"><p class="muted">No games with a timeline yet.</p></div>
{:else}
    <p class="muted small">
        Your win rate when each thing went your way, and when it didn't, over {games.length} games. The gap's range
        is where the real difference likely lies (95%); <b>clear</b> means the range stays on one side of zero.
        These show what goes together with your wins, not what causes them.
    </p>
    {#if clear.length}
        <div class="notice">
            Clearest: <b>{clear[0].factor.label.toLowerCase()}</b>: you win {pct(clear[0].good.rate)} of those games,
            {pct(clear[0].bad.rate)} otherwise.
        </div>
    {/if}

    <div class="factors">
        {#each rows as r}
            <section class="card factor" class:clear={r.clear}>
                <div class="head">
                    <h3>{r.factor.label}</h3>
                    {#if r.gap != null}
                        <span class="gap" class:pos={r.clear && r.gap > 0} class:neg={r.clear && r.gap < 0}
                              title="Range {pts(r.lo)} to {pts(r.hi)} points">
                            {pts(r.gap)} pts{#if r.clear} · clear{/if}
                        </span>
                    {/if}
                </div>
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
                {#if r.gap != null}
                    <div class="gaprange muted small">
                        Gap {pts(r.lo)} to {pts(r.hi)} points
                    </div>
                {/if}
            </section>
        {/each}
    </div>
{/if}

<style>
    .factors {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(330px, 1fr));
        gap: 12px;
        margin-top: 12px;
    }
    .factor.clear {
        border-color: rgba(200, 170, 110, 0.5);
    }
    .head {
        display: flex;
        justify-content: space-between;
        align-items: baseline;
        gap: 8px;
        margin-bottom: 8px;
    }
    h3 {
        margin: 0;
        font-size: 0.95rem;
    }
    .gap {
        font-weight: 700;
        white-space: nowrap;
        color: var(--text-muted);
    }
    .pos {
        color: #2f9e6e;
    }
    .neg {
        color: #d0505a;
    }
    .side {
        display: grid;
        grid-template-columns: 110px 1fr 90px;
        gap: 10px;
        align-items: center;
        font-size: 0.88rem;
        margin: 4px 0;
    }
    .track {
        position: relative;
        height: 12px;
        background: var(--border);
        border-radius: 4px;
    }
    .fill {
        position: absolute;
        left: 0;
        top: 0;
        bottom: 0;
        border-radius: 4px;
        background: #8aa4c8;
    }
    .range {
        position: absolute;
        top: 5px;
        height: 2px;
        background: rgba(0, 0, 0, 0.6);
    }
    .value {
        text-align: right;
        white-space: nowrap;
    }
    .gaprange {
        margin-top: 4px;
    }
</style>
