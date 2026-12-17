// Review methods, after Coach Curtis's review frameworks (Bot Lane Academy: "Reviewing 101" and
// the "How to review your games" lesson). Paraphrased: each method is a way to pick the moments
// of a game worth rewatching, and the questions to answer about each one. A review should take
// five minutes at most; new to reviewing, start with just your first two deaths.

/** A review past this long has stopped being a review and become a chore. */
export const REVIEW_BUDGET_MS = 5 * 60 * 1000

/**
 * @typedef {{ key: string, label: string, hint?: string, required?: boolean }} Question
 * @typedef {{ id: string, label: string, icon: string, when: string, pick: string, questions: Question[] }} Method
 */

/** @type {Method[]} */
export const METHODS = [
    {
        id: "quick",
        label: "First two deaths",
        icon: "Skull",
        when: "New to reviewing, or short on time. A 45-second review beats no review.",
        pick: "Your first two deaths are added for you. Watch each one and say what you'd do differently.",
        questions: [
            { key: "why", label: "Why did I die?" },
            { key: "next", label: "What do I do differently next time?", required: true },
        ],
    },
    {
        id: "holistic",
        label: "Pivotal moments",
        icon: "Crosshair",
        when: "You know your champion, matchups and basics; now you're sharpening game sense.",
        pick: "Pick the 1–4 moments that shaped the game: a lost 2v2, a solo death, a lost fight, a bad lane assignment, being late to a fight. Rewind up to two minutes to see how it came about.",
        questions: [
            { key: "contribute", label: "How did I contribute to this?" },
            { key: "why", label: "Why did I think it was the best play?" },
            { key: "attention", label: "Where did my attention need to be to see it coming?" },
            { key: "mindset", label: "What mindset would have led to the right call?" },
            { key: "next", label: "What do I do next time I'm in this spot?", required: true },
        ],
    },
    {
        id: "feelings",
        label: "Feelings",
        icon: "HeartPulse",
        when: "Most calls are made on feel. Use the moments that made you uneasy to train your instinct; the coach's favourite.",
        pick: "Click the timeline where the game felt off: a fight at 20, a side lane, a skirmish at 12. Work out what objectively happened first.",
        questions: [
            { key: "happened", label: "What actually happened, and why?" },
            { key: "source", label: "Where was the feeling coming from?" },
            { key: "next", label: "How should I read this spot next time, and why?", required: true },
        ],
    },
    {
        id: "exploratory",
        label: "Exploratory",
        icon: "Compass",
        when: "You don't know what's holding you back. Keep an open mind and look for what keeps coming back.",
        pick: "Note what went wrong in each moment and tag what it points to. One game proves nothing: the tags add up over games, and a tag that keeps coming back is your next learning objective.",
        questions: [
            { key: "what", label: "What went wrong here?", required: true },
        ],
    },
]

export const methodById = (/** @type {string} */ id) => METHODS.find((m) => m.id === id) ?? METHODS[1]

/** The method a first review starts with. */
export const DEFAULT_METHOD = "feelings"

/** Your deaths in a game, in time order: [{ tMs, participants }]. */
export function myDeaths(/** @type {any} */ g) {
    return (g?.timeline?.events ?? [])
        .filter((/** @type {any} */ e) => e.kind === "death" && e.subject === "me")
        .sort((/** @type {any} */ a, /** @type {any} */ b) => a.tMs - b.tMs)
}

/** For the feelings method: what the moment felt like. */
export const FEELINGS = ["Anxious", "Nervous", "Threatened", "Confused", "Scared", "Lost"]

/** Was the feeling right? */
export const JUSTIFIED = [
    { id: "yes", label: "It was right" },
    { id: "partly", label: "Partly" },
    { id: "no", label: "It misled me" },
]

/**
 * What a problem looks like in a game. Exploratory tags; a tag that keeps coming back over
 * several games is the thing to work on.
 */
