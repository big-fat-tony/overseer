// Talk a review through instead of typing it: everything the player said while watching (speech
// recognition of someone thinking out loud, scrubbing back and forth) goes to Claude with the
// game, and Claude writes it up as the review, checking terms in the coaching wiki. Each
// write-up replaces the last one; anything the player typed or changed is theirs and is kept.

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
 * The player's score through the game, from the match timeline: one line per kill, death and
 * assist with the score after it ("[4:12] death, now 1/1/0"), then the final score.
 * @param {any} game a stored game ({ timeline: { events }, me: { kills, deaths, assists } })
 */
export function scoreText(game) {
    const events = (game?.timeline?.events ?? [])
        .filter((/** @type {any} */ e) => e.subject === "me" && ["kill", "death", "assist"].includes(e.kind))
        .sort((/** @type {any} */ a, /** @type {any} */ b) => a.tMs - b.tMs)
    let k = 0, d = 0, a = 0
    const lines = events.map((/** @type {any} */ e) => {
        if (e.kind === "kill") k++
        else if (e.kind === "death") d++
        else a++
        return `[${clock(e.tMs)}] ${e.kind}, now ${k}/${d}/${a}`
    })
    const me = game?.me
    if (me && [me.kills, me.deaths, me.assists].every((n) => typeof n === "number")) lines.push(`Final: ${me.kills}/${me.deaths}/${me.assists}`)
    return lines.join("\n")
}

/**
 * The prompt for Claude: the whole talk so far, the game, and what the player wrote themself.
 * @param {{ said: string, review: any, me: string, opp: string, roster?: string, score?: string, deaths: {tMs: number}[], gameMs: number, objective?: any }} a
 */
