import { describe, it, expect } from "vitest"
import { dodgeStatus, replay, DAY, HOUR, leftText, minutesText } from "./penalty.js"

const t0 = 1_800_000_000_000
const min = 60000

describe("dodge penalty", () => {
    it("starts clean", () => {
        const s = dodgeStatus([], t0)
        expect(s.level).toBe(0)
        expect(s.next).toEqual({ lockoutMin: 6, lp: 5 })
        expect(s.lockedUntil).toBeNull()
    })

    it("escalates within a day and steps down a level per day", () => {
        const dodges = [{ at: t0, queueId: 420 }, { at: t0 + 2 * HOUR, queueId: 420 }]
        const { counted } = replay(dodges)
        expect(counted.map((d) => [d.level, d.lp])).toEqual([[1, 5], [2, 15]])
        expect(counted[1].lockoutEnd).toBe(t0 + 2 * HOUR + 30 * min)

        const s = dodgeStatus(dodges, t0 + 3 * HOUR)
        expect(s.level).toBe(2)
        expect(s.next).toEqual({ lockoutMin: 720, lp: 15 })
        expect(s.dropsAt).toBe(t0 + DAY) // timer 48 h from t0, level 1 from 24 h
        expect(s.cleanAt).toBe(t0 + 2 * DAY)
        expect(s.lastDay).toEqual({ count: 2, lp: 20 })

        expect(dodgeStatus(dodges, t0 + DAY + HOUR).level).toBe(1)
        expect(dodgeStatus(dodges, t0 + 2 * DAY).level).toBe(0)
    })

    it("a dodge a day apart stays at level 1", () => {
        const { counted } = replay([{ at: t0 }, { at: t0 + DAY }])
        expect(counted.map((d) => d.level)).toEqual([1, 1])
    })

    it("third and later lock for 12 h; normals cost no LP", () => {
        const { counted } = replay([{ at: t0 }, { at: t0 + HOUR }, { at: t0 + 2 * HOUR, queueId: 400 }, { at: t0 + 3 * DAY }])
        expect(counted.map((d) => d.level)).toEqual([1, 2, 3, 1])
        expect(counted[2].lp).toBe(0)
        expect(counted[2].lockoutEnd - counted[2].at).toBe(12 * HOUR)
    })

    it("uses the client's own lockout and says when the queue opens", () => {
        const s = dodgeStatus([{ at: t0, lockoutS: 400 }], t0 + min)
        expect(s.lockedUntil).toBe(t0 + 400000)
        expect(dodgeStatus([{ at: t0 }], t0 + 7 * min).lockedUntil).toBeNull()
    })

    it("writes times", () => {
        expect(minutesText(6)).toBe("6 min")
        expect(minutesText(720)).toBe("12 h")
        expect(leftText(245000)).toBe("4:05")
        expect(leftText(72 * min)).toBe("1 h 12 min")
        expect(leftText(23 * HOUR + 5 * min)).toBe("23 h")
    })
})
