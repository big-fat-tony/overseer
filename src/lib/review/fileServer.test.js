import { describe, expect, it } from "vitest"
import { addressFits, canSave, missingLine, serverLine, toSave } from "./fileServer.js"

describe("the file server in the settings", () => {
    it("says in one line how it is, and asks again only while that changes by itself", () => {
        const busy = ["making", "reachable", "fetching", "A game is running, so the files are fetched later"]
        for (const s of busy) expect(serverLine(s).busy, s).toBe(true)
        for (const s of ["off", "here", "The file server needs a password"]) expect(serverLine(s).busy, s).toBe(false)
        expect(serverLine("The file server did not accept the password")).toEqual({ text: "Wrong password.", busy: false })
        expect(serverLine("The file server can't be reached")).toEqual({ text: "The file server can't be reached.", busy: false })
    })
    it("names each part that the server lacks", () => {
        const end = " for this version of Overseer. They come only from GitHub, if this PC has access."
        expect(missingLine([])).toBe("")
        expect(missingLine(["looks"])).toBe(`The file server has no spell looks${end}`)
        expect(missingLine(["looks", "sounds", "chromas"])).toBe(`The file server has no spell looks, sounds or chromas${end}`)
    })
    it("takes only an address that a password may go to", () => {
        for (const a of ["", " https://files.example.org ", "https://a.b:8443/x/"]) expect(addressFits(a), a).toBe(true)
        for (const a of ["files.example.org", "http://a.b", "https://", "https://a.b@c.d", "https://a.b/?x"]) expect(addressFits(a), a).toBe(false)
    })
    it("saves the offered address only with a password, and a changed one without", () => {
        const none = { address: "", known: "https://a.b", hasPassword: false, state: "off", missing: [] }
        expect([canSave("https://a.b", "", none), canSave("https://a.b", "word", none), canSave("", "word", none)]).toEqual([false, true, false])
        const set = { ...none, address: "https://a.b", hasPassword: true }
        expect([canSave("https://a.b", "", set), canSave("https://c.d", "", set), canSave("", "", set), canSave("http://c.d", "word", set)]).toEqual([false, true, true, false])
    })
    it("keeps the password when none is typed", () => {
        expect(toSave(" https://a.b ", "")).toEqual({ address: "https://a.b", password: null })
        expect(toSave("https://a.b", " word ")).toEqual({ address: "https://a.b", password: " word " })
    })
})
