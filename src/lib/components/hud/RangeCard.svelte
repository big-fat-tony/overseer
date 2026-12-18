<script>
    // Our auto-attack range against the enemy marksman's, in the HUD's own look: green for us,
    // red for them, the difference in the middle.
    import { rangeGap } from "$lib/hud/lane.js"

    /** the bot lane: `own` and, once locked, `enemyAdc` */
    /** @type {any} */
    export let lane
    /** fill a loading screen box */
    export let fill = false

    $: range = { own: lane.own, enemy: lane.enemyAdc ?? null }
    $: gap = rangeGap(range.own, range.enemy)
    // bars on a fixed scale, so 500 vs 650 looks like a real difference
    const MIN = 400
    const MAX = 700
    const width = (/** @type {number} */ r) => `${Math.max(8, Math.min(100, ((r - MIN) / (MAX - MIN)) * 100))}%`
</script>

<div class="range" class:fill>
    <div class="head">
        <span class="label">Attack range</span>
        {#if gap}
            <span class="gap {gap.tone}">{gap.text}</span>
        {/if}
    </div>
    <div class="row own">
        <span class="name">{range.own.champion}</span>
        <span class="bar"><span style="width:{width(range.own.range)}"></span></span>
        <span class="num">{range.own.range}</span>
    </div>
    {#if range.enemy}
        <div class="row enemy">
            <span class="name">{range.enemy.champion}</span>
            <span class="bar"><span style="width:{width(range.enemy.range)}"></span></span>
            <span class="num">{range.enemy.range}</span>
        </div>
    {:else}
        <div class="row pending"><span class="name">Enemy ADC</span><span class="wait">not locked yet</span></div>
    {/if}
</div>

<style>
    .range {
        border-radius: 10px;
        border: 1px solid rgba(245, 241, 232, 0.18);
        box-shadow: 0 0 0 1px rgba(0, 0, 0, 0.6), 0 6px 22px rgba(0, 0, 0, 0.55);
        background: #0b0f14;
        color: #f5f1e8;
        font-family: var(--font-ui);
        padding: 8px 10px;
        display: flex;
        flex-direction: column;
        gap: 5px;
    }
    .range.fill { border-radius: 0; }
    .head { display: flex; align-items: center; justify-content: space-between; }
    .label {
        font: 800 10px var(--font-ui);
        letter-spacing: 0.1em;
        text-transform: uppercase;
        color: rgba(245, 241, 232, 0.6);
    }
    .gap { font: 800 11px var(--font-ui); letter-spacing: 0.04em; padding: 1px 7px; border-radius: 4px; }
    .gap.good { background: rgba(61, 220, 151, 0.18); color: #3ddc97; }
    .gap.bad { background: rgba(255, 90, 95, 0.18); color: #ff5a5f; }
    .gap.even { background: rgba(245, 241, 232, 0.12); color: #f5f1e8; }
    .row { display: grid; grid-template-columns: 82px 1fr 34px; align-items: center; gap: 8px; }
    .name {
        font: 700 12px var(--font-display, var(--font-ui));
        text-transform: uppercase;
        letter-spacing: 0.03em;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
    }
    .bar { height: 6px; border-radius: 3px; background: rgba(245, 241, 232, 0.08); overflow: hidden; }
    .bar span { display: block; height: 100%; border-radius: 3px; }
    .own .bar span { background: #3ddc97; }
    .enemy .bar span { background: #ff5a5f; }
    .num { font: 700 12px var(--font-mono, var(--font-ui)); text-align: right; font-variant-numeric: tabular-nums; }
    .pending { grid-template-columns: 82px 1fr; }
    .wait { font-size: 11px; color: rgba(245, 241, 232, 0.5); font-style: italic; }
</style>