export const CATEGORIES = [
    { id: "matchup", label: "Matchup understanding", signs: ["Solo deaths in lane", "Poor trades", "Awkward wave states", "No pressure in lane", "Poor resets", "Low CS"] },
    { id: "fundamentals", label: "Inconsistent fundamentals", signs: ["Dying to early ganks", "Poor trades", "Behind in tempo", "Enemy gets free roams", "Low CS"] },
    { id: "lull", label: "Using quiet moments", signs: ["Not calling off bad plays", "Not knowing where the team is", "Bad lane assignments", "Late to fights", "Late to objectives"] },
    { id: "role", label: "My role in the game", signs: ["Lost in mid game", "Indecisive", "Behind in tempo", "Waiting for others", "Only reacting", "No plan for fights", "Bad fights"] },
    { id: "wincon", label: "Win conditions", signs: ["Taking bad fights", "Silly mid-game deaths", "Not calling off plays"] },
    { id: "identity", label: "Champion mindset", signs: ["Unsure how to fight", "Not converting leads"] },
    { id: "mechanics", label: "Execution", signs: ["Messy fight mechanics", "Micro misplays in lane", "Knew what to do, didn't pull it off"] },
    { id: "mental", label: "Mental", signs: ["Nerves", "Checking out after a mistake", "Dwelling on one mistake", "Giving up", "Tilting at teammates"] },
]

export const categoryById = (/** @type {string} */ id) => CATEGORIES.find((c) => c.id === id)

/** A fight: micro first (what happened in it), then macro (should it have happened at all). */
export const MICRO = [
    { key: "abilities", label: "Abilities: order, accuracy, intent" },
    { key: "spacing", label: "Spacing and movement" },
    { key: "positioning", label: "Positioning" },
    { key: "targets", label: "Target selection" },
]
export const MACRO = [
    { key: "wincon", label: "Did this fight fit the win condition?" },
    { key: "risk", label: "Was it too risky to take?" },
    { key: "instead", label: "What could I have done instead: trade an objective?" },
    { key: "identity", label: "Did it fit what my champion wants?" },
]

/** ACE (Coach Cupcake): which step of a team play went wrong. */
export const ACE = [
    { key: "acknowledge", label: "Acknowledge", question: "Did I see the best play?", failure: "Knowledge: learn what the right play was." },
    { key: "communicate", label: "Communicate", question: "Did I ping or call it?", failure: "Communication: call it next time." },
    { key: "embrace", label: "Embrace", question: "Did I adapt to what the team actually did?", failure: "Adaptability: play the situation you're in, not the one you called." },
]

/** Why a game can be let off without a review. */
export const SKIP_REASONS = ["Remake", "AFK or disconnect in my team", "Not a real game (fun mode)"]

/** Whether a moment has the answer its method needs. */
export function momentDone(/** @type {any} */ m, /** @type {string} */ method) {
    const q = methodById(method).questions.find((q) => q.required)
    return !!q && !!m.answers?.[q.key]?.trim()
}

/** What still stands between a review and done, or [] when it can be finished. */
export function missing(/** @type {any} */ review, /** @type {any} */ objective) {
    const out = []
    const moments = review.moments ?? []
    if (!moments.length) out.push("Add at least one moment.")
    else if (!moments.some((m) => momentDone(m, review.method)))
        out.push(`Answer "${methodById(review.method).questions.find((q) => q.required)?.label}" for a moment.`)
    if (objective?.text && !review.objectiveNotes?.trim()) out.push("Say how the game went for your learning objective.")
    return out
}

/** Exploratory tags over all reviews, most common first: [{ id, label, count, games }]. */
export function trends(/** @type {any[]} */ reviews) {
    /** @type {Map<string, { count: number, games: Set<number> }>} */
    const seen = new Map()
    for (const r of reviews) {
        for (const m of r.moments ?? []) {
            for (const t of m.tags ?? []) {
                const s = seen.get(t) ?? { count: 0, games: new Set() }
                s.count++
                s.games.add(r.gameId)
                seen.set(t, s)
            }
        }
    }
    return [...seen.entries()]
        .map(([id, s]) => ({ id, label: categoryById(id)?.label ?? id, count: s.count, games: s.games.size }))
        .sort((a, b) => b.games - a.games || b.count - a.count)
}
