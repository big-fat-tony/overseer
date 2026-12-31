import { readFileSync } from "node:fs"
import { expect, it } from "vitest"
import { IN_GAMES, notPutBackLine } from "./inGames.js"

it("says what to do only when files are left", () => {
    expect(notPutBackLine(0)).toBe("")
    expect(notPutBackLine(3)).toBe("3 of League's files could not be put back. Close League, then run the repair in the Riot client.")
})

it("is the same in the app", () => {
    const app = readFileSync("src-tauri/src/application/features/wad_swap/swap.rs", "utf8")
    expect(app).toContain(`pub const IN_GAMES: bool = ${IN_GAMES};`)
})
