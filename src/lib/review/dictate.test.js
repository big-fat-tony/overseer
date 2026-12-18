import { describe, it, expect } from "vitest"
import { buildPrompt, parseFill, applyFill, parseClock } from "./dictate.js"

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
        expect(p).toContain("Their deaths: 4:12")
        expect(p).toContain("I died to a gank")
    })

    it("takes the JSON out of a wrapped answer", () => {
        expect(parseFill('Here you go:\n```json\n{"bookmark":"ward"}\n```')).toEqual({ bookmark: "ward" })
        expect(() => parseFill("sorry")).toThrow()
    })

    it("fills the nearby moment and adds new ones, keeping what was written", () => {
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
            },
            empty,
        )
        expect(out.moments).toHaveLength(2)
        expect(out.moments[0].title).toBe("Ganked bot")
        expect(out.moments[0].answers.why).toBe("Overstayed. No ward in tri.")
        expect(out.moments[0].answers.next).toBe("Ward tri at 3:00")
        expect(out.moments[1].tMs).toBe(900000)
        expect(out.bookmark).toBe("Track the jungler. Ward tri before level 3.")
        expect(r.moments[0].answers.next).toBeUndefined() // the original is untouched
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

import { videoAt, placeSaid, saidText } from "./dictate.js"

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
})
