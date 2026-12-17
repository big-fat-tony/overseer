<script>
    // Where you die (or kill): a heat layer and each event as a dot on Summoner's Rift, with
    // the areas where it happens most.
    import { mapPoints, zoneCounts, heatGrid, toImage, PHASES, ZONES } from "$lib/stats/heatmap.js"
    import { date, clock } from "$lib/stats/format.js"

    /** @type {any[]} games with a timeline */
    export let games = []
    export let champ = (/** @type {number} */ id) => `#${id}`
    /** Data Dragon version, for the map picture */
    export let version = null
    export let earlyEnd = 14
    export let midEnd = 25

    const KINDS = { death: "Deaths", kill: "Kills", assist: "Assists" }
    const FIGHTS = { all: "Any fight", solo: "1 v 1", group: "3+ enemies" }
    const PHASE_COLOURS = { early: "#f2c94c", mid: "#f2994a", late: "#eb5757" }
    const SIZE = 520

    let kind = "death"
    let phase = "all"
    let fight = "all"
    let showDots = true
    /** @type {{ p: any, u: number, v: number } | null} */
    let hover = null

    $: points = mapPoints(games, { kind, phase, fight: kind === "death" ? fight : "all", earlyEnd, midEnd })
    $: zones = zoneCounts(points)
    $: grid = heatGrid(points, 26)
    $: perGame = games.length ? points.length / games.length : 0
    $: mapUrl = version ? `https://ddragon.leagueoflegends.com/cdn/${version}/img/map/map11.png` : null
    $: heatColour = kind === "death" ? "235, 87, 87" : "39, 174, 96"

    const tip = (p) =>
        `${date(p.game.playedAt)} · ${champ(p.game.me.championId)} · ${p.game.win ? "Win" : "Loss"} · ${clock(p.tMs)}` +
        (kind === "death" ? ` · ${p.participants} enem${p.participants === 1 ? "y" : "ies"}` : "")
</script>

