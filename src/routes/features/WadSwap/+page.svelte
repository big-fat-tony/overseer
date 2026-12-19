<script>
    import { open } from "@tauri-apps/plugin-dialog"
    import { useFeatureSettings } from "$lib/features/useFeatureSettings.js"
    import PageHead from "$lib/components/PageHead.svelte"
    import { ArrowLeftRight, Pencil, X } from "@lucide/svelte"

    const { settings, loaded, saveSetting } = useFeatureSettings("WadSwap")

    let delay = 5000
    $: if ($loaded) delay = $settings.swapDelayMs ?? 5000
    $: patchedDir = $settings.patchedDir || ""
    $: skinsDir = $settings.skinsDir || ""
    $: gameDir = $settings.gameDir || ""

    async function choose(key, current) {
        const picked = await open({ directory: true, defaultPath: current || undefined })
        if (typeof picked === "string") saveSetting(key, picked)
    }
</script>

<div class="page">
    <PageHead icon={ArrowLeftRight} title="WAD Swap" feature="WadSwap"
              sub="Puts skins and patched game files in for each game, and the game's own files back once the match has loaded." />

    {#if $loaded}
        <section class="section">
            <div class="section-head"><h3>Files</h3><span class="muted small">Changes apply from the next champion select.</span></div>

            <div class="field">
                <span class="field-label">Skins</span>
                <div class="field-row">
                    <input class="input path" readonly value={skinsDir} placeholder="Not set: no skins are built"
                           title={skinsDir} aria-label="Skins folder" />
                    <button class="btn" on:click={() => choose("skinsDir", skinsDir)}><Pencil size={16} aria-hidden="true" />Change…</button>
                    {#if skinsDir}
                        <button class="btn btn-ghost" on:click={() => saveSetting("skinsDir", "")}><X size={16} aria-hidden="true" />Clear</button>
                    {/if}
                </div>
                <span class="field-help">Skin packages (.fantome or .zip), each made the champion's skin 0, as Rose's are. One per champion: they are built into the game's files at every champion select, and only again when something changed.</span>
            </div>

            <div class="field">
                <span class="field-label">Patched WADs</span>
                <div class="field-row">
                    <input class="input path" readonly value={patchedDir} placeholder="Not set"
                           title={patchedDir} aria-label="Patched WADs folder" />
                    <button class="btn" on:click={() => choose("patchedDir", patchedDir)}><Pencil size={16} aria-hidden="true" />Change…</button>
                    {#if patchedDir}
                        <button class="btn btn-ghost" on:click={() => saveSetting("patchedDir", "")}><X size={16} aria-hidden="true" />Clear</button>
                    {/if}
                </div>
                <span class="field-help">Laid out as the game's DATA/FINAL folder: Global.wad.client, Champions/Annie.wad.client… Each file replaces the game's whole file of the same path. Optional.</span>
            </div>

            <div class="field">
                <span class="field-label">League folder</span>
                <div class="field-row">
                    <input class="input path" readonly value={gameDir} placeholder="Found from the running client"
                           title={gameDir} aria-label="League folder" />
                    <button class="btn" on:click={() => choose("gameDir", gameDir)}><Pencil size={16} aria-hidden="true" />Change…</button>
                    {#if gameDir}
                        <button class="btn btn-ghost" on:click={() => saveSetting("gameDir", "")}><X size={16} aria-hidden="true" />Clear</button>
                    {/if}
                </div>
                <span class="field-help">The folder holding Game. Leave it empty to use the client's.</span>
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
