<script>
    // Champion pool: one card per pool champion with your record on it, and how the pool covers
    // the four lane types.
    import { onMount } from "svelte"
    import PageHead from "$lib/components/PageHead.svelte"
    import { splashUrl } from "$lib/championArt.js"
    import { TRADE_STYLE } from "$lib/pool/lanes.js"
    import { loadPool, gamesOn, recordOf, coverage, championSlug, pct, signed, POOL_ROLE } from "$lib/pool/pool.js"
    import { Users, Swords, Trophy, TriangleAlert, ArrowRight, Info, ChevronRight, SlidersHorizontal } from "@lucide/svelte"

    /** @type {Awaited<ReturnType<typeof loadPool>> | null} */
    let data = null

    onMount(async () => {
        data = await loadPool()
    })

    $: pool = data?.pool ?? []
    $: cards = data ? cardsOf(data) : []

    function cardsOf(/** @type {NonNullable<typeof data>} */ d) {
        return d.pool.map((/** @type {string} */ name) => ({ name, record: recordOf(gamesOn(d.records, d.names, name)) }))
    }
    $: grid = data ? coverage(pool, data.laneScores) : []
    $: gaps = grid.filter((l) => l.gap).length
</script>

<div class="page">
    <PageHead icon={Users} title="Champion pool"
              sub="Your bot lane picks: how you do on each and which lanes they cover." />

    {#if !data}
        <div class="cards">
            {#each [0, 1, 2] as _}<div class="skeleton" style="height: 168px"></div>{/each}
        </div>
    {:else if !pool.length}
        <div class="empty">
            <div class="empty-icon"><Users size={28} strokeWidth={1.5} /></div>
            <div class="empty-title">No champion pool yet</div>
            <p>Add your bot lane picks to Pick &amp; ban, or play a few games as bottom with Match Stats on.</p>
            <a class="btn btn-primary" href="/features/AutoPickBan/{POOL_ROLE}"><Swords size={16} aria-hidden="true" />Open bottom picks</a>
        </div>
    {:else}
        <section class="section">
            <div class="section-head">
                <h3>Champions</h3>
                <a class="link" href="/features/AutoPickBan/{POOL_ROLE}">
                    {data.poolSource === "picks" ? "Bottom picks" : "Set bottom picks"} <ArrowRight size={14} aria-hidden="true" />
                </a>
            </div>
            {#if data.poolSource === "played"}
                <p class="hint">
                    <Info size={14} aria-hidden="true" />
                    <span>Your bottom pick list is empty, so these are the champions you've played most as bottom.</span>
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

        <section class="section">
            <div class="section-head">
                <h3>Lane coverage</h3>
                <span class="muted small">
                    {#if gaps}<span class="gap-count"><TriangleAlert size={14} aria-hidden="true" />{gaps} gap{gaps === 1 ? "" : "s"}</span>{:else}Every lane type covered{/if}
                </span>
            </div>
            <p class="hint">
                <SlidersHorizontal size={14} aria-hidden="true" />
                <span>
                    Lane scores from
                    {#if data.laneSource === "settings"}your draft conditions{:else}the built-in draft conditions{/if}
                    (our support vs theirs). Edit them on <a href="/features/AutoPickBan/{POOL_ROLE}">bottom picks</a>.
                </span>
            </p>
            <div class="table-wrap">
                <table class="table coverage">
                    <thead>
                        <tr>
                            <th>Lane type</th>
                            {#each pool as name}<th class="num">{name}</th>{/each}
                            <th>Best pick</th>
                        </tr>
                    </thead>
                    <tbody>
                        {#each grid as lane (lane.key)}
                            <tr class:gap={lane.gap}>
                                <td>
                                    <span class="lane-label">{lane.label}</span>
                                    <span class="muted small">{lane.hint}</span>
                                </td>
                                {#each lane.scores as s}
                                    {@const best = lane.best.includes(s.champion)}
                                    <td class="num" class:pos={s.value > 0} class:neg={s.value < 0} class:best>
                                        {#if best}<Trophy size={14} aria-label="Best" />{/if}{signed(s.value)}
                                    </td>
                                {/each}
                                <td>
                                    {#if lane.gap}
                                        <span class="badge warn"><TriangleAlert size={12} aria-hidden="true" />Gap</span>
                                    {:else}
                                        {lane.best.join(", ")}
                                    {/if}
                                </td>
                            </tr>
                        {/each}
                    </tbody>
                </table>
            </div>
        </section>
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

    .coverage tr.gap td:first-child {
        box-shadow: inset 3px 0 0 var(--warn);
    }
</style>
