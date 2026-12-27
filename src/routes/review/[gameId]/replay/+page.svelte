<script>
    // A game played again in 3D from its decoded replay, with what the coach said about it.
    // The viewer (viewer/, WebAssembly) loads only when this page opens.
    import { onMount, onDestroy } from "svelte"
    import { page } from "$app/stores"
    import { convertFileSrc } from "@tauri-apps/api/core"
    import { viewerState, listMatchStats, listChampions } from "$lib/commands.js"
    import { ArrowLeft, Rotate3d, TriangleAlert } from "@lucide/svelte"

    const gameId = Number($page.params.gameId)
    const start = Number($page.url.searchParams.get("t") ?? 0)

    /** @type {HTMLElement} */
    let host
    /** @type {any} */
    let viewer = null
    let gone = false
    /** Why there is nothing to see. */
    let trouble = ""
    let missing = false

    // convertFileSrc also encodes the slashes, so it only gives the address of the scheme
    const at = (/** @type {string} */ path) => convertFileSrc("", "viewer").replace(/\/$/, "") + "/" + path

    onMount(async () => {
        try {
            const files = await viewerState()
            if (!files.games.some((/** @type {any} */ g) => g.gameId === gameId)) {
                missing = true
                return
            }
            // built by `pnpm viewer` into static/, not a module of this app
            const code = "/viewer/ovr_web.js"
            const made = await import(/* @vite-ignore */ code)
            await made.default()
            if (gone) return
            viewer = new made.Viewer(host, { assets: files.modelsReady ? at("models") : undefined, keys: "page" })
            await viewer.load(at(`games/${gameId}`))
            if (gone) return
            if (start > 0) viewer.seek(start)
            const me = await own()
            if (!gone && me >= 0) viewer.follow(me)
        } catch (e) {
            // (a page that was left while it loaded has nothing to say)
            if (!gone) trouble = viewer ? "This game could not be opened. Decode it again with this version of the viewer." : "The 3D viewer is not part of this build."
        }
    })
    /** The player to follow: the user's own champion; -1 when overseer doesn't know this game. */
    async function own() {
        try {
            const [games, champions] = await Promise.all([listMatchStats(), listChampions()])
            const id = games.find((/** @type {any} */ g) => g.gameId === gameId)?.me.championId
            const name = champions.find((/** @type {any} */ c) => c[1] === id)?.[0]
            return name ? viewer.players().indexOf(name) : -1
        } catch (e) {
            return -1
        }
    }
    onDestroy(() => {
        gone = true
        viewer?.destroy()
        viewer = null
    })
</script>

<div class="replay">
    {#if missing}
        <div class="empty">
            <div class="empty-icon"><Rotate3d size={24} aria-hidden="true" /></div>
            <h2>Not decoded yet</h2>
            <p>There is no decoded replay of this game on this computer.</p>
            <a class="btn" href="/review/{gameId}"><ArrowLeft size={16} aria-hidden="true" />Back to the review</a>
        </div>
    {:else if trouble}
        <div class="empty">
            <div class="empty-icon"><TriangleAlert size={24} aria-hidden="true" /></div>
            <h2>Nothing to show</h2>
            <p>{trouble}</p>
            <a class="btn" href="/review"><ArrowLeft size={16} aria-hidden="true" />Back to Review</a>
        </div>
    {/if}
    <div class="host" class:hidden={missing || !!trouble} bind:this={host}></div>
</div>

<style>
    /* the whole page, without its margins */
    .replay {
        height: calc(100% + var(--page-pad-y) + var(--sp-12));
        margin: calc(-1 * var(--page-pad-y)) calc(-1 * var(--page-pad-x)) calc(-1 * var(--sp-12));
        display: flex;
        flex-direction: column;
    }
    .host {
        flex: 1;
        min-height: 0;
    }
    .hidden {
        display: none;
    }
    .empty {
        margin: auto;
    }
</style>
