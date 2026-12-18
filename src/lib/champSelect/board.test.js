import { describe, it, expect } from "vitest"
import {
    positionLabel, positionRank, phaseLabel, secondsLeft, pickOrder, slotState, bansOf, playerFor, padTo,
} from "./board.js"

const act = (actorCellId, type, turn, extra = {}) =>
    ({ actorCellId, type, turn, championId: 0, completed: false, isInProgress: false, ...extra })

describe("positionLabel", () => {
    it("names the client's positions", () => {
        expect(positionLabel("middle")).toBe("Mid")
        expect(positionLabel("UTILITY")).toBe("Support")
        expect(positionLabel("")).toBe("")
        expect(positionLabel(null)).toBe("")
    })
    it("orders top to support, unknown last", () => {
        expect(["utility", "", "top", "middle"].sort((a, b) => positionRank(a) - positionRank(b)))
            .toEqual(["top", "middle", "utility", ""])
    })
})

describe("phaseLabel", () => {
    it("tells bans from picks by the action in progress", () => {
        const actions = [act(1, "ban", 0, { completed: true }), act(1, "pick", 1, { isInProgress: true })]
        expect(phaseLabel({ phase: "BAN_PICK", actions })).toBe("Picks")
        expect(phaseLabel({ phase: "BAN_PICK", actions: [act(1, "ban", 0, { isInProgress: true })] })).toBe("Bans")
    })
    it("names the other phases", () => {
        expect(phaseLabel({ phase: "PLANNING" })).toBe("Planning")
        expect(phaseLabel({ phase: "FINALIZATION" })).toBe("Finalization")
        expect(phaseLabel({ phase: "GAME_STARTING" })).toBe("Game starting")
        expect(phaseLabel(null)).toBe("")
    })
})

describe("secondsLeft", () => {
    it("counts down from when the board was read", () => {
        const b = { active: true, timeLeftMs: 30000, at: 1000 }
        expect(secondsLeft(b, 1000)).toBe(30)
        expect(secondsLeft(b, 11500)).toBe(20)
        expect(secondsLeft(b, 99999)).toBe(0)
    })
    it("has none without a timer or once over", () => {
        expect(secondsLeft({ active: true }, 0)).toBeNull()
        expect(secondsLeft({ active: false, timeLeftMs: 5000, at: 0 }, 0)).toBeNull()
    })
})

describe("pickOrder", () => {
    it("sorts by the turn of each cell's first pick, then cell id", () => {
        const team = [{ cellId: 0 }, { cellId: 1 }, { cellId: 2 }]
        const actions = [act(0, "ban", 0), act(2, "pick", 1), act(0, "pick", 2), act(1, "pick", 2)]
        expect(pickOrder(team, actions).map((c) => c.cellId)).toEqual([2, 0, 1])
    })
    it("falls back to cell order", () => {
        expect(pickOrder([{ cellId: 3 }, { cellId: 1 }], []).map((c) => c.cellId)).toEqual([1, 3])
    })
})

describe("slotState", () => {
    it("shows our hover dimmed and our lock", () => {
        const cell = { cellId: 1, championId: 0, championPickIntent: 99 }
        const actions = [act(1, "pick", 1, { isInProgress: true })]
        expect(slotState(cell, actions, true)).toEqual({ championId: 99, locked: false, hovered: true, picking: true })
        const locked = [act(1, "pick", 1, { completed: true, championId: 99 })]
        expect(slotState({ ...cell, championId: 99, championPickIntent: 0 }, locked, true))
            .toEqual({ championId: 99, locked: true, hovered: false, picking: false })
    })
    it("never shows an enemy hover", () => {
        const cell = { cellId: 6, championId: 0, championPickIntent: 0 }
        const actions = [act(6, "pick", 3, { isInProgress: true, championId: 50 })]
        expect(slotState(cell, actions, false)).toEqual({ championId: 0, locked: false, hovered: false, picking: true })
        const done = [act(6, "pick", 3, { completed: true, championId: 50 })]
        expect(slotState(cell, done, false).championId).toBe(50)
    })
})

