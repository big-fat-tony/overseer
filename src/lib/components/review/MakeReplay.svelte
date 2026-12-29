<script>
    // In the video player: this game is not ready in 3D yet. Offers to make it, says how far it is or why
    // it can't be had, and the video plays on meanwhile.
    import { onDestroy, createEventDispatcher } from "svelte"
    import { FileCog, Rotate3d, RotateCw } from "@lucide/svelte"
    import { viewerPrepare } from "$lib/commands.js"
    import { askAgainIn, wordsFor } from "$lib/review/prepare.js"

    /** @type {number} */
    export let gameId

    const dispatch = createEventDispatcher()
    /** What `viewer_prepare` said last; null: not asked for yet. @type {any} */
    let step = null
    let gone = false
    let timer = 0

    async function make(again = false) {
        clearTimeout(timer)
        step ??= { state: "asking" }
        try {
            step = await viewerPrepare(gameId, again)
        } catch (e) {
            step = { state: "failed", why: String(e) }
        }
        const wait = askAgainIn(step)
        if (wait && !gone) timer = setTimeout(make, wait)
    }
    onDestroy(() => {
        gone = true
        clearTimeout(timer)
    })

    $: ready = step?.state === "ready"
    $: words = !step
        ? { title: "Not ready in 3D yet", text: "Overseer can make the 3D replay of this game now. You can keep watching meanwhile.", busy: false }
        : ready
          ? { title: "The 3D replay is ready", text: "It opens at the moment the video is at.", busy: false }
          : wordsFor(step)
    $: part = Math.round((words.part ?? 0) * 100)
</script>

<div class="make" role="dialog" aria-label="3D replay">
    <div role="status">
        <b>{words.title}</b>
        {#if words.text}<p>{words.text}</p>{/if}
    </div>
    {#if words.busy}
        <div class="done" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={part} aria-label={words.title}>
            <div style="width: {Math.max(2, part)}%"></div>
        </div>
    {/if}
    {#if !step}
        <button class="btn btn-primary btn-sm" on:click={() => make()}><Rotate3d size={14} aria-hidden="true" />Make the 3D replay</button>
    {:else if ready}
        <button class="btn btn-primary btn-sm" on:click={() => dispatch("open")}><Rotate3d size={14} aria-hidden="true" />Watch in 3D</button>
    {:else if words.setup}
        <button class="btn btn-sm" on:click={() => dispatch("open")}><FileCog size={14} aria-hidden="true" />Choose the decoder</button>
    {:else if words.again}
        <button class="btn btn-sm" on:click={() => make(true)}><RotateCw size={14} aria-hidden="true" />Try again</button>
    {/if}
</div>

<style>
    .make {
        position: absolute;
        top: var(--sp-3);
        right: var(--sp-3);
        z-index: 2;
        width: min(320px, calc(100% - 2 * var(--sp-3)));
        display: flex;
        flex-direction: column;
        align-items: flex-start;
        gap: var(--sp-3);
        padding: var(--sp-3) var(--sp-4) var(--sp-4);
        background: var(--surface-translucent);
        border: 1px solid var(--border-strong);
        border-radius: var(--radius-lg);
        box-shadow: var(--shadow-lg);
        backdrop-filter: blur(8px);
        font-size: var(--fs-sm);
    }
    p {
        margin: var(--sp-1) 0 0;
        color: var(--text-muted);
    }
    .done {
        width: 100%;
        height: 4px;
        overflow: hidden;
        background: var(--surface-3);
        border-radius: 2px;
    }
    .done div {
        height: 100%;
        background: var(--accent);
    }
</style>
