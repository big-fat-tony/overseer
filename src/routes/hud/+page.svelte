<script>
    import { onMount, onDestroy } from "svelte";
    import { listen } from "@tauri-apps/api/event";
    import { hudCurrent } from "$lib/commands.js";
    import HudCard from "$lib/components/hud/HudCard.svelte";
    import PlanCard from "$lib/components/hud/PlanCard.svelte";

    /** { own: {champion, lane, mid}, enemyAdc: {champion, wants, playAround}, enemySupport, phase, dryRun } */
    let cards = null;
    let error = "";
    /** A loading screen box shows one card: own, allySupport, enemyAdc or enemySupport. */
    const only = new URLSearchParams(window.location.search).get("card");
    const shows = (card) => !only || only === card;
    let unlisten;

    onMount(async () => {
        try {
            unlisten = await listen("hud-cards", (e) => (cards = e.payload));
            cards = (await hudCurrent()) ?? cards;
        } catch (e) {
            error = String(e);
        }
    });

    onDestroy(() => unlisten?.());

    $: own = cards?.own;
    $: ownTips = own ? (cards.phase === "mid" ? own.mid : own.lane) : [];
    $: enemies = [
        ["enemyAdc", "Enemy ADC", cards?.enemyAdc],
        ["enemySupport", "Enemy support", cards?.enemySupport],
    ].filter(([key, , c]) => c && shows(key));
</script>

{#if error}
    <div class="hud"><p class="error">HUD error: {error}</p></div>
{/if}
{#if cards}
    <div class="hud" class:box={only}>
        {#if cards.dryRun && !only}<div class="tag">Dry run</div>{/if}

        {#if cards.plan && only === "plan"}
            <PlanCard plan={cards.plan} />
        {/if}

        {#if own && shows("own")}
            <HudCard kind="own" fill={!!only} delay={0}
                     badge={cards.phase === "mid" ? "You · mid game" : cards.phase === "loading" ? "You" : "You · lane"}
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
    :global(html),
    :global(body) {
        background: #0b0f14 !important;
        margin: 0;
        overflow: hidden;
    }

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

    .tag {
        align-self: flex-start;
        padding: 2px 8px;
        border-radius: 4px;
        background: #f0b232;
        color: #111;
        font: 800 10px "Segoe UI", system-ui, sans-serif;
        letter-spacing: 0.1em;
        text-transform: uppercase;
    }

    .error {
        color: #ff8a8a;
        font: 13px system-ui, sans-serif;
        padding: 10px;
        margin: 0;
    }
</style>
