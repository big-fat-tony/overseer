<script>
    // Dodging real skill shots in 3D. All of it is in the viewer's module (viewer/crates/train and
    // web/src/train.rs, WebAssembly), which loads only when this page or a replay opens.
    import { onMount, onDestroy } from "svelte"
    import { convertFileSrc } from "@tauri-apps/api/core"
    import { viewerState } from "$lib/commands.js"
    import { viewerOptions } from "$lib/review/prepare.js"
    import { TriangleAlert } from "@lucide/svelte"

    /** @type {HTMLElement} */
    let host
    /** @type {any} */
    let trainer = null
    let gone = false
    /** Why there is nothing to see. */
    let trouble = ""

    // convertFileSrc also encodes the slashes, so it only gives the address of the scheme
    const at = (/** @type {string} */ path) => convertFileSrc("", "viewer").replace(/\/$/, "") + "/" + path

    onMount(async () => {
        /** @type {any} */
        let made
        try {
            // built by `pnpm viewer` into static/, not a module of this app
            const code = "/viewer/ovr_web.js"
            made = await import(/* @vite-ignore */ code)
            await made.default()
        } catch (e) {
            trouble = "The 3D viewer is not part of this build."
            return
        }
        try {
            const files = await viewerState()
            if (!gone) trainer = new made.Trainer(host, viewerOptions(files, at))
        } catch (e) {
            trouble = `The trainer could not start: ${e}`
        }
    })
    onDestroy(() => {
        gone = true
        trainer?.destroy()
        trainer = null
    })
</script>

<div class="trainer">
    {#if trouble}
        <div class="empty">
            <div class="empty-icon"><TriangleAlert size={24} aria-hidden="true" /></div>
            <h2>Nothing to show</h2>
            <p>{trouble}</p>
        </div>
    {/if}
    <div class="host" class:hidden={!!trouble} bind:this={host}></div>
</div>

<style>
    /* the whole page, without its margins */
    .trainer {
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
    .trainer > .empty {
        margin: auto;
    }
</style>
