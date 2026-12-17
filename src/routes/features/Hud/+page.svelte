<script>
    import { onMount } from "svelte";
    import { hudNotesNames, hudDryRun, hudHide } from "$lib/commands.js";

    let names = { own: [], allySupport: [], enemyAdc: [], enemySupport: [] };
    let own = "";
    let allySupport = "";
    let enemyAdc = "";
    let enemySupport = "";
    let phase = "loading";
    let error = "";

    onMount(async () => {
        try {
            names = await hudNotesNames();
            own = names.own[0] ?? "";
            allySupport = names.allySupport.includes("Lulu") ? "Lulu" : (names.allySupport[0] ?? "");
            enemyAdc = names.enemyAdc.includes("Jinx") ? "Jinx" : (names.enemyAdc[0] ?? "");
            enemySupport = names.enemySupport.includes("Leona") ? "Leona" : (names.enemySupport[0] ?? "");
        } catch (e) {
            error = String(e);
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

<div class="page">
    <section class="card">
        <h2>HUD notes</h2>
        <p>
            On the loading screen, boxes across the middle of the screen show reminders for your
            champion, how to play with your support, and what the enemy ADC and support want and
            how to play around it. Once the game runs they move into a panel on the left edge. Lane notes
            switch to mid game ones at 14:00, and the panel closes when the game ends. Clicks go
            through it to the game.
        </p>
        <p class="hint">
            The game must run in borderless or windowed mode: nothing can draw over exclusive
            fullscreen. The notes come from <code>hud-notes.json</code> in the app data folder.
        </p>
    </section>

    <section class="card">
        <h2>Dry run</h2>
        <p>Shows the HUD for a made-up game, without League running.</p>

        {#if names.own.length + names.enemyAdc.length + names.enemySupport.length === 0}
            <p class="error">No notes found: <code>hud-notes.json</code> is missing or empty.</p>
        {:else}
            <div class="form">
                <label>You
                    <select bind:value={own}>
                        <option value="">(none)</option>
                        {#each names.own as n}<option>{n}</option>{/each}
                    </select>
                </label>
                <label>Your support
                    <select bind:value={allySupport}>
                        <option value="">(none)</option>
                        {#each names.allySupport as n}<option>{n}</option>{/each}
                    </select>
                </label>
                <label>Enemy ADC
                    <select bind:value={enemyAdc}>
                        <option value="">(none)</option>
                        {#each names.enemyAdc as n}<option>{n}</option>{/each}
                    </select>
                </label>
                <label>Enemy support
                    <select bind:value={enemySupport}>
                        <option value="">(none)</option>
                        {#each names.enemySupport as n}<option>{n}</option>{/each}
                    </select>
                </label>
                <label>Game time
                    <select bind:value={phase}>
                        <option value="loading">Loading screen (boxes)</option>
                        <option value="lane">Laning (before 14:00)</option>
                        <option value="mid">Mid game</option>
                    </select>
                </label>
            </div>
            <div class="buttons">
                <button class="primary" on:click={show}>Show HUD</button>
                <button on:click={() => hudHide()}>Hide HUD</button>
            </div>
        {/if}
        {#if error}<p class="error">{error}</p>{/if}
    </section>
</div>

<style>
    .page {
        display: flex;
        flex-direction: column;
        gap: 16px;
        max-width: 640px;
    }

    .card {
        background: var(--surface);
        border: 1px solid var(--border);
        border-radius: var(--radius);
        padding: 16px 18px;
    }

    h2 {
        margin: 0 0 8px;
        font-size: 1.05rem;
    }

    p {
        margin: 0 0 8px;
        font-size: 0.9rem;
    }

    .hint {
        opacity: 0.7;
        font-size: 0.8rem;
    }

    .form {
        display: grid;
        grid-template-columns: 1fr 1fr;
        gap: 10px 14px;
        margin: 10px 0 14px;
    }

    label {
        display: flex;
        flex-direction: column;
        gap: 4px;
        font-size: 0.85rem;
        font-weight: 600;
    }

    select {
        padding: 6px 8px;
        border-radius: var(--radius);
        border: 1px solid var(--border);
        background: var(--bg);
        color: var(--text);
    }

    .buttons {
        display: flex;
        gap: 8px;
    }

    button {
        padding: 7px 14px;
        border-radius: var(--radius);
        border: 1px solid var(--border);
        background: var(--bg);
        color: var(--text);
        cursor: pointer;
    }

    button.primary {
        background: var(--accent);
        border-color: var(--accent);
        color: #fff;
    }

    .error {
        color: #e06c6c;
    }
</style>
