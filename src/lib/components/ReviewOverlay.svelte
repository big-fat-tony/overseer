<script>
    // The review overlay, drawn live over the playing video: range rings, enemy ability rows
    // with cooldowns, warnings and the legend, from the recording's overlay file (format v1, see
    // $lib/videos/overlay.js). Redrawn every animation frame from the video's own clock, with
    // positions interpolated between data frames. Never takes the mouse: the video's controls
    // stay usable through it.
    import { onMount, onDestroy } from "svelte"
    import {
        unitsAt, spanAt, spansAt, pictureRect, toDisplay, ellipseToDisplay, ringStyle, abilityStyle, abilityIconUrl, TEAM_COLORS,
        bracketStyle, bracketPaths, floatStyle, bracketState, jungleMark, heatAt, badgeAt, campsAt, campMarks, castsAt, castFade, statsLine, playerAt,
        objectsAt, visibleObjects, objectColor, objectLabel,
    } from "$lib/videos/overlay.js"
    import { pickSource } from "$lib/videos/live.js"

    /** live analysis: the oldest result still drawn (s); older ones would trail the champions */
    const LIVE_MAX_AGE_S = 0.08

    /** the parsed overlay file */
    /** @type {any} */
    export let overlay = null
    /** the live analysis as an overlay (see $lib/videos/live.js); the file wins where it has data */
    /** @type {any} */
    export let live = null
    /** bumped when live data arrives, to draw again while the video stands still */
    export let liveVersion = 0
    /** the video element it is drawn over */
    /** @type {HTMLVideoElement | null} */
    export let video = null
    /** recording second at the video's 0 (a YouTube upload starts later in the recording) */
    export let shift = 0
    /** which layers are on */
    /** @type {Record<string, boolean>} */
    export let layers
    /** for tests: draw at this recording second instead of the video's */
    /** @type {number | null} */
    export let at = null

    /** @type {HTMLCanvasElement} */
    let canvas
    let raf = 0
    let last = ""
    let iconsLoaded = 0
    /** @type {Map<string, HTMLImageElement>} */
    const icons = new Map()
    let font = "Barlow, sans-serif"

    // a layer switched, or new data: draw again even if the video stands still
    $: layers, overlay, live, liveVersion, at, (last = "")
    /** what is drawn this frame: the file or the live data */
    /** @type {any} */
    let cur = null

    function icon(/** @type {string} */ url) {
        let im = icons.get(url)
        if (!im) {
            im = new Image()
            im.crossOrigin = "anonymous"
            im.onload = () => { iconsLoaded++; last = "" }
            im.onerror = () => {
                // without CORS headers, load it plain (the canvas only draws it, never reads it back)
                if (im && im.crossOrigin) {
                    im.crossOrigin = null
                    im.src = url
                }
            }
            im.src = url
            icons.set(url, im)
        }
        return im.complete && im.naturalWidth ? im : null
    }

    onMount(() => {
        font = getComputedStyle(canvas).getPropertyValue("--font-ui").trim() || font
        const loop = () => {
            draw()
            raf = requestAnimationFrame(loop)
        }
        raf = requestAnimationFrame(loop)
    })
    onDestroy(() => cancelAnimationFrame(raf))

    /** the recording second now */
    const now = () => (at != null ? at : video ? video.currentTime + shift : 0)

    function draw() {
        if (!canvas || !(overlay || live)) return
        const dpr = window.devicePixelRatio || 1
        const cw = canvas.clientWidth
        const ch = canvas.clientHeight
        const t = now()
        const key = `${t}|${cw}x${ch}|${dpr}|${iconsLoaded}|${liveVersion}`
        if (key === last) return
        last = key
        if (canvas.width !== Math.round(cw * dpr) || canvas.height !== Math.round(ch * dpr)) {
            canvas.width = Math.round(cw * dpr)
            canvas.height = Math.round(ch * dpr)
        }
        const ctx = canvas.getContext("2d")
        if (!ctx) return
        ctx.setTransform(1, 0, 0, 1, 0, 0)
        ctx.clearRect(0, 0, canvas.width, canvas.height)
        if (!layers.on) return
        cur = pickSource(overlay, layers.live ? live : null, t)
        if (!cur) return
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
        const source = cur.source
        const rect = pictureRect(cw, ch, video?.videoWidth || source.w, video?.videoHeight || source.h)
        if (!rect.w) return
        // sizes in the file are pixels at 1440p; tiny docked players keep them readable
        const k = rect.h / 1440
        const ui = Math.max(k, 0.4)
        const P = (/** @type {number[]} */ p) => toDisplay(p, rect, source)
        const units = unitsAt(cur.frames, t, cur.live ? LIVE_MAX_AGE_S : null)
        // only on the picture, never on the black bars or the video's controls below it
        ctx.save()
        ctx.beginPath()
        ctx.rect(rect.x, rect.y, rect.w, rect.h)
        ctx.clip()

        drawObjects(ctx, visibleObjects(objectsAt(cur.frames, t, cur.live ? LIVE_MAX_AGE_S : null), layers), P, ui)
        if (layers.lasthits || layers.hitnow || layers.diesnext || layers.miniontypes) drawBrackets(ctx, units, P, ui)
        if (layers.ranges) drawRings(ctx, units, rect, source, ui)
        if (layers.abilities) drawRows(ctx, units, t, P, ui)
        if (layers.warnings) drawFlags(ctx, t, P, ui, rect)
        if (layers.jungle && cur.jungle) drawHeat(ctx, cur.jungle, t, P, rect)
        if (layers.jungle && cur.jungle) drawJungle(ctx, cur.jungle, t, P, ui, rect)
        if (layers.jungle && cur.jungle) drawBadge(ctx, cur.jungle, t, ui, rect)
        if (layers.camps && cur.jungle) drawCamps(ctx, cur.jungle, t, P, ui)
        if (layers.hooks && cur.casts) drawCasts(ctx, cur.casts, units, t, P, ui, rect)
        if (layers.playerstats) drawStats(ctx, t, P, ui)
        if (layers.waves && cur.waves) drawSpans(ctx, cur.waves, t, P, ui, rect, "Wave")
        if (layers.legend) drawLegend(ctx, rect, ui)
        ctx.restore()
    }

    function text(/** @type {CanvasRenderingContext2D} */ ctx, /** @type {string} */ s, /** @type {number} */ x, /** @type {number} */ y, /** @type {string} */ color, /** @type {number} */ px, weight = 700) {
        ctx.font = `${weight} ${px}px ${font}`
        ctx.lineJoin = "round"
        ctx.lineWidth = Math.max(2, px / 6)
        ctx.strokeStyle = "rgba(0,0,0,0.9)"
        ctx.strokeText(s, x, y)
        ctx.fillStyle = color
        ctx.fillText(s, x, y)
    }

    function drawRings(/** @type {CanvasRenderingContext2D} */ ctx, /** @type {any[]} */ units, /** @type {any} */ rect, /** @type {any} */ source, /** @type {number} */ ui) {
        for (const u of units) {
            if (u.team === "unknown" && u.box) {
                // a champion whose team can't be read (its health bar is off screen): a neutral box
                const [x0, y0] = toDisplay([u.box[0], u.box[1]], rect, source)
                const [x1, y1] = toDisplay([u.box[2], u.box[3]], rect, source)
                ctx.globalAlpha = 0.8
                ctx.strokeStyle = TEAM_COLORS.unknown
                ctx.lineWidth = Math.max(1, 2 * ui)
                ctx.setLineDash([6 * ui, 4 * ui])
                ctx.strokeRect(x0, y0, x1 - x0, y1 - y0)
                ctx.setLineDash([])
                ctx.globalAlpha = 1
                ctx.textBaseline = "alphabetic"
                ctx.textAlign = "left"
                text(ctx, "?", x0, y1 + 28 * ui, TEAM_COLORS.unknown, 26 * ui)
                continue
            }
            if (!u.ring) continue
            const e = ellipseToDisplay(u.ring, rect, source)
            const st = ringStyle(u.state, u.team)
            ctx.globalAlpha = st.alpha
            ctx.strokeStyle = st.color
            ctx.lineWidth = Math.max(1, st.width * ui + 1)
            ctx.beginPath()
            ctx.ellipse(e.cx, e.cy, e.rx, e.ry, e.rot, 0, Math.PI * 2)
            ctx.stroke()
            const [fx, fy] = toDisplay(u.feet, rect, source)
            ctx.fillStyle = TEAM_COLORS[/** @type {keyof typeof TEAM_COLORS} */ (u.team)] ?? TEAM_COLORS.enemy
            ctx.beginPath()
            ctx.arc(fx, fy, Math.max(2, 7 * ui), 0, Math.PI * 2)
            ctx.fill()
            ctx.globalAlpha = 1
            const [lx, ly] = toDisplay([u.box[0], u.box[3]], rect, source)
            ctx.textBaseline = "alphabetic"
            ctx.textAlign = "left"
            text(ctx, u.label ?? u.name, lx, ly + 28 * ui, /** @type {string} */ (ctx.fillStyle), 26 * ui)
        }
    }

    /** last-hit brackets: `>` and `<` hugging each enemy minion bar that has a state */
    function drawBrackets(/** @type {CanvasRenderingContext2D} */ ctx, /** @type {any[]} */ units, /** @type {(p: number[]) => number[]} */ P, /** @type {number} */ ui) {
        for (const u of units) {
            if (u.kind !== "minion" || !u.bar) continue
            const [x0, y0] = P([u.bar[0], u.bar[1]])
            const [x1, y1] = P([u.bar[2], u.bar[3]])
            if (layers.miniontypes && u.type) {
                ctx.textAlign = "left"
                ctx.textBaseline = "middle"
                text(ctx, String(u.type), x1 + 14 * ui, (y0 + y1) / 2, "#c8cdd4", 15 * ui, 600)
            }
            const fl = layers.lasthits ? floatStyle(u) : null
            if (fl) {
                ctx.save()
                ctx.globalAlpha = fl.alpha
                ctx.textAlign = "center"
                ctx.textBaseline = "alphabetic"
                text(ctx, fl.text, (x0 + x1) / 2, y0 - 8 * ui - fl.rise * ui, fl.color, 26 * ui)
                ctx.restore()
            }
            const shown = bracketState(u, layers)
            const st = shown ? bracketStyle({ ...u, state: shown }) : null
            if (!st) continue
            const p = bracketPaths([x0, y0, x1, y1], 3 * ui, st.pop)
            ctx.save()
            ctx.globalAlpha = st.alpha
            ctx.lineJoin = "miter"
            ctx.setLineDash(st.dashed ? [3 * ui, 2 * ui] : [])
            for (const side of [p.left, p.right]) {
                ctx.beginPath()
                side.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y)))
                ctx.strokeStyle = "rgba(0,0,0,0.85)"
                ctx.lineWidth = Math.max(2, 4 * ui)
                ctx.stroke()
                ctx.strokeStyle = st.color
                ctx.lineWidth = Math.max(1, 2.2 * ui)
                ctx.stroke()
            }
            ctx.restore()
        }
    }

    function drawRows(/** @type {CanvasRenderingContext2D} */ ctx, /** @type {any[]} */ units, /** @type {number} */ t, /** @type {(p: number[]) => number[]} */ P, /** @type {number} */ ui) {
        const version = cur.ddragon?.version
        for (const row of cur.ability_rows ?? []) {
            const seg = spanAt(row.segments, t)
            const u = units.find((x) => x.name === row.champion)
            if (!seg || !u) continue
            const [x0, yb] = P([u.box[0], u.box[1]])
            let x = x0
            const bottom = yb - 6 * ui
            for (const ab of seg.abilities) {
                const s = abilityStyle(ab, t)
                const size = s.size * ui
                drawAbility(ctx, ab, s, x, bottom - size, size, ui, version)
                x += size + 4 * ui
            }
        }
    }

    function drawAbility(/** @type {CanvasRenderingContext2D} */ ctx, /** @type {any} */ ab, /** @type {any} */ s, /** @type {number} */ x, /** @type {number} */ y, /** @type {number} */ size, /** @type {number} */ ui, /** @type {string} */ version) {
        const im = ab.icon ? icon(abilityIconUrl(version, ab.icon)) : null
        ctx.save()
        ctx.filter = s.grey ? "grayscale(1) brightness(0.45)" : s.dim < 1 ? `brightness(${s.dim})` : "none"
        if (im) ctx.drawImage(im, x, y, size, size)
        else {
            ctx.fillStyle = "#1f2630"
            ctx.fillRect(x, y, size, size)
            ctx.filter = "none"
            text(ctx, ab.key, x + size * 0.3, y + size * 0.68, "#9ba3ae", size * 0.45)
        }
        ctx.restore()
        const cx = x + size / 2
        const cy = y + size / 2
        if (s.sweep > 0) {
            // the cooldown still to come, dark, ending at 12 o'clock
            ctx.save()
            ctx.beginPath()
            ctx.rect(x, y, size, size)
            ctx.clip()
            ctx.fillStyle = "rgba(0,0,0,0.6)"
            ctx.beginPath()
            ctx.moveTo(cx, cy)
            ctx.arc(cx, cy, size, -Math.PI / 2 + 2 * Math.PI * (1 - s.sweep), (3 * Math.PI) / 2)
            ctx.closePath()
            ctx.fill()
            ctx.restore()
        }
        if (s.stripes) {
            ctx.save()
            ctx.beginPath()
            ctx.moveTo(x + size / 2, y)
            ctx.lineTo(x + size, y)
            ctx.lineTo(x + size, y + size / 2)
            ctx.closePath()
            ctx.clip()
            ctx.strokeStyle = "#e62828"
            ctx.lineWidth = Math.max(2, 3 * ui)
            for (let k = -size; k < size; k += 7 * ui) {
                ctx.beginPath()
                ctx.moveTo(x + k, y)
                ctx.lineTo(x + k + size, y + size)
                ctx.stroke()
            }
            ctx.restore()
        }
        ctx.lineWidth = s.border === "gold" ? Math.max(2, 3 * ui) : 1
        ctx.strokeStyle = s.border === "gold" ? "#ffc828" : "#6e6e6e"
        ctx.strokeRect(x, y, size, size)
        const r = 8 * ui
        if (s.mark === "check") drawCheck(ctx, x + size - r, y + size - r, r)
        else if (s.mark === "lock") drawLock(ctx, x + size - r, y + size - r, r)
        else if (s.mark === "question") {
            ctx.fillStyle = "#3c3c3c"
            ctx.beginPath()
            ctx.arc(x + size - r, y + r, r, 0, Math.PI * 2)
            ctx.fill()
            ctx.textAlign = "center"
            ctx.textBaseline = "middle"
            ctx.font = `700 ${r * 1.5}px ${font}`
            ctx.fillStyle = "#e6e6e6"
            ctx.fillText("?", x + size - r, y + r + r * 0.08)
        }
        if (s.seconds) {
            ctx.textAlign = "center"
            ctx.textBaseline = "middle"
            text(ctx, s.seconds, cx, cy + size * 0.04, "#ffffff", size * 0.55)
        }
        if (s.really) {
            ctx.textAlign = "left"
            ctx.textBaseline = "alphabetic"
            text(ctx, s.really, x, y - 6 * ui, "#ff5a5a", 20 * ui)
        }
        ctx.textAlign = "left"
        ctx.textBaseline = "alphabetic"
    }

    function drawCheck(/** @type {CanvasRenderingContext2D} */ ctx, /** @type {number} */ cx, /** @type {number} */ cy, /** @type {number} */ r) {
        ctx.fillStyle = "#282828"
        ctx.beginPath()
        ctx.arc(cx, cy, r * 1.3, 0, Math.PI * 2)
        ctx.fill()
        ctx.strokeStyle = "#5ae65a"
        ctx.lineWidth = Math.max(2, r / 3)
        ctx.lineCap = "round"
        ctx.beginPath()
        ctx.moveTo(cx - r * 0.7, cy)
        ctx.lineTo(cx - r * 0.15, cy + r * 0.55)
        ctx.lineTo(cx + r * 0.75, cy - r * 0.6)
        ctx.stroke()
        ctx.lineCap = "butt"
    }

    function drawLock(/** @type {CanvasRenderingContext2D} */ ctx, /** @type {number} */ cx, /** @type {number} */ cy, /** @type {number} */ r) {
        ctx.fillStyle = "#282828"
        ctx.beginPath()
        ctx.arc(cx, cy, r * 1.3, 0, Math.PI * 2)
        ctx.fill()
        const bw = r * 1.3
        const bh = r * 0.9
        ctx.strokeStyle = ctx.fillStyle = "#ebebeb"
        ctx.lineWidth = Math.max(1, r / 4)
        ctx.beginPath()
        ctx.ellipse(cx, cy - bh / 3, r * 0.5, r * 0.6, 0, Math.PI, 2 * Math.PI)
        ctx.stroke()
        ctx.fillRect(cx - bw / 2, cy - bh / 3, bw, bh)
    }

    function drawFlags(/** @type {CanvasRenderingContext2D} */ ctx, /** @type {number} */ t, /** @type {(p: number[]) => number[]} */ P, /** @type {number} */ ui, /** @type {any} */ rect) {
        const a = cur.flag_anchor ?? { x: 760, y: 240, line: 48 }
        let [x, y] = P([a.x, a.y])
        // the same text twice at once (two rules saying it) shows once
        const seen = new Set()
        ctx.textAlign = "left"
        ctx.textBaseline = "alphabetic"
        for (const f of spansAt(cur.flags, t)) {
            if (seen.has(f.text)) continue
            seen.add(f.text)
            x = Math.min(x, rect.x + rect.w * 0.3)
            text(ctx, f.text, x, y, f.color ?? "#ffffff", 34 * ui)
            y += a.line * Math.max(ui, rect.h / 1440)
        }
    }

    /** jungle / wave spans: a marker at their point, if any, and a line of text */
    function drawSpans(/** @type {CanvasRenderingContext2D} */ ctx, /** @type {any[]} */ spans, /** @type {number} */ t, /** @type {(p: number[]) => number[]} */ P, /** @type {number} */ ui, /** @type {any} */ rect, /** @type {string} */ what) {
        if (!Array.isArray(spans)) return
        let y = rect.y + rect.h * 0.72
        for (const s of spansAt(spans, t)) {
            if (s.pos) {
                const [px, py] = P(s.pos)
                ctx.strokeStyle = s.color ?? "#ffc828"
                ctx.lineWidth = Math.max(2, 3 * ui)
                ctx.beginPath()
                ctx.arc(px, py, 14 * ui, 0, Math.PI * 2)
                ctx.stroke()
            }
            if (s.text) {
                text(ctx, `${what}: ${s.text}`, rect.x + 20 * ui, y, s.color ?? "#ffc828", 26 * ui)
                y += 34 * ui
            }
        }
    }

    /** Jungle heat: where the movement model puts the unseen jungler, as soft squares on the video's minimap,
     *  stronger where he is likelier (red while it warns of a gank, amber otherwise) */
    function drawHeat(/** @type {CanvasRenderingContext2D} */ ctx, /** @type {any[]} */ spans, /** @type {number} */ t, /** @type {(p: number[]) => number[]} */ P, /** @type {any} */ rect) {
        const s = heatAt(spans, t)
        if (!s || !Array.isArray(s.cells) || !s.cell) return
        const half = (s.cell * rect.w) / cur.source.w / 2
        ctx.save()
        ctx.fillStyle = s.warn ? "#ff3c3c" : "#ff8c00"
        for (const [x, y, w] of s.cells) {
            const [px, py] = P([x, y])
            ctx.globalAlpha = 0.12 + 0.43 * Math.sqrt(w / 100)
            ctx.fillRect(px - half, py - half, half * 2, half * 2)
        }
        ctx.restore()
    }

    /** Jungle: the jungler's last sighting on the minimap, the reach circle growing from it, his name with
     *  the seconds since, and the warning line while he is or could be near */
    function drawJungle(/** @type {CanvasRenderingContext2D} */ ctx, /** @type {any[]} */ spans, /** @type {number} */ t, /** @type {(p: number[]) => number[]} */ P, /** @type {number} */ ui, /** @type {any} */ rect) {
        if (!Array.isArray(spans)) return
        let y = rect.y + rect.h * 0.72
        const k = rect.w / cur.source.w
        for (const s of spans) {
            const m = jungleMark(s, t)
            if (!m) continue
            if (m.pos && !m.guess) {
                const [px, py] = P(m.pos)
                ctx.strokeStyle = m.color
                ctx.lineWidth = Math.max(2, 3 * ui)
                ctx.beginPath()
                ctx.arc(px, py, Math.max(5, 12 * ui), 0, Math.PI * 2)
                ctx.stroke()
                if (m.radius != null && m.radius * k > 14 * ui) {
                    ctx.save()
                    ctx.globalAlpha = 0.7
                    ctx.setLineDash([4 * ui, 3 * ui])
                    ctx.lineWidth = Math.max(1, 2 * ui)
                    ctx.beginPath()
                    ctx.arc(px, py, m.radius * k, 0, Math.PI * 2)
                    ctx.stroke()
                    ctx.restore()
                }
                if (m.label) {
                    ctx.textAlign = "right"
                    ctx.textBaseline = "middle"
                    text(ctx, m.label, px - 16 * ui, py, m.color, 18 * ui, 600)
                    ctx.textAlign = "left"
                    ctx.textBaseline = "alphabetic"
                }
            }
            const line = m.warn || ((!m.pos || m.guess) && s.text ? s.text : "")
            if (line) {
                text(ctx, m.warn ? line : `Jungle: ${line}`, rect.x + 20 * ui, y, m.color, 26 * ui)
                y += 34 * ui
            }
        }
    }

    /** Lane badge: "Jungle cover: <ours> N s" (green) or "2v3: <ours> N s away, <theirs> unseen" (red), a pill
     *  centred near the top of the game */
    function drawBadge(/** @type {CanvasRenderingContext2D} */ ctx, /** @type {any[]} */ spans, /** @type {number} */ t, /** @type {number} */ ui, /** @type {any} */ rect) {
        const s = badgeAt(spans, t)
        if (!s?.text) return
        const px = 24 * ui
        ctx.save()
        ctx.font = `700 ${px}px sans-serif`
        const w = ctx.measureText(s.text).width + 32 * ui
        const h = px + 18 * ui
        const x = rect.x + (rect.w - w) / 2
        const y = rect.y + rect.h * 0.11
        ctx.globalAlpha = 0.9
        ctx.fillStyle = s.color ?? "#e5484d"
        ctx.beginPath()
        ctx.roundRect(x, y, w, h, 10 * ui)
        ctx.fill()
        ctx.globalAlpha = 1
        ctx.textAlign = "center"
        ctx.textBaseline = "middle"
        text(ctx, s.text, x + w / 2, y + h / 2, "#ffffff", px)
        ctx.restore()
    }

    /** Jungle camps: on the video's minimap, each of the enemy jungler's camps with its respawn timer
     *  ("1:40"; "up?" when unsure; a dot when up), faded by confidence; his likely spot (red ring, with how
     *  sure) and a dashed line to his likeliest next target */
    function drawCamps(/** @type {CanvasRenderingContext2D} */ ctx, /** @type {any[]} */ spans, /** @type {number} */ t, /** @type {(p: number[]) => number[]} */ P, /** @type {number} */ ui) {
        const m = campMarks(campsAt(spans, t), t)
        if (!m) return
        const px = Math.max(9, 15 * ui)
        ctx.save()
        ctx.textAlign = "center"
        ctx.textBaseline = "middle"
        for (const c of m.camps) {
            if (!c.pos) continue
            const [x, y] = P(c.pos)
            ctx.globalAlpha = c.alpha
            if (c.up) {
                ctx.fillStyle = "#7bd88f"
                ctx.beginPath()
                ctx.arc(x, y, Math.max(2, 4 * ui), 0, Math.PI * 2)
                ctx.fill()
            } else {
                text(ctx, c.text, x, y, c.text === "up?" ? "#ffc828" : "#ffffff", px, 700)
            }
        }
        if (m.route) {
            // his guessed route through the camps (solid, faded by how sure)
            ctx.globalAlpha = m.route.alpha
            ctx.strokeStyle = "#ff9b8f"
            ctx.lineWidth = Math.max(1, 2 * ui)
            ctx.beginPath()
            m.route.points.forEach((/** @type {number[]} */ p, /** @type {number} */ i) => {
                const [x, y] = P(p)
                if (i === 0) ctx.moveTo(x, y)
                else ctx.lineTo(x, y)
            })
            ctx.stroke()
        }
        if (m.next) {
            const [x0, y0] = P(m.next.from)
            const [x1, y1] = P(m.next.to)
            ctx.globalAlpha = m.next.alpha
            ctx.strokeStyle = "#ff6b5b"
            ctx.lineWidth = Math.max(1, 2 * ui)
            ctx.setLineDash([5 * ui, 4 * ui])
            ctx.beginPath()
            ctx.moveTo(x0, y0)
            ctx.lineTo(x1, y1)
            ctx.stroke()
            ctx.setLineDash([])
            text(ctx, m.next.label, (x0 + x1) / 2, (y0 + y1) / 2 - px * 0.8, "#ff6b5b", px * 0.85, 600)
        }
        if (m.jungler) {
            const [x, y] = P(m.jungler.pos)
            ctx.globalAlpha = m.jungler.alpha
            ctx.strokeStyle = "#ff3c3c"
            ctx.lineWidth = Math.max(2, 3 * ui)
            ctx.beginPath()
            ctx.arc(x, y, Math.max(6, 13 * ui), 0, Math.PI * 2)
            ctx.stroke()
            text(ctx, m.jungler.label, x, y - Math.max(6, 13 * ui) - px * 0.7, "#ff3c3c", px * 0.9, 600)
        }
        if (m.hint && m.camps[0]?.pos) {
            // a missed Tab (from the replay): above the minimap
            const ys = m.camps.map((c) => P(c.pos)[1])
            const xs = m.camps.map((c) => P(c.pos)[0])
            ctx.globalAlpha = 1
            ctx.textAlign = "right"
            text(ctx, m.hint, Math.max(...xs), Math.min(...ys) - px * 3, "#ffc828", px, 700)
        }
        ctx.restore()
    }

    /** Hooks: a cast seen on video, at its caster (a ring that fades) with the ability's name */
    function drawCasts(/** @type {CanvasRenderingContext2D} */ ctx, /** @type {any[]} */ casts, /** @type {any[]} */ units, /** @type {number} */ t, /** @type {(p: number[]) => number[]} */ P, /** @type {number} */ ui, /** @type {any} */ rect) {
        let y = rect.y + rect.h * 0.66
        for (const c of castsAt(casts, t)) {
            const a = castFade(c, t)
            const label = `${c.champion} ${c.key}${c.source === "stun" ? " (stun)" : ""}`
            const u = units.find((x) => x.name === c.champion && x.box)
            ctx.save()
            ctx.globalAlpha = 0.35 + 0.65 * a
            if (u) {
                const [x0, y0] = P([u.box[0], u.box[1]])
                const [x1, y1] = P([u.box[2], u.box[3]])
                const r = Math.max(x1 - x0, y1 - y0) * (0.6 + 0.25 * (1 - a))
                ctx.strokeStyle = "#ff3cdc"
                ctx.lineWidth = Math.max(2, 4 * ui)
                ctx.beginPath()
                ctx.arc((x0 + x1) / 2, (y0 + y1) / 2, r, 0, Math.PI * 2)
                ctx.stroke()
                ctx.textAlign = "center"
                text(ctx, label, (x0 + x1) / 2, (y0 + y1) / 2 + r + 26 * ui, "#ff3cdc", 24 * ui)
                ctx.textAlign = "left"
            } else {
                text(ctx, `Hook: ${label}`, rect.x + 20 * ui, y, "#ff3cdc", 26 * ui)
                y -= 34 * ui
            }
            ctx.restore()
        }
    }

    /** Player stats (debug): level, AD, AS and crit as read from the HUD, over the stats panel */
    function drawStats(/** @type {CanvasRenderingContext2D} */ ctx, /** @type {number} */ t, /** @type {(p: number[]) => number[]} */ P, /** @type {number} */ ui) {
        const line = statsLine(playerAt(cur.frames, t))
        if (!line) return
        const [x, y] = P([600 * cur.source.h / 1440, 1270 * cur.source.h / 1440])
        ctx.textAlign = "left"
        ctx.textBaseline = "alphabetic"
        text(ctx, line, x, y, "#c8cdd4", 18 * ui, 600)
    }

    /** the object detector's boxes: per-class colour, the class name and score under the box
     * (minimap icons are small: box only) */
    function drawObjects(/** @type {CanvasRenderingContext2D} */ ctx, /** @type {any[]} */ objects, /** @type {(p: number[]) => number[]} */ P, /** @type {number} */ ui) {
        if (!objects.length) return
        ctx.textBaseline = "top"
        ctx.textAlign = "left"
        for (const o of objects) {
            if (!o.box) continue
            const [x0, y0] = P([o.box[0], o.box[1]])
            const [x1, y1] = P([o.box[2], o.box[3]])
            const color = objectColor(o)
            ctx.globalAlpha = 0.5 + 0.5 * Math.min(1, Math.max(0, o.score ?? 1))
            ctx.strokeStyle = color
            ctx.lineWidth = Math.max(1, 2 * ui)
            ctx.strokeRect(x0, y0, x1 - x0, y1 - y0)
            ctx.globalAlpha = 1
            if (o.group !== "minimap") text(ctx, objectLabel(o), x0, y1 + 4 * ui, color, 18 * ui, 600)
        }
    }

    function drawLegend(/** @type {CanvasRenderingContext2D} */ ctx, /** @type {any} */ rect, /** @type {number} */ ui) {
        const items = cur.legend ?? []
        if (!items.length) return
        const px = 20 * ui
        const lh = 32 * ui
        ctx.font = `600 ${px}px ${font}`
        const w = Math.max(...items.map((/** @type {any} */ l) => ctx.measureText(l.text).width)) + 76 * ui
        const h = items.length * lh + 12 * ui
        // top right, under the score strip, inside the picture
        const x = rect.x + rect.w - w - 12 * ui
        const y = rect.y + rect.h * (88 / 1440)
        ctx.fillStyle = "rgba(10,13,17,0.72)"
        ctx.fillRect(x, y, w, h)
        ctx.textAlign = "left"
        ctx.textBaseline = "middle"
        items.forEach((/** @type {any} */ l, /** @type {number} */ i) => {
            const yy = y + 6 * ui + lh * (i + 0.5)
            ctx.strokeStyle = l.color ?? ringStyle(l.state, "enemy").color
            ctx.lineWidth = Math.max(2, 6 * ui)
            ctx.beginPath()
            ctx.moveTo(x + 12 * ui, yy)
            ctx.lineTo(x + 52 * ui, yy)
            ctx.stroke()
            ctx.fillStyle = "#ece9e1"
            ctx.font = `600 ${px}px ${font}`
            ctx.fillText(l.text, x + 64 * ui, yy)
        })
    }
</script>

<canvas bind:this={canvas} class="review-overlay" aria-hidden="true"></canvas>

<style>
    .review-overlay {
        position: absolute;
        inset: 0;
        width: 100%;
        height: 100%;
        pointer-events: none;
    }
</style>
