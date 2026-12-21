// The review overlay (format v1, see docs/overlay-format.md): what is drawn over a recording
// while it plays, from per-frame data keyed by the recording's second. Pure helpers here; the
// drawing is in ReviewOverlay.svelte.

/** the layers the player can switch on and off, in the order of the menu */
// The layers of the first demo (minions, last hits, hooks, key abilities, HUD stats) ran on the old
// models and are retired while the champion work is redone: hidden and always off.
export const RETIRED_LAYERS = ["abilities", "hitnow", "diesnext", "lasthits", "hooks", "miniontypes", "playerstats"]
/** @type {{ id: string, label: string, help: string, group?: string }[]} */
export const LAYERS = [
    { id: "ranges", label: "Ranges", help: "Attack ranges, coloured by who reaches whom" },
    { id: "warnings", label: "Warnings", help: "In hook range, free autos, stepped in" },
    { id: "jungle", label: "Jungle", help: "The enemy jungler's last sighting on the minimap, how far he could have walked since, and a warning while he could be near" },
    { id: "camps", label: "Jungle camps", help: "The enemy jungler's camps on the minimap: respawn timers (faded when unsure), where he likely is and his likely next target" },
    { id: "waves", label: "Waves", help: "The bot lane wave: who is pushing, crashing into a tower, how many minions each side has" },
    { id: "legend", label: "Legend", help: "What the ring colours mean" },
]

// The many-class object detector (DLL-labelled models): each detection carries its class name, a
// score and its group, and each group is a layer `obj_<group>`. Its classes come from the model's
// sidecar, so the overlay only knows the groups. The layers show in the menu only while the
// overlay has that group (no model, no switches).
export const OBJECT_GROUPS = [
    { group: "champion", label: "Champions (detector)", help: "Champions found by the object detector, named by its class" },
    { group: "minion", label: "Minions", help: "Lane minions by type (melee, caster, siege, super)" },
    { group: "monster", label: "Monsters", help: "Jungle monsters, dragons, the herald, baron" },
    { group: "ward", label: "Wards", help: "Stealth, control, farsight and zombie wards" },
    { group: "companion", label: "Companions", help: "Jungle companions and champions' pets and summons" },
    { group: "plant", label: "Plants", help: "Blast cones, scryer's blooms, honeyfruit" },
    { group: "structure", label: "Structures", help: "Turrets, inhibitors, the nexus and turret crystals" },
    { group: "missile", label: "Missiles", help: "Ability missiles in flight, by ability" },
    { group: "effect", label: "Ability effects", help: "Ability effects on the ground" },
    { group: "ping", label: "Pings", help: "Pings on the map" },
    { group: "minimap", label: "Minimap icons", help: "Icons the minimap model finds" },
    { group: "other", label: "Other objects", help: "Detector classes that fit no other group" },
]
for (const g of OBJECT_GROUPS) LAYERS.push({ id: `obj_${g.group}`, label: g.label, help: g.help, group: g.group })

export const DEFAULT_LAYERS = { on: true, ranges: true, abilities: false, warnings: true, jungle: true, camps: true, waves: true, legend: true, lasthits: false, hitnow: false, diesnext: false, hooks: false, miniontypes: false, playerstats: false, live: false, ...Object.fromEntries(OBJECT_GROUPS.map((g) => [`obj_${g.group}`, g.group !== "other"])) }
const LAYERS_KEY = "player.overlayLayers"

/** the layer switches as the user left them */
export function loadLayers(storage = globalThis.localStorage) {
    try {
        return retire({ ...DEFAULT_LAYERS, ...JSON.parse(storage?.getItem(LAYERS_KEY) ?? "{}") })
    } catch {
        return retire({ ...DEFAULT_LAYERS })
    }
}

/** the layers with every retired one off */
function retire(/** @type {Record<string, boolean>} */ layers) {
    for (const id of RETIRED_LAYERS) layers[id] = false
    return layers
}

export function saveLayers(/** @type {Record<string, boolean>} */ layers, storage = globalThis.localStorage) {
    storage?.setItem(LAYERS_KEY, JSON.stringify(layers))
}

/** An overlay file's text, checked: null when it isn't one this player can draw. */
export function parseOverlay(/** @type {string | null} */ text) {
    if (!text) return null
    const o = JSON.parse(text)
    if (o?.version !== 1 || !o.source?.w || !Array.isArray(o.frames)) return null
    o.frames.sort((/** @type {any} */ a, /** @type {any} */ b) => a.t - b.t)
    bridgeDropouts(o.frames)
    steadyStates(o.frames)
    return o
}

