// Cuts a stream of microphone frames into utterances: speech starts when a frame is louder
// than the voice threshold, and ends after a pause (or at a length cap, so a long ramble still
// gets written down as it goes). A little audio from before the first loud frame is kept, so
// the start of the first word isn't clipped.

export const VOICE_RMS = 0.015
export const PAUSE_MS = 1000
export const MAX_MS = 25000
export const PREROLL_MS = 400
/** shorter than this is a cough or a click, not speech */
export const MIN_SPEECH_MS = 300

export function rms(/** @type {Float32Array} */ frame) {
    let sum = 0
    for (let i = 0; i < frame.length; i++) sum += frame[i] * frame[i]
    return Math.sqrt(sum / (frame.length || 1))
}

export class Utterances {
    /** @param {number} sampleRate */
    constructor(sampleRate, { voice = VOICE_RMS, pauseMs = PAUSE_MS, maxMs = MAX_MS, prerollMs = PREROLL_MS, minSpeechMs = MIN_SPEECH_MS } = {}) {
        this.rate = sampleRate
        this.voice = voice
        this.pauseMs = pauseMs
        this.maxMs = maxMs
        this.prerollMs = prerollMs
        this.minSpeechMs = minSpeechMs
        /** @type {{ frame: Float32Array, wallMs: number }[]} */
        this.pre = []
        /** @type {Float32Array[] | null} */
        this.cur = null
        this.startWall = 0
        this.curMs = 0
        this.speechMs = 0
        this.quietMs = 0
    }

    /**
     * Feeds a frame recorded at `wallMs` (when it began). Returns a finished utterance
     * `{ samples, startWallMs }`, or null.
     * @param {Float32Array} frame
     * @param {number} wallMs
     */
    push(frame, wallMs) {
        const ms = (frame.length / this.rate) * 1000
        const loud = rms(frame) > this.voice
        if (!this.cur) {
            if (!loud) {
                this.pre.push({ frame, wallMs })
                let kept = this.pre.reduce((n, p) => n + (p.frame.length / this.rate) * 1000, 0)
                while (this.pre.length > 1 && kept - (this.pre[0].frame.length / this.rate) * 1000 >= this.prerollMs) {
                    kept -= (this.pre[0].frame.length / this.rate) * 1000
                    this.pre.shift()
                }
                return null
            }
            this.startWall = this.pre[0]?.wallMs ?? wallMs
            this.cur = [...this.pre.map((p) => p.frame), frame]
            this.curMs = this.pre.reduce((n, p) => n + (p.frame.length / this.rate) * 1000, 0) + ms
            this.pre = []
            this.speechMs = ms
            this.quietMs = 0
            return null
        }
        this.cur.push(frame)
        this.curMs += ms
        if (loud) {
            this.speechMs += ms
            this.quietMs = 0
        } else {
            this.quietMs += ms
        }
        if (this.quietMs >= this.pauseMs || this.curMs >= this.maxMs) return this.flush()
        return null
    }

    /** Ends the current utterance now (the page is closing, the player muted). */
    flush() {
        const cur = this.cur
        this.cur = null
        if (!cur || this.speechMs < this.minSpeechMs) return null
        const n = cur.reduce((a, f) => a + f.length, 0)
        const samples = new Float32Array(n)
        let o = 0
        for (const f of cur) {
            samples.set(f, o)
            o += f.length
        }
        return { samples, startWallMs: this.startWall }
    }
}

/** Float samples as 16-bit little-endian PCM bytes, what the backend takes. */
export function toPcm16(/** @type {Float32Array} */ samples) {
    const out = new Uint8Array(samples.length * 2)
    const view = new DataView(out.buffer)
    for (let i = 0; i < samples.length; i++) {
        const s = Math.max(-1, Math.min(1, samples[i]))
        view.setInt16(i * 2, Math.round(s < 0 ? s * 32768 : s * 32767), true)
    }
    return out
}
