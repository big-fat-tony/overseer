<script>
    // The HUD's cards, as the in-game HUD lays them out: the side panel (all cards stacked), or
    // with `only` one loading screen box. Used by the HUD windows and by the video player.
    import HudCard from "$lib/components/hud/HudCard.svelte"
    import PlanCard from "$lib/components/hud/PlanCard.svelte"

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
    $: enemies = [
        ["enemyAdc", "Enemy ADC", cards?.enemyAdc],
        ["enemySupport", "Enemy support", cards?.enemySupport],
    ].filter(([key, , c]) => c && shows(/** @type {string} */ (key)))
</script>

{#if cards}
    <div class="hud" class:box={only}>
        {#if cards.dryRun && !only}<div class="tag">Dry run</div>{/if}

        {#if cards.plan && only === "plan"}
            <PlanCard plan={cards.plan} />
        {/if}

        {#if own && shows("own")}
            <HudCard kind="own" fill={!!only} delay={0}
                     badge={ph === "mid" ? "You · mid game" : ph === "loading" ? "You" : "You · lane"}
                     champion={own.champion}
                     headline={ownTips[0] ?? ""}
                     actions={ownTips.slice(1)} />
        {/if}

        {#if cards.allySupport && shows("allySupport")}
            <HudCard kind="ally" fill={!!only} delay={only ? 0.12 : 0.06}
                     badge="Your support"
                     champion={cards.allySupport.champion}
                     wants={cards.allySupport.wants}
                     actions={cards.allySupport.playWith} />
        {/if}

        {#each enemies as [key, label, c], i}
            <HudCard kind="enemy" fill={!!only} delay={(only ? 0.24 : 0.12) + i * (only ? 0.12 : 0.06)}
                     badge={label}
                     champion={c.champion}
                     wants={c.wants}
                     actions={c.playAround} />
        {/each}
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

    /* a wide panel (placed by the player): the notes in columns */
    @media (min-width: 640px) {
        .hud:not(.box) {
            display: grid;
            grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
            align-content: start;
        }
        .hud:not(.box) .tag {
            grid-column: 1 / -1;
        }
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