/** shortest time (seconds) a ring state is shown; shorter blips take the state around them */
export const MIN_STATE_S = 0.35

/**
 * A ring's state (hook range, danger...) can flip for a frame or two while the detector wobbles,
 * which flashed the ring. Runs of one state shorter than `MIN_STATE_S` take the state before
 * them (in place), so a ring changes colour only when the change lasts.
 * @param {any[]} frames sorted by `t`
 */
export function steadyStates(frames) {
    /** @type {Map<string, any[]>} name -> that unit's entries in frame order */
    const tracks = new Map()
    for (const f of frames)
        for (const u of f.units ?? []) {
            if (u.kind === "minion") continue
            if (!tracks.has(u.name)) tracks.set(u.name, [])
            tracks.get(u.name)?.push(Object.assign(u, { _t: f.t }))
        }
    for (const us of tracks.values()) {
        let i = 0
        while (i < us.length) {
            let j = i
            while (j + 1 < us.length && (us[j + 1].state ?? null) === (us[i].state ?? null)) j++
            const short = us[j]._t - us[i]._t < MIN_STATE_S
            if (short && i > 0 && j < us.length - 1) for (let m = i; m <= j; m++) us[m].state = us[i - 1].state
            i = j + 1
        }
        for (const u of us) delete u._t
    }
}

/** longest detector dropout (seconds) a unit is carried across instead of blinking out */
export const HOLD_S = 0.6

/**
 * The detector misses a champion for a frame or two now and then, which made its ring blink.
 * Fill each such hole (in place) with the unit interpolated between the frames either side,
 * matched by name; holes longer than `HOLD_S` are real (the unit left the screen) and stay.
 * @param {any[]} frames sorted by `t`
 */
export function bridgeDropouts(frames) {
    /** @type {Map<string, number>} name -> index of the last frame it was seen in */
    const last = new Map()
    frames.forEach((f, j) => {
        for (const v of f.units ?? []) {
            if (v.kind === "minion") continue
            const p = last.get(v.name)
            last.set(v.name, j)
            if (p === undefined || j - p < 2 || f.t - frames[p].t > HOLD_S) continue
            const u = frames[p].units.find((/** @type {any} */ x) => x.name === v.name)
            for (let m = p + 1; m < j; m++) {
                const k = (frames[m].t - frames[p].t) / (f.t - frames[p].t)
                frames[m].units.push({
                    ...u,
                    id: v.id,
                    feet: lerpArr(u.feet, v.feet, k),
                    box: lerpArr(u.box, v.box, k),
                    ring: u.ring && v.ring && {
                        cx: lerp(u.ring.cx, v.ring.cx, k),
                        cy: lerp(u.ring.cy, v.ring.cy, k),
                        rx: lerp(u.ring.rx, v.ring.rx, k),
                        ry: lerp(u.ring.ry, v.ring.ry, k),
                        rot: lerp(u.ring.rot, v.ring.rot, k),
                    },
                })
            }
        }
    })
}

/** which layers have data in this overlay */
export function available(/** @type {any} */ o) {
    return {
        ranges: !!o?.frames?.length,
        abilities: !!o?.ability_rows?.length,
        warnings: !!o?.flags?.length,
        jungle: !!o?.live || !!(Array.isArray(o?.jungle) ? o.jungle.length : o?.jungle),
        camps: !!o?.live || (Array.isArray(o?.jungle) && o.jungle.some((/** @type {any} */ s) => s.kind === "camps")),
        waves: !!(Array.isArray(o?.waves) ? o.waves.length : o?.waves),
        legend: !!o?.legend?.length,
        lasthits: hasMinions(o),
        hitnow: hasMinions(o),
        diesnext: hasMinions(o),
        miniontypes: hasMinions(o),
        hooks: !!o?.live || !!o?.casts?.length,
        playerstats: !!o?.live || !!o?.frames?.some((/** @type {any} */ f) => f.player),
        ...objectLayers(o),
    }
}

/** `obj_<group>` -> whether the overlay has that group: from the live header, else the frames */
function objectLayers(/** @type {any} */ o) {
    const seen = new Set(o?.object_groups ?? [])
    if (!o?.live) for (const f of o?.frames ?? []) for (const x of f.objects ?? []) seen.add(x.group)
    return Object.fromEntries(OBJECT_GROUPS.map((g) => [`obj_${g.group}`, seen.has(g.group)]))
}

