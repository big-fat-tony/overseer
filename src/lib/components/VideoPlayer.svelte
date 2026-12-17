<script>
    // A recording played inside the app, filling the window, from a given second, with its
    // chapters to jump to and keys for skipping, speed and chapters (see $lib/videos/player.js).
    import { onMount, onDestroy, createEventDispatcher } from "svelte"
    import { convertFileSrc } from "@tauri-apps/api/core"
    import { getCurrentWindow } from "@tauri-apps/api/window"
    import { allowVideo } from "$lib/commands.js"
    import { SKIP_S, KEY_HELP, stepSpeed, chapterAt, nextChapter, prevChapter, keyAction } from "$lib/videos/player.js"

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
    let speed = 1
    let fullscreen = false
    let showHelp = false
    /** a short note on what a key did ("+5 s", "1.5×") */
    let flash = ""
    /** @type {any} */
    let flashTimer

    onMount(async () => {
        try {
            await allowVideo(path)
            src = convertFileSrc(path)
        } catch (e) {
            error = String(e)
        }
        // capture: before the video element's own arrow-key handling
        window.addEventListener("keydown", onKey, true)
    })
    onDestroy(() => {
        window.removeEventListener("keydown", onKey, true)
        clearTimeout(flashTimer)
        if (fullscreen) setFullscreen(false)
    })

    function note(/** @type {string} */ text) {
        flash = text
        clearTimeout(flashTimer)
        flashTimer = setTimeout(() => (flash = ""), 900)
    }

    async function setFullscreen(/** @type {boolean} */ on) {
        try {
            await getCurrentWindow().setFullscreen(on)
            fullscreen = on
        } catch (e) {
            note("Full screen isn't available")
        }
    }

    function close() {
        if (fullscreen) setFullscreen(false)
        dispatch("close")
    }

    function seek(/** @type {number} */ s) {
        if (!video) return
        video.currentTime = Math.max(0, Math.min(s, video.duration || s))
        video.play().catch(() => {})
    }

    function setSpeed(/** @type {number} */ s) {
        speed = s
        if (video) video.playbackRate = s
        note(`${s}×`)
    }

    function onKey(/** @type {KeyboardEvent} */ e) {
        const target = /** @type {HTMLElement} */ (e.target)
        if (target?.tagName === "INPUT" || target?.tagName === "TEXTAREA") return
        const action = keyAction(e)
        if (!action) return
        e.preventDefault()
        e.stopPropagation()
        switch (action) {
            case "forward":
                seek(now + SKIP_S)
                note(`+${SKIP_S} s`)
                break
            case "back":
                seek(now - SKIP_S)
                note(`−${SKIP_S} s`)
                break
            case "toggle":
                if (video?.paused) video.play().catch(() => {})
                else video?.pause()
                break
            case "faster":
                setSpeed(stepSpeed(speed, 1))
                break
            case "slower":
                setSpeed(stepSpeed(speed, -1))
                break
            case "normalSpeed":
                setSpeed(1)
                break
            case "nextChapter": {
                const t = nextChapter(chapters, now)
                if (t === null) note("Last chapter")
                else {
                    seek(t)
                    note(chapters[chapterAt(chapters, t)]?.title ?? "")
                }
                break
            }
            case "prevChapter": {
                const t = prevChapter(chapters, now)
                seek(t)
                note(chapters[chapterAt(chapters, t)]?.title ?? "Start")
                break
            }
            case "fullscreen":
                setFullscreen(!fullscreen)
                break
            case "mute":
                if (video) {
                    video.muted = !video.muted
                    note(video.muted ? "Muted" : "Sound on")
                }
                break
            case "close":
                if (showHelp) showHelp = false
                else if (fullscreen) setFullscreen(false)
                else close()
                break
        }
    }

    const clock = (/** @type {number} */ s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`
    $: current = chapterAt(chapters, now)
</script>

<div class="player" role="dialog" aria-label={title || "Video"}>
    <div class="bar">
        <b class="title">{title}</b>
        {#if current >= 0}<span class="muted">{chapters[current].title}</span>{/if}
        <span class="speed" class:off={speed === 1} title="[ and ] change the speed">{speed}×</span>
        <button class="icon" on:click={() => (showHelp = !showHelp)} title="Keys">⌨</button>
        <button class="icon" on:click={() => setFullscreen(!fullscreen)} title="Full screen (F)">{fullscreen ? "⤡" : "⤢"}</button>
        <button class="icon" on:click={close} title="Close (Esc)">✕</button>
    </div>

    <div class="stage">
        {#if error}
            <p class="error">{error}</p>
        {:else if src}
            <!-- svelte-ignore a11y-media-has-caption -->
            <video bind:this={video} bind:currentTime={now} {src} controls autoplay preload="auto"
                   on:loadedmetadata={() => { video.playbackRate = speed; seek(start) }}
                   on:ratechange={() => (speed = video.playbackRate)}></video>
        {/if}
        {#if flash}<div class="flash">{flash}</div>{/if}
        {#if showHelp}
            <div class="help">
                {#each KEY_HELP as [k, what]}<kbd>{k}</kbd><span>{what}</span>{/each}
            </div>
        {/if}
    </div>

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

<style>
    .player {
        position: fixed;
        inset: 0;
        z-index: 100;
        background: #000;
        display: flex;
        flex-direction: column;
        color: #e6e6e6;
    }
    .bar {
        display: flex;
        align-items: center;
        padding: 6px 12px;
        gap: 12px;
        background: #0b0d10;
        border-bottom: 1px solid #1d222a;
    }
    .title {
        flex: 1;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }
    .muted {
        opacity: 0.6;
        font-size: 0.85rem;
        white-space: nowrap;
    }
    .speed {
        font-variant-numeric: tabular-nums;
        font-weight: 700;
        color: #d29922;
    }
    .speed.off {
        opacity: 0.4;
        color: inherit;
        font-weight: 400;
    }
    .icon {
        background: none;
        border: none;
        color: inherit;
        font-size: 1.1rem;
        cursor: pointer;
        padding: 2px 4px;
    }
    .stage {
        flex: 1;
        min-height: 0;
        position: relative;
        display: flex;
    }
    video {
        width: 100%;
        height: 100%;
        object-fit: contain;
        background: #000;
    }
    .flash {
        position: absolute;
        top: 18px;
        left: 50%;
        transform: translateX(-50%);
        background: rgba(0, 0, 0, 0.7);
        padding: 6px 14px;
        border-radius: 8px;
        font-weight: 700;
        pointer-events: none;
    }
    .help {
        position: absolute;
        top: 12px;
        right: 12px;
        background: rgba(11, 13, 16, 0.92);
        border: 1px solid #1d222a;
        border-radius: 8px;
        padding: 12px 14px;
        display: grid;
        grid-template-columns: auto auto;
        gap: 6px 14px;
        font-size: 0.85rem;
    }
    kbd {
        font-family: inherit;
        font-weight: 700;
        text-align: right;
    }
    .chapters {
        display: flex;
        gap: 6px;
        padding: 6px 12px;
        overflow-x: auto;
        background: #0b0d10;
        border-top: 1px solid #1d222a;
    }
    .chapters button {
        font-size: 0.8rem;
        border: 1px solid #1d222a;
        background: #12161c;
        color: inherit;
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
        margin: auto;
    }
</style>
