<script>
    // The matchup over the loading screen (the Hud feature), and optionally in game: its
    // switches, the in-game panel's place, and a dry run. Part of the Champion select page.
    import { onMount } from "svelte";
    import { hudNotesNames, hudDryRun, hudHide, hudPanelPlace, hudSetPanelPlace, hudInGamePanel, hudSetInGamePanel, enableFeature, disableFeature } from "$lib/commands.js";
    import { features } from "$lib/stores/features.js";
    import { Eye, EyeOff, CircleX, Save, RotateCcw, CircleCheck } from "@lucide/svelte";

    let names = { own: [], allySupport: [], enemyAdc: [], enemySupport: [] };
    let own = "";
    let allySupport = "";
    let enemyAdc = "";
    let enemySupport = "";
    let phase = "game";
    let error = "";
    let loaded = false;

    // the in-game panel: the left edge, or a place of the player's
    let custom = false;
    let place = { x: 40, y: 0, width: 1240, height: 1440 };
    let placeSaved = "";

    // the notes stay up once the game runs; off: loading screen only
    let inGame = false;

    async function setInGame(/** @type {boolean} */ on) {
        error = "";
        try {
            await hudSetInGamePanel(on);
            inGame = on;
        } catch (e) {
            error = String(e);
        }
    }

    async function loadPlace() {
        const p = await hudPanelPlace();
        custom = !!p;
        if (p) place = p;
    }

    async function savePlace() {
        error = "";
        placeSaved = "";
        try {
            await hudSetPanelPlace(custom ? {
                x: Math.round(+place.x), y: Math.round(+place.y),
                width: Math.round(+place.width), height: Math.round(+place.height),
            } : null);
            placeSaved = custom ? "Saved: the panel opens there." : "Saved: the panel goes on the left edge.";
        } catch (e) {
            error = String(e);
        }
    }

    onMount(async () => {
        loadPlace().catch((e) => (error = String(e)));
        hudInGamePanel().then((on) => (inGame = on)).catch(() => {});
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

    // the Hud feature: the boxes over the loading screen at all
    $: overlayOn = $features.find((/** @type {any} */ f) => f.id === "Hud")?.enabled ?? false;

    async function setOverlay(/** @type {boolean} */ on) {
        error = "";
        try {
            await (on ? enableFeature("Hud") : disableFeature("Hud"));
            await features.refresh();
        } catch (e) {
            error = String(e);
        }
    }

    async function show() {
        error = "";
        try {
            await hudDryRun(own, allySupport, enemyAdc, enemySupport, phase);
        } catch (e) {
            error = String(e);
        }
    }
</script>

<div class="field">
    <label class="check">
        <input type="checkbox" class="switch" role="switch" checked={overlayOn}
               on:change={(e) => setOverlay(e.currentTarget.checked)} />
        <span>Show the matchup over the loading screen</span>
    </label>
    <span class="field-help">
        The bot lane boxes from champ select, across the middle of the screen while the game loads.
        The game must run borderless or windowed; clicks go through to the game. Notes come from
        <code>hud-notes.json</code> in the app data folder.
    </span>
</div>

<div class="block">
    <div class="section-head">
        <h4>In game</h4>
        <span class="muted small">Off by default: reading notes mid-fight costs more than it gives.</span>
    </div>
    <div class="field">
        <label class="check">
            <input type="checkbox" class="switch" role="switch" checked={inGame}
                   on:change={(e) => setInGame(e.currentTarget.checked)} />
            <span>Keep the notes up once the game starts</span>
        </label>
        <span class="field-help">A panel on the left edge or where you put it, with lane notes until 14:00 and mid game ones after.</span>
    </div>
    {#if inGame}
    <div class="cluster">
        <label class="check"><input type="radio" bind:group={custom} value={false} /> Left edge of the game screen</label>
        <label class="check"><input type="radio" bind:group={custom} value={true} /> A place of my own</label>
    </div>
    {#if custom}
        <div class="form four">
            <div class="field"><label for="p-x">X</label><input id="p-x" class="input mono" type="number" bind:value={place.x} /></div>
            <div class="field"><label for="p-y">Y</label><input id="p-y" class="input mono" type="number" bind:value={place.y} /></div>
            <div class="field"><label for="p-w">Width</label><input id="p-w" class="input mono" type="number" min="200" bind:value={place.width} /></div>
            <div class="field"><label for="p-h">Height</label><input id="p-h" class="input mono" type="number" min="200" bind:value={place.height} /></div>
        </div>
        <p class="muted small hint">
            Screen pixels, from the top left of your main screen; a screen to its left has negative X.
            A wide panel lays the notes out in columns.
        </p>
    {/if}
    <div class="cluster">
        <button class="btn btn-primary" on:click={savePlace}><Save size={16} aria-hidden="true" />Save place</button>
        {#if custom}
            <button class="btn" on:click={() => { custom = false; savePlace(); }}><RotateCcw size={16} aria-hidden="true" />Back to the left edge</button>
        {/if}
    </div>
    {#if placeSaved}
        <div class="notice"><CircleCheck size={16} aria-hidden="true" /><span>{placeSaved} Try it with a dry run below, at "Laning".</span></div>
    {/if}
    {/if}
</div>

<div class="block">
    <div class="section-head">
        <h4>Dry run</h4>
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
                    <option value="game">Loading screen, then the game (after 8 s)</option>
                    <option value="loading">Loading screen</option>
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
</div>

<style>
    .block {
        display: flex;
        flex-direction: column;
        gap: var(--sp-3);
        margin-top: var(--sp-4);
    }

    .section-head h4 {
        margin: 0;
    }

    .form {
        display: grid;
        grid-template-columns: 1fr 1fr;
        gap: var(--sp-3) var(--sp-4);
    }

    .form.four {
        grid-template-columns: repeat(4, 1fr);
    }

    .check {
        display: inline-flex;
        align-items: center;
        gap: var(--sp-2);
        cursor: pointer;
    }

    .hint {
        margin: 0;
    }
</style>