/**
 * The detector's objects at second `t`: the last data frame's, while it is at most `maxAge` old
 * (live), else at most MAX_GAP_S. Objects have no track ids, so they are not interpolated.
 * @param {any[]} frames
 * @param {number} t
 * @param {number | null} [maxAge]
 */
export function objectsAt(frames, t, maxAge = null) {
    const i = frameIndex(frames, t)
    if (i < 0) return []
    const a = frames[i]
    return t - a.t <= (maxAge ?? MAX_GAP_S) ? a.objects ?? [] : []
}

/** The objects whose layer is on. */
export function visibleObjects(/** @type {any[]} */ objects, /** @type {Record<string, boolean>} */ layers) {
    return objects.filter((o) => layers[`obj_${o.group}`])
}

// Each group a hue (no team blue or red: the detector doesn't know teams); each class a shade of
// it, the same every time, so a class can be told from its neighbours.
const GROUP_HUES = {
    champion: [45, 90], minion: [275, 70], monster: [28, 85], ward: [165, 70], companion: [320, 70],
    plant: [100, 60], structure: [210, 25], missile: [55, 100], effect: [190, 80], ping: [60, 100],
    minimap: [0, 0], other: [0, 0],
}

/** a small stable hash of a class name */
function nameHash(/** @type {string} */ s) {
    let h = 0
    for (let i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) >>> 0
    return h
}

/** An object's colour: its kind's hue (a minimap icon is coloured by what it is), shaded by class. */
export function objectColor(/** @type {any} */ o) {
    const kind = o.kind ?? o.group
    const [hue, sat] = GROUP_HUES[/** @type {keyof typeof GROUP_HUES} */ (kind)] ?? GROUP_HUES.other
    const h = nameHash(String(o.name ?? ""))
    const dh = sat ? (h % 25) - 12 : 0
    const light = 58 + ((h >> 5) % 4) * 5
    return `hsl(${(hue + dh + 360) % 360}, ${sat}%, ${light}%)`
}

/** An object's label: its class name readable ("minion_caster" -> "minion caster") and score. */
export function objectLabel(/** @type {any} */ o) {
    const name = String(o.name ?? "").replace(/_/g, " ")
    return o.score == null ? name : `${name} ${Math.round(o.score * 100)}%`
}

function hasMinions(/** @type {any} */ o) {
    return !!o?.live || !!o?.frames?.some((/** @type {any} */ f) => f.units?.some((/** @type {any} */ u) => u.kind === "minion"))
}

/** Index of the last frame at or before `t` (-1 before the first). Frames are sorted by `t`. */
export function frameIndex(/** @type {{ t: number }[]} */ frames, /** @type {number} */ t) {
    let lo = 0
    let hi = frames.length - 1
    let found = -1
    while (lo <= hi) {
        const mid = (lo + hi) >> 1
        if (frames[mid].t <= t) {
            found = mid
            lo = mid + 1
        } else hi = mid - 1
    }
    return found
}

const lerp = (/** @type {number} */ a, /** @type {number} */ b, /** @type {number} */ k) => a + (b - a) * k
const lerpArr = (/** @type {number[]} */ a, /** @type {number[]} */ b, /** @type {number} */ k) => a.map((v, i) => lerp(v, b[i], k))

/** longest gap between data frames that is still interpolated (seconds): past it, the data has a hole */
export const MAX_GAP_S = 0.5

/**
 * The units (champions with their rings) at second `t`, positions interpolated between the data
 * frames either side, matched by track id. A unit in only one of the two frames shows while
 * `t` is nearer that frame. Nothing outside the data's span.
 * `maxAge` (live analysis): past the data's end or in a hole, the last units only while they are
 * at most that old, so boxes never trail the champions (after a seek, or while the analysis
 * catches up, nothing is drawn until fresh frames arrive).
 * @param {any[]} frames
 * @param {number} t
 * @param {number | null} [maxAge]
 */
