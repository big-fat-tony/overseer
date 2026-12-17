<script>
    // One-axis line chart over game index, with a crosshair tooltip.
    // series: [{ name, color, values: (number|null)[], kind: "line" | "dashed" | "dots" }]

    /** @type {{ name: string, color: string, values: (number|null)[], kind?: string }[]} */
    export let series = []
    export let height = 220
    export let yFormat = (v) => (Math.round(v * 10) / 10).toString()
    /** (min, max) => tick values; defaults to round numbers.
     *  @type {((lo: number, hi: number) => number[]) | null} */
    export let yTicks = null
    /** Fixed [min, max]; otherwise fitted to the data.
     *  @type {number[] | null} */
    export let yDomain = null
    export let zeroLine = false
    export let left = 48
    /** index => x-axis tick text */
    export let xLabel = (/** @type {number} */ i) => String(i + 1)
    /** index => heading for the tooltip */
    export let tooltipTitle = (/** @type {number} */ i) => `Game ${i + 1}`

    const right = 14
    const top = 10
    const bottom = 26

    let width = 600
    /** @type {number | null} */
    let hover = null

    $: n = Math.max(0, ...series.map((s) => s.values.length))
    $: known = series.flatMap((s) => s.values.filter((v) => v != null && Number.isFinite(v)))
    $: domain = fitDomain(known, yDomain, zeroLine)
    $: plotW = Math.max(10, width - left - right)
    $: plotH = height - top - bottom
    $: x = (i) => left + (n <= 1 ? plotW / 2 : (i / (n - 1)) * plotW)
    $: y = (v) => top + plotH - ((v - domain[0]) / (domain[1] - domain[0] || 1)) * plotH
    $: ticks = (yTicks ?? niceTicks)(domain[0], domain[1]).filter((t) => t >= domain[0] && t <= domain[1])
    $: xTicks = indexTicks(n)

    function fitDomain(values, fixed, zero) {
        if (fixed) return fixed
        if (!values.length) return [0, 1]
        let lo = Math.min(...values)
        let hi = Math.max(...values)
        if (zero) {
            lo = Math.min(lo, 0)
            hi = Math.max(hi, 0)
        }
        if (lo === hi) {
            lo -= 1
            hi += 1
        }
        const pad = (hi - lo) * 0.08
        return [lo - pad, hi + pad]
    }

    function niceTicks(lo, hi, count = 5) {
        const raw = (hi - lo) / count
        const mag = 10 ** Math.floor(Math.log10(raw))
        const step = [1, 2, 2.5, 5, 10].map((m) => m * mag).find((s) => s >= raw) ?? raw
        const out = []
        for (let v = Math.ceil(lo / step) * step; v <= hi + 1e-9; v += step) out.push(Number(v.toFixed(10)))
        return out
    }

    function indexTicks(count) {
        if (count <= 1) return count ? [0] : []
        const step = Math.max(1, Math.ceil(count / 8))
        const out = []
        for (let i = 0; i < count; i += step) out.push(i)
        if (out[out.length - 1] !== count - 1 && count - 1 - out[out.length - 1] >= step / 2) out.push(count - 1)
        return out
    }

    // Scales are passed in so the template re-runs this when they change.
    function path(values, x, y) {
        let d = ""
        let pen = false
        values.forEach((v, i) => {
            if (v == null || !Number.isFinite(v)) {
                pen = false
                return
            }
            d += `${pen ? "L" : "M"}${x(i).toFixed(1)},${y(v).toFixed(1)}`
            pen = true
        })
        return d
    }

    function onMove(e) {
        if (!n) return
        const rect = e.currentTarget.getBoundingClientRect()
        const px = e.clientX - rect.left
        const i = n <= 1 ? 0 : Math.round(((px - left) / plotW) * (n - 1))
        hover = Math.max(0, Math.min(n - 1, i))
    }

    $: tipLeft = hover == null ? 0 : x(hover)
    $: tipFlip = tipLeft > width * 0.6
</script>

