import { expect, test } from "vitest"
import { soundsFor } from "./sounds.js"

/** What was given and waited for, if the asking brings `answers`, one after the other. */
async function run(/** @type {(string[] | null)[]} */ answers, closed = Infinity) {
    /** @type {any[]} */
    const said = []
    const ask = async () => {
        const files = answers.shift()
        if (!files) throw "busy"
        return files
    }
    const wait = async (/** @type {number} */ ms) => void said.push(ms / 1000)
    await soundsFor(["ashe", "flash"], ask, (files) => said.push(files.length), () => said.length >= closed, wait)
    return said
}

test("asks again until all sounds are here", async () => {
    const both = ["sound/ashe.ova", "sound/flash.ova"]
    expect(await run([both])).toEqual([2])
    expect(await run([null, [], ["sound/ashe.ova"], both])).toEqual([0, 15, 0, 60, 1, 60, 2])
})
test("a closed replay asks no more", async () => {
    expect(await run([], 2)).toEqual([0, 15])
    expect((await run([], 40)).slice(-3)).toEqual([300, 0, 300])
})