export function unitsAt(frames, t, maxAge = null) {
    const i = frameIndex(frames, t)
    if (i < 0) return []
    const a = frames[i]
    const b = frames[i + 1]
    if (!b) return t - a.t <= (maxAge ?? MAX_GAP_S) ? a.units : []
    const span = b.t - a.t
    if (span > MAX_GAP_S) return t - a.t <= (maxAge ?? MAX_GAP_S / 2) ? a.units : []
    const k = span > 0 ? (t - a.t) / span : 0
    const byId = new Map(b.units.map((/** @type {any} */ u) => [u.id, u]))
    const out = []
    for (const u of a.units) {
        const v = byId.get(u.id)
        byId.delete(u.id)
        if (!v || v.name !== u.name) {
            if (k < 0.5) out.push(u)
            continue
        }
        out.push({
            ...(k < 0.5 ? u : v),
            ...(u.feet && v.feet && { feet: lerpArr(u.feet, v.feet, k) }),
            ...(u.box && v.box && { box: lerpArr(u.box, v.box, k) }),
            ...(u.bar && v.bar && { bar: lerpArr(u.bar, v.bar, k) }),
            ...(u.ring && v.ring && {
                ring: {
                    cx: lerp(u.ring.cx, v.ring.cx, k),
                    cy: lerp(u.ring.cy, v.ring.cy, k),
                    rx: lerp(u.ring.rx, v.ring.rx, k),
                    ry: lerp(u.ring.ry, v.ring.ry, k),
                    rot: lerp(u.ring.rot, v.ring.rot, k),
                },
            }),
        })
    }
    if (k >= 0.5) for (const v of byId.values()) out.push(v)
    return out
}

/** The span (`t0` <= t < `t1`) covering `t` in a list sorted by `t0`, or null. */
export function spanAt(/** @type {{ t0: number, t1: number }[]} */ spans, /** @type {number} */ t) {
    for (const s of spans ?? []) {
        if (s.t0 > t) break
        if (t < s.t1) return s
    }
    return null
}

/** every span covering `t` (warnings can overlap) */
export function spansAt(/** @type {{ t0: number, t1: number }[]} */ spans, /** @type {number} */ t) {
    return (spans ?? []).filter((s) => s.t0 <= t && t < s.t1)
}

/**
 * Where the video's picture sits in its element (object-fit: contain): letterboxed or
 * pillarboxed, centred.
 */
export function pictureRect(/** @type {number} */ boxW, /** @type {number} */ boxH, /** @type {number} */ videoW, /** @type {number} */ videoH) {
    const k = Math.min(boxW / videoW, boxH / videoH) || 0
    return { x: (boxW - videoW * k) / 2, y: (boxH - videoH * k) / 2, w: videoW * k, h: videoH * k }
}

/** a point in the overlay's source pixels, on the display */
export function toDisplay(/** @type {number[]} */ [x, y], /** @type {{x:number,y:number,w:number,h:number}} */ rect, /** @type {{w:number,h:number}} */ source) {
    return [rect.x + (x * rect.w) / source.w, rect.y + (y * rect.h) / source.h]
}

/**
 * A ring (ellipse in source pixels: centre, semi-axes, rotation in radians clockwise) on the
 * display. Exact for any scale, the same in x and y or not: the ellipse is the image of the
 * unit circle under A = S·R·diag(rx, ry); its axes and rotation come from A's 2×2 SVD.
 * @param {{cx:number, cy:number, rx:number, ry:number, rot:number}} e
 * @param {{x:number,y:number,w:number,h:number}} rect
 * @param {{w:number,h:number}} source
 */
export function ellipseToDisplay(e, rect, source) {
    const sx = rect.w / source.w
    const sy = rect.h / source.h
    const [cx, cy] = toDisplay([e.cx, e.cy], rect, source)
    const c = Math.cos(e.rot)
    const s = Math.sin(e.rot)
    // A = [[a, b], [cc, d]]
    const a = sx * c * e.rx
    const b = -sx * s * e.ry
    const cc = sy * s * e.rx
    const d = sy * c * e.ry
    const E = (a + d) / 2
    const F = (a - d) / 2
    const G = (cc + b) / 2
    const H = (cc - b) / 2
    const Q = Math.hypot(E, H)
    const R = Math.hypot(F, G)
    const phi = (Math.atan2(H, E) + Math.atan2(G, F)) / 2
    return { cx, cy, rx: Q + R, ry: Math.abs(Q - R), rot: phi }
}

