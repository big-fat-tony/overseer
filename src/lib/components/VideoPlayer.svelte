<script>
    // A recording played inside the app, filling the window, from a given second, with its
    // chapters to jump to and keys for skipping, speed and chapters (see $lib/videos/player.js).
    // Docked, it sits at the window's right edge instead, so the page beside it stays usable:
    // reviewing while you watch.
    import { onMount, onDestroy, createEventDispatcher } from "svelte"
    import { convertFileSrc } from "@tauri-apps/api/core"
    import { emit, emitTo, listen } from "@tauri-apps/api/event"
    import { goto } from "$app/navigation"
    import { getCurrentWindow } from "@tauri-apps/api/window"
    import { Keyboard, Maximize2, Minimize2, X, CircleX, PanelRight, Expand, BookmarkPlus, PauseCircle, ExternalLink, Rotate3d, ListVideo, NotebookText, Layers, Radius, Zap, TriangleAlert, Trees, Waves, List, Crosshair, Radar, Tag, Target, Hourglass, Anchor, Gauge, Tent, Swords, Users, PawPrint, Eye, Dog, Sprout, Castle, Rocket, Sparkles, MapPin, Map as MapIcon, Shapes } from "@lucide/svelte"
    import { allowVideo, hudCardsFor, youtubeVideoSource, liveOverlayReady, liveOverlayStart, liveOverlaySend, liveOverlayStop, viewerState } from "$lib/commands.js"
    import MakeReplay from "$lib/components/review/MakeReplay.svelte"
    import { replayUrl } from "$lib/review/prepare.js"
    import { gameTime } from "$lib/videos/match.js"
    import ReviewOverlay from "$lib/components/ReviewOverlay.svelte"
    import { LAYERS, loadLayers, saveLayers, available } from "$lib/videos/overlay.js"
    import { createLive, applyMessage, liveOverlay, needsRestart, statusText, ratesText, liveWanted, loadLiveAuto, saveLiveAuto } from "$lib/videos/live.js"
    import HudView from "$lib/components/hud/HudView.svelte"
    import WindowControls from "$lib/components/WindowControls.svelte"
    import { IS_MAC } from "$lib/platform.js"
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
    /** the game it shows, where the page knows it and the recording may not */
    export let gameId = 0
    /** it lies over this game's 3D replay: that one goes on (dispatches `replay` with its moment) */
    export let overReplay = false
    // The review overlay (rings, ability cooldowns, warnings) drawn live over the video, when the
    // recording has one (`<name>.overlay.json` beside it); each layer switches on and off.
    /** @type {any} */
    let overlay = null
    let layers = { ...loadLayers(), live: loadLiveAuto() }
    let showLayers = false
    $: has = ((a, b) => Object.fromEntries(Object.keys(a).map((k) => [k, a[k] || b[k]])))(available(overlay), available(layers.live ? liveData : null))
    const LAYER_ICONS = { ranges: Radius, abilities: Zap, warnings: TriangleAlert, jungle: Trees, camps: Tent, waves: Waves, legend: List, lasthits: Crosshair, hitnow: Target, diesnext: Hourglass, hooks: Anchor, miniontypes: Tag, playerstats: Gauge,
        obj_champion: Swords, obj_minion: Users, obj_monster: PawPrint, obj_ward: Eye, obj_companion: Dog, obj_plant: Sprout,
        obj_structure: Castle, obj_missile: Rocket, obj_effect: Sparkles, obj_ping: MapPin, obj_minimap: MapIcon, obj_other: Shapes }
    function setLayer(/** @type {string} */ id, /** @type {boolean} */ on) {
        layers = { ...layers, [id]: on }
        saveLayers(layers)
        if (id === "live") {
            saveLiveAuto(on)
            liveFailed = false
        }
        syncLive()
    }

    // Live analysis: the vision service analyses the recording just ahead of the playhead and
    // streams overlay frames, so any local recording gets the overlay without a prepared file. It
    // starts by itself while the video plays with the overlay on and no prepared file covers the
    // playhead, and stops on pause and close; the Layers switch turns it off (remembered).
    let live = createLive()
    /** @type {any} */
    let liveData = null
    let liveVersion = 0
    let liveRunning = false
    /** the start failed (no service, no GPU packages): not retried until the switch is flipped */
    let liveFailed = false
    /** this player's number for the running session; lines of older ones are ignored */
    let liveRun = 0
    /** @type {(() => void) | null} */
    let unlisten = null
    let playheadSent = 0
    /** the models are on this computer; without them (every installed Overseer) the overlay isn't offered */
    let liveReady = false
    liveOverlayReady().then((r) => (liveReady = r), () => {})
    $: canLive = liveReady && !!src && !fromYouTube
    $: liveStatus = liveRunning || live.error ? statusText(live) : ""
    // another video in this player: the last one's analysis stops and is cleared
    let livePath = path
    $: if (path !== livePath) {
        livePath = path
        stopLive()
        liveFailed = false
    }
    /** starts or stops the analysis to match what's wanted now */
    function syncLive() {
        const want = liveWanted({
            can: canLive, on: layers.on, auto: layers.live, failed: liveFailed, running: liveRunning,
            playing: !!video && !video.paused && !video.ended, prepared: overlay, t: video ? video.currentTime + shift : start,
        })
        if (want && !liveRunning) startLive()
        else if (!want && liveRunning) stopLive(true)
    }
    async function startLive() {
        if (!canLive || liveRunning) return
        // what was analysed stays drawn until the new session's first lines replace it
        live = { ...createLive(), header: live.header, frames: live.frames, rows: live.rows, flags: live.flags, jungle: live.jungle, casts: live.casts, waves: live.waves }
        liveRunning = true
        const run = ++liveRun
        try {
            if (!unlisten) {
                unlisten = await listen("live-overlay", (/** @type {any} */ e) => {
                    if (e.payload?.path !== path || (e.payload?.run ?? 0) !== liveRun) return
                    let m
                    try {
                        m = JSON.parse(e.payload.line)
                    } catch {
                        return
                    }
                    if (m.type === "status" && m.state === "stopped") liveRunning = false
                    if (applyMessage(live, m)) {
                        liveData = liveOverlay(live)
                        liveVersion++
                    }
                    live = live
                })
            }
            if (run !== liveRun) return
            await liveOverlayStart(path, video ? video.currentTime + shift : start, run)
        } catch (e) {
            // no Python, no venv, a recording the app doesn't know: say so in the panel, quietly
            live.error = String(e)
            live = live
            liveRunning = false
            liveFailed = true
        }
    }
    /** stops the analysis; `keep` leaves what it analysed drawn (a pause), else it's cleared */
    function stopLive(keep = false) {
        if (liveRunning) liveOverlayStop(path).catch(() => {})
        liveRunning = false
        liveRun++
        if (keep) return
        live = createLive()
        liveData = null
        liveVersion++
    }
    /** keeps the service at the playhead: where the video is, or a restart after a far jump */
    function tellLive(seeked = false) {
        syncLive()
        if (!liveRunning || !video) return
        const t = video.currentTime + shift
        if (seeked && needsRestart(live, t)) {
            liveOverlaySend(path, "seek", t).catch(() => {})
            return
        }
        const p = performance.now()
        if (!seeked && p - playheadSent < 500) return
        playheadSent = p
        liveOverlaySend(path, "playhead", t).catch(() => {})
    }
    // Prepared `<name>.overlay.json` files came from the old pipeline and are no longer read: the
    // overlay is live analysis only (the files stay on disk).
    async function loadOverlay() {
        overlay = null
        syncLive()
    }
    /** pause while a text field on the page has focus */
    let pauseOnType = localStorage.getItem("player.pauseOnType") !== "0"

    /** Jump to a second of the video, from the page (a moment's Watch button). */
    export function seekTo(/** @type {number} */ s) {
        seek(s)
    }

    const dispatch = createEventDispatcher()

    // Tells the app where the video is (`player-time`: the recording's second and whether it's
    // playing), docked or popped out, so what the player says while watching can be placed on
    // the game's timeline. About once a second, and at once on play, pause and seek.
    let toldAt = 0
    function tellTime(force = false) {
        if (!video) return
        const t = performance.now()
        if (!force && t - toldAt < 1000) return
        toldAt = t
        emit("player-time", { path, videoS: video.currentTime + shift, playing: !video.paused }).catch(() => {})
    }
    /** @type {HTMLVideoElement} */
    let video
    let src = ""
    // Played from YouTube (the recording is gone): the sound comes as its own stream, played in
    // step with the picture, and the uploaded video starts `shift` seconds into the recording
    // (its loading screen was cut). Times here stay the recording's: `now` and `seek` convert.
    let fromYouTube = false
    let audioSrc = ""
    /** @type {HTMLAudioElement} */
    let audio
    let shift = 0
    let error = ""
    let now = 0
    /** how fast it plays */
    export let speed = 1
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

    // The HUD's loading screen layout (see the HUD service): the game plan above a row of
    // boxes, as wide as the HUD windows; each grows to fit its notes (the game's windows have a
    // fixed size), and the whole is scaled to fill the video's picture.
    let stageW = 0
    let stageH = 0
    let videoW = 16
    let videoH = 9
    // the picture inside the video element (object-fit: contain)
    $: pic = (() => {
        const k = Math.min(stageW / videoW, stageH / videoH) || 0
        return { w: videoW * k, h: videoH * k, x: (stageW - videoW * k) / 2, y: (stageH - videoH * k) / 2 }
    })()
    $: boxes = cards ? ["own", "allySupport", "enemyAdc", "enemySupport"].filter((c) => cards[c]) : []
    // as wide as the row of boxes (two at least, as the HUD sizes its plan window)
    $: rowWidth = Math.max(2, boxes.length) * 330 + (Math.max(2, boxes.length) - 1) * 16
    // the laid out size, before scaling (offset sizes ignore the transform)
    let layoutW = 0
    let layoutH = 0
    $: scale = layoutW && layoutH ? Math.min((pic.w * 0.96) / layoutW, (pic.h * 0.94) / layoutH) : 0
    $: stageX = pic.x + (pic.w - layoutW * scale) / 2
    $: stageY = pic.y + (pic.h - layoutH * scale) / 2
    $: hasNotes = !!(cards?.own || cards?.allySupport || cards?.enemyAdc || cards?.enemySupport || cards?.plan)

    /** A box for every champion in the lane: one without notes says so. */
    function withPlaceholders(/** @type {any} */ c, /** @type {any} */ l) {
        const none = (/** @type {string} */ name) => [`No notes for ${name} yet: add them to hud-notes.json.`]
        const out = { ...c }
        if (!out.allySupport && l.allySupport) out.allySupport = { champion: l.allySupport, wants: [], playWith: none(l.allySupport) }
        if (!out.enemyAdc && l.enemyAdc) out.enemyAdc = { champion: l.enemyAdc, wants: [], playAround: none(l.enemyAdc) }
        if (!out.enemySupport && l.enemySupport) out.enemySupport = { champion: l.enemySupport, wants: [], playAround: none(l.enemySupport) }
        return out
    }

    async function toggleNotes() {
        showNotes = !showNotes
        if (showNotes) list = null
        if (!showNotes || cards || !lane) return
        try {
            cards = withPlaceholders(await hudCardsFor(lane.own, lane.allySupport, lane.enemyAdc, lane.enemySupport), lane)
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
            const source = await youtubeVideoSource(path)
            if (source.kind === "youTube") {
                fromYouTube = true
                shift = source.shift
                audioSrc = source.links.audio ?? ""
                src = source.links.video
            } else {
                await allowVideo(path)
                src = convertFileSrc(path)
            }
        } catch (e) {
            error = String(e)
        }
        loadOverlay()
        // capture: before the video element's own arrow-key handling
        window.addEventListener("keydown", onKey, true)
        window.addEventListener("focusin", onFocus)
    })
    onDestroy(() => {
        stopLive()
        unlisten?.()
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

    // R: this moment in the 3D replay, as fast as here, and playing or paused as here
    $: game = info?.gameId || gameId
    let showMake = false
    /** The game is there in 3D; null: not known yet. @type {boolean | null} */
    let made = null
    $: lookFor(game)
    async function lookFor(/** @type {number} */ id) {
        made = null
        if (!id) return
        try {
            const { games } = await viewerState()
            if (id === game) made = games.some((/** @type {any} */ g) => g.gameId === id)
        } catch {
            // the replay's own page says what is wrong
        }
    }
    async function toReplay() {
        if (showMake) return (showMake = false)
        if (game && !overReplay && !made) await lookFor(game)
        // (which game it is, one is asked on the replay's page)
        if (!game || overReplay || made !== false) return openReplay()
        showMake = true
        showHelp = showLayers = false
        list = null
    }
    function openReplay() {
        const from = { t: gameTime({ info }, video ? video.currentTime + shift : start), speed, play: !!video && !video.paused && !video.ended }
        video?.pause()
        showMake = false
        if (overReplay) return dispatch("replay", from)
        const url = replayUrl(game, { video: path, ...from })
        if (windowed) emitTo("main", "player-replay", url).catch(() => note("The replay could not be opened"))
        else goto(url)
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
        const t = s - shift
        video.currentTime = Math.max(0, Math.min(t, video.duration || t))
        video.play().catch(() => {})
    }

    // the YouTube sound follows the picture
    function syncAudio(/** @type {Event} */ e) {
        if (!audio || !video) return
        audio.playbackRate = video.playbackRate
        audio.volume = video.volume
        audio.muted = video.muted
        const drift = Math.abs(audio.currentTime - video.currentTime)
        if (e.type === "seeked" || e.type === "playing" || drift > 0.3) audio.currentTime = video.currentTime
        if (video.paused || video.seeking || e.type === "waiting") audio.pause()
        else if (audio.paused) audio.play().catch(() => {})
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
        if (action === "overlay") {
            if (!overlay && !canLive) return
            setLayer("on", !layers.on)
            return note(layers.on ? "Overlay on" : "Overlay off")
        }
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
            case "replay":
                toReplay()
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
                else if (showMake) showMake = false
                else if (showLayers) showLayers = false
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
        {#if fromYouTube}<span class="from-yt" title="The recording is no longer on this computer: playing the uploaded video">From YouTube</span>{/if}
        <span class="speed" class:off={speed === 1} title="[ and ] change the speed" data-tauri-drag-region={!docked || undefined}>{speed}×</span>
        <div class="tools">
            {#if canMark}
                <button class="btn btn-sm mark" on:click={mark} title="Pause and add a moment at this time (B)">
                    <BookmarkPlus size={16} strokeWidth={1.75} aria-hidden="true" />Add moment
                </button>
            {/if}
            <button class="btn btn-sm mark in-3d" class:on={showMake} aria-pressed={showMake} on:click={toReplay}
                    title={made === false && !overReplay ? "Not ready in 3D yet: make the 3D replay of this game (R)" : "This moment in the 3D replay (R)"}>
                <Rotate3d size={16} strokeWidth={1.75} aria-hidden="true" /><span>{made === false && !overReplay ? "Make 3D replay" : "3D replay"}</span>
            </button>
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
            {#if overlay || canLive}
                <button class="btn btn-ghost btn-icon btn-sm" class:on={showLayers} class:off={!layers.on} aria-pressed={showLayers}
                        on:click={() => { showLayers = !showLayers; showMake = showHelp = false; list = null }}
                        title="Overlay layers (V turns the overlay off and on)" aria-label="Overlay layers">
                    <Layers size={16} strokeWidth={1.75} aria-hidden="true" />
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
                    on:click={() => { showHelp = !showHelp; list = null; showLayers = false }} title="Keys" aria-label="Keys">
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
        {#if windowed && !IS_MAC}<WindowControls ownClose on:close={close} />{/if}
    </div>

    <div class="stage" bind:clientWidth={stageW} bind:clientHeight={stageH}>
        {#if error}
            <div class="notice error failed"><CircleX size={16} strokeWidth={1.75} aria-hidden="true" /><span>{error}</span></div>
        {:else if src}
            <!-- svelte-ignore a11y-media-has-caption -->
            <video bind:this={video} {src} controls autoplay preload="auto"
                   on:timeupdate={() => { now = video.currentTime + shift; tellTime(); tellLive() }}
                   on:loadedmetadata={() => { video.playbackRate = speed; videoW = video.videoWidth || 16; videoH = video.videoHeight || 9; seek(start) }}
                   on:ratechange={(e) => { speed = video.playbackRate; syncAudio(e) }}
                   on:play={(e) => { syncAudio(e); tellTime(true); syncLive() }} on:pause={(e) => { syncAudio(e); tellTime(true); syncLive() }} on:ended={syncLive} on:playing={syncAudio} on:waiting={syncAudio}
                   on:seeking={syncAudio} on:seeked={(e) => { syncAudio(e); tellTime(true); tellLive(true) }} on:volumechange={syncAudio}
                   on:error={() => { if (fromYouTube) error = "YouTube stopped the stream. Close the video and open it again for fresh links." }}></video>
            {#if audioSrc}<audio bind:this={audio} src={audioSrc} preload="auto" on:canplay={() => video && syncAudio(new Event("seeked"))}></audio>{/if}
        {/if}
        {#if (overlay || liveData) && src}
            <ReviewOverlay {overlay} live={liveData} {liveVersion} {video} {shift} {layers} />
        {/if}
        {#if flash}<div class="flash">{flash}</div>{/if}
        {#if showNotes && hasNotes}
            <div class="hud-stage" aria-label="HUD notes as on the loading screen" bind:offsetWidth={layoutW} bind:offsetHeight={layoutH}
                 style="left: {stageX}px; top: {stageY}px; width: {rowWidth}px; transform: scale({scale}); visibility: {scale ? 'visible' : 'hidden'}">
                {#if cards.plan}
                    <div class="hud-win"><HudView {cards} only="plan" phase="loading" /></div>
                {/if}
                {#if boxes.length}
                    <div class="hud-row">
                        {#each boxes as c (c)}
                            <div class="hud-win box"><HudView {cards} only={c} phase="loading" /></div>
                        {/each}
                    </div>
                {/if}
            </div>
            <div class="hud-tag">HUD notes, as on the loading screen <kbd>H</kbd></div>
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
                    <p class="lead-note">No HUD notes for {lane.own}{lane.enemyAdc ? ` against ${lane.enemyAdc}` : ""}. Add them to hud-notes.json.</p>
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
        {#if showLayers && (overlay || canLive)}
            <div class="layers" role="dialog" aria-label="Overlay layers">
                <label class="layer master">
                    <Layers size={16} strokeWidth={1.75} aria-hidden="true" />
                    <span>Overlay</span>
                    <kbd>V</kbd>
                    <input type="checkbox" class="switch" role="switch" checked={layers.on}
                           on:change={(e) => setLayer("on", e.currentTarget.checked)} />
                </label>
                {#if canLive}
                    <label class="layer live" title="Analyses the video by itself while it plays; off stays off (needs the vision service in tools/live and a GPU for real time)">
                        <Radar size={16} strokeWidth={1.75} aria-hidden="true" />
                        <span>Live analysis</span>
                        {#if layers.live && liveStatus}<small class="live-status" class:bad={!!live.error || liveStatus === "behind" || liveStatus === "no GPU"} title={live.error || [liveStatus, ratesText(live)].filter(Boolean).join(" · ")}>{live.error ? "unavailable" : liveStatus}</small>{:else}<small></small>{/if}
                        <input type="checkbox" class="switch" role="switch" data-layer="live" checked={layers.live}
                               on:change={(e) => setLayer("live", e.currentTarget.checked)} />
                    </label>
                {/if}
                <!-- the object detector's groups only while it has them (no model, no switches) -->
                {#each LAYERS.filter((l) => !l.group || has[l.id]) as l (l.id)}
                    <label class="layer" class:none={!has[l.id]} title={has[l.id] ? l.help : `No ${l.label.toLowerCase()} data in this overlay yet`}>
                        <svelte:component this={LAYER_ICONS[l.id]} size={16} strokeWidth={1.75} aria-hidden="true" />
                        <span>{l.label}</span>
                        <input type="checkbox" class="switch" role="switch" data-layer={l.id}
                               checked={has[l.id] && layers[l.id]} disabled={!has[l.id] || !layers.on}
                               on:change={(e) => setLayer(l.id, e.currentTarget.checked)} />
                    </label>
                {/each}
            </div>
        {/if}
        {#if showMake}
            {#key game}<MakeReplay gameId={game} on:open={openReplay} />{/key}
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
    .from-yt {
        padding: 2px 8px;
        border-radius: var(--radius-sm, 4px);
        background: var(--surface-2);
        color: var(--text-muted);
        font-size: 12px;
        white-space: nowrap;
    }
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
    /* beside a review the bar is short */
    .docked .in-3d span {
        position: absolute;
        width: 1px;
        height: 1px;
        overflow: hidden;
        clip-path: inset(50%);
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
    .tools .off {
        color: var(--text-faint);
    }
    .layers {
        position: absolute;
        top: var(--sp-3);
        right: var(--sp-3);
        z-index: 1;
        width: 240px;
        display: flex;
        flex-direction: column;
        padding: var(--sp-1) 0;
        background: var(--surface-translucent);
        border: 1px solid var(--border-strong);
        border-radius: var(--radius-lg);
        box-shadow: var(--shadow-lg);
        backdrop-filter: blur(8px);
        font-size: var(--fs-sm);
    }
    .layer {
        display: grid;
        grid-template-columns: 16px 1fr auto auto;
        align-items: center;
        gap: var(--sp-2);
        padding: 6px var(--sp-3);
        color: var(--text);
        cursor: pointer;
    }
    .layer.master {
        border-bottom: 1px solid var(--border);
        padding-bottom: var(--sp-2);
        margin-bottom: var(--sp-1);
        font-weight: 600;
    }
    .layer:not(.master, .live) span {
        grid-column: 2 / 4;
    }
    .layer.live {
        border-bottom: 1px solid var(--border);
        padding-bottom: var(--sp-2);
        margin-bottom: var(--sp-1);
    }
    .live-status {
        color: var(--text-muted);
        font-size: var(--fs-micro);
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
        max-width: 90px;
    }
    .live-status.bad {
        color: var(--warn);
    }
    .layer.none {
        color: var(--text-faint);
        cursor: not-allowed;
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
        display: flex;
        flex-direction: column;
        gap: 16px;
        transform-origin: 0 0;
        pointer-events: none;
        --hud-h: auto;
    }
    .hud-row {
        display: flex;
        justify-content: center;
        gap: 16px;
    }
    .hud-win {
        background: #0b0f14;
    }
    .hud-win.box {
        width: 330px;
        display: flex;
        flex-direction: column;
    }
    /* the boxes in a row as tall as the tallest */
    .hud-win.box > :global(.hud),
    .hud-win.box :global(.card.fill) {
        flex: 1;
        height: 100%;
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
