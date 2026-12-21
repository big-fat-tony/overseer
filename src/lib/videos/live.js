// The live review overlay: what the analysis service (tools/live/live.py) streams while a video
// plays, kept as an overlay of the same shape as a prepared file (format v1, see overlay.js), and
// which of the two to draw at a given second (the prepared file wins where it has data).

/** The empty live state; `status` is what the Layers panel shows. */
export function createLive() {
    return {
        header: null,
        session: 0,
        start: 0,
        /** @type {any[]} */ frames: [],
        /** @type {Map<string, any[]>} champion -> segments by seq */ rows: new Map(),
        /** @type {Map<number, any>} */ flags: new Map(),
        /** @type {Map<number, any>} jungle spans by id */ jungle: new Map(),
        /** @type {Map<number, any>} hook casts by id */ casts: new Map(),
        /** @type {Map<number, any>} wave spans by id */ waves: new Map(),
        status: { state: "starting", fps: 0, t: 0, lead: 0 },
        error: "",
        version: 0,
    }
}

/**
 * One message from the service (a parsed line), applied in place. Returns true when what is drawn
 * changed. Chunks from an older session (before a seek) are dropped.
 * @param {ReturnType<typeof createLive>} live
 * @param {any} m
 */
export function applyMessage(live, m) {
    switch (m?.type) {
        case "hello":
            live.header = m
            return true
        case "reset":
            live.session = m.session
            live.start = m.start
            live.frames = []
            live.rows = new Map()
            live.flags = new Map()
            live.jungle = new Map()
            live.casts = new Map()
            live.waves = new Map()
            live.version++
            return true
        case "chunk": {
            if (m.session !== live.session) return false
            for (const f of m.frames ?? []) {
                const last = live.frames[live.frames.length - 1]
                if (!last || f.t > last.t) live.frames.push(f)
            }
            for (const r of m.rows ?? []) {
                if (!live.rows.has(r.champion)) live.rows.set(r.champion, [])
                const segs = /** @type {any[]} */ (live.rows.get(r.champion))
                segs[r.seq - 1] = r
            }
            for (const f of m.flags ?? []) live.flags.set(f.id, f)
            for (const j of m.jungle ?? []) live.jungle.set(j.id, j)
            for (const c of m.casts ?? []) live.casts.set(c.id, c)
            for (const w of m.waves ?? []) live.waves.set(w.id, w)
            live.version++
            return true
        }
        case "status":
            live.status = { ...live.status, ...m }
            return false
        case "error":
            live.error = m.message ?? "analysis failed"
            live.status = { ...live.status, state: "error" }
            return false
        default:
            return false
    }
}

/** The live data as an overlay (format v1), or null before the service said hello. */
export function liveOverlay(/** @type {ReturnType<typeof createLive>} */ live) {
    const h = live.header
    if (!h) return null
    return {
        version: 1,
        live: true,
        source: h.source,
        ddragon: h.ddragon,
        legend: h.legend,
        flag_anchor: h.flag_anchor,
        style: h.style,
        frames: live.frames,
        ability_rows: [...live.rows].map(([champion, segs]) => ({
            champion,
            anchor: "box_top_left",
            segments: segs.filter((s) => s && s.t1 > s.t0),
        })),
        flags: [...live.flags.values()].sort((a, b) => a.t0 - b.t0),
        jungle: [...live.jungle.values()].sort((a, b) => a.t0 - b.t0),
        casts: [...live.casts.values()].sort((a, b) => a.t0 - b.t0),
        waves: live.waves.size ? [...live.waves.values()].sort((a, b) => a.t0 - b.t0) : null,
        object_groups: h.object_groups ?? [],
    }
}

/** the seconds an overlay's frames cover, or null */
export function coverage(/** @type {any} */ o) {
    const f = o?.frames
    return f?.length ? { t0: f[0].t, t1: f[f.length - 1].t } : null
}

/** Whether second `t` is inside `o`'s frames (with a little slack at the ends). */
export function covers(/** @type {any} */ o, /** @type {number} */ t, slack = 0.5) {
    const c = coverage(o)
    return !!c && t >= c.t0 - slack && t <= c.t1 + slack
}

/** What to draw at `t`: the prepared overlay where it has data, else the live one. */
export function pickSource(/** @type {any} */ prepared, /** @type {any} */ live, /** @type {number} */ t) {
    if (prepared && covers(prepared, t)) return prepared
    if (live && covers(live, t)) return live
    return prepared ?? live ?? null
}

/** Whether a jump to `t` can keep the live data (it's inside what was analysed) or must start over. */
export function needsRestart(/** @type {ReturnType<typeof createLive>} */ live, /** @type {number} */ t) {
    const c = coverage({ frames: live.frames })
    if (!c) return Math.abs(t - live.start) > 2
    return t < c.t0 - 0.5 || t > c.t1 + 2
}

/** how far the analysis may trail the playhead before the panel says "behind" (seconds) */
export const BEHIND_S = 1.5

/** The panel's word for the service's state. */
export function statusText(/** @type {ReturnType<typeof createLive>} */ live) {
    const s = live.status
    if (live.error || s.state === "error") return live.error || "analysis failed"
    if (live.header && live.header.producer?.device === "cpu") return "no GPU"
    switch (s.state) {
        case "starting": return "starting"
        case "behind": return "behind"
        case "waiting": return "analysing"
        // the lead jitters around 0 when the analysis is level with the video: not "behind" for that
        case "analysing": return s.lead < -BEHIND_S ? "behind" : "analysing"
        case "ended": return "analysed to the end"
        case "stopped": return "stopped"
        default: return s.state ?? ""
    }
}

/** The service's speed for the Layers panel's tooltip: analysed fps and each slow layer's rate. */
export function ratesText(/** @type {ReturnType<typeof createLive>} */ live) {
    const s = /** @type {any} */ (live.status)
    const parts = s.fps ? [`${s.fps} fps`] : []
    for (const [k, hz] of Object.entries(s.rates ?? {})) parts.push(`${k} ${hz} Hz`)
    return parts.join(" · ")
}

// Auto-start: live analysis runs by itself while the video plays with the overlay on and no
// prepared overlay covers the playhead. The Layers switch is an override, remembered off.
const LIVE_KEY = "player.liveAnalysis"

/** whether the user left live analysis on (the default) */
export function loadLiveAuto(storage = globalThis.localStorage) {
    try {
        return storage?.getItem(LIVE_KEY) !== "off"
    } catch {
        return true
    }
}

export function saveLiveAuto(/** @type {boolean} */ on, storage = globalThis.localStorage) {
    try {
        on ? storage?.removeItem(LIVE_KEY) : storage?.setItem(LIVE_KEY, "off")
    } catch {
        // no storage: the switch lasts for this player only
    }
}

/**
 * Whether live analysis should be running now. `running` adds a little hysteresis: a session that
 * runs is stopped for a prepared file only once the playhead is well inside it.
 * @param {{ can: boolean, on: boolean, auto: boolean, playing: boolean, failed?: boolean, running?: boolean, prepared: any, t: number }} s
 */
export function liveWanted(s) {
    if (!s.can || !s.on || !s.auto || !s.playing || s.failed) return false
    return !covers(s.prepared, s.t, s.running ? -1 : 0.5)
}
