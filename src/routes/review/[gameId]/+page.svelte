<script>
    // One game's review: pick the moments worth rewatching, answer the method's questions about
    // each, and leave a line for next time. The queue stays held until it's done (or skipped).
    import { onMount, onDestroy, tick } from "svelte"
    import { page } from "$app/stores"
    import { goto } from "$app/navigation"
    import { listMatchStats, listChampions, youtubeRecordings, reviewSave } from "$lib/commands.js"
    import { book, refreshBook } from "$lib/stores/review.js"
    import { features } from "$lib/stores/features.js"
    import { hasTimeline } from "$lib/stats/phases.js"
    import { findMistakes, csBaseline, MISTAKES } from "$lib/stats/mistakes.js"
    import { gameTime, recordingFor, videoTime } from "$lib/videos/match.js"
    import { clock } from "$lib/stats/format.js"
    import { splashUrl } from "$lib/championArt.js"
    import {
        METHODS, methodById, FEELINGS, JUSTIFIED, CATEGORIES, MICRO, MACRO, ACE, SKIP_REASONS,
        momentDone, missing, myDeaths, DEFAULT_METHOD, REVIEW_BUDGET_MS,
    } from "$lib/review/methods.js"
    import PageHead from "$lib/components/PageHead.svelte"
    import ReviewButton from "$lib/components/review/ReviewButton.svelte"
    import VideoPlayer from "$lib/components/VideoPlayer.svelte"
    import { popOut, seekPopOut } from "$lib/videos/popout.js"
    import { layoutFrom, opensVideo, placeNotes } from "$lib/review/layout.js"
    import { getFeatureSettings } from "$lib/commands.js"
    import { youtubeAddReview, reviewDictateFill } from "$lib/commands.js"
    import TalkThrough from "$lib/components/review/TalkThrough.svelte"
    import { buildPrompt, parseFill, applyFill, saidText, scoreText } from "$lib/review/dictate.js"
    import { openUrl } from "@tauri-apps/plugin-opener"
    import { listen } from "@tauri-apps/api/event"
    import {
        NotebookPen, Play, Plus, X, Check, Bookmark, Target, Lock, Crosshair, HeartPulse, Compass,
        Swords, SkipForward, LoaderCircle, CircleCheck, Skull, Hourglass, Upload, Undo2,
    } from "@lucide/svelte"

    const METHOD_ICONS = { Crosshair, HeartPulse, Compass, Skull }

    $: gameId = Number($page.params.gameId)

    /** @type {any} */
    let game = null
    /** @type {any[]} */
    let games = []
    /** @type {any[]} */
    let recordings = []
    let champions = new Map()
    let loaded = false
    let waited = 0
    /** @type {any} */
    let review = null
    /** @type {any} */
    let playing = null
    let skipping = false
    let saving = false
    let saveTimer = 0
    let pollTimer = 0

    onMount(async () => {
        await refreshBook()
        const [c, v] = await Promise.allSettled([listChampions(), youtubeRecordings()])
        if (c.status === "fulfilled") champions = new Map(c.value.map(([name, id]) => [id, name]))
        if (v.status === "fulfilled") recordings = v.value
        await loadGame()
        loaded = true
        startReview()
        await openLayout()
    })

    // The review layout (set on the Review page): the video popped out in its place and
    // Overseer beside it, as soon as a review opens.
    let layout = layoutFrom(null)
    /** the video opens by itself (switched on the Review page) */
    let openVideo = true
    async function openLayout() {
        try {
            const saved = await getFeatureSettings("Review")
            layout = layoutFrom(saved)
            openVideo = opensVideo(saved)
        } catch {
            // the defaults
        }
        if (!openVideo || !layout.enabled || !video || review?.doneAt || review?.skipped) return
        placeNotes(layout.notes).catch((e) => console.error("Placing Overseer", e))
        openPopOut(videoTime(video, 0, 5))
    }

    function openPopOut(/** @type {number} */ start) {
        if (!video) return
        popOut({ path: video.path, start, title: video.title, chapters: video.info?.chapters ?? [], info: video.info, gameId, canMark: !done }, layout.video)
        poppedOut = true
    }
    // time spent on this review, over every time it was open: five minutes is the budget
    let openedAt = Date.now()
    let baseSpent = 0
    let now = Date.now()
    const clockTimer = setInterval(() => (now = Date.now()), 1000)
    $: spent = baseSpent + (review?.doneAt ? 0 : now - openedAt)
    $: overBudget = spent > REVIEW_BUDGET_MS

    onDestroy(() => {
        clearInterval(clockTimer)
        clearTimeout(pollTimer)
        clearTimeout(videoTimer)
        if (saveTimer) {
            clearTimeout(saveTimer)
            persist()
        }
    })

    // The recording is saved a little after the game ends, often after the review opened:
    // while a recent game has none, look again every few seconds, and once it's there start it
    // as the review layout does (or docked, without the layout).
    const VIDEO_WAIT_MS = 10 * 60 * 1000
    let videoTimer = 0
    /** "" | "waiting" | "gave-up" */
    let videoWait = ""
    $: recorderOn = $features.find((/** @type {any} */ f) => f.id === "Recorder")?.enabled ?? false
    $: endedAt = game ? game.playedAt + game.durationS * 1000 : 0
    $: if (loaded && game && !video && !videoWait && recorderOn && Date.now() - endedAt < 30 * 60 * 1000) waitForVideo()

    function waitForVideo() {
        videoWait = "waiting"
        const until = Date.now() + VIDEO_WAIT_MS
        const look = async () => {
            try {
                recordings = await youtubeRecordings()
            } catch {
                // try again next time
            }
            await tick()
            if (video) {
                videoWait = ""
                return startVideo()
            }
            if (Date.now() < until) videoTimer = setTimeout(look, 4000)
            else videoWait = "gave-up"
        }
        videoTimer = setTimeout(look, 4000)
    }

    /** The recording just came in: into review mode, unless the review is already over. */
    async function startVideo() {
        if (!openVideo || review?.doneAt || review?.skipped) return
        if (layout.enabled) return openLayout()
        watch(0, 0)
    }

    // Match Stats writes the game a few seconds after it ends: look again until it's there.
    async function loadGame() {
        try {
            games = await listMatchStats()
        } catch {
            games = []
        }
        game = games.find((g) => g.gameId === gameId) ?? null
        if (!game && waited < 40) {
            waited++
            pollTimer = setTimeout(loadGame, 5000)
        } else if (game && !hasTimeline(game) && waited < 40) {
            // the timeline (and the moments found in it) comes a little later
            waited++
            pollTimer = setTimeout(loadGame, 15000)
        }
    }

    function startReview() {
        const saved = $book.reviews.find((r) => r.gameId === gameId)
        review = saved
            ? structuredClone(saved)
            : {
                  gameId,
                  method: localStorage.getItem("review.method") ?? DEFAULT_METHOD,
                  objective: $book.objective ?? null,
                  objectiveNotes: "",
                  moments: [],
                  bookmark: "",
                  startedAt: Date.now(),
              }
        baseSpent = review.spentMs ?? 0
        openedAt = Date.now()
    }

    function persist() {
        saveTimer = 0
        if (!review) return
        if (!review.doneAt) review.spentMs = baseSpent + (Date.now() - openedAt)
        return reviewSave(review).catch((e) => console.warn("review save:", e))
    }
    /** Save a draft shortly after the last change. */
    function changed() {
        review = review
        clearTimeout(saveTimer)
        saveTimer = setTimeout(persist, 600)
    }

    $: champ = (/** @type {number} */ id) => champions.get(id) ?? `#${id}`
    $: me = game ? champ(game.me.championId) : ""
    $: opp = game?.opponent ? champ(game.opponent.championId) : ""
    $: video = game ? recordingFor(game, recordings, champions.get(game.me.championId)) : null
    $: baseline = csBaseline(games.filter(hasTimeline), 14)
    $: found = game && hasTimeline(game) ? findMistakes(game, { baseline }) : []
    $: objective = review?.objective ?? null
    $: inWindow = (/** @type {number} */ tMs) => !objective?.untilMin || tMs <= objective.untilMin * 60000
    $: suggestions = found.filter((m) => !review?.moments.some((x) => x.tMs === m.tMs && x.kind === m.kind))
    $: method = review ? methodById(review.method) : methodById(DEFAULT_METHOD)
    $: deaths = myDeaths(game)
    $: gameMs = game ? Math.max(game.durationS * 1000, ...deaths.map((d) => d.tMs), 60000) : 0
    // "First two deaths" fills itself in, once
    $: if (review && !review.doneAt && review.method === "quick" && !review.quickAdded && deaths.length) addFirstDeaths()

    function addFirstDeaths() {
        review.quickAdded = true
        for (const d of deaths.slice(0, 2)) {
            if (!review.moments.some((m) => m.tMs === d.tMs)) addMoment({ tMs: d.tMs, title: `Death ${deaths.indexOf(d) + 1}` })
        }
        changed()
    }

    function popVideo(/** @type {CustomEvent} */ e) {
        if (!playing) return
        popOut({ ...playing, gameId, start: e.detail.videoS, canMark: !done }, layout.enabled ? layout.video : null)
        poppedOut = true
        playing = null
    }
    /** @type {(() => void)[]} */
    const unlistenPopOut = []
    onMount(async () => {
        unlistenPopOut.push(
            await listen("player-moment", (e) => markHere(/** @type {any} */ ({ detail: e.payload }))),
            await listen("player-closed", () => (poppedOut = false)),
        )
    })
    onDestroy(() => unlistenPopOut.forEach((u) => u()))

    /** "Add moment" in the docked video: a moment at that second of the game, named next. */
    function markHere(/** @type {CustomEvent} */ e) {
        const tMs = Math.round(gameTime(video, e.detail.videoS)) * 1000
        const id = addMoment({ tMs, title: "" })
        tick().then(() => {
            const input = /** @type {HTMLInputElement | null} */ (document.querySelector(`[data-moment="${id}"] .title`))
            input?.scrollIntoView({ behavior: "smooth", block: "center" })
            input?.focus({ preventScroll: true })
        })
    }

    /** Clicking the timeline: a moment at that time, named next. */
    function pickTime(/** @type {MouseEvent} */ e) {
        if (done || !gameMs) return
        const bar = /** @type {HTMLElement} */ (e.currentTarget).getBoundingClientRect()
        const tMs = Math.round(((e.clientX - bar.left) / bar.width) * gameMs / 1000) * 1000
        newTime = clock(Math.max(0, Math.min(gameMs, tMs)))
        document.getElementById("moment-title")?.focus()
    }
    let hoverMs = /** @type {number | null} */ (null)
    function hoverTime(/** @type {MouseEvent} */ e) {
        const bar = /** @type {HTMLElement} */ (e.currentTarget).getBoundingClientRect()
        hoverMs = Math.max(0, ((e.clientX - bar.left) / bar.width) * gameMs)
    }
    const at = (/** @type {number} */ tMs) => `${Math.min(100, (tMs / gameMs) * 100)}%`
    $: due = $book.pending.includes(gameId)
    $: done = !!review?.doneAt
    $: left = review ? missing(review, objective) : []
    $: previous = [...$book.reviews]
        .filter((r) => r.gameId !== gameId && r.doneAt && r.bookmark?.trim())
        .sort((a, b) => b.doneAt - a.doneAt)[0]

    function setMethod(/** @type {string} */ id) {
        review.method = id
        localStorage.setItem("review.method", id)
        changed()
    }

    /** A new moment, not yet in the review. */
    function newMoment(/** @type {any} */ m) {
        return {
            id: `${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
            tMs: m.tMs,
            kind: m.kind ?? null,
            title: m.kind ? MISTAKES[m.kind]?.label ?? "" : m.title ?? "",
            detail: m.text ?? "",
            answers: {},
            feelings: [],
            justified: null,
            tags: [],
            fight: false,
            micro: {},
            macro: {},
            ace: {},
        }
    }

    function addMoment(/** @type {any} */ m) {
        const moment = newMoment(m)
        review.moments = [...review.moments, moment].sort((a, b) => a.tMs - b.tMs)
        changed()
        return moment.id
    }

    // Talking it through: what the player says is kept as it was heard (review.spoken), and a
    // while after they stop talking Claude writes all of it up into the review (replacing its
    // last write-up, never what the player wrote). One write-up at a time; talk that comes in
    // meanwhile gets another. The last one can be undone.
    const WRITE_UP_AFTER_MS = 20000
    let filling = false
    let fillError = ""
    /** @type {any} the review as it was before the last write-up */
    let beforeFill = null
    /** @type {ReturnType<typeof setTimeout> | null} */
    let writeUpTimer = null
    let writeUpAgain = false
    // primes Whisper's spelling: the game's champions, and the words a bot laner says
    $: champNames = [me, opp, ...[...(video?.info?.allies ?? []), ...(video?.info?.enemies ?? [])].map((p) => p.champion), "League of Legends", "ADC", "support", "jungler", "gank", "wave", "freeze", "crash", "recall", "trade", "all-in", "dragon", "grubs", "herald", "tri bush", "flash"]
        .filter(Boolean).join(", ")
    // the champions, for the write-up
    $: roster = [
        ...(video?.info?.allies ?? []).map((p) => `${p.champion} (ally ${String(p.position ?? "").toLowerCase()})`),
        ...(video?.info?.enemies ?? []).map((p) => `${p.champion} (enemy ${String(p.position ?? "").toLowerCase()})`),
    ].filter((x) => !x.startsWith(" ")).join(", ")

    async function onSaid(/** @type {{ tMs: number | null, text: string }[]} */ lines) {
        if (!review || done) return
        review.spoken = [...(review.spoken ?? []), ...lines]
        changed()
        if (writeUpTimer) clearTimeout(writeUpTimer)
        writeUpTimer = setTimeout(writeUp, WRITE_UP_AFTER_MS)
    }

    async function writeUp() {
        writeUpTimer = null
        if (!review || done || !review.spoken?.length) return
        if (filling) {
            writeUpAgain = true
            return
        }
        filling = true
        try {
            const prompt = buildPrompt({ said: saidText(review.spoken), review, me, opp, roster, score: scoreText(game), deaths, gameMs, objective })
            const fill = parseFill(await reviewDictateFill(prompt))
            const before = structuredClone(review)
            // talk that came in while Claude wrote stays in
            review = { ...applyFill(review, fill, newMoment), spoken: review.spoken }
            beforeFill = before
            fillError = ""
            changed()
        } catch (e) {
            fillError = String(e?.message ?? e)
        } finally {
            filling = false
        }
        if (writeUpAgain) {
            writeUpAgain = false
            writeUp()
        }
    }

    onDestroy(() => { if (writeUpTimer) clearTimeout(writeUpTimer) })

    function undoFill() {
        if (!beforeFill) return
        const spoken = review.spoken
        review = { ...beforeFill, spoken }
        beforeFill = null
        changed()
    }

    let newTime = ""
    let newTitle = ""
    $: newMs = parseClock(newTime)
    function parseClock(/** @type {string} */ s) {
        const m = s.trim().match(/^(\d{1,2})(?::(\d{1,2}))?$/)
        return m ? (Number(m[1]) * 60 + Number(m[2] ?? 0)) * 1000 : null
    }
    function addOwn() {
        if (newMs == null) return
        addMoment({ tMs: newMs, title: newTitle.trim() || "Moment" })
        newTime = ""
        newTitle = ""
    }

    function removeMoment(/** @type {string} */ id) {
        review.moments = review.moments.filter((m) => m.id !== id)
        changed()
    }

    function toggle(/** @type {any[]} */ list, /** @type {string} */ v) {
        return list.includes(v) ? list.filter((x) => x !== v) : [...list, v]
    }

    /** Watch from a little before the moment: enough to see how it came about. */
    /** @type {any} */
    let player
    /** the video is in its own window */
    let poppedOut = false
    async function watch(/** @type {number} */ tMs, lead = 30) {
        if (!video) return
        const start = videoTime(video, tMs, lead)
        if (poppedOut && (await seekPopOut(start))) return
        poppedOut = false
        if (layout.enabled) return openPopOut(start)
        if (playing && player) return player.seekTo(start)
        playing = { path: video.path, start, title: video.title, chapters: video.info?.chapters ?? [], info: video.info }
    }

    async function finish() {
        if (left.length) return
        saving = true
        clearTimeout(saveTimer)
        review.doneAt = Date.now()
        await toYouTube()
        await persist()
        saving = false
        goto("/review")
    }

    // The review's takeaways in the description of the game's YouTube video: each moment
    // (a link to that second) with what to do next time, and the objective. Feelings and
    // mindset notes stay here.
    let sending = false
    async function toYouTube() {
        if (!video || review.skipped) return
        const note = {
            objective: objective?.text ?? null,
            moments: review.moments.map((/** @type {any} */ m) => ({
                tMs: m.tMs,
                title: m.title,
                next: m.answers?.next || m.answers?.what || "",
            })),
        }
        sending = true
        try {
            review.youtube = { ...(await youtubeAddReview(video.path, note)), at: Date.now() }
        } catch (e) {
            review.youtube = { kind: "failed", detail: String(e), at: Date.now() }
        }
        sending = false
    }
    async function retryYouTube() {
        await toYouTube()
        await persist()
        review = review
    }

    async function skip(/** @type {string} */ reason) {
        clearTimeout(saveTimer)
        review = { ...review, skipped: reason, doneAt: Date.now() }
        await persist()
        goto("/review")
    }

    function reopen() {
        delete review.doneAt
        delete review.skipped
        changed()
    }

    const aceDiagnosis = (/** @type {any} */ ace) => ACE.find((a) => ace?.[a.key] === "no")
</script>

<div class="page review" class:docked={!!playing}>
    <PageHead icon={NotebookPen} title="Review" sub={game ? `${me}${opp ? ` vs ${opp}` : ""} · ${game.win ? "Victory" : "Defeat"} · ${new Date(game.playedAt).toLocaleString(undefined, { weekday: "short", hour: "2-digit", minute: "2-digit" })}` : `Game ${gameId}`}>
        <svelte:fragment slot="actions">
            {#if review && !done}
                <button class="btn btn-ghost" on:click={() => (skipping = !skipping)} aria-expanded={skipping}>
                    <SkipForward size={16} aria-hidden="true" />Skip
                </button>
            {/if}
            <ReviewButton {gameId} label="Review in 3D" kind="" size={16} />
            {#if video}
                <button class="btn" on:click={() => watch(0, 0)}><Play size={16} aria-hidden="true" />Watch the game</button>
            {/if}
        </svelte:fragment>
    </PageHead>

    {#if videoWait === "waiting"}
        <div class="notice video-wait" role="status">
            <LoaderCircle size={16} class="spin" aria-hidden="true" />
            <span>The recording is still being saved. {openVideo ? "It starts here by itself as soon as it's ready." : "You can open it here as soon as it's ready."}</span>
        </div>
    {:else if videoWait === "gave-up" && !video}
        <div class="notice warn" role="status">
            <Hourglass size={16} aria-hidden="true" />
            <span>No recording turned up within 10 minutes. If it shows up later, open the review again.</span>
        </div>
    {/if}

    {#if !loaded || !review}
        <div class="skeleton" style="height: 160px"></div>
    {:else}
        {#if skipping && !done}
            <div class="notice">
                <SkipForward size={16} aria-hidden="true" />
                <div class="stack tight">
                    <span>Only games that weren't real games can be let off.</span>
                    <div class="cluster">
                        {#each SKIP_REASONS as r}
                            <button class="btn btn-sm" on:click={() => skip(r)}>{r}</button>
                        {/each}
                    </div>
                </div>
            </div>
        {/if}

        {#if done}
            <div class="notice ok">
                <CircleCheck size={16} aria-hidden="true" />
                <span>{review.skipped ? `Skipped: ${review.skipped}.` : "Reviewed."} <button class="link" on:click={reopen}>Reopen</button></span>
            </div>
            {#if review.youtube && review.youtube.kind !== "notQueued"}
                {@const yt = review.youtube}
                <div class="notice" class:ok={yt.kind === "updated" || yt.kind === "atUpload"} class:warn={yt.kind === "signInAgain"} class:error={yt.kind === "failed"}>
                    <Upload size={16} aria-hidden="true" />
                    <span>
                        {#if yt.kind === "updated"}
                            The review is in the description of <button class="link" on:click={() => openUrl(yt.detail)}>the YouTube video</button>.
                        {:else if yt.kind === "atUpload"}
                            The review goes into the YouTube description when the video is uploaded.
                        {:else if yt.kind === "signInAgain"}
                            To put reviews on your videos, Overseer needs to edit their descriptions: <a class="link" href="/features/YouTube">sign in to YouTube again</a>, then
                            <button class="link" on:click={retryYouTube} disabled={sending}>try again</button>.
                        {:else}
                            The review didn't reach YouTube: {yt.detail}. <button class="link" on:click={retryYouTube} disabled={sending}>Try again</button>
                        {/if}
                    </span>
                </div>
            {/if}
        {:else if $book.reminded.includes(gameId) && $book.blockQueue}
            <div class="notice warn">
                <Lock size={16} aria-hidden="true" />
                <span>Queueing is held until this game is reviewed. Overseer cancels the search and brings you back here.</span>
            </div>
        {/if}

        {#if game}
            <article class="hero" class:win={game.win} class:loss={!game.win}>
                <div class="hero-art" style="background-image: url({splashUrl(me)})"></div>
                <div class="hero-shade"></div>
                <div class="hero-body compact">
                    <div class="hero-title">{me}{#if opp}<span class="vs">vs</span>{opp}{/if}</div>
                    <div class="cluster">
                        <span class="badge" class:win={game.win} class:loss={!game.win}>{game.win ? "Victory" : "Defeat"}</span>
                        <span class="chip">{game.me.kills}/{game.me.deaths}/{game.me.assists} KDA</span>
                        <span class="chip">{game.me.cs} CS</span>
                        <span class="chip">{clock(game.durationS * 1000)}</span>
                        {#if !video}<span class="muted small">{videoWait === "waiting" ? "Recording is being saved…" : "No recording of this game"}</span>{/if}
                    </div>
                </div>
            </article>
        {:else}
            <div class="empty inline">
                <div class="empty-icon"><LoaderCircle size={16} class="spin" /></div>
                <p>Waiting for the game's stats from the client…</p>
            </div>
        {/if}

        {#if previous}
            <div class="notice">
                <Bookmark size={16} aria-hidden="true" />
                <span><b>Where you left off:</b> {previous.bookmark}</span>
            </div>
        {/if}

        <section class="section">
            <div class="section-head"><h3>Learning objective</h3>{#if !objective}<a class="link" href="/review">Set one</a>{/if}</div>
            {#if objective}
                <div class="card objective">
                    <div class="cluster spread">
                        <span class="lo"><Target size={16} aria-hidden="true" />{objective.text}</span>
                        {#if objective.untilMin && video}
                            <button class="btn btn-sm" on:click={() => watch(0, 0)}><Play size={14} aria-hidden="true" />Watch the first {objective.untilMin} min</button>
                        {/if}
                    </div>
                    <div class="field">
                        <label for="lo-notes">How did this game go for it?</label>
                        <textarea id="lo-notes" class="input" rows="2" bind:value={review.objectiveNotes} on:input={changed} disabled={done}
                                  placeholder={objective.untilMin ? `Skim the first ${objective.untilMin} minutes for it.` : "Skim the game for it."}></textarea>
                    </div>
                </div>
            {:else}
                <p class="muted small">No learning objective: the review below is all there is. Exploratory reviews show what to set one on.</p>
            {/if}
        </section>

        <section class="section">
            <div class="section-head"><h3>Method</h3></div>
            <div class="segmented" role="tablist">
                {#each METHODS as m}
                    <button role="tab" aria-selected={review.method === m.id} class:active={review.method === m.id} on:click={() => setMethod(m.id)} disabled={done}>
                        <svelte:component this={METHOD_ICONS[m.icon]} size={14} aria-hidden="true" />{m.label}
                    </button>
                {/each}
            </div>
            <p class="muted small method-text">{method.when} {method.pick}</p>
        </section>

        <TalkThrough active={!done} said={review.spoken ?? []} names={champNames} gameStartS={video?.info?.gameStartS ?? 0} {onSaid} {filling} />
        {#if fillError || beforeFill}
            <div class="fill-bar small">
                {#if fillError}<span class="err">Couldn't write the review up: {fillError}</span>{/if}
                {#if beforeFill && !done}
                    <button class="btn btn-ghost btn-sm" on:click={undoFill}><Undo2 size={14} aria-hidden="true" /> Undo the last write-up</button>
                {/if}
            </div>
        {/if}

        <section class="section" id="moments">
            <div class="section-head">
                <h3>Moments</h3>
                <span class="cluster">
                    <span class="muted small">{review.moments.length} of 1–4</span>
                    <span class="chip timer" class:over={overBudget} title="A review should take five minutes at most">
                        <Hourglass size={14} aria-hidden="true" />{clock(spent)} / 5:00
                    </span>
                </span>
            </div>
            {#if overBudget && !done}
                <p class="small over-text">Past five minutes: wrap up with what you have. A short review every game beats a long one now and then.</p>
            {/if}

            {#if game && gameMs}
                <div class="timeline-wrap">
                    <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
                    <div class="timeline" class:readonly={done} on:click={pickTime} on:mousemove={hoverTime} on:mouseleave={() => (hoverMs = null)}
                         title={done ? "" : "Click where the game felt off"}>
                        {#each [5, 10, 15, 20, 25, 30, 35, 40, 45] as min}
                            {#if min * 60000 < gameMs}<span class="tick" style="left: {at(min * 60000)}"><span>{min}</span></span>{/if}
                        {/each}
                        {#each found as f}<span class="mark found" style="left: {at(f.tMs)}" title="{clock(f.tMs)} {MISTAKES[f.kind].label}"></span>{/each}
                        {#each deaths as d}<span class="mark death" style="left: {at(d.tMs)}" title="{clock(d.tMs)} death"><Skull size={12} /></span>{/each}
                        {#each review.moments as m (m.id)}<span class="mark moment-mark" style="left: {at(m.tMs)}" title="{clock(m.tMs)} {m.title}"></span>{/each}
                        {#if hoverMs != null && !done}<span class="cursor" style="left: {at(hoverMs)}"><span>{clock(hoverMs)}</span></span>{/if}
                    </div>
                    <div class="legend muted small">
                        <span><span class="key death"></span>Your deaths</span>
                        <span><span class="key found"></span>Found in the timeline</span>
                        <span><span class="key moment-mark"></span>Your moments</span>
                        {#if !done}<span class="hint-text">Click where the game felt off to add a moment there.</span>{/if}
                    </div>
                </div>
            {/if}

            {#if !done}
                {#if suggestions.length}
                    <div class="cluster">
                        <span class="muted small">Found in the timeline:</span>
                        {#each suggestions as s}
                            <button class="chip" class:faded={!inWindow(s.tMs)} on:click={() => addMoment(s)} title={s.text}>
                                <Plus size={14} aria-hidden="true" /><span class="mono">{clock(s.tMs)}</span>{MISTAKES[s.kind].label}
                            </button>
                        {/each}
                    </div>
                {/if}
                <form class="add" on:submit|preventDefault={addOwn}>
                    <input class="input input-sm time" placeholder="12:30" bind:value={newTime} aria-label="Moment time" />
                    <input id="moment-title" class="input input-sm" placeholder="What happened (lost a 2v2, felt lost…)" bind:value={newTitle} aria-label="Moment title" />
                    <button class="btn btn-sm" disabled={newMs == null}><Plus size={14} aria-hidden="true" />Add moment</button>
                </form>
            {/if}

            {#each review.moments as m (m.id)}
                <article class="card moment" data-moment={m.id} class:ok={momentDone(m, review.method)}>
                    <header class="moment-head">
                        <span class="row-time">{clock(m.tMs)}</span>
                        <input class="input input-sm title" bind:value={m.title} on:input={changed} disabled={done} placeholder="What happened here?" aria-label="Moment title" />
                        {#if video}
                            <button class="btn btn-sm" on:click={() => watch(m.tMs)} title="From 30 s before"><Play size={14} aria-hidden="true" />Watch</button>
                        {/if}
                        {#if !done}
                            <button class="btn btn-ghost btn-icon btn-sm" on:click={() => removeMoment(m.id)} aria-label="Remove moment" title="Remove moment"><X size={14} /></button>
                        {/if}
                    </header>
                    {#if m.detail}<p class="muted small detail">{m.detail}</p>{/if}

                    {#if review.method === "feelings"}
                        <div class="cluster">
                            <span class="label">I felt</span>
                            {#each FEELINGS as f}
                                <button class="chip" aria-pressed={m.feelings.includes(f)} disabled={done}
                                        on:click={() => { m.feelings = toggle(m.feelings, f); changed() }}>{f}</button>
                            {/each}
                        </div>
                        <div class="cluster">
                            <span class="label">Was it right?</span>
                            <div class="segmented">
                                {#each JUSTIFIED as j}
                                    <button class:active={m.justified === j.id} aria-pressed={m.justified === j.id} disabled={done}
                                            on:click={() => { m.justified = j.id; changed() }}>{j.label}</button>
                                {/each}
                            </div>
                        </div>
                    {/if}

                    {#each method.questions as q}
                        <div class="field">
                            <label for="{m.id}-{q.key}">{q.label}{#if q.required}<span class="req"> *</span>{/if}</label>
                            <textarea id="{m.id}-{q.key}" class="input" rows="2" bind:value={m.answers[q.key]} on:input={changed} disabled={done}></textarea>
                        </div>
                    {/each}

                    {#if review.method === "exploratory"}
                        <div class="stack tight">
                            <span class="label">It points to</span>
                            <div class="cluster">
                                {#each CATEGORIES as c}
                                    <button class="chip" aria-pressed={m.tags.includes(c.id)} title={c.signs.join(" · ")} disabled={done}
                                            on:click={() => { m.tags = toggle(m.tags, c.id); changed() }}>{c.label}</button>
                                {/each}
                            </div>
                        </div>
                    {/if}

                    <label class="check fight-toggle">
                        <input type="checkbox" class="switch" bind:checked={m.fight} on:change={changed} disabled={done} />
                        <Swords size={14} aria-hidden="true" />It was a fight
                    </label>
                    {#if m.fight}
                        <div class="inset fight">
                            <div class="stack tight">
                                <span class="eyebrow">Micro first: the fight itself</span>
                                {#each MICRO as q}
                                    <div class="field inline">
                                        <label for="{m.id}-mi-{q.key}">{q.label}</label>
                                        <input id="{m.id}-mi-{q.key}" class="input input-sm" bind:value={m.micro[q.key]} on:input={changed} disabled={done} />
                                    </div>
                                {/each}
                            </div>
                            <div class="stack tight">
                                <span class="eyebrow">Then macro: rewind 30–60 s</span>
                                {#if video}
                                    <button class="btn btn-sm btn-ghost start" on:click={() => watch(m.tMs, 60)}><Play size={14} aria-hidden="true" />Watch from 60 s before</button>
                                {/if}
                                {#each MACRO as q}
                                    <div class="field inline">
                                        <label for="{m.id}-ma-{q.key}">{q.label}</label>
                                        <input id="{m.id}-ma-{q.key}" class="input input-sm" bind:value={m.macro[q.key]} on:input={changed} disabled={done} />
                                    </div>
                                {/each}
                            </div>
                            <div class="stack tight">
                                <span class="eyebrow">ACE: where did the team play break?</span>
                                {#each ACE as a}
                                    <div class="ace">
                                        <span><b>{a.label}.</b> {a.question}</span>
                                        <div class="segmented">
                                            {#each [["yes", "Yes"], ["no", "No"]] as [v, l]}
                                                <button class:active={m.ace[a.key] === v} aria-pressed={m.ace[a.key] === v} disabled={done}
                                                        on:click={() => { m.ace[a.key] = v; changed() }}>{l}</button>
                                            {/each}
                                        </div>
                                    </div>
                                {/each}
                                {#if aceDiagnosis(m.ace)}
                                    <p class="small diagnosis">{aceDiagnosis(m.ace)?.failure}</p>
                                {/if}
                            </div>
                        </div>
                    {/if}
                </article>
            {:else}
                <div class="empty inline">
                    <div class="empty-icon"><Crosshair size={16} /></div>
                    <p>{method.pick}</p>
                </div>
            {/each}
        </section>

        <section class="section">
            <div class="section-head"><h3>For next time</h3></div>
            <div class="field">
                <label for="bookmark">A line or two to read before your next game. It's a bookmark, not an essay.</label>
                <textarea id="bookmark" class="input" rows="2" bind:value={review.bookmark} on:input={changed} disabled={done}></textarea>
            </div>
        </section>

        {#if !done}
            <footer class="finish">
                {#if left.length}
                    <ul class="muted small">{#each left as l}<li>{l}</li>{/each}</ul>
                {:else}
                    <span class="pos small">Ready to finish.</span>
                {/if}
                <button class="btn btn-primary btn-lg" disabled={left.length > 0 || saving} on:click={finish}>
                    <Check size={18} aria-hidden="true" />Finish review
                </button>
            </footer>
        {/if}
    {/if}
</div>

{#if playing}
    <VideoPlayer info={playing.info} bind:this={player} path={playing.path} start={playing.start} title={playing.title} chapters={playing.chapters}
                 {gameId} docked canMark={!done} canPopOut on:moment={markHere} on:popout={popVideo} on:close={() => (playing = null)} />
{/if}

<style>
    .review {
        max-width: 960px;
    }
    /* the video docked at the right: the review fills what's left */
    .review.docked {
        max-width: none;
        margin-right: calc(var(--dock-w) - var(--page-pad-x) + var(--sp-6));
    }
    .hero-body.compact {
        padding: var(--sp-5) var(--sp-6);
        gap: var(--sp-3);
    }
    .vs {
        margin: 0 6px;
    }
    .small {
        font-size: var(--fs-sm);
    }
    .tight {
        gap: var(--sp-2);
    }
    .spread {
        justify-content: space-between;
    }
    .objective {
        display: flex;
        flex-direction: column;
        gap: var(--sp-3);
    }
    .lo {
        display: inline-flex;
        align-items: center;
        gap: var(--sp-2);
        font-weight: 600;
    }
    .lo :global(svg) {
        color: var(--accent);
    }
    .method-text {
        margin: 0;
        max-width: 80ch;
    }
    .segmented button {
        gap: 6px;
    }
    .add {
        display: grid;
        grid-template-columns: 80px 1fr auto;
        gap: var(--sp-2);
    }
    .timer {
        font-variant-numeric: tabular-nums;
    }
    .timer.over {
        color: var(--warn);
        border-color: color-mix(in srgb, var(--warn) 45%, var(--border));
    }
    .over-text {
        margin: 0;
        color: var(--warn);
    }
    .timeline-wrap {
        display: flex;
        flex-direction: column;
        gap: var(--sp-2);
    }
    .timeline {
        position: relative;
        height: 44px;
        margin-bottom: 14px;
        background: var(--surface);
        border: 1px solid var(--border);
        border-radius: var(--radius);
        cursor: crosshair;
    }
    .timeline.readonly {
        cursor: default;
    }
    .timeline:hover:not(.readonly) {
        border-color: var(--border-strong);
    }
    .tick {
        position: absolute;
        top: 0;
        bottom: 0;
        width: 1px;
        background: var(--border);
        pointer-events: none;
    }
    .tick span {
        position: absolute;
        top: 100%;
        transform: translate(-50%, 2px);
        font-size: var(--fs-micro);
        color: var(--text-faint);
    }
    .mark {
        position: absolute;
        top: 50%;
        transform: translate(-50%, -50%);
        pointer-events: auto;
    }
    .mark.found {
        width: 4px;
        height: 30px;
        border-radius: 2px;
        background: color-mix(in srgb, var(--warn) 55%, transparent);
    }
    .mark.death {
        display: grid;
        place-items: center;
        width: 20px;
        height: 20px;
        border-radius: 50%;
        background: var(--loss);
        color: var(--bg);
    }
    .mark.moment-mark {
        top: 3px;
        transform: translateX(-50%);
        width: 0;
        height: 0;
        border-left: 6px solid transparent;
        border-right: 6px solid transparent;
        border-top: 9px solid var(--accent);
    }
    .cursor {
        position: absolute;
        top: -4px;
        bottom: -4px;
        width: 2px;
        background: var(--accent);
        pointer-events: none;
    }
    .cursor span {
        position: absolute;
        bottom: 100%;
        transform: translate(-50%, -2px);
        padding: 1px 5px;
        border-radius: 3px;
        background: var(--accent);
        color: var(--on-accent);
        font-family: var(--font-mono);
        font-size: var(--fs-micro);
    }
    .legend {
        display: flex;
        flex-wrap: wrap;
        gap: var(--sp-4);
        align-items: center;
    }
    .legend > span {
        display: inline-flex;
        align-items: center;
        gap: 6px;
    }
    .key {
        display: inline-block;
        width: 10px;
        height: 10px;
        border-radius: 2px;
    }
    .key.death {
        border-radius: 50%;
        background: var(--loss);
    }
    .key.found {
        background: color-mix(in srgb, var(--warn) 55%, transparent);
    }
    .key.moment-mark {
        background: var(--accent);
    }
    .hint-text {
        margin-left: auto;
    }
    .chip.faded {
        opacity: 0.55;
    }
    .mono {
        font-family: var(--font-mono);
        color: var(--accent);
    }
    .moment {
        display: flex;
        flex-direction: column;
        gap: var(--sp-3);
        border-left: 3px solid var(--border-strong);
    }
    .moment.ok {
        border-left-color: var(--ok);
    }
    .moment-head {
        display: grid;
        grid-template-columns: auto 1fr auto auto;
        gap: var(--sp-3);
        align-items: center;
    }
    .moment-head .title {
        font-weight: 600;
    }
    .detail {
        margin: calc(var(--sp-2) * -1) 0 0;
    }
    .label {
        font-size: var(--fs-sm);
        color: var(--text-muted);
        min-width: 90px;
    }
    .req {
        color: var(--accent);
    }
    .fill-bar { display: flex; align-items: center; justify-content: space-between; gap: var(--space-3, 12px); margin-top: calc(-1 * var(--space-2, 8px)); }
    .fill-bar .err { color: var(--danger); }
    textarea.input {
        height: auto;
        padding: var(--sp-2) var(--sp-3);
        resize: vertical;
        line-height: 1.45;
    }
    .fight-toggle {
        align-self: flex-start;
    }
    .fight {
        display: grid;
        grid-template-columns: 1fr 1fr;
        gap: var(--sp-4);
    }
    .fight > :last-child {
        grid-column: 1 / -1;
    }
    .field.inline {
        gap: 4px;
    }
    .start {
        align-self: flex-start;
    }
    .ace {
        display: flex;
        justify-content: space-between;
        align-items: center;
        gap: var(--sp-3);
        font-size: var(--fs-sm);
    }
    .diagnosis {
        margin: 0;
        color: var(--warn);
    }
    .finish {
        position: sticky;
        bottom: 0;
        display: flex;
        justify-content: space-between;
        align-items: center;
        gap: var(--sp-4);
        padding: var(--sp-4) 0;
        background: linear-gradient(transparent, var(--bg) 35%);
    }
    .finish ul {
        margin: 0;
        padding-left: var(--sp-4);
    }
    @media (max-width: 900px) {
        .fight {
            grid-template-columns: 1fr;
        }
    }
</style>
