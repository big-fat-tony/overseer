<script>
    // A recording played inside the app, from a given second, with its chapters to jump to.
    import { onMount, onDestroy, createEventDispatcher } from "svelte"
    import { convertFileSrc } from "@tauri-apps/api/core"
    import { allowVideo } from "$lib/commands.js"

    /** the recording's path */
    export let path
    /** seconds into the video to start at */
    export let start = 0
    export let title = ""
    /** @type {{ start: number, title: string }[]} */
    export let chapters = []

    const dispatch = createEventDispatcher()
    /** @type {HTMLVideoElement} */
    let video
    let src = ""
    let error = ""
    let now = 0

    onMount(async () => {
        try {
            await allowVideo(path)
            src = convertFileSrc(path)
        } catch (e) {
            error = String(e)
        }
        window.addEventListener("keydown", onKey)
    })
    onDestroy(() => window.removeEventListener("keydown", onKey))

    function onKey(/** @type {KeyboardEvent} */ e) {
        if (e.key === "Escape") dispatch("close")
    }

    function seek(/** @type {number} */ s) {
        if (!video) return
        video.currentTime = Math.max(0, s)
        video.play().catch(() => {})
    }

    const clock = (/** @type {number} */ s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`
    $: current = chapters.reduce((c, ch, i) => (ch.start <= now + 0.5 ? i : c), -1)
</script>

<div class="backdrop" role="presentation" on:click|self={() => dispatch("close")}>
    <div class="player" role="dialog" aria-label={title || "Video"}>
        <div class="bar">
            <b class="title">{title}</b>
            <button class="close" on:click={() => dispatch("close")} title="Close (Esc)">✕</button>
        </div>
        {#if error}
            <p class="error">{error}</p>
        {:else if src}
            <!-- svelte-ignore a11y-media-has-caption -->
            <video bind:this={video} bind:currentTime={now} {src} controls autoplay preload="auto"
                   on:loadedmetadata={() => seek(start)}></video>
        {/if}
        {#if chapters.length}
            <div class="chapters">
                {#each chapters as ch, i}
                    <button class:on={i === current} on:click={() => seek(ch.start)}>
                        <span class="t">{clock(ch.start)}</span> {ch.title}
                    </button>
                {/each}
            </div>
        {/if}
    </div>
</div>

<style>
    .backdrop {
        position: fixed;
        inset: 0;
        background: rgba(0, 0, 0, 0.7);
        display: flex;
        align-items: center;
        justify-content: center;
        z-index: 100;
    }
    .player {
        width: min(1200px, 94vw);
        max-height: 94vh;
        background: var(--surface);
        border: 1px solid var(--border);
        border-radius: var(--radius);
        display: flex;
        flex-direction: column;
        overflow: hidden;
    }
    .bar {
        display: flex;
        align-items: center;
        padding: 8px 12px;
        gap: 10px;
    }
    .title {
        flex: 1;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }
    .close {
        background: none;
        border: none;
        color: inherit;
        font-size: 1.1rem;
        cursor: pointer;
    }
    video {
        width: 100%;
        max-height: 70vh;
        background: #000;
    }
    .chapters {
        display: flex;
        gap: 6px;
        padding: 8px 12px;
        overflow-x: auto;
        max-height: 18vh;
        flex-wrap: wrap;
    }
    .chapters button {
        font-size: 0.8rem;
        border: 1px solid var(--border);
        background: var(--surface);
        color: var(--text);
        border-radius: 6px;
        padding: 2px 8px;
        cursor: pointer;
        white-space: nowrap;
    }
    .chapters button.on {
        border-color: #338ced;
        background: rgba(51, 140, 237, 0.15);
    }
    .t {
        font-variant-numeric: tabular-nums;
        font-weight: 600;
    }
    .error {
        color: #d0505a;
        padding: 12px;
    }
</style>