// Ring colours as the prototype drew them (its legend says what they mean); a state makes the
// ring thick, a plain team ring is thin.
export const RING_COLORS = {
    window: "#1e8cff",
    triangle: "#3ce13c",
    danger: "#ff8c00",
    hook: "#ff3cdc",
}
export const TEAM_COLORS = { self: "#ebebeb", ally: "#78bee6", enemy: "#c83c3c", unknown: "#9aa0a6" }

/** How a ring is drawn: its colour, width (source px at 1440p) and opacity. */
export function ringStyle(/** @type {string | null | undefined} */ state, /** @type {string} */ team) {
    const color = (state && RING_COLORS[/** @type {keyof typeof RING_COLORS} */ (state)]) || TEAM_COLORS[/** @type {keyof typeof TEAM_COLORS} */ (team)] || TEAM_COLORS.enemy
    const strong = !!(state && state in RING_COLORS)
    return { color, width: strong ? 7 : 2, alpha: strong ? 0.9 : 0.7 }
}

/**
 * How one ability icon is drawn at second `t`.
 * - up: full colour; seen cast adds a green check
 * - assumed_up: full colour, no mark (the worst case until a cast is seen)
 * - cooldown: dimmed, a dark sweep over the part still to come, seconds in the middle
 * - assumed_up_actually_cd: full colour, red stripes top right, "really Ns" above
 * - not_learned (usually) / not_tracked: grey or full with a "?" tag
 * - known_not_learned: grey with a lock
 * Key (tracked) abilities get a gold border and are drawn bigger.
 * @param {any} ab an ability of a row segment
 * @param {number} t the recording second
 */
export function abilityStyle(ab, t) {
    const st = ab.state
    const remaining = st === "cooldown" && ab.ready_at != null ? Math.max(0, ab.ready_at - t) : null
    const really = st === "assumed_up_actually_cd" && ab.really_ready_at != null ? Math.max(0, ab.really_ready_at - t) : null
    const cooling = remaining != null && remaining > 0
    return {
        size: ab.tracked ? 48 : 40,
        border: ab.tracked ? "gold" : "grey",
        grey: st === "not_learned" || st === "known_not_learned",
        dim: cooling ? 0.75 : 1,
        // the part of the cooldown still to come, as a fraction of the circle (from 12 o'clock)
        sweep: cooling && ab.cd ? Math.min(1, remaining / ab.cd) : 0,
        seconds: cooling ? String(Math.ceil(remaining - 0.05)) : "",
        mark: st === "known_not_learned" ? "lock" : ab.seen ? "check" : !ab.tracked ? "question" : null,
        stripes: st === "assumed_up_actually_cd" && (really == null || really > 0),
        really: st === "assumed_up_actually_cd" && really != null && really > 0 ? `really ${Math.ceil(really - 0.05)}s` : "",
    }
}

/** Data Dragon's icon for a champion ability (the file name from the overlay's row). */
export function abilityIconUrl(/** @type {string} */ version, /** @type {string} */ image) {
    return version && image ? `https://ddragon.leagueoflegends.com/cdn/${version}/img/spell/${image}` : ""
}

// Last-hit brackets (docs/overlay-format.md, "Minion units"): `>` left and `<` right of an enemy
// minion's health bar. Grey: next to last-hit; white: one auto kills it now; green: your last hit;
// yellow: a support item's execute gave it to you; red: missed (a guess).
export const BRACKET_COLORS = {
    next: "#9ca3af",
    hitnow: "#ffffff",
    killable: "#ffffff",
    last_hit: "#4ade80",
    support: "#facc15",
    missed: "#f85a5a",
}
const ALIVE = new Set(["next", "hitnow", "killable"])
const DEATHS = new Set(["last_hit", "support", "missed"])

/**
 * Which bracket state a minion shows with these layers on: white (hit now) wins over grey (dies next);
 * death colours need "Last hits". A unit is grey when its state is "next" or it carries `next: true`.
 * @param {any} u
 * @param {Record<string, boolean>} layers
 */
export function bracketState(u, layers) {
    if (!u?.bar) return null
    if (DEATHS.has(u.state)) return layers.lasthits ? u.state : null
    if ((u.state === "hitnow" || u.state === "killable") && layers.hitnow) return "hitnow"
    if ((u.state === "next" || u.next) && layers.diesnext) return "next"
    return null
}
export const BRACKET_HOLD_S = 1
export const FLOAT_S = 1

/**
 * How a minion unit's brackets are drawn, or null for none. Deaths pop for a moment (scale up
 * then settle) and fade out over BRACKET_HOLD_S.
 * @param {any} u a unit with kind "minion": bar [x0, y0, x1, y1], state, since (s after death)
 */