<div class="chart" bind:clientWidth={width}>
    {#if series.length > 1}
        <div class="legend">
            {#each series as s}
                <span class="key">
                    <svg width="18" height="10" aria-hidden="true">
                        {#if s.kind === "dots"}
                            <circle cx="9" cy="5" r="4" fill={s.color} />
                        {:else}
                            <line x1="1" y1="5" x2="17" y2="5" stroke={s.color} stroke-width="2"
                                  stroke-dasharray={s.kind === "dashed" ? "4 3" : null} stroke-linecap="round" />
                        {/if}
                    </svg>
                    {s.name}
                </span>
            {/each}
        </div>
    {/if}

    <svg {width} {height} role="img" aria-label={series.map((s) => s.name).join(", ")}
         on:mousemove={onMove} on:mouseleave={() => (hover = null)}>
        {#each ticks as t}
            <line class="gridline" x1={left} x2={left + plotW} y1={y(t)} y2={y(t)} />
            <text class="tick" x={left - 8} y={y(t)} text-anchor="end" dominant-baseline="middle">{yFormat(t)}</text>
        {/each}
        {#if zeroLine && domain[0] < 0 && domain[1] > 0}
            <line class="zero" x1={left} x2={left + plotW} y1={y(0)} y2={y(0)} />
        {/if}
        {#each xTicks as i}
            <text class="tick" x={x(i)} y={height - 8} text-anchor="middle">{xLabel(i)}</text>
        {/each}

        {#each series as s}
            {#if s.kind === "dots"}
                {#each s.values as v, i}
                    {#if v != null && Number.isFinite(v)}
                        <circle cx={x(i)} cy={y(v)} r="4" fill={s.color} class="pt" opacity={n > 60 ? 0.55 : 0.8} />
                    {/if}
                {/each}
            {:else}
                <path d={path(s.values, x, y)} fill="none" stroke={s.color} stroke-width="2"
                      stroke-linejoin="round" stroke-linecap="round"
                      stroke-dasharray={s.kind === "dashed" ? "6 4" : null} />
            {/if}
        {/each}

        {#if hover != null}
            <line class="cross" x1={x(hover)} x2={x(hover)} y1={top} y2={top + plotH} />
            {#each series as s}
                {#if s.values[hover] != null && Number.isFinite(s.values[hover])}
                    <circle cx={x(hover)} cy={y(s.values[hover])} r="5" fill={s.color} class="pt" />
                {/if}
            {/each}
        {/if}
    </svg>

    {#if hover != null}
        <div class="tip" style="left:{tipLeft}px; top:{top}px" class:flip={tipFlip}>
            <div class="tip-title">{tooltipTitle(hover)}</div>
            {#each series as s}
                {#if s.values[hover] != null && Number.isFinite(s.values[hover])}
                    <div class="tip-row">
                        <span class="swatch" style="background:{s.color}"></span>
                        <span class="tip-name">{s.name}</span>
                        <span class="tip-value">{yFormat(s.values[hover])}</span>
                    </div>
                {/if}
            {/each}
        </div>
    {/if}
</div>

<style>
    .chart {
        position: relative;
        width: 100%;
    }

    svg {
        display: block;
        overflow: visible;
    }

    .legend {
        display: flex;
        flex-wrap: wrap;
        gap: var(--sp-1) var(--sp-4);
        font-size: var(--fs-sm);
        color: var(--text-muted);
        margin-bottom: var(--sp-2);
    }

    .key {
        display: inline-flex;
        align-items: center;
        gap: 6px;
    }

    .gridline {
        stroke: var(--border);
        stroke-width: 1;
    }

    .zero {
        stroke: var(--border-strong);
        stroke-width: 1.5;
    }

    .tick {
        fill: var(--text-muted);
        font-family: var(--font-ui);
        font-size: var(--fs-micro);
        font-variant-numeric: tabular-nums;
    }

    .pt {
        stroke: var(--bg);
        stroke-width: 2;
    }

    .cross {
        stroke: var(--text-muted);
        stroke-width: 1;
        stroke-dasharray: 3 3;
    }

    .tip {
        position: absolute;
        transform: translateX(12px);
        pointer-events: none;
        background: var(--surface-3);
        border: 1px solid var(--border-strong);
        border-radius: var(--radius);
        padding: var(--sp-2) var(--sp-3);
        font-size: var(--fs-sm);
        min-width: 160px;
        box-shadow: var(--shadow);
        z-index: 2;
    }

    .tip.flip {
        transform: translateX(calc(-100% - 12px));
    }

    .tip-title {
        color: var(--text);
        font-weight: 600;
        margin-bottom: var(--sp-1);
        white-space: nowrap;
    }

    .tip-row {
        display: flex;
        align-items: center;
        gap: 6px;
        color: var(--text-muted);
    }

    .swatch {
        width: 8px;
        height: 8px;
        border-radius: 2px;
        flex: none;
    }

    .tip-name {
        flex: 1;
    }

    .tip-value {
        color: var(--text);
        font-variant-numeric: tabular-nums;
        white-space: nowrap;
    }
</style>