export function buildPrompt({ said, review, me, opp, roster = "", score = "", deaths, gameMs, objective }) {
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
    // what the player wrote themself (talk-written moments are rewritten, so they're left out)
    const own = review.moments.filter((/** @type {any} */ m) => !m.talk)
    const moments = own.length
        ? own.map((/** @type {any} */ m) => {
            const written = Object.entries(m.answers ?? {})
                .filter(([k, v]) => typeof v === "string" && v.trim() && v !== m.talkWrote?.[k])
                .map(([k, v]) => `${k}: ${v}`).join(" | ")
            return `- ${clock(m.tMs)} ${m.title || "(untitled)"}${written ? ` (written: ${written})` : ""}`
        }).join("\n")
        : "(none)"
    return [
        "You write up a League of Legends game review from what the player said out loud while watching their recording.",
        "The transcript below is speech recognition of someone thinking out loud: they scrub back and forth through the video, ramble, start sentences over, and the recognizer mishears words, champion and ability names especially (\"fresh\" for Thresh, \"flame\" for flash). Each line has the game time they were watching when they said it.",
        "",
        "Turn it into the review the player would write after thinking it over:",
        "- Group what they said into moments: one per thing that happened, at the time it happened. Lines about the same play belong together even when they're minutes apart in the transcript.",
        "- Fix misheard names from the champions in this game and from the wiki. Write clean, short first-person sentences in the player's voice, with League's usual terms.",
        "- Keep their meaning: don't invent events, causes or feelings they didn't express. Leave out filler and false starts, and drop what you can't make sense of.",
        "- Before writing, search the coaching wiki (the We Teach League bot lane courses). Search with `qmd search \"<words>\" -c wtl -n 5`, read a page with `qmd get <path>`. Look up:",
        "  1. the bot lane matchup (the player's champion and support against the enemy bot lane), for how the coaches say to play it;",
        "  2. the learning objective, for what the coaches mean by it;",
        "  3. each concept, ability or term the player talks about (a hook, a trap, a wave state, spacing), to get the term and the ability right.",
        "  Three to six searches; skip one that has nothing to look up. Where the coaches say something about exactly what the player describes, add one short line of it to that moment's \"next\" answer, starting with \"Coach:\". Never quote more than a sentence.",
        "",
        `Game: the player was ${me || "unknown"}${opp ? ` against ${opp}` : ""}, ${clock(gameMs)} long.`,
        roster ? `Champions in the game: ${roster}.` : "",
        `The player's deaths: ${deaths.length ? deaths.map((d) => clock(d.tMs)).join(", ") : "none"}.`,
        score ? "The player's score (kills/deaths/assists) through the game, from the match record. Numbers the player says are often misheard: when they mention their score, use the score at that time from here.\n" + score : "",
        objective ? `Learning objective: ${objective.label ?? objective.title ?? JSON.stringify(objective)}.` : "",
        `Review method: ${method.label}. Its questions for each moment: ${method.questions.map((q) => q.label).join(" / ")}`,
        "Moments the player wrote themself (add to these by using their time; don't repeat what they wrote):",
        moments,
        "",
        "When you're done, answer with only a JSON object, no other text:",
        "{",
        `  "moments": [ { "time": "m:ss" (when it happened), "title": short label of what happened, "answers": { ${answerKeys} }${extra.length ? ", " + extra.join(", ") : ""} } ],`,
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

const text = (/** @type {any} */ v) => (typeof v === "string" ? v.trim() : "")
/** A field the write-up may set: empty, or still what the last write-up put there. */
const ours = (/** @type {any} */ value, /** @type {any} */ wrote) => !text(value) || (wrote != null && value === wrote)

/** A talk-written moment the player hasn't touched since. */
function untouched(/** @type {any} */ m) {
    if (!m.talk) return false
    if ((m.title ?? "") !== (m.talk.title ?? "")) return false
    const keys = new Set([...Object.keys(m.answers ?? {}), ...Object.keys(m.talk.answers ?? {})])
    return [...keys].every((k) => text(m.answers?.[k]) === text(m.talk.answers?.[k]))
}

/**
 * The review with a write-up in it. The last write-up's moments go, unless the player changed
 * them (then they're the player's); its text in the player's own moments, the objective notes
 * and the bookmark is replaced, unless the player changed it. Returns a new review.
 * @param {any} review
 * @param {any} fill parsed answer: { moments, objectiveNotes, bookmark }
 * @param {(m: {tMs: number, title: string}) => any} newMoment makes an empty moment
 */
export function applyFill(review, fill, newMoment) {
    const out = structuredClone(review)
    const method = methodById(out.method)
    const keys = method.questions.map((q) => q.key)
    out.moments = out.moments.filter((/** @type {any} */ m) => !untouched(m))
    for (const m of out.moments) delete m.talk
    for (const f of Array.isArray(fill?.moments) ? fill.moments : []) {
        const tMs = parseClock(f.time)
        if (tMs == null) continue
        const title = text(f.title)
        let m = out.moments
            .filter((/** @type {any} */ x) => Math.abs(x.tMs - tMs) <= SAME_MOMENT_MS)
            .sort((/** @type {any} */ a, /** @type {any} */ b) => Math.abs(a.tMs - tMs) - Math.abs(b.tMs - tMs))[0]
        if (m) {
            m.talkWrote = m.talkWrote ?? {}
            m.answers = m.answers ?? {}
            if (title && (!text(m.title) || /^Death \d+$/.test(m.title) || m.title === m.talkWrote.title)) {
                m.title = title
                m.talkWrote.title = title
            }
            for (const k of keys) {
                const add = text(f.answers?.[k])
                if (add && ours(m.answers[k], m.talkWrote[k])) {
                    m.answers[k] = add
                    m.talkWrote[k] = add
                }
            }
        } else {
            m = newMoment({ tMs, title })
            for (const k of keys) {
                const add = text(f.answers?.[k])
                if (add) m.answers[k] = add
            }
            m.talk = { title: m.title, answers: { ...m.answers } }
            out.moments.push(m)
        }
        if (Array.isArray(f.feelings)) m.feelings = [...new Set([...(m.feelings ?? []), ...f.feelings.filter((/** @type {any} */ x) => FEELINGS.includes(x))])]
        if (!m.justified && JUSTIFIED.some((j) => j.id === f.justified)) m.justified = f.justified
        if (Array.isArray(f.tags)) m.tags = [...new Set([...(m.tags ?? []), ...f.tags.filter((/** @type {any} */ x) => CATEGORIES.some((c) => c.id === x))])]
        if (m.talk) m.talk = { title: m.title, answers: { ...m.answers } }
    }
    out.moments.sort((/** @type {any} */ a, /** @type {any} */ b) => a.tMs - b.tMs)
    out.talkWrote = out.talkWrote ?? {}
    for (const k of /** @type {const} */ (["objectiveNotes", "bookmark"])) {
        const add = text(fill?.[k])
        if (add && ours(out[k], out.talkWrote[k])) {
            out[k] = add
            out.talkWrote[k] = add
        }
    }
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

/**
 * One line per thought: Whisper splits a sentence into pieces, and the pieces said about the
 * same moment (in order, within `withinMs` of game time) read as one line.
 * @param {{ tMs: number | null, text: string }[]} lines
 */
export function mergeSaid(lines, withinMs = 8000) {
    /** @type {{ tMs: number | null, text: string }[]} */
    const out = []
    let lastMs = /** @type {number | null} */ (null)
    for (const l of lines) {
        const prev = out[out.length - 1]
        const near = prev && (l.tMs == null
            ? prev.tMs == null
            : lastMs != null && l.tMs >= lastMs && l.tMs - lastMs <= withinMs)
        if (near) prev.text = `${prev.text} ${l.text}`
        else out.push({ ...l })
        lastMs = l.tMs
    }
    return out
}

/** Timed sentences as lines for the prompt: "[12:31] text". */
export function saidText(/** @type {{ tMs: number | null, text: string }[]} */ lines) {
    return lines.map((l) => (l.tMs == null ? l.text : `[${clock(l.tMs)}] ${l.text}`)).join("\n")
}
