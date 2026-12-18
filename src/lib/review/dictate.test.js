import { describe, it, expect } from "vitest"
import { buildPrompt, parseFill, applyFill, parseClock, scoreText } from "./dictate.js"

const empty = ({ tMs, title }) => ({ id: `m${tMs}`, tMs, title, answers: {}, feelings: [], justified: null, tags: [] })

const review = (over = {}) => ({
    method: "quick",
    moments: [empty({ tMs: 252000, title: "Death 1" })],
    objectiveNotes: "",
    bookmark: "",
    ...over,
})

describe("dictate", () => {
    it("reads clock times", () => {
        expect(parseClock("4:12")).toBe(252000)
        expect(parseClock("12")).toBe(720000)
        expect(parseClock("soon")).toBe(null)
    })

    it("asks for the method's questions and names the deaths", () => {
        const p = buildPrompt({ said: "I died to a gank", review: review(), me: "Ashe", opp: "Caitlyn", deaths: [{ tMs: 252000 }], gameMs: 1800000 })
        expect(p).toContain('"next": "What do I do differently next time?"')
        expect(p).toContain("The player's deaths: 4:12")
        expect(p).toContain("I died to a gank")
    })

    it("gives the score at each kill, death and assist", () => {
        const game = {
            me: { kills: 2, deaths: 1, assists: 1 },
            timeline: { events: [
                { tMs: 250000, kind: "death", subject: "me" },
                { tMs: 130000, kind: "kill", subject: "me" },
                { tMs: 300000, kind: "kill", subject: "opp" },
                { tMs: 400000, kind: "assist", subject: "me" },
                { tMs: 500000, kind: "kill", subject: "me" },
                { tMs: 600000, kind: "dragon", subject: "ally" },
            ] },
        }
        expect(scoreText(game)).toBe("[2:10] kill, now 1/0/0\n[4:10] death, now 1/1/0\n[6:40] assist, now 1/1/1\n[8:20] kill, now 2/1/1\nFinal: 2/1/1")
        const p = buildPrompt({ said: "x", review: review(), me: "Ashe", opp: "", score: scoreText(game), deaths: [], gameMs: 1800000 })
        expect(p).toContain("[4:10] death, now 1/1/0")
    })

    it("takes the JSON out of a wrapped answer", () => {
        expect(parseFill('Here you go:\n```json\n{"bookmark":"ward"}\n```')).toEqual({ bookmark: "ward" })
        expect(() => parseFill("sorry")).toThrow()
    })

    it("writes into the player's moments without replacing what they wrote", () => {
        const r = review({ bookmark: "Track the jungler." })
        r.moments[0].answers.why = "Overstayed."
        const out = applyFill(
            r,
            {
                moments: [
                    { time: "4:20", title: "Ganked bot", answers: { why: "No ward in tri.", next: "Ward tri at 3:00" } },
                    { time: "15:00", title: "Lost dragon fight", answers: { next: "Wait for support" } },
                    { time: "never", answers: {} },
                ],
                bookmark: "Ward tri before level 3.",
                objectiveNotes: "Respected Thresh's Q once.",
            },
            empty,
        )
        expect(out.moments).toHaveLength(2)
        expect(out.moments[0].title).toBe("Ganked bot")
        expect(out.moments[0].answers.why).toBe("Overstayed.") // theirs
        expect(out.moments[0].answers.next).toBe("Ward tri at 3:00")
        expect(out.moments[1].tMs).toBe(900000)
        expect(out.bookmark).toBe("Track the jungler.")
        expect(out.objectiveNotes).toBe("Respected Thresh's Q once.")
        expect(r.moments[0].answers.next).toBeUndefined() // the original is untouched
    })

    it("replaces the last write-up, but not what the player changed in it", () => {
        const first = applyFill(
            review(),
            {
                moments: [
                    { time: "2:14", title: "Q from fresh", answers: { why: "fresh flashes" } },
                    { time: "9:00", title: "Bad recall", answers: { why: "No vision" } },
                    { time: "4:12", title: "Died to Thresh", answers: { next: "Respect flash" } },
                ],
                objectiveNotes: "Q from fresh",
            },
            empty,
        )
        // the player fixes the 9:00 moment themself
        first.moments.find((/** @type {any} */ m) => m.tMs === 540000).answers.why = "No vision, and I was low."
        const second = applyFill(
            first,
            {
                moments: [
                    { time: "2:14", title: "Thresh flash-hook", answers: { why: "Thresh flashed into range and hooked me." } },
                    { time: "4:12", title: "Died to Thresh", answers: { next: "Stay out of flash-hook range." } },
                ],
                objectiveNotes: "I didn't respect Thresh's Q.",
            },
            empty,
        )
        expect(second.moments.map((/** @type {any} */ m) => m.title)).toEqual(["Thresh flash-hook", "Died to Thresh", "Bad recall"])
        expect(second.moments[0].answers.why).toBe("Thresh flashed into range and hooked me.")
        expect(second.moments[1].answers.next).toBe("Stay out of flash-hook range.")
        expect(second.moments[2].answers.why).toBe("No vision, and I was low.")
        expect(second.moments[2].talk).toBeUndefined() // the player's now
        expect(second.objectiveNotes).toBe("I didn't respect Thresh's Q.")
    })

    it("keeps only known feelings and tags", () => {
        const out = applyFill(
            review({ method: "feelings", moments: [] }),
            { moments: [{ time: "10:00", title: "Felt off", answers: { happened: "x" }, feelings: ["Scared", "Hungry"], justified: "partly" }] },
            empty,
        )
        expect(out.moments[0].feelings).toEqual(["Scared"])
        expect(out.moments[0].justified).toBe("partly")
    })
})

import { videoAt, placeSaid, saidText, mergeSaid } from "./dictate.js"

describe("placing what was said", () => {
    const reports = [
        { wallMs: 1000, videoS: 100, playing: true },
        { wallMs: 5000, videoS: 104, playing: false }, // paused at 104
        { wallMs: 9000, videoS: 300, playing: true }, // jumped to a chapter
    ]

    it("follows the video through playing, pausing and seeking", () => {
        expect(videoAt(reports, 500)).toBe(null)
        expect(videoAt(reports, 3000)).toBe(102)
        expect(videoAt(reports, 7000)).toBe(104)
        expect(videoAt(reports, 10000)).toBe(301)
    })

    it("puts each sentence at the game time being watched", () => {
        const lines = placeSaid(
            [{ start: 1, text: " I should have warded tri. " }, { start: 8.5, text: "Here we lost the fight" }, { start: 9, text: " " }],
            1500,
            reports,
            40,
        )
        expect(lines).toEqual([
            { tMs: 61500, text: "I should have warded tri." },
            { tMs: 261000, text: "Here we lost the fight" },
        ])
        expect(saidText(lines)).toBe("[1:02] I should have warded tri.\n[4:21] Here we lost the fight")
    })

    it("joins the pieces of one thought, not what's said about another moment", () => {
        const lines = [
            { tMs: 134000, text: "he flashes" },
            { tMs: 134000, text: "and then he uses the root," },
            { tMs: 136000, text: "so I get trapped." },
            { tMs: 131000, text: "Back here, Thresh's Q." }, // rewound
            { tMs: 200000, text: "Later." },
        ]
        expect(mergeSaid(lines)).toEqual([
            { tMs: 134000, text: "he flashes and then he uses the root, so I get trapped." },
            { tMs: 131000, text: "Back here, Thresh's Q." },
            { tMs: 200000, text: "Later." },
        ])
    })
})