describe("bansOf", () => {
    it("splits bans by team, empty until banned", () => {
        const board = {
            myTeam: [{ cellId: 0 }, { cellId: 1 }],
            actions: [
                act(0, "ban", 0, { completed: true, championId: 7 }),
                act(5, "ban", 0, { isInProgress: true, championId: 8 }),
                act(1, "pick", 1),
            ],
        }
        expect(bansOf(board)).toEqual({
            ours: [{ championId: 7, active: false }],
            theirs: [{ championId: 0, active: true }],
        })
    })
})

describe("playerFor", () => {
    const players = [
        { puuid: "a", isMe: true, position: "middle" },
        { puuid: "b", isMe: false, position: "top" },
    ]
    it("finds us in our cell and the others by position", () => {
        expect(playerFor(players, { cellId: 2, assignedPosition: "middle" }, 2)?.puuid).toBe("a")
        expect(playerFor(players, { cellId: 0, assignedPosition: "top" }, 2)?.puuid).toBe("b")
        expect(playerFor(players, { cellId: 1, assignedPosition: "" }, 2)).toBeNull()
    })
})

describe("padTo", () => {
    it("fills empty slots", () => {
        expect(padTo([1], 3)).toEqual([1, null, null])
        expect(padTo([1, 2], 1)).toEqual([1, 2])
    })
})

import { allySlot, pillarOf, rolePool } from "./board.js"

describe("allySlot", () => {
    const pick = (cell, completed, championId) => ({ actorCellId: cell, championId, type: "pick", completed, isInProgress: !completed, turn: 1 })
    it("shows a lock full width, without the guess", () => {
        const s = allySlot({ cellId: 1, championId: 89, championPickIntent: 0, likely: { championId: 412, games: 5, of: 20 } }, [pick(1, true, 89)])
        expect(s.mode).toBe("locked")
        expect(s.likely).toBe(null)
    })
    it("splits a hover and a different guess", () => {
        const s = allySlot({ cellId: 1, championId: 0, championPickIntent: 103, likely: { championId: 89, games: 7, of: 20 } }, [pick(1, false, 103)])
        expect(s.mode).toBe("split")
        expect(s.championId).toBe(103)
        expect(s.likely.championId).toBe(89)
    })
    it("splits with an empty hover side when only the guess is known", () => {
        const s = allySlot({ cellId: 1, championId: 0, championPickIntent: 0, likely: { championId: 89, games: 7, of: 20 } }, [pick(1, false, 0)])
        expect(s.mode).toBe("split")
        expect(s.championId).toBe(0)
    })
    it("shows a hover that matches the guess full width", () => {
        const s = allySlot({ cellId: 1, championId: 0, championPickIntent: 89, likely: { championId: 89, games: 7, of: 20 } }, [pick(1, false, 89)])
        expect(s.mode).toBe("hover")
    })
    it("is empty with nothing to go by", () => {
        expect(allySlot({ cellId: 1, championId: 0, championPickIntent: 0 }, [pick(1, false, 0)]).mode).toBe("empty")
    })
})

describe("pillarOf", () => {
    const lists = [["Leona", "engage"], ["Renata Glasc", "enchanter"]]
    it("matches names loosely and defaults to other", () => {
        expect(pillarOf("leona", lists)).toBe("engage")
        expect(pillarOf("Renata", lists)).toBe("other")
        expect(pillarOf("RenataGlasc", lists)).toBe("enchanter")
        expect(pillarOf("Lux", lists)).toBe("other")
        expect(pillarOf("", lists)).toBe("")
    })
})

describe("rolePool", () => {
    const player = {
        recent: {
            pool: [
                { role: "MIDDLE", champions: [{ championId: 134, games: 6, wins: 4 }, { championId: 103, games: 2, wins: 1 }] },
                { role: "TOP", champions: [{ championId: 24, games: 1, wins: 0 }] },
            ],
        },
    }
    it("finds the pool for the cell's position", () => {
        expect(rolePool(player, "middle").map((c) => c.championId)).toEqual([134, 103])
        expect(rolePool(player, "top")).toHaveLength(1)
    })
    it("is empty for a role they haven't played, or without data", () => {
        expect(rolePool(player, "utility")).toEqual([])
        expect(rolePool(null, "middle")).toEqual([])
        expect(rolePool(player, "")).toEqual([])
    })
})