export function bracketStyle(u) {
    const color = u?.state ? BRACKET_COLORS[/** @type {keyof typeof BRACKET_COLORS} */ (u.state)] : null
    if (!color || !u.bar) return null
    const dead = !ALIVE.has(u.state)
    const since = dead ? Math.max(0, u.since ?? 0) : 0
    const pop = dead ? 1 + 0.35 * Math.max(0, 1 - since / 0.25) : 1
    const alpha = dead ? Math.max(0, Math.min(1, (BRACKET_HOLD_S - since) / 0.3)) : u.state === "next" ? 0.8 : 0.95
    return { color, pop, alpha, dashed: !!u.low_conf }
}

/**
 * A minion's "+1" / "-1" float (a CS won or lost): rises above the bar and fades over FLOAT_S.
 * `float_since` is the seconds since it started (0 when missing). Null when there is none.
 * @param {any} u
 */
export function floatStyle(u) {
    if (!u?.float || !u.bar) return null
    const since = Math.max(0, u.float_since ?? u.since ?? 0)
    if (since >= FLOAT_S) return null
    const plus = String(u.float).startsWith("+")
    return { text: String(u.float), color: plus ? "#4ade80" : "#f85a5a", rise: 40 * since, alpha: Math.min(1, (FLOAT_S - since) / 0.4) }
}

/**
 * The two brackets of a bar on the display: a `>` hugging the bar's left end and a `<` its right,
 * `gap` px from it, as tall as the bar (both scaled by `pop` about the bar's centre).
 * @param {number[]} bar [x0, y0, x1, y1] on the display
 * @param {number} gap
 * @param {number} pop
 */
export function bracketPaths(bar, gap, pop = 1) {
    const [x0, y0, x1, y1] = bar
    const cy = (y0 + y1) / 2
    const h = Math.max(4, (y1 - y0) * 1.6) * pop
    const w = h * 0.55
    const l = x0 - gap
    const r = x1 + gap
    return {
        left: [[l - w, cy - h / 2], [l, cy], [l - w, cy + h / 2]],
        right: [[r + w, cy - h / 2], [r, cy], [r + w, cy + h / 2]],
    }
}

// Jungle layer (live, tools/live/jungle.py): spans with the jungler's last sighting on the minimap
// (`pos`, source px, at `seen_t`) and a reach circle growing from it (`r0` + `grow` px per s).

/**
 * How a jungle span is drawn at `t`: the marker, the reach circle's radius, the label and the warning
 * line (only for "near" / "could be near"). Null outside the span.
 * @param {any} s
 * @param {number} t
 */
export function jungleMark(s, t) {
    if (!s || s.kind || t < s.t0 || t >= s.t1) return null
    const age = s.seen_t != null ? Math.max(0, t - s.seen_t) : null
    const radius = s.pos && s.r0 != null && age != null ? s.r0 + (s.grow ?? 0) * age : null
    const label = s.champion && age != null ? (age < 1 ? s.champion : `${s.champion} ${Math.round(age)}s`) : ""
    return { pos: s.pos ?? null, radius, label, warn: s.warn ? (s.text ?? "") : "", color: s.color ?? "#ffc828", guess: !!s.guess }
}

// Jungle heat (live; Overseer's movement model, src-tauri crates/live/src/jungle_track.rs): "heat" spans in the
// jungle list, one a game second, with the likeliest cells of the unseen jungler (`cells`: [x, y, w] source px,
// w 1..100 relative to the likeliest), the cell size (`cell`, source px) and the held gank risk (`risk`, `warn`).

/**
 * The heat span to draw at `t`: the newest covering it, else one at most 1 s old (live reads can skip a second).
 * @param {any[]} spans
 * @param {number} t
 */
export function heatAt(spans, t) {
    let best = null
    for (const s of spans ?? []) {
        if (s?.kind === "heat" && s.t0 <= t && t < s.t1 + 1 && (!best || s.t0 > best.t0)) best = s
    }
    return best
}

// Lane badge (live; play to your jungler's position, src-tauri crates/live/src/jungle_badge.rs): "badge" spans in
// the jungle list, one a game second while a badge is up: `badge` "cover" | "2v3", `text`, `color`.

/**
 * The badge span to show at `t`: the newest covering it, else one at most 1 s old (live reads can skip a second).
 * @param {any[]} spans
 * @param {number} t
 */
