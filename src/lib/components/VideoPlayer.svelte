<script>
    // A recording played inside the app, filling the window, from a given second, with its
    // chapters to jump to and keys for skipping, speed and chapters (see $lib/videos/player.js).
    // Docked, it sits at the window's right edge instead, so the page beside it stays usable:
    // reviewing while you watch.
    import { onMount, onDestroy, createEventDispatcher } from "svelte"
    import { convertFileSrc } from "@tauri-apps/api/core"
    import { getCurrentWindow } from "@tauri-apps/api/window"
    import { Keyboard, Maximize2, Minimize2, X, CircleX, PanelRight, Expand, BookmarkPlus, PauseCircle, ExternalLink, ListVideo, NotebookText } from "@lucide/svelte"
    import { allowVideo, hudCardsFor } from "$lib/commands.js"
    import HudView from "$lib/components/hud/HudView.svelte"
    import { primaryMonitor } from "@tauri-apps/api/window"
    import WindowControls from "$lib/components/WindowControls.svelte"
    import { SKIP_S, KEY_HELP, LISTS, listEntries, stepSpeed, chapterAt, nextChapter, prevChapter, keyAction } from "$lib/videos/player.js"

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
    /** the player is its own undecorated window: its bar drags the window and has window controls */
    export let windowed = false
    /** the recording's info (teams, game start): what the HUD notes are looked up by */
    /** @type {any} */
    export let info = null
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
    // H: the HUD notes for this game's bot lane, as the HUD showed them in the game
    let showNotes = false
    /** @type {any} */
    let cards = null
    let notesError = ""
    const at = (/** @type {any[]} */ team, /** @type {string} */ pos) => team?.find((p) => p.position === pos)?.champion ?? ""
    $: lane = info?.champion
        ? { own: info.champion, allySupport: at(info.allies, "UTILITY"), enemyAdc: at(info.enemies, "BOTTOM"), enemySupport: at(info.enemies, "UTILITY") }
        : null
    // lane tips until 14:00 on the game clock, mid game after; the loading screen before 0:00
    $: midGame = now - (info?.gameStartS ?? 0) >= 14 * 60
    $: loading = info?.gameStartS != null && now < info.gameStartS
    $: hudPhase = loading ? "loading" : midGame ? "mid" : "lane"

    // The HUD drawn where it sat on the screen: a stage the size of the screen (logical px,
    // as the HUD windows are placed), scaled onto the video's picture.
    let screenW = 1920
    let screenH = 1080
    primaryMonitor()
        .then((m) => {
            if (!m) return
            screenW = m.size.width / m.scaleFactor
            screenH = m.size.height / m.scaleFactor
        })
        .catch(() => {})
    let stageW = 0
    let stageH = 0
    let videoW = 16
    let videoH = 9
    // the picture inside the video element (object-fit: contain)
    $: pic = (() => {
        const k = Math.min(stageW / videoW, stageH / videoH) || 0
        return { w: videoW * k, h: videoH * k, x: (stageW - videoW * k) / 2, y: (stageH - videoH * k) / 2 }
    })()
    // the screen the game ran on, fitted to the picture's shape
    $: designH = screenH
    $: designW = screenH * (videoW / videoH)
    $: scale = pic.h / designH || 0

    // where the HUD windows go (see the HUD service): the panel at the left edge, or the
    // loading screen's boxes in a row with the plan above
    const PANEL = { w: 330, h: 720 }
    const BOX = { w: 330, h: 250, gap: 16, planH: 256 }
    $: boxes = cards ? ["own", "allySupport", "enemyAdc", "enemySupport"].filter((c) => cards[c]) : []
    $: layout = (() => {
        if (!cards) return []
        if (hudPhase !== "loading") return [{ only: null, x: 12, y: Math.max(0, (designH - PANEL.h) * 0.3), w: PANEL.w, h: PANEL.h }]
        const n = boxes.length
        const total = n * BOX.w + Math.max(0, n - 1) * BOX.gap
        const x0 = Math.max(0, (designW - total) / 2)
        const plan = !!cards.plan
        const group = BOX.h + (plan ? BOX.planH + BOX.gap : 0)
        const top = Math.max(0, (designH - group) / 2)
        const out = boxes.map((c, i) => ({ only: c, x: x0 + i * (BOX.w + BOX.gap), y: plan ? top + BOX.planH + BOX.gap : top, w: BOX.w, h: BOX.h }))
        if (plan) {
            const w = Math.max(total, 2 * BOX.w + BOX.gap)
            out.unshift({ only: "plan", x: Math.max(0, (designW - w) / 2), y: top, w, h: BOX.planH })
        }
        return out
    })()
    $: hasNotes = !!(cards?.own || cards?.allySupport || cards?.enemyAdc || cards?.enemySupport || cards?.plan)

    async function toggleNotes() {
        showNotes = !showNotes
        if (showNotes) list = null
        if (!showNotes || cards || !lane) return
        try {
            cards = await hudCardsFor(lane.own, lane.allySupport, lane.enemyAdc, lane.enemySupport)
        } catch (e) {
            notesError = String(e)
        }
    }

    /** the open jump list (C, D, K, O), and the row picked in it */
    let list = /** @type {keyof typeof LISTS | null} */ (null)
    let picked = 0
    $: entries = list ? listEntries(chapters, list) : []

    function openList(/** @type {keyof typeof LISTS} */ which) {
        if (list === which) return (list = null)
        list = which
        showHelp = false
        showNotes = false
        // start on the entry just before now, so Enter replays the latest one
        const before = listEntries(chapters, which).filter((c) => c.start <= now + 1)
        picked = Math.max(0, before.length - 1)
    }

    function jump(/** @type {any} */ c) {
        if (!c || !list) return
        seek(c.start - LISTS[list].lead)
        note(c.title)
        list = null
    }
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
        // an open list takes the arrows, Enter and the digits
        if (list) {
            const n = Number(e.key)
            const nav = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0
            if (nav || e.key === "Enter" || (n >= 1 && n <= 9)) {
                e.preventDefault()
                e.stopPropagation()
                if (nav) picked = Math.max(0, Math.min(entries.length - 1, picked + nav))
                else jump(e.key === "Enter" ? entries[picked] : entries[n - 1])
                return
            }
        }
        const action = keyAction(e)
        if (!action) return
        // docked, Page Up and Down scroll the page beside it
        if (docked && (e.key === "PageUp" || e.key === "PageDown")) return
        if (action === "mark" && !canMark) return
        e.preventDefault()
        e.stopPropagation()
        if (action === "notes") return toggleNotes()
        if (action.startsWith("list:")) return openList(/** @type {any} */ (action.slice(5)))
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
                if (list) list = null
                else if (showNotes) showNotes = false
                else if (showHelp) showHelp = false
                else if (fullscreen) setFullscreen(false)
                else close()
                break
        }
    }

    const clock = (/** @type {number} */ s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`
    $: current = chapterAt(chapters, now)
</script>

<div class="player" class:docked role={docked ? "region" : "dialog"} aria-label={title || "Video"}>
    <div class="bar" class:windowed data-tauri-drag-region={!docked || undefined}>
        <b class="title" data-tauri-drag-region={!docked || undefined}>{title}</b>
        {#if current >= 0}<span class="chapter" data-tauri-drag-region={!docked || undefined}>{chapters[current].title}</span>{/if}
        <span class="speed" class:off={speed === 1} title="[ and ] change the speed" data-tauri-drag-region={!docked || undefined}>{speed}×</span>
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
            <button class="btn btn-ghost btn-icon btn-sm" class:on={showNotes} aria-pressed={showNotes}
                    on:click={toggleNotes} title="HUD notes for the lane (H)" aria-label="HUD notes">
                <NotebookText size={16} strokeWidth={1.75} aria-hidden="true" />
            </button>
            <button class="btn btn-ghost btn-icon btn-sm" class:on={!!list} aria-pressed={!!list}
                    on:click={() => openList(list ?? "chapters")} title="Chapters, deaths, kills, objectives (C D K O)" aria-label="Jump list">
                <ListVideo size={16} strokeWidth={1.75} aria-hidden="true" />
            </button>
            <button class="btn btn-ghost btn-icon btn-sm" class:on={showHelp} aria-pressed={showHelp}
                    on:click={() => { showHelp = !showHelp; list = null }} title="Keys" aria-label="Keys">
                <Keyboard size={16} strokeWidth={1.75} aria-hidden="true" />
            </button>
            <button class="btn btn-ghost btn-icon btn-sm" on:click={() => setFullscreen(!fullscreen)}
                    title={fullscreen ? "Leave full screen (F)" : "Full screen (F)"}
                    aria-label={fullscreen ? "Leave full screen" : "Full screen"}>
                <svelte:component this={fullscreen ? Minimize2 : Maximize2} size={16} strokeWidth={1.75} aria-hidden="true" />
            </button>
            {#if !windowed}
                <button class="btn btn-ghost btn-icon btn-sm" on:click={close} title="Close (Esc)" aria-label="Close">
                    <X size={16} strokeWidth={1.75} aria-hidden="true" />
                </button>
            {/if}
        </div>
        {#if windowed}<WindowControls ownClose on:close={close} />{/if}
    </div>

    <div class="stage" bind:clientWidth={stageW} bind:clientHeight={stageH}>
        {#if error}
            <div class="notice error failed"><CircleX size={16} strokeWidth={1.75} aria-hidden="true" /><span>{error}</span></div>
        {:else if src}
            <!-- svelte-ignore a11y-media-has-caption -->
            <video bind:this={video} bind:currentTime={now} {src} controls autoplay preload="auto"
                   on:loadedmetadata={() => { video.playbackRate = speed; videoW = video.videoWidth || 16; videoH = video.videoHeight || 9; seek(start) }}
                   on:ratechange={() => (speed = video.playbackRate)}></video>
        {/if}
        {#if flash}<div class="flash">{flash}</div>{/if}
        {#if showNotes && hasNotes}
            <div class="hud-stage" aria-label="HUD notes as in the game"
                 style="left: {pic.x}px; top: {pic.y}px; width: {designW}px; height: {designH}px; transform: scale({scale})">
                {#each layout as b (b.only ?? "panel")}
                    <div class="hud-win" style="left: {b.x}px; top: {b.y}px; width: {b.w}px; height: {b.h}px; --hud-h: {b.h}px">
                        <HudView {cards} only={b.only} phase={hudPhase} />
                    </div>
                {/each}
            </div>
            <div class="hud-tag">HUD notes · {hudPhase === "loading" ? "loading screen" : hudPhase === "mid" ? "mid game" : "lane"} <kbd>H</kbd></div>
        {:else if showNotes}
            <div class="notes" role="dialog" aria-label="HUD notes">
                <div class="notes-head">
                    <b>HUD notes</b>
                    <span class="muted"><kbd>H</kbd></span>
                </div>
                {#if notesError}
                    <p class="lead-note">{notesError}</p>
                {:else if !lane}
                    <p class="lead-note">This recording doesn't say who played, so there are no notes to show.</p>
                {:else if !cards}
                    <p class="lead-note">Loading…</p>
                {:else if !hasNotes}
                    <p class="lead-note">No HUD notes for {lane.own}{lane.enemyAdc ? ` against ${lane.enemyAdc}` : ""}. Add them on the HUD notes page.</p>
                {/if}
            </div>
        {/if}
        {#if list}
            <div class="jump" role="dialog" aria-label={LISTS[list].label}>
                <div class="tabs" role="tablist">
                    {#each Object.entries(LISTS) as [id, l]}
                        <button role="tab" aria-selected={id === list} class:active={id === list}
                                on:click={() => openList(/** @type {any} */ (id))}>
                            {l.label}<kbd>{l.key}</kbd>
                        </button>
                    {/each}
                </div>
                {#if entries.length}
                    <ol>
                        {#each entries as c, i}
                            <li>
                                <button class:picked={i === picked} class:passed={c.start <= now} on:click={() => jump(c)}
                                        on:mouseenter={() => (picked = i)}>
                                    <span class="n">{i < 9 ? i + 1 : ""}</span>
                                    <span class="t">{clock(c.start)}</span>
                                    <span class="what">{c.title}</span>
                                </button>
                            </li>
                        {/each}
                    </ol>
                    {#if LISTS[list].lead}<p class="lead-note">Jumps land {LISTS[list].lead} s early, to show the build-up.</p>{/if}
                {:else}
                    <p class="lead-note">{LISTS[list].empty}</p>
                {/if}
            </div>
        {/if}
        {#if showHelp}
            <div class="help">
                {#each KEY_HELP as [k, what]}<kbd>{k}</kbd><span>{what}</span>{/each}
            </div>
        {/if}
    </div>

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
    /* its own window: the bar is the title bar, the window controls flush at its right */
    .bar.windowed {
        min-height: var(--titlebar-h);
        height: var(--titlebar-h);
        padding: 0 0 0 var(--sp-4);
        background: var(--surface);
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
    .jump {
        position: absolute;
        top: var(--sp-3);
        right: var(--sp-3);
        bottom: var(--sp-3);
        width: min(380px, calc(100% - 2 * var(--sp-3)));
        display: flex;
        flex-direction: column;
        background: var(--surface-translucent);
        border: 1px solid var(--border-strong);
        border-radius: var(--radius-lg);
        box-shadow: var(--shadow-lg);
        backdrop-filter: blur(8px);
        overflow: hidden;
    }
    .notes {
        position: absolute;
        top: var(--sp-3);
        left: var(--sp-3);
        bottom: var(--sp-3);
        width: min(400px, calc(100% - 2 * var(--sp-3)));
        display: flex;
        flex-direction: column;
        background: var(--surface-translucent);
        border: 1px solid var(--border-strong);
        border-radius: var(--radius-lg);
        box-shadow: var(--shadow-lg);
        backdrop-filter: blur(8px);
        overflow: hidden;
    }
    .notes-head {
        display: flex;
        justify-content: space-between;
        align-items: center;
        padding: var(--sp-2) var(--sp-3);
        border-bottom: 1px solid var(--border);
        font-size: var(--fs-sm);
    }
    .hud-stage {
        position: absolute;
        transform-origin: 0 0;
        pointer-events: none;
    }
    .hud-win {
        position: absolute;
        overflow: hidden;
        background: #0b0f14;
    }
    .hud-tag {
        position: absolute;
        top: var(--sp-2);
        left: 50%;
        transform: translateX(-50%);
        padding: 2px var(--sp-3);
        border-radius: var(--radius);
        background: var(--surface-translucent);
        border: 1px solid var(--border);
        font-size: var(--fs-sm);
        color: var(--text-muted);
        pointer-events: none;
    }
    .tabs {
        display: flex;
        border-bottom: 1px solid var(--border);
    }
    .tabs button {
        flex: 1;
        display: flex;
        align-items: center;
        justify-content: center;
        gap: 6px;
        padding: var(--sp-2) var(--sp-1);
        border: 0;
        border-bottom: 2px solid transparent;
        background: none;
        color: var(--text-muted);
        font: inherit;
        font-size: var(--fs-sm);
        white-space: nowrap;
        cursor: pointer;
    }
    .tabs button:hover {
        color: var(--text);
    }
    .tabs button.active {
        color: var(--text);
        border-bottom-color: var(--accent);
    }
    .tabs kbd {
        justify-self: auto;
    }
    .jump ol {
        list-style: none;
        margin: 0;
        padding: var(--sp-1);
        overflow-y: auto;
        flex: 1;
    }
    .jump li button {
        display: grid;
        grid-template-columns: 14px 44px 1fr;
        gap: var(--sp-2);
        align-items: center;
        width: 100%;
        padding: 6px var(--sp-2);
        border: 0;
        border-radius: var(--radius);
        background: none;
        color: var(--text);
        font: inherit;
        font-size: var(--fs-sm);
        text-align: left;
        cursor: pointer;
    }
    .jump li button.passed {
        color: var(--text-muted);
    }
    .jump li button.picked {
        background: var(--surface-3);
        color: var(--text);
    }
    .jump .n {
        color: var(--text-faint);
        font-size: var(--fs-micro);
        font-weight: 700;
    }
    .jump .t {
        color: var(--accent);
    }
    .what {
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }
    .lead-note {
        margin: 0;
        padding: var(--sp-2) var(--sp-3);
        border-top: 1px solid var(--border);
        color: var(--text-muted);
        font-size: var(--fs-sm);
    }
    .t {
        font-variant-numeric: tabular-nums;
        font-weight: 700;
    }
    .failed {
        margin: auto;
    }
</style>
