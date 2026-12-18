<script>
    // Talk the review through: while the page is open it listens, cuts what the player says at
    // their pauses, and has Whisper on this PC write each piece down. The sentences are placed
    // at the second of the game the player was watching when they said them (the player reports
    // its time as `player-time`) and go to `onSaid`. No buttons to press: the only control is
    // mute.
    import { onMount, onDestroy } from "svelte"
    import { listen } from "@tauri-apps/api/event"
    import { Mic, MicOff, LoaderCircle, CircleX } from "@lucide/svelte"
    import { reviewSpeechTranscribe } from "$lib/commands.js"
    import { placeSaid, mergeSaid } from "$lib/review/dictate.js"
    import { Utterances, toPcm16 } from "$lib/review/utterances.js"

    /** the video second the game starts at */
    export let gameStartS = 0
    /** listen at all: off once the review is done */
    export let active = true
    /** what was said so far: [{ tMs, text }] */
    export let said = []
    /** names Whisper should spell right (the game's champions) */
    export let names = ""
    /** gets the newly placed sentences */
    export let onSaid = async (/** @type {{ tMs: number | null, text: string }[]} */ _lines) => {}
    /** filling the review in from them (shown as status) */
    export let filling = false

    const RATE = 16000
    const FRAME = 2048

    let muted = localStorage.getItem("review.listen") === "0"
    let error = ""
    let listening = false
    let speaking = false
    let waiting = 0
    /** @type {{ wallMs: number, videoS: number, playing: boolean }[]} */
    let reports = []
    /** @type {MediaStream | null} */
    let stream = null
    /** @type {AudioContext | null} */
    let ctx = null
    /** @type {ScriptProcessorNode | null} */
    let node = null
    /** @type {Utterances | null} */
    let cutter = null
    let stopped = false
    /** one at a time, in order */
    let queue = Promise.resolve()
    /** @type {(() => void) | null} */
    let unlisten = null

    const clock = (/** @type {number} */ ms) => {
        const s = Math.round(ms / 1000)
        return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`
    }

    onMount(async () => {
        unlisten = await listen("player-time", (e) => {
            const p = /** @type {any} */ (e.payload)
            reports = [...reports.slice(-1999), { wallMs: Date.now(), videoS: p.videoS, playing: p.playing }]
        })
    })

    $: if (active && !muted && !listening && !stopped) start()
    $: if ((!active || muted) && listening) stop()

    async function start() {
        listening = true
        error = ""
        try {
            stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true } })
        } catch (e) {
            listening = false
            error = `Can't use the microphone: ${e?.message ?? e}`
            return
        }
        ctx = new AudioContext({ sampleRate: RATE })
        cutter = new Utterances(ctx.sampleRate)
        node = ctx.createScriptProcessor(FRAME, 1, 1)
        node.onaudioprocess = (e) => {
            const frame = new Float32Array(e.inputBuffer.getChannelData(0))
            const wallMs = Date.now() - (frame.length / RATE) * 1000
            const done = cutter?.push(frame, wallMs)
            speaking = !!cutter?.cur
            if (done) send(done)
        }
        ctx.createMediaStreamSource(stream).connect(node)
        // a ScriptProcessor only runs while connected to an output; it writes silence there
        node.connect(ctx.destination)
    }

    function stop() {
        listening = false
        speaking = false
        const rest = cutter?.flush()
        if (rest) send(rest)
        cutter = null
        node?.disconnect()
        node = null
        stream?.getTracks().forEach((t) => t.stop())
        stream = null
        ctx?.close().catch(() => {})
        ctx = null
    }

    function send(/** @type {{ samples: Float32Array, startWallMs: number }} */ u) {
        waiting++
        queue = queue.then(async () => {
            try {
                const segments = await reviewSpeechTranscribe(toPcm16(u.samples), names)
                const lines = mergeSaid(placeSaid(segments, u.startWallMs, reports, gameStartS))
                if (lines.length) await onSaid(lines)
                error = ""
            } catch (e) {
                error = String(e?.message ?? e)
            } finally {
                waiting--
            }
        })
    }

    function toggleMute() {
        muted = !muted
        localStorage.setItem("review.listen", muted ? "0" : "1")
    }

    onDestroy(() => {
        stopped = true
        stop()
        unlisten?.()
    })
</script>

<section class="section talk">
    <div class="section-head">
        <h3>Talk it through</h3>
        <button class="btn btn-ghost btn-sm" on:click={toggleMute} disabled={!active} aria-pressed={muted}>
            {#if muted}<MicOff size={14} aria-hidden="true" /> Muted{:else}<Mic size={14} aria-hidden="true" /> Listening{/if}
        </button>
    </div>
    <p class="muted small">
        Say what you see while you watch. Each sentence goes to the second you were watching, and a while after you stop talking, Claude writes it up as the review.
    </p>
    <div class="status small" role="status">
        {#if error}
            <span class="err"><CircleX size={14} aria-hidden="true" /> {error}</span>
        {:else if waiting || filling}
            <span><LoaderCircle size={14} class="spin" aria-hidden="true" /> {waiting ? "Writing down what you said" : "Writing up the review"}…</span>
        {:else if speaking}
            <span class="hearing"><Mic size={14} aria-hidden="true" /> Hearing you…</span>
        {:else if listening}
            <span class="muted">{reports.length ? "Listening." : "Listening. Start the video so what you say lands on the right second."}</span>
        {/if}
    </div>
    {#if said.length}
        <ul class="said">
            {#each said as l}
                <li><span class="num t">{l.tMs == null ? "–" : clock(l.tMs)}</span><span>{l.text}</span></li>
            {/each}
        </ul>
    {/if}
</section>

<style>
    .talk .section-head { justify-content: space-between; align-items: center; }
    .status { display: flex; align-items: center; min-height: 20px; margin-top: var(--space-2, 8px); }
    .status span { display: inline-flex; align-items: center; gap: 6px; }
    .err { color: var(--danger); }
    .hearing { color: var(--accent); }
    .said { list-style: none; margin: var(--space-2, 8px) 0 0; padding: 0; display: grid; gap: 4px; max-height: 220px; overflow: auto; }
    .said li { display: grid; grid-template-columns: 44px 1fr; gap: 8px; font-size: 13px; }
    .t { color: var(--text-muted); }
</style>
