<script>
    import { onMount } from "svelte"
    import { open } from "@tauri-apps/plugin-dialog"
    import { listChampions, wadSwapSkins } from "$lib/commands.js"
    import { useFeatureSettings } from "$lib/features/useFeatureSettings.js"
    import PageHead from "$lib/components/PageHead.svelte"
    import { ArrowLeftRight, Pencil, Plus, X } from "@lucide/svelte"

    const { settings, loaded, saveSetting } = useFeatureSettings("WadSwap")

    let delay = 5000
    $: if ($loaded) delay = $settings.swapDelayMs ?? 5000
    $: patchedDir = $settings.patchedDir || ""
    $: skinsDir = $settings.skinsDir || ""
    $: gameDir = $settings.gameDir || ""

    /** @type {[string, number][]} */
    let champions = []
    let pickChampion = ""
    /** @type {{ id: number, name: string }[]} */
    let skinsOf = []
    let pickSkin = ""
    let skinsError = ""
    /** Skin names already looked up, by skin id */
    let skinNames = {}

    $: choices = $settings.skinChoices || {}
    $: championName = Object.fromEntries(champions.map(([name, id]) => [String(id), name]))

    onMount(async () => {
        try {
            champions = (await listChampions()).slice().sort((a, b) => a[0].localeCompare(b[0]))
        } catch { champions = [] }
    })

    async function loadSkins() {
        skinsOf = []
        pickSkin = ""
        skinsError = ""
        if (!pickChampion) return
        try {
            skinsOf = await wadSwapSkins(Number(pickChampion))
            for (const s of skinsOf) skinNames[s.id] = s.name
        } catch (e) {
            skinsError = String(e)
        }
    }

    function addChoice() {
        if (!pickChampion || !pickSkin) return
        saveSetting("skinChoices", { ...choices, [pickChampion]: Number(pickSkin) })
        pickSkin = ""
    }

    function removeChoice(championId) {
        const next = { ...choices }
        delete next[championId]
        saveSetting("skinChoices", next)
    }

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
            <div class="section-head"><h3>Skins</h3><span class="muted small">Made from your game's own files, for the champion you lock.</span></div>

            {#if Object.keys(choices).length}
                <ul class="rows">
                    {#each Object.entries(choices) as [championId, skinId]}
                        <li class="list-row">
                            <div class="row-main">
                                <span class="row-title">{championName[championId] ?? `Champion ${championId}`}</span>
                                <span class="row-meta">{skinNames[skinId] ?? `Skin ${skinId % 1000}`}</span>
                            </div>
                            <button class="btn btn-ghost" aria-label="Remove" on:click={() => removeChoice(championId)}><X size={16} aria-hidden="true" /></button>
                        </li>
                    {/each}
                </ul>
            {/if}

            <div class="field-row pick">
                <select class="input" bind:value={pickChampion} on:change={loadSkins} aria-label="Champion">
                    <option value="">Champion…</option>
                    {#each champions as [name, id]}
                        <option value={String(id)}>{name}</option>
                    {/each}
                </select>
                <select class="input" bind:value={pickSkin} disabled={!skinsOf.length} aria-label="Skin">
                    <option value="">Skin…</option>
                    {#each skinsOf as s}
                        <option value={String(s.id)}>{s.name}</option>
                    {/each}
                </select>
                <button class="btn" disabled={!pickChampion || !pickSkin} on:click={addChoice}><Plus size={16} aria-hidden="true" />Add</button>
            </div>
            {#if skinsError}<span class="field-help error">{skinsError}</span>{/if}
            <span class="field-help">Once you lock a champion that has a skin here, it is built into the game's files for that game. The client must be running to list skins.</span>
        </section>

        <section class="section">
            <div class="section-head"><h3>Files</h3><span class="muted small">Changes apply from the next champion select.</span></div>

            <div class="field">
                <span class="field-label">Skin packages</span>
                <div class="field-row">
                    <input class="input path" readonly value={skinsDir} placeholder="Not set: no skins are built"
                           title={skinsDir} aria-label="Skins folder" />
                    <button class="btn" on:click={() => choose("skinsDir", skinsDir)}><Pencil size={16} aria-hidden="true" />Change…</button>
                    {#if skinsDir}
                        <button class="btn btn-ghost" on:click={() => saveSetting("skinsDir", "")}><X size={16} aria-hidden="true" />Clear</button>
                    {/if}
                </div>
                <span class="field-help">Skin packages (.fantome or .zip), each made the champion's skin 0, as Rose's are. Used for a champion that has no skin chosen above: the package of the champion you lock is built in.</span>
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
    .pick {
        display: flex;
        gap: var(--sp-2);
        flex-wrap: wrap;
        margin-top: var(--sp-2);
    }
    .pick select {
        min-width: 180px;
    }
    .error {
        color: var(--danger);
    }
    .row-main {
        flex-direction: column;
        align-items: flex-start;
        gap: 0;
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
