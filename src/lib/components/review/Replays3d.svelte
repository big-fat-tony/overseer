<script>
    // The Review page's decoded games: open one in 3D, and where the files are.
    import { onMount } from "svelte"
    import { open } from "@tauri-apps/plugin-dialog"
    import { viewerState, viewerSetFolder } from "$lib/commands.js"
    import { Rotate3d, FolderOpen, Box, RotateCcw, ChevronRight } from "@lucide/svelte"

    /** A game's name for people. @type {(id: number) => string} */
    export let name
    /** @type {(id: number) => boolean | undefined} */
    export let won

    const FEW = 5
    /** @type {any} */
    let files = null
    let trouble = ""
    let all = false

    async function load() {
        try {
            files = await viewerState()
        } catch (e) {
            trouble = String(e)
        }
    }
    onMount(load)

    async function choose(/** @type {boolean} */ models) {
        const folder = await open({ directory: true, title: models ? "Folder with models" : "Folder with decoded games" })
        if (typeof folder === "string") await set(models, folder)
    }
    async function set(/** @type {boolean} */ models, /** @type {string | null} */ folder) {
        await viewerSetFolder(models, folder)
        await load()
    }
    $: games = files?.games ?? []
</script>

<section class="section">
    <div class="section-head">
        <h3>Watch in 3D</h3>
        {#if games.length}<span class="muted small">{games.length} decoded</span>{/if}
    </div>
    {#if trouble}
        <p class="muted small">{trouble}</p>
    {:else if files && !games.length}
        <div class="empty inline">
            <div class="empty-icon"><Rotate3d size={16} /></div>
            <p>No decoded games yet. Games decoded on this computer show up here, to watch without League.</p>
        </div>
    {:else}
        <ul class="rows">
            {#each all ? games : games.slice(0, FEW) as g (g.gameId)}
                <li>
                    <a class="list-row" class:win={won(g.gameId) === true} class:loss={won(g.gameId) === false} href="/review/{g.gameId}/replay">
                        <span class="row-lead"><Rotate3d size={16} aria-hidden="true" /></span>
                        <div class="row-main"><span class="row-title">{name(g.gameId)}</span></div>
                        <ChevronRight size={16} aria-hidden="true" class="muted" />
                    </a>
                </li>
            {/each}
        </ul>
        {#if games.length > FEW && !all}
            <div class="cluster"><button class="btn btn-sm btn-ghost" on:click={() => (all = true)}>Show all</button></div>
        {/if}
    {/if}
    {#if files}
        <div class="cluster">
            <button class="btn btn-sm" title={files.folder} on:click={() => choose(false)}><FolderOpen size={14} aria-hidden="true" />Folder of games</button>
            <button class="btn btn-sm" title={files.models ?? "Overseer's own models"} on:click={() => choose(true)}><Box size={14} aria-hidden="true" />Folder of models</button>
            {#if files.models}
                <button class="btn btn-sm btn-ghost" on:click={() => set(true, null)}><RotateCcw size={14} aria-hidden="true" />Overseer's own models</button>
            {/if}
        </div>
        {#if files.models && !files.modelsReady}
            <p class="muted small">There are no models in that folder, so Overseer's own are used.</p>
        {/if}
    {/if}
</section>

<style>
    .small {
        font-size: var(--fs-sm);
        margin: 0;
    }
</style>
