<script>
    import ReviewButton from "$lib/components/review/ReviewButton.svelte"
    import { Swords } from "@lucide/svelte"
    import LineChart from "./LineChart.svelte"
    import { hasOpponent, firstDeath } from "$lib/stats/phases.js"
    import { powerTimeline, stateAt, shares, stateCurve, SPENT_EDGE } from "$lib/stats/power.js"
    import { itemIconUrl } from "$lib/items/catalog.js"
    import { C2, C3, date, clock, minutesClock } from "$lib/stats/format.js"

    /** @type {any[]} games with a timeline, oldest first */
    export let games = []
    export let champ = (/** @type {number} */ id) => `#${id}`
    export let earlyEnd = 14
    export let midEnd = 25
    /** @type {any} */
    export let catalog = null
    export let position = "all"

    const EVEN = "#4a5462"
    const COLORS = { ahead: C3, even: EVEN, behind: C2 }
    const WORDS = { ahead: "Stronger", even: "Even", behind: "Weaker" }

    $: finished = catalog?.finished ?? null
    $: laned = games.filter(hasOpponent)
    $: powers = new Map(laned.map((g) => [g, powerTimeline(g, finished)]))
    $: list = laned.map((g) => powers.get(g))

    // Time spent stronger / weaker in the early game, over all games together.
    $: early = list.reduce(
        (acc, p) => {
            const s = shares(p, 0, earlyEnd)
            for (const k of ["ahead", "even", "behind", "total"]) acc[k] += s[k]
            return acc
        },
        { ahead: 0, even: 0, behind: 0, total: 0 },
    )
    const part = (s, k) => (s.total ? s[k] / s.total : null)

    function median(xs) {
        const v = xs.filter((x) => x != null).sort((a, b) => a - b)
        if (!v.length) return null
        const m = Math.floor(v.length / 2)
        return v.length % 2 ? v[m] : (v[m - 1] + v[m]) / 2
    }
    const share = (v) => (v == null ? "–" : `${Math.round(v * 100)}%`)

    /** You first, out of games where both happened (or only you did). */
    function race(pairs) {
        const both = pairs.filter(([a, b]) => a != null || b != null)
        if (!both.length) return null
        return both.filter(([a, b]) => a != null && (b == null || a < b)).length / both.length
    }

    $: lv2 = list.filter((p) => p.exactLevels).map((p) => [p.level[2].me, p.level[2].opp])
    $: lv6 = list.map((p) => [p.level[6].me, p.level[6].opp])
    $: item1 = list.map((p) => [p.items.me[0]?.tMs ?? null, p.items.opp[0]?.tMs ?? null])
    $: item1Done = item1.filter(([a, b]) => a != null && b != null)

    $: deathsAt = laned
        .map((g) => {
            const f = firstDeath(g)
            return f ? stateAt(powers.get(g), f.tMs)?.state : null
        })
        .filter(Boolean)
    $: deathCount = (k) => deathsAt.filter((s) => s === k).length

    $: until = Math.max(midEnd, earlyEnd + 1)
    $: sc = stateCurve(list, until)
    $: curveSeries = [
        { name: "Stronger", color: C3, kind: "line", values: sc.ahead },
        { name: "Weaker", color: C2, kind: "line", values: sc.behind },
    ]

    // Per-game strips share one time scale, so the same minute lines up across games.
    $: recent = [...laned].reverse().slice(0, 30)
    $: span = Math.min(40, Math.max(earlyEnd + 2, ...recent.map((g) => Math.ceil((powers.get(g)?.end ?? 0) / 60000))))
    const W = 100
    $: px = (ms) => (ms / 60000 / span) * W

    const itemName = (id) => catalog?.finishedById.get(id)?.name ?? `Item ${id}`
    function describe(s) {
        const parts = []
        if (s.levelDiff) parts.push(`${s.levelDiff > 0 ? "+" : "−"}${Math.abs(s.levelDiff)} level${Math.abs(s.levelDiff) > 1 ? "s" : ""}`)
        if (s.itemDiff) parts.push(`${s.itemDiff > 0 ? "+" : "−"}${Math.abs(s.itemDiff)} item${Math.abs(s.itemDiff) > 1 ? "s" : ""}`)
        if (!parts.length && s.spentDiff != null && Math.abs(s.spentDiff) >= SPENT_EDGE) {
            parts.push(`${s.spentDiff > 0 ? "+" : "−"}${Math.abs(s.spentDiff)} gold in items`)
        }
        return `${clock(s.from)}–${clock(s.to)} ${WORDS[s.state]}${parts.length ? ` (${parts.join(", ")})` : ""}`
    }
</script>

