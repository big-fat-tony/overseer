<script>
    import { onMount, onDestroy } from "svelte";
    import { listen } from "@tauri-apps/api/event";
    import { hudCurrent } from "$lib/commands.js";
    import HudView from "$lib/components/hud/HudView.svelte";

    /** { own: {champion, lane, mid}, enemyAdc: {champion, wants, playAround}, enemySupport, phase, dryRun } */
    let cards = null;
    let error = "";
    /** A loading screen box shows one card: own, allySupport, enemyAdc or enemySupport. */
    const only = new URLSearchParams(window.location.search).get("card");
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
</script>

{#if error}
    <div class="hud"><p class="error">HUD error: {error}</p></div>
{/if}
<HudView {cards} {only} />

<style>
    :global(html),
    :global(body) {
        background: #0b0f14 !important;
        margin: 0;
        overflow: hidden;
    }

    .error {
        color: #ff8a8a;
        font: 13px var(--font-ui);
        padding: 10px;
        margin: 0;
    }
</style>
