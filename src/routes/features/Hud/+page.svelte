<script>
    import { onMount } from "svelte";
    import { hudNotesNames, hudDryRun, hudHide } from "$lib/commands.js";
    import PageHead from "$lib/components/PageHead.svelte";
    import { ScanEye, Eye, EyeOff, Info, CircleX } from "@lucide/svelte";

    let names = { own: [], allySupport: [], enemyAdc: [], enemySupport: [] };
    let own = "";
    let allySupport = "";
    let enemyAdc = "";
    let enemySupport = "";
    let phase = "loading";
    let error = "";
    let loaded = false;

    onMount(async () => {
        try {
            names = await hudNotesNames();
            own = names.own[0] ?? "";
            allySupport = names.allySupport.includes("Lulu") ? "Lulu" : (names.allySupport[0] ?? "");
            enemyAdc = names.enemyAdc.includes("Jinx") ? "Jinx" : (names.enemyAdc[0] ?? "");
            enemySupport = names.enemySupport.includes("Leona") ? "Leona" : (names.enemySupport[0] ?? "");
        } catch (e) {
            error = String(e);
        } finally {
            loaded = true;
        }
    });

    async function show() {
        error = "";
        try {
            await hudDryRun(own, allySupport, enemyAdc, enemySupport, phase);
        } catch (e) {
            error = String(e);
        }
    }
</script>

<div class="page narrow">
    <PageHead icon={ScanEye} title="HUD notes" feature="Hud"
              sub="Matchup reminders over the game: on the loading screen, then in a panel on the left edge." />

    <section class="section">
        <div class="section-head"><h3>How it works</h3></div>
        <p class="body">
            On the loading screen, boxes across the middle of the screen show reminders for your
            champion, how to play with your support, and what the enemy ADC and support want and
            how to play around it. Once the game runs they move into a panel on the left edge. Lane notes
            switch to mid game ones at 14:00, and the panel closes when the game ends. Clicks go
            through it to the game.
        </p>
        <div class="notice">
            <Info size={16} aria-hidden="true" />
            <span>
                The game must run in borderless or windowed mode: nothing can draw over exclusive
                fullscreen. The notes come from <code>hud-notes.json</code> in the app data folder.
            </span>
        </div>
    </section>

    <section class="section">
        <div class="section-head">
            <h3>Dry run</h3>
            <span class="muted small">Shows the HUD for a made-up game, without League running.</span>
        </div>

        {#if !loaded}
            <div class="skeleton" style="height: 120px"></div>
        {:else if names.own.length + names.enemyAdc.length + names.enemySupport.length === 0}
            <div class="notice error">
                <CircleX size={16} aria-hidden="true" />
                <span>No notes found: <code>hud-notes.json</code> is missing or empty.</span>
            </div>
        {:else}
            <div class="form">
                <div class="field">
                    <label for="hud-own">You</label>
                    <select id="hud-own" class="input" bind:value={own}>
                        <option value="">(none)</option>
                        {#each names.own as n}<option>{n}</option>{/each}
                    </select>
                </div>
                <div class="field">
                    <label for="hud-ally">Your support</label>
                    <select id="hud-ally" class="input" bind:value={allySupport}>
                        <option value="">(none)</option>
                        {#each names.allySupport as n}<option>{n}</option>{/each}
                    </select>
                </div>
                <div class="field">
                    <label for="hud-adc">Enemy ADC</label>
                    <select id="hud-adc" class="input" bind:value={enemyAdc}>
                        <option value="">(none)</option>
                        {#each names.enemyAdc as n}<option>{n}</option>{/each}
                    </select>
                </div>
                <div class="field">
                    <label for="hud-sup">Enemy support</label>
                    <select id="hud-sup" class="input" bind:value={enemySupport}>
                        <option value="">(none)</option>
                        {#each names.enemySupport as n}<option>{n}</option>{/each}
                    </select>
                </div>
                <div class="field">
                    <label for="hud-phase">Game time</label>
                    <select id="hud-phase" class="input" bind:value={phase}>
                        <option value="loading">Loading screen (boxes)</option>
                        <option value="lane">Laning (before 14:00)</option>
                        <option value="mid">Mid game</option>
                    </select>
                </div>
            </div>
            <div class="cluster">
                <button class="btn btn-primary" on:click={show}><Eye size={16} aria-hidden="true" />Show HUD</button>
                <button class="btn" on:click={() => hudHide()}><EyeOff size={16} aria-hidden="true" />Hide HUD</button>
            </div>
        {/if}
        {#if error}
            <div class="notice error"><CircleX size={16} aria-hidden="true" /><span>{error}</span></div>
        {/if}
    </section>
</div>

<style>
    .narrow {
        max-width: 720px;
    }

    .body {
        margin: 0;
        max-width: 72ch;
    }

    .form {
        display: grid;
        grid-template-columns: 1fr 1fr;
        gap: var(--sp-3) var(--sp-4);
    }
</style>
