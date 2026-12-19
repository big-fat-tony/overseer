<script>
    // Champion pool for one role: one card per pool champion with your record on it, and for
    // bottom how the pool covers the three kinds of support (engage, enchanter, other).
    import PageHead from "$lib/components/PageHead.svelte"
    import RolePicker from "$lib/components/RolePicker.svelte"
    import { splashUrl } from "$lib/championArt.js"
    import { TRADE_STYLE } from "$lib/pool/trade.js"
    import { loadPool, gamesOn, recordOf, championSlug, pct, poolRole } from "$lib/pool/pool.js"
    import { pillarCoverage, pickWhenUnknown, worstCase, tierOf, COVERED } from "$lib/pool/ratings.js"
    import { Users, Swords, Trophy, TriangleAlert, ArrowRight, Info, ChevronRight, SlidersHorizontal } from "@lucide/svelte"

    /** @type {Awaited<ReturnType<typeof loadPool>> | null} */
    let data = null

    let role = $poolRole
    $: poolRole.set(role)
    $: load(role)

    async function load(/** @type {string} */ r) {
        data = null
        const d = await loadPool({ role: r })
        if (r === role) data = d
    }
    $: bottom = role === "bottom"

    $: pool = data?.pool ?? []
    $: cards = data ? cardsOf(data) : []

    function cardsOf(/** @type {NonNullable<typeof data>} */ d) {
        return d.pool.map((/** @type {string} */ name) => ({ name, record: recordOf(gamesOn(d.records, d.names, name)) }))
    }
    $: grid = data ? pillarCoverage(pool, data.ratings) : []
    $: gaps = grid.filter((p) => p.gap).length
    $: unknown = data ? pickWhenUnknown(pool, data.ratings) : null
    $: worst = data ? pool.map((/** @type {string} */ champion) => ({ champion, ...worstCase(data?.ratings[champion]) })) : []
    const rated = (/** @type {number | null} */ v) => (v == null ? "–" : `${tierOf(v)} ${v}`)
</script>

