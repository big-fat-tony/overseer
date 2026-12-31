<script>
    // The Review page's decoded games: open one in 3D, and where the files are.
    import { onDestroy, onMount } from "svelte"
    import { open } from "@tauri-apps/plugin-dialog"
    import FileServer from "$lib/components/review/FileServer.svelte"
    import OthersReplays from "$lib/components/review/OthersReplays.svelte"
    import { byOwner } from "$lib/review/library.js"
    import { modelsInUse } from "$lib/review/prepare.js"
    import { decoderLine } from "$lib/review/decoderUpdate.js"
    import { viewerState, viewerChoose, viewerDecodeNew, viewerDecoderUpdate, viewerUpdateDecoder } from "$lib/commands.js"
    import { Rotate3d, FolderOpen, Box, RotateCcw, ChevronRight, FileCog, RotateCw, Info, TriangleAlert } from "@lucide/svelte"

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

    // The decoder's update. While there is something to say, it is asked for again and again.
    const AGAIN = 2000
    /** @type {import("$lib/review/decoderUpdate.js").DecoderUpdate} */
    let update = null
    /** @type {ReturnType<typeof setTimeout> | undefined} */
    let timer
    let gone = false
    async function ask() {
        clearTimeout(timer)
        update = await viewerDecoderUpdate().catch(() => null)
        clearTimeout(timer)
        if (update && !gone) timer = setTimeout(ask, AGAIN)
    }
    onMount(ask)
    onDestroy(() => {
        gone = true
        clearTimeout(timer)
    })
    async function updateDecoder() {
        await viewerUpdateDecoder()
        update = { state: "working", part: 0, what: "Starting", waiting: false }
        clearTimeout(timer)
        timer = setTimeout(ask, AGAIN)
    }
    $: line = decoderLine(update)

    const TITLES = { games: "Folder with decoded games", models: "Folder with models", decoder: "Program that decodes replays" }
    async function choose(/** @type {"games" | "models" | "decoder"} */ what) {
        const path = await open({ directory: what !== "decoder", title: TITLES[what] })
        if (typeof path === "string") await set(what, path)
    }
    async function set(/** @type {string} */ what, /** @type {string | null} */ path) {
        await viewerChoose(what, path)
        await load()
    }
    async function decodeNew(/** @type {boolean} */ on) {
        await viewerDecodeNew(on)
        await load()
    }
    $: chosen = files?.folderChosen || files?.modelsChosen || files?.decoderChosen
    async function automatic() {
        for (const what of ["games", "models", "decoder"]) await viewerChoose(what, null)
        await load()
    }
    $: decoded = files?.games ?? []
    $: ({ own: games, others } = byOwner(decoded))
    /** The part that is shown, once there are games of others. @type {"mine" | "others"} */
    let part = "mine"
    $: mine = part === "mine" || !others.length
</script>

<section class="section">
    <div class="section-head">
        <h3>Review in 3D</h3>
        {#if decoded.length}<span class="muted small">{decoded.length} decoded</span>{/if}
    </div>
    {#if others.length}
        <div class="segmented parts" role="tablist" aria-label="Whose games">
            <button role="tab" aria-selected={mine} class:active={mine} on:click={() => (part = "mine")}>Mine ({games.length})</button>
            <button role="tab" aria-selected={!mine} class:active={!mine} on:click={() => (part = "others")}>Others ({others.length})</button>
        </div>
    {/if}
    {#if trouble}
        <p class="muted small">{trouble}</p>
    {:else if !mine}
        {#key files}<OthersReplays games={others} />{/key}
    {:else if files && !games.length}
        <div class="empty inline">
            <div class="empty-icon"><Rotate3d size={16} /></div>
            <p>No decoded games yet. Press Review on any game, and it is made ready to watch in 3D, without League.</p>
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
            <span>Models: <b>{modelsInUse(files)}</b></span>
            {#if files.ownInstead}
                <button class="btn btn-sm" on:click={() => set("models", null)}>Use League's models</button>
            {:else if files.modelsReady}
                <button class="btn btn-sm btn-ghost" on:click={() => set("models", "")}>Use Overseer's own models instead</button>
            {/if}
        </div>
        <div class="cluster">
            <button class="btn btn-sm" title={files.folder} on:click={() => choose("games")}><FolderOpen size={14} aria-hidden="true" />Folder of games</button>
            <button class="btn btn-sm" title={files.models ?? "Overseer's own models"} on:click={() => choose("models")}><Box size={14} aria-hidden="true" />Folder of models</button>
            <button class="btn btn-sm" title={files.decoder ?? "Not found"} on:click={() => choose("decoder")}><FileCog size={14} aria-hidden="true" />Decoder</button>
            {#if chosen}
                <button class="btn btn-sm btn-ghost" title="Forget what was chosen" on:click={automatic}><RotateCcw size={14} aria-hidden="true" />Find them by itself</button>
            {/if}
        </div>
        {#if files.decoder}
            <label class="check">
                <input type="checkbox" class="switch" checked={files.decodeNew} on:change={(e) => decodeNew(e.currentTarget.checked)} />
                <span>Decode new replays by itself, never while a game is running</span>
            </label>
        {:else}
            <p class="muted small">The program that decodes replays isn't on this computer. Without it, only games that are decoded already can be watched.</p>
        {/if}
        {#if line}
            <div class="notice" class:warn={update?.state === "failed"} role="status">
                {#if line.busy}<RotateCw size={16} class="spin" aria-hidden="true" />{:else if update?.state === "failed"}<TriangleAlert size={16} aria-hidden="true" />{:else}<Info size={16} aria-hidden="true" />{/if}
                <span class="grow">{line.text}</span>
                {#if line.button}<button class="btn btn-sm" on:click={updateDecoder}><RotateCw size={14} aria-hidden="true" />{line.button}</button>{/if}
            </div>
        {/if}
        {#if files.models && !files.modelsReady}
            <p class="muted small">There are no models in that folder, so Overseer's own are used.</p>
        {/if}
        <FileServer />
    {/if}
</section>

<style>
    .check {
        display: inline-flex;
        align-items: center;
        gap: var(--sp-2);
        cursor: pointer;
    }
    .grow {
        flex: 1;
    }
    .parts {
        align-self: flex-start;
    }
    .small {
        font-size: var(--fs-sm);
        margin: 0;
    }
</style>
