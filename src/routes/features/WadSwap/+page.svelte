<script>
    import { open } from "@tauri-apps/plugin-dialog"
    import { useFeatureSettings } from "$lib/features/useFeatureSettings.js"
    import PageHead from "$lib/components/PageHead.svelte"
    import { Shirt, Pencil, X, Users, ArrowRight } from "@lucide/svelte"

    const { settings, loaded, saveSetting } = useFeatureSettings("WadSwap")

    let delay = 5000
    $: if ($loaded) delay = $settings.swapDelayMs ?? 5000
    $: gameDir = $settings.gameDir || ""

    async function choose(key, current) {
        const picked = await open({ directory: true, defaultPath: current || undefined })
        if (typeof picked === "string") saveSetting(key, picked)
    }
</script>

<div class="page">
    <PageHead icon={Shirt} title="Skins" feature="WadSwap"
              sub="Puts your chosen skin into the game's files for each game, and the game's own files back once the match has loaded." />

    {#if $loaded}
        <section class="section">
            <div class="section-head"><h3>Skins</h3></div>
            <p class="lead-in">
                <Users size={16} strokeWidth={1.75} aria-hidden="true" />
                <span>Choose each champion's skin on its page in your champion pool. The skin is made from the game's own files when you lock that champion.</span>
            </p>
            <a class="btn" href="/pool">Champion pool <ArrowRight size={16} aria-hidden="true" /></a>
        </section>

        <section class="section">
            <div class="section-head"><h3>League folder</h3><span class="muted small">Found from the running client.</span></div>
            <div class="field">
                <div class="field-row">
                    <input class="input path" readonly value={gameDir} placeholder="Found from the running client"
                           title={gameDir} aria-label="League folder" />
                    <button class="btn" on:click={() => choose("gameDir", gameDir)}><Pencil size={16} aria-hidden="true" />Change…</button>
                    {#if gameDir}
                        <button class="btn btn-ghost" on:click={() => saveSetting("gameDir", "")}><X size={16} aria-hidden="true" />Clear</button>
                    {/if}
                </div>
                <span class="field-help">The folder holding Game. Only needed if the client's isn't found.</span>
            </div>
        </section>

        <section class="section">
            <div class="section-head"><h3>Timing</h3></div>
            <div class="field slider">
                <label for="swap-delay">Swap back after loading</label>
                <input id="swap-delay" type="range" min="0" max="30000" step="500"
                       bind:value={delay} on:change={() => saveSetting("swapDelayMs", delay)} />
                <span class="value num">{(delay / 1000).toFixed(1)} s</span>
                <span class="field-help">How long after the loading screen ends the game's own files go back on disk.</span>
            </div>
        </section>
    {/if}
</div>

<style>
    .field-row {
        flex-wrap: nowrap;
        align-items: center;
    }
    .path {
        flex: 1;
        min-width: 0;
    }
    .lead-in {
        display: flex;
        gap: var(--sp-2);
        align-items: flex-start;
        margin: 0 0 var(--sp-3);
        color: var(--text-muted);
    }
    .slider {
        display: grid;
        grid-template-columns: 1fr auto;
        gap: 6px var(--sp-3);
        align-items: center;
        max-width: 420px;
    }
    .slider label, .slider .field-help {
        grid-column: 1 / -1;
    }
    .slider input {
        width: 100%;
        margin: 0;
    }
    .value {
        min-width: 8ch;
        text-align: right;
        font-weight: 600;
        font-size: var(--fs-base);
    }
</style>