{#if !laned.length}
    <div class="empty">
        <div class="empty-icon"><Swords size={28} strokeWidth={1.5} aria-hidden="true" /></div>
        <div class="empty-title">No known lane opponent</div>
        <p>No games with a known lane opponent match these filters. Press <b>Import recent games</b> to read
            timelines from the client's match history.</p>
    </div>
{:else}
    <p class="muted small lead">
        Compared with your lane opponent{position === "BOTTOM" ? " (the enemy ADC)" : ""}, from the game's
        timeline. <b>Stronger</b>: at least even on level and finished items and ahead on one of them, or
        even on both with {SPENT_EDGE} more gold spent on items (a big component). <b>Weaker</b> is the
        reverse; anything else, like a level up but an item down, counts as even.
        {#if position !== "BOTTOM"}Set Position to Bottom to compare with the enemy ADC only.{/if}
        {#if !catalog}The item list couldn't be loaded, so finished items aren't compared.{/if}
    </p>

    <div class="tiles">
        <div class="tile">
            <span class="tile-label">Stronger before {earlyEnd}</span>
            <span class="tile-value">{share(part(early, "ahead"))}</span>
            <span class="tile-sub">of the time · weaker {share(part(early, "behind"))}</span>
        </div>
        <div class="tile">
            <span class="tile-label">Level 2 first</span>
            <span class="tile-value">{share(race(lv2))}</span>
            <span class="tile-sub">median {clock(median(lv2.map((p) => p[0])))} vs {clock(median(lv2.map((p) => p[1])))}</span>
        </div>
        <div class="tile">
            <span class="tile-label">Level 6 first</span>
            <span class="tile-value">{share(race(lv6))}</span>
            <span class="tile-sub">median {clock(median(lv6.map((p) => p[0])))} vs {clock(median(lv6.map((p) => p[1])))}</span>
        </div>
        {#if catalog}
            <div class="tile">
                <span class="tile-label">First item first</span>
                <span class="tile-value">{share(race(item1))}</span>
                <span class="tile-sub">median {clock(median(item1Done.map((p) => p[0])))} vs {clock(median(item1Done.map((p) => p[1])))}</span>
            </div>
        {/if}
        <div class="tile">
            <span class="tile-label">Weaker at first death</span>
            <span class="tile-value">{deathCount("behind")} of {deathsAt.length}</span>
            <span class="tile-sub">stronger in {deathCount("ahead")} · even in {deathCount("even")}</span>
        </div>
    </div>

    <section class="section">
        <div class="section-head"><h3>When you're stronger</h3></div>
        <p class="muted small">
            Share of games where you were stronger, or weaker, than your opponent at each minute, out of
            the games that lasted that long ({laned.length} game{laned.length === 1 ? "" : "s"}).
        </p>
        <LineChart series={curveSeries} yDomain={[0, 1]} yTicks={() => [0, 0.25, 0.5, 0.75, 1]}
                   yFormat={(v) => `${Math.round(v * 100)}%`}
                   xLabel={(i) => `${i}`}
                   tooltipTitle={(i) => `Minute ${i} · ${sc.games[i]} game${sc.games[i] === 1 ? "" : "s"}`} />
    </section>

    <section class="section">
        <div class="section-head"><h3>Game by game</h3></div>
        <div class="legend small">
            {#each Object.entries(WORDS) as [k, w]}
                <span><i class="swatch" style="background:{COLORS[k]}"></i>{w}</span>
            {/each}
            <span><i class="tick mine"></i>Your finished item</span>
            <span><i class="tick theirs"></i>Theirs</span>
            <span><i class="death"></i>Your first death</span>
            <span><i class="cut-key"></i>End of early game ({earlyEnd}:00)</span>
            <span class="muted">Hover a stretch for levels and items.</span>
        </div>
        <div class="table-wrap">
            <table class="table">
                <thead>
                <tr>
                    <th>Date</th><th>Matchup</th><th>Result</th>
                    <th><div class="strip-head"><span>0:00</span><span>{span}:00</span></div></th>
                    <th class="num">Lvl 2</th><th class="num">1st item</th><th>At first death</th>
                    <th><span class="sr-only">Actions</span></th>
                </tr>
                </thead>
                <tbody>
                {#each recent as g (g.gameId)}
                    {@const p = powers.get(g)}
                    {@const f = firstDeath(g)}
                    {@const atDeath = f ? stateAt(p, f.tMs)?.state : null}
                    <tr>
                        <td class="muted">{date(g.playedAt)}</td>
                        <td>
                            {champ(g.me.championId)}
                            {#if g.opponent}<span class="muted"> vs {champ(g.opponent.championId)}</span>{/if}
                        </td>
                        <td><span class="result" class:win-text={g.win} class:loss-text={!g.win}>{g.win ? "Win" : "Loss"}</span></td>
                        <td class="strip-cell">
                            <svg viewBox="0 0 {W} 16" preserveAspectRatio="none" class="strip">
                                {#each p.stretches as s}
                                    {#if s.from < span * 60000}
                                        <rect x={px(s.from)} y="4" height="8" fill={COLORS[s.state]}
                                              width={Math.max(0.2, px(Math.min(s.to, span * 60000)) - px(s.from))}>
                                            <title>{describe(s)}</title>
                                        </rect>
                                    {/if}
                                {/each}
                                <line x1={px(earlyEnd * 60000)} x2={px(earlyEnd * 60000)} y1="0" y2="16" class="cut" />
                                {#each p.items.me as it}
                                    <rect x={px(it.tMs) - 0.25} y="0" width="0.5" height="4" class="mine">
                                        <title>You: {itemName(it.id)} {clock(it.tMs)}</title>
                                    </rect>
                                {/each}
                                {#each p.items.opp as it}
                                    <rect x={px(it.tMs) - 0.25} y="12" width="0.5" height="4" class="theirs">
                                        <title>Them: {itemName(it.id)} {clock(it.tMs)}</title>
                                    </rect>
                                {/each}
                                {#if f && f.tMs < span * 60000}
                                    <rect x={px(f.tMs) - 0.3} y="0" width="0.6" height="16" class="death">
                                        <title>First death {clock(f.tMs)} ({f.kind})</title>
                                    </rect>
                                {/if}
                            </svg>
                        </td>
                        <td class="num">
                            {#if p.exactLevels && (p.level[2].me != null || p.level[2].opp != null)}
                                <span class:pos={p.level[2].me != null && (p.level[2].opp == null || p.level[2].me < p.level[2].opp)}>
                                    {clock(p.level[2].me)}</span>
                                <span class="muted"> / {clock(p.level[2].opp)}</span>
                            {:else}–{/if}
                        </td>
                        <td class="num">
                            {#if p.items.me[0] || p.items.opp[0]}
                                {#if p.items.me[0] && catalog}
                                    <img class="icon" src={itemIconUrl(catalog.version, p.items.me[0].id)}
                                         alt="" title={itemName(p.items.me[0].id)} />
                                {/if}
                                {clock(p.items.me[0]?.tMs)}<span class="muted"> / {clock(p.items.opp[0]?.tMs)}</span>
                            {:else}–{/if}
                        </td>
                        <td>
                            {#if atDeath}
                                <span class="chip state"><i class="swatch" style="background:{COLORS[atDeath]}"></i>{WORDS[atDeath]}</span>
                                <span class="muted">{clock(f?.tMs)}</span>
                            {:else}–{/if}
                        </td>
                        <td class="action"><ReviewButton gameId={g.gameId} /></td>
                    </tr>
                {/each}
                </tbody>
            </table>
        </div>
        <p class="muted small">
            Lvl 2 and 1st item: yours / theirs. Levels to the second need the client's level-up events;
            where it has none, levels come from the minute frames and Lvl 2 is left out.
        </p>
    </section>
{/if}

<style>
    .lead,
    .section > p {
        margin: 0;
    }
    .tiles {
        grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    }
    .legend {
        display: flex;
        flex-wrap: wrap;
        gap: var(--sp-1) var(--sp-4);
        align-items: center;
        color: var(--text);
    }
    .legend span {
        display: inline-flex;
        align-items: center;
        gap: 6px;
    }
    .swatch {
        width: 14px;
        height: 8px;
        border-radius: 2px;
        display: inline-block;
    }
    .state .swatch {
        width: 8px;
    }
    .tick {
        width: 3px;
        height: 10px;
        display: inline-block;
    }
    .death {
        width: 3px;
        height: 14px;
        display: inline-block;
        background: var(--text);
    }
    .tick.mine,
    rect.mine {
        background: var(--text);
        fill: var(--text);
    }
    .tick.theirs,
    rect.theirs {
        background: var(--text-muted);
        fill: var(--text-muted);
    }
    rect.death {
        fill: var(--text);
    }
    .cut {
        stroke: var(--text-muted);
        stroke-width: 0.3;
        stroke-dasharray: 1 1;
        vector-effect: non-scaling-stroke;
    }
    .table-wrap {
        overflow-x: auto;
    }
    .table td {
        white-space: nowrap;
    }
    .result {
        font-weight: 600;
    }
    .strip-cell {
        width: 42%;
        min-width: 260px;
    }
    .strip {
        width: 100%;
        height: 18px;
        display: block;
    }
    .cut-key {
        width: 0;
        height: 12px;
        border-left: 1px dashed var(--text-muted);
        display: inline-block;
    }
    .strip-head {
        display: flex;
        justify-content: space-between;
    }
    .icon {
        width: 18px;
        height: 18px;
        border-radius: 2px;
        vertical-align: middle;
        margin-right: var(--sp-1);
    }
    .state {
        margin-right: var(--sp-1);
    }
    .pos {
        font-weight: 600;
    }
</style>
