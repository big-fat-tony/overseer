<script>
    // A recording played inside the app, filling the window, from a given second, with its
    // chapters to jump to and keys for skipping, speed and chapters (see $lib/videos/player.js).
    // Docked, it sits at the window's right edge instead, so the page beside it stays usable:
    // reviewing while you watch.
    import { onMount, onDestroy, createEventDispatcher } from "svelte"
    import { convertFileSrc } from "@tauri-apps/api/core"
    import { getCurrentWindow } from "@tauri-apps/api/window"
    import { Keyboard, Maximize2, Minimize2, X, CircleX, PanelRight, Expand, BookmarkPlus, PauseCircle, ExternalLink } from "@lucide/svelte"
    import { allowVideo } from "$lib/commands.js"
    import { SKIP_S, KEY_HELP, stepSpeed, chapterAt, nextChapter, prevChapter, keyAction } from "$lib/videos/player.js"

    /** the recording's path */
    export let path
    /** seconds into the video to start at */
    export let start = 0
    export let title = ""
    /** @type {{ start: number, title: string }[]} */
    export let chapters = []
    /** beside the page rather than over it; the user can switch */
    export let docked = false
    /** offer "Add a moment here" (dispatches `moment` with the video second) */
    export let canMark = false
    /** offer "Pop out" (dispatches `popout` with the video second; the page opens the window) */
    export let canPopOut = false
    /** pause while a text field on the page has focus */
    let pauseOnType = localStorage.getItem("player.pauseOnType") !== "0"

    /** Jump to a second of the video, from the page (a moment's Watch button). */
    export function seekTo(/** @type {number} */ s) {
        seek(s)
    }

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
        window.addEventListener("focusin", onFocus)
    })
    onDestroy(() => {
        window.removeEventListener("keydown", onKey, true)
        window.removeEventListener("focusin", onFocus)
        clearTimeout(flashTimer)
        if (fullscreen) setFullscreen(false)
    })

    const typing = (/** @type {any} */ t) => t?.tagName === "TEXTAREA" || (t?.tagName === "INPUT" && !["checkbox", "radio", "range"].includes(t.type))

    function onFocus(/** @type {FocusEvent} */ e) {
        if (!docked || !pauseOnType || !video || video.paused || !typing(e.target)) return
        video.pause()
        note("Paused while you write")
    }

    function togglePauseOnType() {
        pauseOnType = !pauseOnType
        localStorage.setItem("player.pauseOnType", pauseOnType ? "1" : "0")
        note(pauseOnType ? "Pauses while you write" : "Keeps playing while you write")
    }

    function mark() {
        video?.pause()
        dispatch("moment", { videoS: now })
    }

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
        if (target?.tagName === "INPUT" || target?.tagName === "TEXTAREA" || target?.tagName === "SELECT") return
        // docked, the page's buttons keep Space and Enter
        if (docked && target?.tagName === "BUTTON" && !target.closest(".player") && (e.key === " " || e.key === "Enter")) return
        const action = keyAction(e)
        if (!action) return
        // docked, Page Up and Down scroll the page beside it
        if (docked && (e.key === "PageUp" || e.key === "PageDown")) return
        if (action === "mark" && !canMark) return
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
            case "mark":
                mark()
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