export function badgeAt(spans, t) {
    let best = null
    for (const s of spans ?? []) {
        if (s?.kind === "badge" && s.t0 <= t && t < s.t1 + 1 && (!best || s.t0 > best.t0)) best = s
    }
    return best
}

// Jungle camps layer (live; Overseer's camp tracker, src-tauri application/jungle_camps_live.rs): "camps"
// spans in the jungle list, one a second, with the enemy jungler's camps (`pos` source px, `text` "1:40" /
// "up" / "up?", `alpha` = confidence), his likely place (`jungler`) and next targets (`next`, with p).

/**
 * The camps span to draw at `t` (the newest covering it), or null.
 * @param {any[]} spans
 * @param {number} t
 */
export function campsAt(spans, t) {
    let best = null
    for (const s of spans ?? []) {
        if (s?.kind === "camps" && s.t0 <= t && t < s.t1 && (!best || s.t0 > best.t0)) best = s
    }
    return best
}

/**
 * What a camps span draws: timer labels per camp, the jungler's marker, and his likeliest next target
 * (a line to it, when it's on the map). Timers count down within the span.
 * @param {any} s
 * @param {number} t
 */
export function campMarks(s, t) {
    if (!s) return null
    const dt = Math.max(0, t - s.t0)
    const tick = (/** @type {string} */ text) => {
        const m = /^(\d+):(\d\d)$/.exec(text ?? "")
        if (!m) return text ?? ""
        const left = Math.max(0, Number(m[1]) * 60 + Number(m[2]) - Math.floor(dt))
        return `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`
    }
    const camps = (s.camps ?? []).map((/** @type {any} */ c) => ({
        pos: c.pos, text: tick(c.text), alpha: Math.max(0.15, Math.min(1, c.alpha ?? 1)), up: c.text === "up",
    }))
    const j = s.jungler
    const jungler = j?.pos ? { pos: j.pos, label: `${j.champion ?? "Jungler"} ${Math.round((j.p ?? 0) * 100)}%`, alpha: Math.max(0.3, Math.min(1, j.p ?? 0)) } : null
    const n = (s.next ?? []).find((/** @type {any} */ x) => x.pos)
    const next = n && jungler ? { from: jungler.pos, to: n.pos, label: `${Math.round(n.p * 100)}%`, alpha: Math.max(0.3, Math.min(1, n.p * 1.5)) } : null
    // his likely route: the camps he probably took lately, oldest first, then where he is
    const steps = (s.route ?? []).filter((/** @type {any} */ r) => r.pos)
    const route = steps.length && jungler
        ? { points: [...steps.map((/** @type {any} */ r) => r.pos), jungler.pos], alpha: Math.max(0.3, Math.min(1, Math.min(...steps.map((/** @type {any} */ r) => r.p)))) }
        : null
    return { camps, jungler, next, route, hint: s.tab_hint ?? null }
}

/** the hook marks at `t`: casts seen within their span, newest first */
export function castsAt(/** @type {any[]} */ casts, /** @type {number} */ t) {
    return (casts ?? []).filter((c) => c.t0 <= t && t < c.t1).sort((a, b) => b.t0 - a.t0)
}

/** a cast mark's fade (1 at the cast, 0 at its end) */
export function castFade(/** @type {any} */ c, /** @type {number} */ t) {
    return Math.max(0, Math.min(1, (c.t1 - t) / Math.max(0.01, c.t1 - c.t0)))
}

/** The Player stats layer's line from a frame's `player` readout. */
export function statsLine(/** @type {any} */ p) {
    if (!p) return ""
    const parts = []
    if (p.level) parts.push(`Lv ${p.level}`)
    parts.push(`AD ${Math.round(p.ad)}`, `AS ${Number(p.as).toFixed(2)}`, `crit ${Math.round((p.crit ?? 0) * 100)}%`)
    if (p.panel_ad && Math.abs(p.panel_ad - p.ad) >= 3) parts.push(`panel AD ${p.panel_ad}`)
    return parts.join("  ·  ")
}

/** the last `player` readout at or before `t` (within 3 s) */
export function playerAt(/** @type {any[]} */ frames, /** @type {number} */ t) {
    for (let i = frameIndex(frames, t); i >= 0; i--) {
        const f = frames[i]
        if (t - f.t > 3) break
        if (f.player) return f.player
    }
    return null
}