<div class="page">
    <PageHead icon={Users} title="Champion pool"
              sub="Your picks for a role: how you do on each, and its skins and setup." />

    <RolePicker bind:role />

    {#if !data}
        <div class="cards">
            {#each [0, 1, 2] as _}<div class="skeleton" style="height: 168px"></div>{/each}
        </div>
    {:else if !pool.length}
        <div class="empty">
            <div class="empty-icon"><Users size={28} strokeWidth={1.5} /></div>
            <div class="empty-title">No champion pool yet</div>
            <p>Add your {role} picks to Pick &amp; ban, or play a few games as {role} with Match Stats on.</p>
            <a class="btn btn-primary" href="/features/AutoPickBan/{role}"><Swords size={16} aria-hidden="true" />Open <span class="cap">{role}</span> picks</a>
        </div>
    {:else}
        <section class="section">
            <div class="section-head">
                <h3>Champions</h3>
                <a class="link" href="/features/AutoPickBan/{role}">
                    {data.poolSource === "picks" ? "Edit picks" : "Set picks"} <ArrowRight size={14} aria-hidden="true" />
                </a>
            </div>
            {#if data.poolSource === "played"}
                <p class="hint">
                    <Info size={14} aria-hidden="true" />
                    <span>Your {role} pick list is empty, so these are the champions you've played most as {role}.</span>
                </p>
            {/if}
            <div class="cards">
                {#each cards as c (c.name)}
                    <a class="hero pool-card" href="/pool/{championSlug(c.name)}">
                        <div class="hero-art" style="background-image: url({splashUrl(c.name)})"></div>
                        <div class="hero-shade"></div>
                        <div class="hero-body">
                            <div class="card-top">
                                <span class="hero-title name">{c.name}</span>
                                <ChevronRight size={18} strokeWidth={1.75} aria-hidden="true" class="go" />
                            </div>
                            {#if TRADE_STYLE[c.name]}
                                <div class="cluster"><span class="chip">{TRADE_STYLE[c.name]}</span></div>
                            {/if}
                            {#if c.record.games}
                                <div class="stat">
                                    <span class="record"><b class="w">{c.record.wins}</b>W <b class="l">{c.record.losses}</b>L</span>
                                    <span class="muted rate">{pct(c.record.winRate)} win rate</span>
                                </div>
                            {:else}
                                <span class="muted small">No games in Match Stats yet</span>
                            {/if}
                        </div>
                    </a>
                {/each}
            </div>
        </section>

        {#if bottom}
        <section class="section">
            <div class="section-head">
                <h3>Support coverage</h3>
                <span class="muted small">
                    {#if gaps}<span class="gap-count"><TriangleAlert size={14} aria-hidden="true" />{gaps} gap{gaps === 1 ? "" : "s"}</span>{:else}Every kind of support covered{/if}
                </span>
            </div>
            <p class="hint">
                <SlidersHorizontal size={14} aria-hidden="true" />
                <span>
                    Rating with each kind of support; a gap has nobody at B ({COVERED}) or better.
                    {#if data.edited.length}{data.edited.length} edited, the rest{:else}All{/if}
                    {data.hasDefaults ? "from the built-in ratings" : "unrated (built-in ratings didn't load)"}.
                    Edit them on <a href="/features/AutoPickBan/{role}">bottom picks</a>.
                </span>
            </p>
            <div class="table-wrap">
                <table class="table coverage">
                    <thead>
                        <tr>
                            <th>Our support</th>
                            {#each pool as name}<th class="num">{name}</th>{/each}
                            <th>Picked</th>
                        </tr>
                    </thead>
                    <tbody>
                        {#each grid as pillar (pillar.key)}
                            <tr class:gap={pillar.gap}>
                                <td>
                                    <span class="lane-label">{pillar.label}</span>
                                    <span class="muted small">{pillar.hint}</span>
                                </td>
                                {#each pillar.scores as s}
                                    {@const best = s.champion === pillar.best}
                                    <td class="num" class:best class:low={s.value < COVERED}>
                                        {#if best}<Trophy size={14} aria-label="Picked" />{/if}{rated(s.value)}
                                    </td>
                                {/each}
                                <td>
                                    {#if pillar.gap}
                                        <span class="badge warn"><TriangleAlert size={12} aria-hidden="true" />Gap</span>
                                        <span class="muted small">{pillar.best} at {rated(pillar.value)}</span>
                                    {:else}
                                        {pillar.best}
                                    {/if}
                                </td>
                            </tr>
                        {/each}
                        <tr class="unknown">
                            <td>
                                <span class="lane-label">Unknown</span>
                                <span class="muted small">best worst case</span>
                            </td>
                            {#each worst as w}
                                {@const best = w.champion === unknown?.champion}
                                <td class="num" class:best class:low={w.value < COVERED}>
                                    {#if best}<Trophy size={14} aria-label="Picked" />{/if}{rated(w.value)}
                                </td>
                            {/each}
                            <td>{unknown?.champion ?? "–"}</td>
                        </tr>
                    </tbody>
                </table>
            </div>
        </section>
        {/if}
    {/if}
</div>

<style>
    .cards {
        display: grid;
        grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
        gap: var(--sp-4);
    }

    .pool-card {
        display: block;
        color: var(--text);
        min-height: 168px;
        transition: border-color var(--dur-fast) var(--ease);
    }

    .pool-card:hover {
        border-color: var(--border-strong);
        text-decoration: none;
        color: var(--text);
    }

    .pool-card:focus-visible {
        outline: 2px solid var(--focus);
        outline-offset: 2px;
    }

    .pool-card .hero-body {
        padding: var(--sp-5);
        gap: var(--sp-2);
    }

    .card-top {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
        gap: var(--sp-2);
    }

    .name {
        font-size: var(--fs-h1);
    }

    .card-top :global(.go) {
        color: var(--text-muted);
        flex-shrink: 0;
    }

    .stat {
        display: flex;
        align-items: baseline;
        gap: var(--sp-3);
        margin-top: auto;
    }

    .rate {
        font-size: var(--fs-sm);
        font-weight: 600;
    }

    .small {
        font-size: var(--fs-sm);
    }

    .hint {
        margin: 0;
    }

    .cap {
        text-transform: capitalize;
    }

    .gap-count {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        color: var(--warn);
    }

    .table-wrap {
        overflow-x: auto;
    }

    .lane-label {
        display: block;
        font-weight: 600;
    }

    .coverage td.num {
        font-weight: 600;
        white-space: nowrap;
    }

    .coverage td.best {
        background: var(--win-soft);
    }

    .coverage td.best :global(svg) {
        vertical-align: -2px;
        margin-right: 6px;
    }

    .coverage td.low {
        color: var(--text-muted);
    }

    .coverage tr.unknown td {
        border-top: 1px solid var(--border-strong);
    }

    .coverage tr.gap td:first-child {
        box-shadow: inset 3px 0 0 var(--warn);
    }
</style>
