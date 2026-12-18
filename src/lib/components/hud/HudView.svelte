<script>
    // The HUD's cards, as the in-game HUD lays them out: the side panel (all cards stacked), or
    // with `only` one loading screen box. Used by the HUD windows and by the video player.
    import HudCard from "$lib/components/hud/HudCard.svelte"
    import PlanCard from "$lib/components/hud/PlanCard.svelte"
    import RangeCard from "$lib/components/hud/RangeCard.svelte"

    /** @type {any} */
    export let cards = null
    /** one loading screen box: "own" | "allySupport" | "enemyAdc" | "enemySupport" | "plan" */
    /** @type {string | null} */
    export let only = null
    /** "loading" | "lane" | "mid" in place of the cards' own phase (a video's time) */
    /** @type {string | null} */
    export let phase = null

    const shows = (/** @type {string} */ card) => !only || only === card
    $: ph = phase ?? cards?.phase
    $: own = cards?.own
    $: ownTips = own ? (ph === "mid" ? own.mid : own.lane) ?? [] : []
    // A wide panel (the player placed it): the game plan across the top and the cards in a
    // 2 × 2 grid filling the rest, all scaled up to the panel's width. Narrow: the side column.
    let width = 0
    let height = 0
    $: wide = !only && width >= 640
    $: zoom = wide ? Math.min(1.8, Math.max(1, width / 1000)) : 1
    $: enemies = [
        ["enemyAdc", "Enemy ADC", cards?.enemyAdc],
        ["enemySupport", "Enemy support", cards?.enemySupport],
    ].filter(([key, , c]) => c && shows(/** @type {string} */ (key)))
</script>

<svelte:window bind:innerWidth={width} bind:innerHeight={height} />

{#if cards}
    <div class="hud" class:box={only} class:wide
         style={wide ? `zoom: ${zoom}; height: ${height / zoom}px` : ""}>
        {#if cards.dryRun && !only}<div class="tag">Dry run</div>{/if}

        {#if cards.plan && (only === "plan" || wide)}
            <div class="plan-slot"><PlanCard plan={cards.plan} /></div>
        {/if}

        {#if cards.lane?.own?.marksman && !only}
            <div class="range-slot"><RangeCard lane={cards.lane} /></div>
        {/if}

        <div class="cards" class:grid={wide}>

        {#if own && shows("own")}
            <HudCard kind="own" fill={!!only || wide} delay={0}
                     badge={ph === "mid" ? "You · mid game" : ph === "loading" ? "You" : "You · lane"}
                     champion={own.champion}
                     headline={ownTips[0] ?? ""}
                     actions={ownTips.slice(1)} />
        {/if}

        {#if cards.allySupport && shows("allySupport")}
            <HudCard kind="ally" fill={!!only || wide} delay={only ? 0.12 : 0.06}
                     badge="Your support"
                     champion={cards.allySupport.champion}
                     wants={cards.allySupport.wants}
                     actions={cards.allySupport.playWith} />
        {/if}

        {#each enemies as [key, label, c], i}
            <HudCard kind="enemy" fill={!!only || wide} delay={(only ? 0.24 : 0.12) + i * (only ? 0.12 : 0.06)}
                     badge={label}
                     champion={c.champion}
                     wants={c.wants}
                     actions={c.playAround} />
        {/each}
        </div>
    </div>
{/if}

<style>
    .hud {
        display: flex;
        flex-direction: column;
        gap: 8px;
        padding: 8px;
        user-select: none;
    }

    .hud.box {
        padding: 0;
    }

    .cards {
        display: flex;
        flex-direction: column;
        gap: 8px;
    }

    .hud.box .cards {
        display: contents;
    }

    /* a wide panel: plan on top, the cards in a 2 × 2 grid filling the rest */
    .hud.wide {
        box-sizing: border-box;
        gap: 12px;
        padding: 12px;
    }
    .range-slot { flex: none; }
    .hud.wide .plan-slot {
        --hud-h: auto;
        flex: none;
    }
    .cards.grid {
        flex: 1;
        min-height: 0;
        display: grid;
        grid-template-columns: 1fr 1fr;
        grid-auto-rows: 1fr;
        gap: 12px;
        --hud-h: 100%;
    }

    .tag {
        align-self: flex-start;
        padding: 2px 8px;
        border-radius: 4px;
        background: #f0b232;
        color: #111;
        font: 800 10px var(--font-ui);
        letter-spacing: 0.1em;
        text-transform: uppercase;
    }
</style>
