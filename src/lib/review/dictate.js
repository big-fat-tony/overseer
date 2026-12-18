// Talk a review through instead of typing it: what the player said about the game goes to
// Claude with the game and the review method's questions, and the answer fills the review in.
// Nothing the player already wrote is replaced: empty fields are filled, written ones get the
// new text appended.

import { methodById, FEELINGS, JUSTIFIED, CATEGORIES } from "./methods.js"

/** A moment Claude names within this of an existing one is that moment. */
export const SAME_MOMENT_MS = 30000

const clock = (/** @type {number} */ ms) => {
    const s = Math.max(0, Math.round(ms / 1000))
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`
}

/** "12:30", "12.30", "12" (minutes) → ms; null when it isn't a time. */
export function parseClock(/** @type {any} */ t) {
    if (typeof t === "number" && isFinite(t)) return Math.round(t * 1000)
    const m = String(t ?? "").trim().match(/^(\d{1,2})(?:[:.](\d{1,2}))?$/)
    if (!m) return null
    return (Number(m[1]) * 60 + Number(m[2] ?? 0)) * 1000
}

/**
 * The prompt for Claude.
 * @param {{ said: string, review: any, me: string, opp: string, deaths: {tMs: number}[], gameMs: number, objective?: any }} a
 */
export function buildPrompt({ said, review, me, opp, deaths, gameMs, objective }) {
    const method = methodById(review.method)
    const answerKeys = method.questions.map((q) => `"${q.key}": "${q.label}"`).join(", ")
    const extra = []
    if (method.id === "feelings") {
        extra.push(`"feelings": a list from ${JSON.stringify(FEELINGS)} (what the moment felt like)`)
        extra.push(`"justified": one of ${JSON.stringify(JUSTIFIED.map((j) => j.id))} (was the feeling right?)`)
    }
    if (method.id === "exploratory") {
        extra.push(`"tags": a list of ids from ${JSON.stringify(CATEGORIES.map((c) => c.id))} (${CATEGORIES.map((c) => `${c.id} = ${c.label}`).join("; ")})`)
    }
    const moments = review.moments.length
        ? review.moments.map((/** @type {any} */ m) => `- ${clock(m.tMs)} ${m.title || "(untitled)"}`).join("\n")
        : "(none yet)"
    return [
        "You fill in a League of Legends game review from what the player said about the game out loud.",
        "Use only what the player said. Don't add advice, coaching or anything they didn't say; keep their words, tidied into short first-person sentences. Leave out anything they didn't talk about.",
        "",
        `Game: the player was ${me || "unknown"}${opp ? ` against ${opp}` : ""}, ${clock(gameMs)} long.`,
        `Their deaths: ${deaths.length ? deaths.map((d) => clock(d.tMs)).join(", ") : "none"}.`,
        objective ? `Learning objective: ${objective.label ?? objective.title ?? JSON.stringify(objective)}.` : "",
        `Review method: ${method.label}. Its questions for each moment: ${method.questions.map((q) => q.label).join(" / ")}`,
        "Moments already in the review:",
        moments,
        "",
        "Answer with only a JSON object, no other text:",
        "{",
        `  "moments": [ { "time": "m:ss" (when it happened; the player may say "my second death", use the death times above, or a moment above), "title": short label of what happened, "answers": { ${answerKeys} }${extra.length ? ", " + extra.join(", ") : ""} } ],`,
        '  "objectiveNotes": what they said about their learning objective, or "",',
        '  "bookmark": one or two lines to read before the next game, from what they said they will do differently, or ""',
        "}",
        "",
        "What the player said:",
        '"""',
        said.trim(),
        '"""',
    ]
        .filter((l) => l !== "")
        .join("\n")
}

/** The JSON object in Claude's answer (it may come wrapped in text or a code fence). */
export function parseFill(/** @type {string} */ text) {
    const s = String(text ?? "")
    const start = s.indexOf("{")
    const end = s.lastIndexOf("}")
    if (start < 0 || end <= start) throw new Error("Claude's answer had no review in it")
    return JSON.parse(s.slice(start, end + 1))
}

const join = (/** @type {string} */ had, /** @type {any} */ add) => {
    const a = typeof add === "string" ? add.trim() : ""
    if (!a) return had ?? ""
    if (!had?.trim()) return a
    return had.includes(a) ? had : `${had.trim()} ${a}`
}

/**
 * The review with the fill merged in. Returns a new review; `review` is untouched.
 * @param {any} review
 * @param {any} fill parsed answer: { moments, objectiveNotes, bookmark }
 * @param {(m: {tMs: number, title: string}) => any} newMoment makes an empty moment
 */
export function applyFill(review, fill, newMoment) {
    const out = structuredClone(review)
    const method = methodById(out.method)
    const keys = method.questions.map((q) => q.key)
    for (const f of Array.isArray(fill?.moments) ? fill.moments : []) {
        const tMs = parseClock(f.time)
        if (tMs == null) continue
        let m = out.moments
            .filter((/** @type {any} */ x) => Math.abs(x.tMs - tMs) <= SAME_MOMENT_MS)
            .sort((/** @type {any} */ a, /** @type {any} */ b) => Math.abs(a.tMs - tMs) - Math.abs(b.tMs - tMs))[0]
        if (!m) {
            m = newMoment({ tMs, title: "" })
            out.moments.push(m)
        }
        if (!m.title?.trim() || /^Death \d+$/.test(m.title)) m.title = typeof f.title === "string" && f.title.trim() ? f.title.trim() : m.title
        m.answers = m.answers ?? {}
        for (const k of keys) m.answers[k] = join(m.answers[k], f.answers?.[k])
        if (Array.isArray(f.feelings)) m.feelings = [...new Set([...(m.feelings ?? []), ...f.feelings.filter((/** @type {any} */ x) => FEELINGS.includes(x))])]
        if (!m.justified && JUSTIFIED.some((j) => j.id === f.justified)) m.justified = f.justified
        if (Array.isArray(f.tags)) m.tags = [...new Set([...(m.tags ?? []), ...f.tags.filter((/** @type {any} */ x) => CATEGORIES.some((c) => c.id === x))])]
    }
    out.moments.sort((/** @type {any} */ a, /** @type {any} */ b) => a.tMs - b.tMs)
    out.objectiveNotes = join(out.objectiveNotes, fill?.objectiveNotes)
    out.bookmark = join(out.bookmark, fill?.bookmark)
    return out
}

/**
 * The video second at wall-clock time `wallMs`, from the player's reports
 * (`[{ wallMs, videoS, playing }]`, oldest first): the last report before it, moved on by the
 * time since if the video was playing. Null before the first report.
 * @param {{ wallMs: number, videoS: number, playing: boolean }[]} reports
 * @param {number} wallMs
 */
export function videoAt(reports, wallMs) {
    let last = null
    for (const r of reports) {
        if (r.wallMs > wallMs) break
        last = r
    }
    if (!last) return null
    return last.playing ? last.videoS + (wallMs - last.wallMs) / 1000 : last.videoS
}

/**
 * Timed sentences from a transcribed piece of talk: each placed at the game time being watched
 * when it was said (null when no video was playing yet).
 * @param {{ start: number, text: string }[]} segments seconds into the piece
 * @param {number} pieceStartMs wall clock when the piece began
 * @param {{ wallMs: number, videoS: number, playing: boolean }[]} reports
 * @param {number} gameStartS the video second the game starts at
 */
export function placeSaid(segments, pieceStartMs, reports, gameStartS) {
    return segments
        .map((s) => {
            const v = videoAt(reports, pieceStartMs + s.start * 1000)
            return { tMs: v == null ? null : Math.max(0, Math.round((v - gameStartS) * 1000)), text: String(s.text ?? "").trim() }
        })
        .filter((l) => l.text)
}

/** Timed sentences as lines for the prompt: "[12:31] text". */
export function saidText(/** @type {{ tMs: number | null, text: string }[]} */ lines) {
    return lines.map((l) => (l.tMs == null ? l.text : `[${clock(l.tMs)}] ${l.text}`)).join("\n")
}
