import { expect, it } from "vitest"
import { notPutBackLine } from "./inGames.js"

it("says what to do only when files are left", () => {
    expect(notPutBackLine(0)).toBe("")
    expect(notPutBackLine(3)).toBe("3 of League's files could not be put back. Close League, then run the repair in the Riot client.")
})
