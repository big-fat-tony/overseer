<script>
    // The pop-out 3D replay: a slim title bar and the replay (see $lib/review/popout.js).
    import { onMount, onDestroy } from "svelte"
    import { listen, emitTo } from "@tauri-apps/api/event"
    import { getCurrentWindow } from "@tauri-apps/api/window"
    import { IS_MAC } from "$lib/platform.js"
    import { keepPlace, poppedReplay } from "$lib/review/popout.js"
    import Replay3d from "$lib/components/review/Replay3d.svelte"
    import WindowControls from "$lib/components/WindowControls.svelte"
    import { Clapperboard, Maximize2, Minimize2 } from "@lucide/svelte"

    let args = poppedReplay()
    /** bumped for another replay */
    let key = 0
    let name = ""
    let hasVideo = false
    let fullscreen = false
    /** @type {any} */
    let replay
    /** @type {(() => void)[]} */
    const unlisten = []

    const title = (/** @type {string} */ name) => (name ? `${name} - 3D replay` : "3D replay")
    $: getCurrentWindow().setTitle(title(name)).catch(() => {})

    onMount(async () => {
        const win = getCurrentWindow()
        unlisten.push(
            await listen("replay-load", (e) => load(e.payload)),
            await listen("replay-back", () => win.close()),
            await listen("replay-ask", sayWhere),
            await win.onCloseRequested(handOver),
            await keepPlace(win),
        )
    })
    onDestroy(() => unlisten.forEach((u) => u()))

    function load(/** @type {any} */ next) {
        // (the same game: only to the moment that was asked for)
        if (next.gameId && next.gameId === args?.gameId && replay?.goTo(next)) return
        args = next
        name = ""
        key++
    }
    /** The main window plays the video from here. */
    function sayWhere() {
        emitTo("main", "replay-now", { gameId: args?.gameId, ...replay?.stopHere() }).catch(() => {})
    }
    /** The main window goes on from here, once this one has let go of the graphics card. */
    async function handOver() {
        const state = replay?.letGo() ?? null
        await emitTo("main", "replay-closed", { gameId: args?.gameId, state }).catch(() => {})
    }

    async function setFullscreen(/** @type {boolean} */ on) {
        await getCurrentWindow().setFullscreen(on)
        fullscreen = on
    }
    function onKey(/** @type {KeyboardEvent} */ e) {
        const typing = e.target instanceof Element && e.target.closest("input, textarea, select")
        // (the replay's own keys come first: Escape closes its menus)
        if (e.defaultPrevented || typing || e.ctrlKey || e.metaKey || e.altKey) return
        if (e.key === "f" || e.key === "F") setFullscreen(!fullscreen)
        else if (e.key === "Escape" && fullscreen) setFullscreen(false)
    }
</script>

<svelte:window on:keydown={onKey} />

<div class="window">
    {#if !fullscreen}
        <div class="bar" data-tauri-drag-region>
            <b class="title truncate" data-tauri-drag-region>{title(name)}</b>
            {#if hasVideo}
                <button class="btn btn-ghost btn-icon btn-sm" on:click={() => replay?.watchVideo()} title="Watch the video at this moment" aria-label="Watch the video at this moment">
                    <Clapperboard size={14} strokeWidth={1.75} aria-hidden="true" />
                </button>
            {/if}
            <button class="btn btn-ghost btn-icon btn-sm" on:click={() => setFullscreen(true)} title="Full screen (F)" aria-label="Full screen">
                <Maximize2 size={14} strokeWidth={1.75} aria-hidden="true" />
            </button>
            {#if !IS_MAC}<WindowControls />{/if}
        </div>
    {/if}
    <div class="stage">
        {#if args}
            {#key key}
                <Replay3d bind:this={replay} bind:name bind:hasVideo gameId={args.gameId} start={args.start} videoPath={args.videoPath} speed={args.speed} play={args.play} state={args.state} windowed />
            {/key}
        {:else}
            <div class="empty"><p>No replay to show.</p></div>
        {/if}
    </div>
    {#if fullscreen}
        <button class="btn btn-ghost btn-icon btn-sm leave" on:click={() => setFullscreen(false)} title="Leave full screen (F)" aria-label="Leave full screen">
            <Minimize2 size={16} strokeWidth={1.75} aria-hidden="true" />
        </button>
    {/if}
</div>

<style>
    .window {
        position: fixed;
        inset: 0;
        display: flex;
        flex-direction: column;
        background: var(--bg);
        color: var(--text);
    }
    .bar {
        display: flex;
        align-items: center;
        gap: var(--sp-2);
        height: 30px;
        padding-left: var(--sp-3);
        background: var(--surface);
        border-bottom: 1px solid var(--border);
    }
    .title {
        flex: 1;
        min-width: 0;
        font-size: var(--fs-sm);
    }
    .stage {
        flex: 1;
        min-height: 0;
    }
    /* only while the pointer is in its corner */
    .leave {
        position: absolute;
        top: 0;
        right: 0;
        z-index: 5;
        width: 48px;
        height: 48px;
        opacity: 0;
    }
    .leave:hover,
    .leave:focus-visible {
        opacity: 1;
    }
</style>
