<script>
    // The dodge trainer: here, or in its own window as large as the game (see $lib/dodge/window.js).
    import { onMount, onDestroy } from "svelte"
    import { listen } from "@tauri-apps/api/event"
    import { dodgeWindow, popOutDodge } from "$lib/dodge/window.js"
    import Trainer from "$lib/dodge/Trainer.svelte"
    import { Footprints, PictureInPicture2 } from "@lucide/svelte"

    /** null: not known yet @type {boolean | null} */
    let away = null
    let trouble = ""
    /** @type {(() => void) | null} */
    let unlisten = null
    let gone = false
    // (while a new window opens, the end of the last one may still be told)
    let opening = false
    const ended = () => {
        if (!opening) away = false
    }

    onMount(async () => {
        const end = await listen("dodge-closed", ended).catch(() => null)
        if (gone) return end?.()
        unlisten = end
        away = !!(await watched())
    })
    onDestroy(() => {
        gone = true
        unlisten?.()
    })

    // (it is also gone when nobody closed it, and then it can't tell)
    async function watched() {
        const win = await dodgeWindow().catch(() => null)
        win?.once("tauri://destroyed", async () => {
            if (!(await dodgeWindow().catch(() => null))) ended()
        }).catch(() => {})
        return win
    }
    async function popOut() {
        trouble = ""
        const was = away
        // (one 3D picture at a time)
        away = opening = true
        try {
            await popOutDodge()
            away = !!(await watched())
        } catch (e) {
            away = was
            trouble = `The window could not be opened: ${e}`
        } finally {
            opening = false
        }
    }
    async function back() {
        const win = await dodgeWindow().catch(() => null)
        if (win) win.close()
        else away = false
    }
</script>

<div class="page">
    {#if away}
        <div class="empty">
            <div class="empty-icon"><Footprints size={24} aria-hidden="true" /></div>
            <h2>In its own window</h2>
            <p>The dodge trainer is as large there as your game.</p>
            <div class="row">
                <button class="btn btn-primary" on:click={popOut}>Go there</button>
                <button class="btn" on:click={back}>Play here</button>
            </div>
        </div>
    {:else if away === false}
        <Trainer />
        <button class="btn out" on:click={popOut} title="Play in its own window, as large as your game">
            <PictureInPicture2 size={16} strokeWidth={1.75} aria-hidden="true" /> As large as the game
        </button>
        {#if trouble}<p class="trouble">{trouble}</p>{/if}
    {/if}
</div>

<style>
    /* the whole page, without its margins */
    .page {
        position: relative;
        height: calc(100% + var(--page-pad-y) + var(--sp-12));
        margin: calc(-1 * var(--page-pad-y)) calc(-1 * var(--page-pad-x)) calc(-1 * var(--sp-12));
        display: flex;
        flex-direction: column;
    }
    .empty {
        margin: auto;
    }
    .row {
        display: flex;
        justify-content: center;
        gap: var(--sp-2);
        margin-top: var(--sp-3);
    }
    .out {
        position: absolute;
        top: var(--sp-3);
        right: var(--sp-3);
    }
    /* not in the way of a round, nor over the pictures of champions and skins */
    .page:has(:global(.ovr-train.playing), :global(.ovr-train-panel.aside.on)) .out {
        display: none;
    }
    .trouble {
        position: absolute;
        top: 56px;
        right: var(--sp-3);
        color: var(--danger);
    }
</style>
