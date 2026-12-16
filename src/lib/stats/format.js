// Shared formatting and chart colors for the Match Stats page.

// Series colors, validated for the dark surface and colorblind separation.
export const C1 = "#338ced"
export const C2 = "#e76624"
export const C3 = "#00a888"

export const ROLLING = 10

export const date = (ms) => new Date(ms).toLocaleDateString(undefined, { day: "numeric", month: "short" })
export const pct = (v) => `${Math.round(v)}%`
export const signed = (v, digits = 0) =>
    v == null ? "–" : (v > 0 ? "+" : v < 0 ? "−" : "") + Math.abs(v).toFixed(digits)
/**
 * A least-squares fit (see linearFit) as words: "trending +0.4 per 10 games".
 * `delta` formats the change over 10 games.
 */
export const trendText = (fit, delta = (v) => signed(v, 1)) =>
    fit ? `trending ${delta(fit.slope * 10)} per 10 games` : ""
export const num = (v, digits = 1) => (v == null ? "–" : v.toFixed(digits))

/** 6:05 from milliseconds or minutes. */
export function clock(ms) {
    if (ms == null) return "–"
    const s = Math.round(ms / 1000)
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`
}

export const minutesClock = (m) => (m == null ? "–" : clock(m * 60000))
