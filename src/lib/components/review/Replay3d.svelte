<script>
    // A game played again in 3D from its decoded replay, with what the coach said about it.
    // A game that isn't decoded yet is made ready first, or the page says what is in the way.
    // The viewer (viewer/, WebAssembly) loads only when this page opens.
    import { onMount, onDestroy } from "svelte"
    import { listen, emitTo } from "@tauri-apps/api/event"
    import { convertFileSrc } from "@tauri-apps/api/core"
    import { open } from "@tauri-apps/plugin-dialog"
    import { dodgeScreen, viewerState, viewerBefore, viewerSounds, viewerMouse, viewerWhatIf, viewerStats, viewerPrepare, viewerChoose, viewerLinkVideo, listMatchStats, listChampions, youtubeRecordings, myTier } from "$lib/commands.js"
    import { askAgainIn, viewerOptions, wordsFor } from "$lib/review/prepare.js"
    import { soundsFor } from "$lib/review/sounds.js"
    import { lanes } from "$lib/review/library.js"
    import { recordingFor, videoTime } from "$lib/videos/match.js"
    import { videoSpeed } from "$lib/videos/player.js"
    import { playedAt } from "$lib/videos/filter.js"
    import { REPLAY_LABEL, askPopped, loadPopped, popOutReplay, replayWindow } from "$lib/review/popout.js"
    import OwnFigures from "$lib/components/review/OwnFigures.svelte"
    import VideoPlayer from "$lib/components/VideoPlayer.svelte"
    import { ArrowLeft, Rotate3d, TriangleAlert, Clapperboard, RotateCw, FileCog, Hourglass, Link, PictureInPicture2 } from "@lucide/svelte"

    /** 0: the recording's game is not known. */
    export let gameId = 0
    /** Seconds into the game. */
    export let start = 0
    /** The recording it was opened from. @type {string | null} */
    export let videoPath = null
    /** How fast, and whether it plays at once: as the video that was left for it. */
    export let speed = 1
    export let play = false
    /** How fast the replay runs now. */
    let pace = speed
    /** How another viewer of this game stood: it goes on from there. @type {any} */
    export let state = null
    /** It has a window of its own, with a title bar that says `name`. */
    export let windowed = false
    /** Which game it is, for that title bar. */
    export let name = ""
    /** There is a recording of it, for the button there (`watchVideo`). */
    export let hasVideo = false

    /** The replay is in its own window, and here only the way back. */
    let away = false
    /** All of the game is there. */
    let whole = false
    let noWindow = false
    /** Overseer's own figures are shown although League's models are here. */
    let ownInstead = false
    /** @type {(() => void)[]} */
    const unlisten = []

    /** @type {HTMLElement} */
    let host
    /** @type {any} */
    let viewer = null
    let gone = false
    /** Why there is nothing to see. */
    let trouble = ""
    /** The game's file is what is wrong: decoding it again may help. */
    let badFile = false
    /** What is being done until the game is ready. @type {any} */
    let step = null
    let ready = false
    /** Who played on the bottom lanes, for a game overseer knows nothing else about. */
    let played = ""
    let timer = 0

    /** @type {any[]} */
    let games = []
    /** @type {any[]} */
    let recordings = []
    let champions = new Map()
    /** @type {any} */
    let playing = null

    // convertFileSrc also encodes the slashes, so it only gives the address of the scheme
    const at = (/** @type {string} */ path) => convertFileSrc("", "viewer").replace(/\/$/, "") + "/" + path

    /** Settled once the lists are in: which champion is the user's, and the recording. @type {Promise<void>} */
    let lists
    /** The user's tier, once it is known: the viewer doesn't wait for it. */
    let rank = ""
    onMount(async () => {
        myTier().then(rankIs, () => {})
        lists = loadLists()
        if (!windowed) {
            const end = await listen("replay-closed", (e) => comeBack(/** @type {any} */ (e.payload)))
            if (gone) return end()
            unlisten.push(end)
            // (one replay at a time: the window that is open shows this one)
            away = !!gameId && (await loadPopped({ gameId, start, speed, play, videoPath }).catch(() => false))
            if (away) return watchWindow()
            if (gone) return
        }
        if (gameId) prepare()
    })
    function rankIs(/** @type {string} */ tier) {
        rank = tier
        // (older viewers don't know it)
        viewer?.setRank?.(tier)
    }
    async function loadLists() {
        const [g, c, v] = await Promise.allSettled([listMatchStats(), listChampions(), youtubeRecordings()])
        if (g.status === "fulfilled") games = g.value
        if (c.status === "fulfilled") champions = new Map(c.value.map((/** @type {any[]} */ x) => [x[1], x[0]]))
        if (v.status === "fulfilled") recordings = v.value
    }

    /** Asks for the game until it is ready. */
    async function prepare(again = false) {
        clearTimeout(timer)
        try {
            step = await viewerPrepare(gameId, again)
        } catch (e) {
            step = { state: "failed", why: String(e) }
        }
        if (gone) return
        if (step.state === "ready") return show()
        const wait = askAgainIn(step)
        if (wait) timer = setTimeout(prepare, wait)
    }
    $: words = step && step.state !== "ready" ? wordsFor(step) : null

    async function show() {
        ready = true
        try {
            const [files, game] = await Promise.all([viewerState(), dodgeScreen().catch(() => null)])
            // built by `pnpm viewer` into static/, not a module of this app
            const code = "/viewer/ovr_web.js"
            const made = await import(/* @vite-ignore */ code)
            await made.default()
            if (gone) return
            ownInstead = files.ownInstead
            const mine = (viewer = new made.Viewer(host, viewerOptions(files, at, rank, game?.volume, game?.cursor)))
            // (left, or gone to its own window meanwhile)
            const over = () => gone || viewer !== mine
            // (a fight with something changed; an older viewer never asks)
            viewer.on("whatif", whatIf)
            viewer.on("state", (/** @type {{ speed: number }} */ s) => (pace = s.speed))
            await viewer.load(at(`games/${gameId}`))
            if (over()) return
            // (an older viewer only knows the moment)
            if (state && viewer.setState) viewer.setState(state)
            else goOn({ t: state?.time ?? start, speed, play })
            whole = true
            loadSounds(mine)
            // (what to work on comes from the games before; an older viewer doesn't know it)
            viewerBefore(gameId).then((b) => !gone && viewer?.setBefore?.(b), () => {})
            // (without them the tooltips say only how a number is made; an older viewer doesn't know it)
            if (viewer.wantsStats?.()) viewerStats(gameId).then((s) => !over() && mine.setStats(s), () => {})
            // (without the mouse the replay is as it was)
            viewerMouse(gameId).then((m) => !gone && viewer?.setMouse?.(m), () => {})
            await lists
            if (over()) return
            played = lanes(viewer.players())
            const me = own()
            if (me >= 0 && !state) viewer.follow(me)
        } catch (e) {
            // (a page that was left while it loaded has nothing to say)
            if (gone || away) return
            badFile = !!viewer
            trouble = viewer ? "This game could not be opened. Its file may be damaged." : "The 3D viewer is not part of this build."
        }
    }

    /** League's sounds may have to be downloaded first; until then, and without them, the replay is silent. An older viewer has none. */
    function loadSounds(/** @type {any} */ to) {
        if (!to.setSounds) return
        soundsFor([...to.soundsWanted()], viewerSounds, (files) => to.setSounds(files), () => gone || viewer !== to)
    }
    // (only one of the two is heard)
    $: viewer?.setQuiet?.(!!playing)

    /** The replay goes on where a video was left. */
    async function goOn(/** @type {{ t: number, speed: number, play: boolean }} */ from) {
        const to = viewer
        if (from.t > 0) to.seek(from.t)
        to.setSpeed(from.speed)
        if (!from.play) return to.pause()
        // (what plays while the 3D picture is still on its way would be missed)
        for (let i = 0; i < 100 && !to.stats(); i++) {
            await new Promise((done) => setTimeout(done, 200))
            if (gone || viewer !== to || to.playing) return
        }
        to.play()
    }
    /** From the video that lies over the replay. */
    function backTo3d(/** @type {CustomEvent} */ e) {
        playing = null
        if (whole) goOn(e.detail)
        // (not ready yet: then from there)
        else ({ t: start, speed, play } = e.detail)
    }

    function whatIf(/** @type {{ id: number, at: number, clicks: string[] }} */ q) {
        const to = viewer
        viewerWhatIf(gameId, q.at, q.clicks).then(
            (a) => !gone && viewer === to && to.setAnswer(q.id, a, null),
            (e) => !gone && viewer === to && to.setAnswer(q.id, null, String(e))
        )
    }

    /** Ends the viewer and says how it stood, with nothing kept on the graphics card. */
    export function letGo() {
        const was = viewer
        viewer = null
        gone = windowed
        whole = ready = false
        // (not before the game was there: then it begins as it was asked for)
        const stood = was?.duration > 0 ? was.state?.() ?? { time: was.time } : state
        if (was?.letGo) was.letGo()
        else was?.destroy()
        return stood
    }
    /** Another moment of this game was asked for. False: the replay is not there yet. */
    export function goTo(/** @type {{ start: number, speed?: number, play?: boolean }} */ to) {
        if (!whole) return false
        playing = null
        if (to.start > 0) goOn({ t: to.start, speed: to.speed ?? 1, play: !!to.play })
        return true
    }
    async function popOut() {
        noWindow = false
        away = true
        state = letGo()
        try {
            await popOutReplay({ gameId, start, videoPath, state })
            watchWindow()
        } catch (e) {
            console.error("Pop-out window failed", e)
            noWindow = true
            comeBack(null)
        }
    }
    /** Should the window go without a word, the replay comes back all the same. */
    async function watchWindow() {
        const win = await replayWindow()
        if (!win) return comeBack(null)
        const end = await win.once("tauri://destroyed", () => setTimeout(() => comeBack(null), 500))
        gone ? end() : unlisten.push(end)
    }
    function comeBack(/** @type {any} */ from) {
        if (!away || gone) return
        away = false
        if (from?.gameId === gameId && from.state) state = from.state
        prepare()
    }
    const showWindow = async () => (await replayWindow())?.setFocus()

    /** Another try with a game that did not open. A file that is whole stays as it is. */
    function decodeAgain() {
        viewer?.destroy()
        viewer = null
        whole = ready = badFile = false
        trouble = ""
        step = null
        prepare(true)
    }

    /** League's models were chosen: the same moment again, with them. */
    function withLeagues() {
        state = letGo()
        // (it goes on here, also in its own window)
        gone = ownInstead = false
        prepare()
    }

    const norm = (/** @type {any} */ s) => String(s ?? "").replace(/[^a-z]/gi, "").toLowerCase()
    /** The player to follow: the user's own champion; -1 when overseer doesn't know this game. */
    function own() {
        const name = champions.get(game?.me.championId) ?? video?.info?.champion
        return name ? viewer.players().findIndex((/** @type {string} */ p) => norm(p) === norm(name)) : -1
    }

    $: game = games.find((g) => g.gameId === gameId) ?? null
    $: champ = (/** @type {number} */ id) => champions.get(id) ?? `#${id}`
    $: nameOf = (/** @type {any} */ g) => `${champ(g.me.championId)}${g.opponent ? ` vs ${champ(g.opponent.championId)}` : ""}`
    const when = (/** @type {number} */ ms) => new Date(ms).toLocaleString(undefined, { weekday: "short", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" })
    $: name = game ? nameOf(game) : played
    $: video =
        recordings.find((r) => (videoPath ? r.path === videoPath : gameId && r.info?.gameId === gameId) && (r.exists || r.url) && !r.recording) ??
        (game ? recordingFor(game, recordings, champions.get(game.me.championId)) : null)

    $: hasVideo = !!video

    /** Stops the replay, and says where it is. Until the game is there, that is where it will begin. */
    export function stopHere() {
        const time = whole ? viewer.time : state?.time ?? start
        viewer?.pause()
        return { time, speed: pace }
    }
    /** The recording, from the moment the replay is at, here or in its own window. */
    export async function watchVideo() {
        const now = (away && (await askPopped(gameId).catch(() => null))) || stopHere()
        if (gone) return
        const seconds = now.time
        playing = {
            speed: videoSpeed(now.speed),
            path: video.path,
            start: seconds > 0 ? videoTime(video, seconds * 1000, 0) : 0,
            title: video.title || video.name,
            chapters: video.info?.chapters ?? [],
            info: video.info,
        }
    }

    async function chooseDecoder() {
        const file = await open({ title: "Program that decodes replays" })
        if (typeof file !== "string") return
        await viewerChoose("decoder", file)
        prepare(true)
    }

    // a recording of nobody knows which game: the nearest ones to choose from
    $: near = gameId || !video ? [] : [...games].sort((a, b) => Math.abs(a.playedAt - playedAt(video)) - Math.abs(b.playedAt - playedAt(video))).slice(0, 40)
    async function link(/** @type {any} */ g) {
        try {
            await viewerLinkVideo(videoPath, g.gameId)
        } catch (e) {
            // it opens all the same
        }
        gameId = g.gameId
        prepare()
    }

    onDestroy(() => {
        gone = true
        clearTimeout(timer)
        unlisten.forEach((end) => end())
        viewer?.destroy()
        viewer = null
    })
</script>

<div class="replay" class:windowed>
    {#if !windowed}<div class="head">
        <button class="btn btn-sm btn-ghost" on:click={() => history.back()}><ArrowLeft size={14} aria-hidden="true" />Back</button>
        <span class="name truncate">
            {#if game}{nameOf(game)} <span class="muted">{when(game.playedAt)}</span>{:else if video}{video.title || video.name}{:else}{played}{/if}
        </span>
        {#if video}
            <button class="btn btn-sm" on:click={watchVideo} title="Open the recording at this moment"><Clapperboard size={14} aria-hidden="true" />Watch the video</button>
        {/if}
        {#if whole}
            <button class="btn btn-ghost btn-icon btn-sm" on:click={popOut} title="Pop out into its own window" aria-label="Pop out into its own window">
                <PictureInPicture2 size={16} strokeWidth={1.75} aria-hidden="true" />
            </button>
        {/if}
    </div>{/if}
    {#if noWindow}
        <div class="notice warn" role="status"><TriangleAlert size={16} aria-hidden="true" /><span>The window could not be opened.</span></div>
    {/if}
    {#if ownInstead && whole && !away && !trouble}<OwnFigures on:change={withLeagues} />{/if}
    {#if !gameId}
        <div class="page pick">
            <div class="empty inline">
                <div class="empty-icon"><Link size={16} aria-hidden="true" /></div>
                <p>Overseer can't tell which game this video shows. Choose it once, and it is remembered.</p>
            </div>
            <ul class="rows">
                {#each near as g (g.gameId)}
                    <li class="list-row" class:win={g.win} class:loss={!g.win}>
                        <span class="row-lead"><Rotate3d size={16} aria-hidden="true" /></span>
                        <div class="row-main">
                            <span class="row-title">{nameOf(g)}</span>
                            <span class="row-meta">{when(g.playedAt)} · {g.me.kills}/{g.me.deaths}/{g.me.assists}</span>
                        </div>
                        <button class="btn btn-sm row-action" on:click={() => link(g)}>It's this one</button>
                    </li>
                {/each}
            </ul>
        </div>
    {:else if away}
        <div class="empty">
            <div class="empty-icon"><PictureInPicture2 size={24} aria-hidden="true" /></div>
            <h2>In its own window</h2>
            <p>The replay stays on top of your other windows. When you close it, it goes on here.</p>
            <div class="cluster">
                <button class="btn btn-primary" on:click={() => emitTo(REPLAY_LABEL, "replay-back", null)}>Bring it back</button>
                <button class="btn" on:click={showWindow}>Show the window</button>
            </div>
        </div>
    {:else if trouble}
        <div class="empty">
            <div class="empty-icon"><TriangleAlert size={24} aria-hidden="true" /></div>
            <h2>Nothing to show</h2>
            <p>{trouble}</p>
            {#if badFile}<button class="btn" on:click={decodeAgain}><RotateCw size={16} aria-hidden="true" />Decode it again</button>{/if}
        </div>
    {:else if words}
        <div class="empty" role="status">
            <div class="empty-icon"><svelte:component this={words.busy ? Rotate3d : words.wait ? Hourglass : TriangleAlert} size={24} aria-hidden="true" /></div>
            <h2>{words.title}</h2>
            <p>{words.text}</p>
            {#if words.busy}
                <div class="done" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round((words.part ?? 0) * 100)} aria-label={words.title}>
                    <div style="width: {Math.max(2, (words.part ?? 0) * 100)}%"></div>
                </div>
            {/if}
            <div class="cluster">
                {#if words.setup}<button class="btn btn-primary" on:click={chooseDecoder}><FileCog size={16} aria-hidden="true" />Choose the decoder</button>{/if}
                {#if words.again}<button class="btn" on:click={() => prepare(true)}><RotateCw size={16} aria-hidden="true" />Try again</button>{/if}
                {#if video}<button class="btn" on:click={watchVideo}><Clapperboard size={16} aria-hidden="true" />Watch the video instead</button>{/if}
            </div>
        </div>
    {/if}
    <div class="host" class:hidden={!ready || !!trouble || away} bind:this={host}></div>
</div>

{#if playing}
    <VideoPlayer speed={playing.speed} info={playing.info} path={playing.path} start={playing.start} title={playing.title} chapters={playing.chapters}
                 {gameId} overReplay={windowed || (ready && !trouble)} on:replay={backTo3d} on:close={() => (playing = null)} />
{/if}

<style>
    /* the whole page, without its margins */
    .replay {
        height: calc(100% + var(--page-pad-y) + var(--sp-12));
        margin: calc(-1 * var(--page-pad-y)) calc(-1 * var(--page-pad-x)) calc(-1 * var(--sp-12));
        display: flex;
        flex-direction: column;
    }
    .replay.windowed {
        height: 100%;
        margin: 0;
    }
    .head {
        display: flex;
        align-items: center;
        gap: var(--sp-3);
        padding: var(--sp-1) var(--sp-3);
        border-bottom: 1px solid var(--border);
    }
    .name {
        flex: 1;
        min-width: 0;
        font-weight: 600;
    }
    .name .muted {
        font-weight: 400;
        font-size: var(--fs-sm);
        margin-left: var(--sp-2);
    }
    .host {
        flex: 1;
        min-height: 0;
    }
    .hidden {
        display: none;
    }
    .replay > .empty {
        margin: auto;
    }
    .pick {
        flex: 1;
        min-height: 0;
        overflow-y: auto;
        width: 100%;
        padding: var(--sp-6);
        box-sizing: border-box;
    }
    .done {
        width: min(360px, 80vw);
        height: 6px;
        border-radius: 3px;
        overflow: hidden;
        background: var(--surface-3);
    }
    .done div {
        height: 100%;
        background: var(--accent);
        transition: width 0.4s;
    }
</style>