<div class="player" class:docked role={docked ? "region" : "dialog"} aria-label={title || "Video"}>
    <div class="bar">
        <b class="title">{title}</b>
        {#if current >= 0}<span class="chapter">{chapters[current].title}</span>{/if}
        <span class="speed" class:off={speed === 1} title="[ and ] change the speed">{speed}×</span>
        <div class="tools">
            {#if canMark}
                <button class="btn btn-sm mark" on:click={mark} title="Pause and add a moment at this time (B)">
                    <BookmarkPlus size={16} strokeWidth={1.75} aria-hidden="true" />Add moment
                </button>
            {/if}
            {#if docked}
                <button class="btn btn-ghost btn-icon btn-sm" class:on={pauseOnType} aria-pressed={pauseOnType}
                        on:click={togglePauseOnType} title="Pause while you write" aria-label="Pause while you write">
                    <PauseCircle size={16} strokeWidth={1.75} aria-hidden="true" />
                </button>
            {/if}
            {#if canMark}
                <button class="btn btn-ghost btn-icon btn-sm" on:click={() => (docked = !docked)}
                        title={docked ? "Fill the window" : "Dock beside the review"} aria-label={docked ? "Fill the window" : "Dock beside the review"}>
                    <svelte:component this={docked ? Expand : PanelRight} size={16} strokeWidth={1.75} aria-hidden="true" />
                </button>
            {/if}
            {#if canPopOut}
                <button class="btn btn-ghost btn-icon btn-sm" on:click={() => { video?.pause(); dispatch("popout", { videoS: now }) }}
                        title="Pop out into its own window" aria-label="Pop out into its own window">
                    <ExternalLink size={16} strokeWidth={1.75} aria-hidden="true" />
                </button>
            {/if}
            <button class="btn btn-ghost btn-icon btn-sm" class:on={showHelp} aria-pressed={showHelp}
                    on:click={() => (showHelp = !showHelp)} title="Keys" aria-label="Keys">
                <Keyboard size={16} strokeWidth={1.75} aria-hidden="true" />
            </button>
            <button class="btn btn-ghost btn-icon btn-sm" on:click={() => setFullscreen(!fullscreen)}
                    title={fullscreen ? "Leave full screen (F)" : "Full screen (F)"}
                    aria-label={fullscreen ? "Leave full screen" : "Full screen"}>
                <svelte:component this={fullscreen ? Minimize2 : Maximize2} size={16} strokeWidth={1.75} aria-hidden="true" />
            </button>
            <button class="btn btn-ghost btn-icon btn-sm" on:click={close} title="Close (Esc)" aria-label="Close">
                <X size={16} strokeWidth={1.75} aria-hidden="true" />
            </button>
        </div>
    </div>

    <div class="stage">
        {#if error}
            <div class="notice error failed"><CircleX size={16} strokeWidth={1.75} aria-hidden="true" /><span>{error}</span></div>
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
                <button class="chip" aria-pressed={i === current} on:click={() => seek(ch.start)}>
                    <span class="t">{clock(ch.start)}</span> {ch.title}
                </button>
            {/each}
        </div>
    {/if}
</div>

<style>
    /* An overlay over video: stays dark (black stage), controls use the global button classes. */
    .player {
        position: fixed;
        inset: 0;
        z-index: 100;
        background: #000;
        display: flex;
        flex-direction: column;
        color: var(--text);
    }
    .player.docked {
        inset: var(--titlebar-h) 0 0 auto;
        width: var(--dock-w);
        z-index: 40;
        border-left: 1px solid var(--border);
        box-shadow: var(--shadow-lg);
    }
    .docked .title {
        font-size: var(--fs-sm);
    }
    .docked .chapter {
        display: none;
    }
    .mark {
        white-space: nowrap;
    }
    .bar {
        display: flex;
        align-items: center;
        padding: var(--sp-1) var(--sp-2) var(--sp-1) var(--sp-4);
        gap: var(--sp-3);
        min-height: 40px;
        background: var(--bg);
        border-bottom: 1px solid var(--border);
    }
    .title {
        flex: 1;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        font-weight: 600;
    }
    .chapter {
        color: var(--text-muted);
        font-size: var(--fs-sm);
        white-space: nowrap;
    }
    .speed {
        font-family: var(--font-display);
        font-size: var(--fs-md);
        font-variant-numeric: tabular-nums;
        font-weight: 700;
        color: var(--accent);
    }
    .speed.off {
        color: var(--text-faint);
        font-weight: 600;
    }
    .tools {
        display: flex;
        gap: 2px;
    }
    .tools .on {
        background: var(--surface-3);
        color: var(--text);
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
        top: var(--sp-5);
        left: 50%;
        transform: translateX(-50%);
        background: var(--surface-translucent);
        border: 1px solid var(--border-strong);
        padding: 6px var(--sp-4);
        border-radius: var(--radius);
        font-family: var(--font-display);
        font-size: var(--fs-h2);
        font-weight: 700;
        pointer-events: none;
    }
    .help {
        position: absolute;
        top: var(--sp-3);
        right: var(--sp-3);
        background: var(--surface-translucent);
        border: 1px solid var(--border-strong);
        border-radius: var(--radius-lg);
        box-shadow: var(--shadow-lg);
        padding: var(--sp-3) var(--sp-4);
        display: grid;
        grid-template-columns: auto auto;
        gap: 6px var(--sp-4);
        font-size: var(--fs-sm);
        align-items: center;
    }
    kbd {
        justify-self: end;
        font-family: var(--font-ui);
        font-size: var(--fs-micro);
        font-weight: 700;
        letter-spacing: 0.06em;
        padding: 1px 6px;
        border-radius: var(--radius-sm);
        border: 1px solid var(--border-strong);
        background: var(--surface-3);
        white-space: nowrap;
    }
    .chapters {
        display: flex;
        gap: 6px;
        padding: var(--sp-2) var(--sp-3);
        overflow-x: auto;
        background: var(--bg);
        border-top: 1px solid var(--border);
    }
    .chapters .chip {
        flex-shrink: 0;
    }
    .t {
        font-variant-numeric: tabular-nums;
        font-weight: 700;
    }
    .failed {
        margin: auto;
    }
</style>
