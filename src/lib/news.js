// What is new in a version, as the app's backend gives it (changes/tool). Always plain text.

/**
 * @typedef {{ kind: "new" | "better" | "fixed", text: string, where: string, test: string, known?: string }} Entry
 * @typedef {{ version: string, date: string, summary?: string, entries: Entry[] }} Release
 */

/** The groups in their order; without the empty ones. @param {Entry[]} entries */
export function grouped(entries) {
    return [["new", "New"], ["better", "Better"], ["fixed", "Fixed"]]
        .map(([kind, title]) => ({ kind, title, entries: entries.filter((e) => e.kind === kind) }))
        .filter((g) => g.entries.length)
}

/** "0.2.4-nightly.72" is Nightly 72; a stable release has its number. @param {string} version */
export function versionName(version) {
    const nightly = version.match(/-nightly\.(\d+)$/)
    return nightly ? `Nightly ${nightly[1]}` : `Version ${version}`
}

/** "2026-12-28" is 28 Dec 2026, everywhere. @param {string} date */
export function dateName(date) {
    const t = Date.parse(`${date}T00:00:00Z`)
    return Number.isNaN(t) ? "" : new Date(t).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" })
}

const some = (/** @type {number} */ n, /** @type {string} */ what) => `${n} ${what}${n === 1 ? "" : "s"}`

/** One line on what an update brings. @param {Release[]} releases */
export function summary(releases) {
    const n = releases.reduce((s, r) => s + r.entries.length, 0)
    if (!n) return "This update came without notes."
    return some(n, "change") + (releases.length > 1 ? ` in ${some(releases.length, "version")}` : "") + " to look at and test."
}