<div class="map-tab">
    <div class="controls">
        <div class="segmented">
            {#each Object.entries(KINDS) as [k, label]}
                <button class:active={kind === k} aria-pressed={kind === k} on:click={() => (kind = k)}>{label}</button>
            {/each}
        </div>
        <div class="segmented">
            {#each Object.entries(PHASES) as [k, label]}
                <button class:active={phase === k} aria-pressed={phase === k} on:click={() => (phase = k)}>{label}</button>
            {/each}
        </div>
        {#if kind === "death"}
            <div class="segmented">
                {#each Object.entries(FIGHTS) as [k, label]}
                    <button class:active={fight === k} aria-pressed={fight === k} on:click={() => (fight = k)}>{label}</button>
                {/each}
            </div>
        {/if}
        <label class="check small"><input type="checkbox" bind:checked={showDots} /> Dots</label>
    </div>

    <div class="layout">
        <div class="map" style="width:{SIZE}px;height:{SIZE}px">
            {#if mapUrl}
                <img src={mapUrl} alt="Summoner's Rift" width={SIZE} height={SIZE} />
            {:else}
                <div class="no-map"></div>
            {/if}
            <svg width={SIZE} height={SIZE} role="img" aria-label="{KINDS[kind]} on the map">
                <defs>
                    <filter id="blur" x="-50%" y="-50%" width="200%" height="200%">
                        <feGaussianBlur stdDeviation="9" />
                    </filter>
                </defs>
                <g filter="url(#blur)">
                    {#each grid.cells as c}
                        <circle cx={c.cx * SIZE} cy={c.cy * SIZE} r={SIZE / 26}
                                fill="rgba({heatColour}, {0.25 + 0.65 * (c.n / grid.max)})" />
                    {/each}
                </g>
                {#if showDots}
                    {#each points as p}
                        {@const [u, v] = toImage(p.x, p.y)}
                        <circle class="pt" cx={u * SIZE} cy={v * SIZE} r="4"
                                fill={PHASE_COLOURS[p.phase]}
                                on:mouseenter={() => (hover = { p, u, v })}
                                on:mouseleave={() => (hover = null)} />
                    {/each}
                {/if}
            </svg>
            {#if hover}
                <div class="tip" style="left:{hover.u * SIZE + 10}px;top:{hover.v * SIZE + 10}px">{tip(hover.p)}</div>
            {/if}
        </div>

        <div class="side">
            <div class="tile">
                <span class="tile-label">{KINDS[kind]}</span>
                <span class="tile-value">{points.length}</span>
                <span class="tile-sub">{perGame.toFixed(1)} per game over {games.length} games</span>
            </div>
            {#if points.length}
                <h3>Where</h3>
                <ul class="zones">
                    {#each zones as [z, n]}
                        <li>
                            <span>{ZONES[z]}</span>
                            <span class="bar"><span style="width:{(n / zones[0][1]) * 100}%; background: rgb({heatColour})"></span></span>
                            <span class="share">{Math.round((n / points.length) * 100)}%</span>
                        </li>
                    {/each}
                </ul>
                <p class="muted small note">Areas are rough and the same for both sides: the timeline does not say which team you were on.</p>
            {/if}
            {#if showDots}
                <div class="legend muted small">
                    {#each Object.entries(PHASE_COLOURS) as [k, c]}
                        <span><i style="background:{c}"></i>{PHASES[k]}</span>
                    {/each}
                </div>
            {/if}
        </div>
    </div>
</div>

<style>
    .controls {
        display: flex;
        flex-wrap: wrap;
        gap: var(--sp-2) var(--sp-4);
        align-items: center;
        margin-bottom: var(--sp-4);
    }
    .layout {
        display: flex;
        flex-wrap: wrap;
        gap: var(--sp-5);
        align-items: flex-start;
    }
    .map {
        position: relative;
        border-radius: var(--radius);
        border: 1px solid var(--border);
        overflow: hidden;
        background: var(--surface-2);
        flex: none;
    }
    .map img,
    .map svg,
    .no-map {
        position: absolute;
        inset: 0;
    }
    .map img {
        filter: saturate(0.6) brightness(0.75);
    }
    .pt {
        stroke: rgba(0, 0, 0, 0.6);
        stroke-width: 1;
        cursor: default;
    }
    .pt:hover {
        r: 6;
    }
    /* over the map picture: translucent is allowed over art */
    .tip {
        position: absolute;
        background: var(--surface-translucent);
        border: 1px solid var(--border-strong);
        color: var(--text);
        font-size: var(--fs-sm);
        padding: var(--sp-1) var(--sp-2);
        border-radius: var(--radius-sm);
        box-shadow: var(--shadow);
        white-space: nowrap;
        pointer-events: none;
    }
    .side {
        flex: 1;
        min-width: 220px;
        display: flex;
        flex-direction: column;
        gap: var(--sp-3);
    }
    h3 {
        margin-top: var(--sp-2);
    }
    .zones {
        list-style: none;
        margin: 0;
        padding: 0;
        display: flex;
        flex-direction: column;
        gap: var(--sp-2);
    }
    .zones li {
        display: grid;
        grid-template-columns: 80px 1fr 40px;
        gap: var(--sp-2);
        align-items: center;
        font-size: var(--fs-sm);
    }
    .zones .bar {
        height: 8px;
        background: var(--surface-3);
        border-radius: 2px;
        overflow: hidden;
    }
    .zones .bar span {
        display: block;
        height: 100%;
    }
    .share {
        text-align: right;
        font-variant-numeric: tabular-nums;
    }
    .note {
        margin: 0;
    }
    .legend {
        display: flex;
        gap: var(--sp-3);
    }
    .legend i {
        display: inline-block;
        width: 8px;
        height: 8px;
        border-radius: 50%;
        margin-right: var(--sp-1);
    }
</style>
