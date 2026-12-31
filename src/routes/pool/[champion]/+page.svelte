<script>
    // One pool champion: your record on it, the skin to wear, the supports to want and to fear,
    // its setup (runes, items, pick & ban) and its recent games.
    import { page } from "$app/stores"
    import PageHead from "$lib/components/PageHead.svelte"
    import VideoPlayer from "$lib/components/VideoPlayer.svelte"
    import ReviewButton from "$lib/components/review/ReviewButton.svelte"
    import SkinSummary from "$lib/components/pool/SkinSummary.svelte"
    import { IN_GAMES } from "$lib/skins/inGames.js"
    import { skinSplashUrl, tileUrl } from "$lib/championArt.js"
    import { recordingFor } from "$lib/videos/match.js"
    import { TRADE_STYLE } from "$lib/pool/trade.js"
    import { supportGuide } from "$lib/pool/supports.js"
    import {
        loadPool, gamesOn, recordOf, supportRecords, championFromSlug, assignedTo, pickEntries, pct, poolRole,
    } from "$lib/pool/pool.js"
    import { bestWorstPillars, tierOf } from "$lib/pool/ratings.js"
    import {
        Users, ArrowLeft, Play, ChevronRight, Hexagon, Backpack, Swords, Plus, ChartColumn, HeartHandshake,
        Info, TrendingUp, TrendingDown, ArrowRight,
    } from "@lucide/svelte"

    /** @type {Awaited<ReturnType<typeof loadPool>> | null} */
    let data = null
    /** @type {any} */
    let playing = null

    // load once; the slug can change without a remount (pool card to pool card)
    // the role the pool page was on: its pick list and ratings
    const role = $poolRole
    loadPool({ role, withSetup: true, withRecordings: true }).then((d) => (data = d))
    /** The supports section is bot lane's */
    const bottom = role === "bottom"

    $: slug = $page.params.champion ?? ""
    $: champion = data ? championFromSlug(slug, [...data.pool, ...data.names.values()]) : null
    $: games = data && champion ? gamesOn(data.records, data.names, champion) : []
    $: rec = recordOf(games)
    $: pillars = data && champion ? bestWorstPillars(data.ratings[champion]) : { best: null, worst: null }
    $: inPool = !!(data && champion && data.pool.includes(champion))
    $: championId = data && champion ? [...data.names].find(([, n]) => n === champion)?.[0] ?? 0 : 0
    /** The chosen skin's id, for the hero's splash (a chroma shows its skin's art) */
    let skinId = 0
    $: skinNum = skinId % 1000
    $: guide = champion ? supportGuide(champion) : null
    $: duo = data ? supportRecords(games, data.names) : { with: [], against: [] }
    $: runePages = data && champion ? assignedTo(data.runePages, champion) : []
    $: itemBuilds = data && champion ? assignedTo(data.itemBuilds, champion) : []
    $: picks = data && champion ? pickEntries(data.settings, champion) : []
    $: recent = games.slice(0, 10).map((g) => ({
        g,
        opponent: g.opponent ? data?.names.get(g.opponent.championId) ?? null : null,
        video: data && champion ? recordingFor(g, data.recordings, champion) : null,
    }))

    function watch(/** @type {any} */ video, /** @type {number} */ gameId) {
        playing = { gameId, path: video.path, start: 0, title: video.title, chapters: video.info?.chapters ?? [], info: video.info }
    }

    const kda = (/** @type {any} */ p) => `${p.kills}/${p.deaths}/${p.assists}`
    const date = (/** @type {number} */ ms) => new Date(ms).toLocaleDateString(undefined, { day: "numeric", month: "short" })
    const fixed = (/** @type {number | null} */ v, d = 1) => (v == null ? "–" : v.toFixed(d))
</script>

<div class="page">
    <PageHead icon={Users} title={champion ?? "Champion"} sub={bottom ? "Your record, supports, setup and recent games." : "Your record, setup and recent games."}>
        <a slot="actions" class="btn btn-ghost" href="/pool"><ArrowLeft size={16} strokeWidth={1.75} aria-hidden="true" />Back</a>
    </PageHead>

    {#if !data}
        <div class="skeleton" style="height: 184px"></div>
    {:else if !champion}
        <div class="empty">
            <div class="empty-icon"><Users size={28} strokeWidth={1.5} /></div>
            <div class="empty-title">Unknown champion</div>
            <p>No champion matches "{slug}".</p>
            <a class="btn" href="/pool"><ArrowLeft size={16} aria-hidden="true" />Back to the pool</a>
        </div>
    {:else}
        <article class="hero">
            <div class="hero-art" style="background-image: url({skinSplashUrl(champion, skinNum)}), url({skinSplashUrl(champion)})"></div>
            <div class="hero-shade"></div>
            <div class="hero-body">
                <div class="cluster">
                    {#if !inPool}<span class="badge">Not in your {role} pool</span>{/if}
                    {#if TRADE_STYLE[champion]}<span class="badge">{TRADE_STYLE[champion]}</span>{/if}
                </div>
                <div class="hero-title">{champion}</div>
                {#if rec.games}
                    <div class="stat">
                        <span class="record"><b class="w">{rec.wins}</b>W <b class="l">{rec.losses}</b>L</span>
                        <span class="muted rate">{pct(rec.winRate)} win rate · {rec.games} game{rec.games === 1 ? "" : "s"}</span>
                    </div>
                {/if}
                <div class="cluster">
                    {#if rec.avg}
                        <span class="chip" title="Average kills / deaths / assists">
                            {fixed(rec.avg.kills)}/{fixed(rec.avg.deaths)}/{fixed(rec.avg.assists)} · {fixed(rec.kda, 2)} KDA
                        </span>
                    {/if}
                    {#if rec.csPerMin != null}<span class="chip">{fixed(rec.csPerMin)} CS/min</span>{/if}
                    {#if pillars.best}
                        <span class="chip win" title="Best kind of support (pick rating)">
                            <TrendingUp size={14} aria-hidden="true" />With {pillars.best.label.toLowerCase()} {tierOf(pillars.best.value)} {pillars.best.value}
                        </span>
                    {/if}
                    {#if pillars.worst}
                        <span class="chip loss" title="Worst kind of support (pick rating)">
                            <TrendingDown size={14} aria-hidden="true" />With {pillars.worst.label.toLowerCase()} {tierOf(pillars.worst.value)} {pillars.worst.value}
                        </span>
                    {/if}
                </div>
                {#if !rec.games}<span class="muted small">No games on {champion} in Match Stats yet.</span>{/if}
            </div>
        </article>

        {#if bottom}
        <section class="section">
            <div class="section-head">
                <h3>Supports</h3>
                {#if guide}<span class="muted small">{guide.source}</span>{/if}
            </div>
            {#if !guide || (!guide.with.length && !guide.against.length)}
                <div class="empty inline">
                    <div class="empty-icon"><HeartHandshake size={16} /></div>
                    <p>No support tier list for {champion} yet.</p>
                </div>
            {:else}
                <div class="sides">
                    {#each [{ title: "With you", tiers: guide.with, none: "No list of partners in the guide." }, { title: "Against you", tiers: guide.against, none: "No list of enemy supports in the guide." }] as side}
                        <div class="side">
                            <span class="eyebrow">{side.title}</span>
                            {#if side.tiers.length}
                                <ul class="tiers">
                                    {#each side.tiers as t}
                                        <li class="tier">
                                            <span class="badge" class:win={t.tone === "good"} class:loss={t.tone === "bad"}>{t.tier}</span>
                                            <div class="tier-body">
                                                <div class="cluster">
                                                    {#each t.champions as s}
                                                        <span class="chip"><img src={tileUrl(s)} alt="" loading="lazy" />{s}</span>
                                                    {/each}
                                                </div>
                                                <span class="muted small">{t.reason}</span>
                                            </div>
                                        </li>
                                    {/each}
                                </ul>
                            {:else}
                                <span class="muted small">{side.none}</span>
                            {/if}
                        </div>
                    {/each}
                </div>
            {/if}

            {#if duo.with.length || duo.against.length}
                <div class="sides">
                    {#each [{ title: "Your record with", list: duo.with }, { title: "Your record against", list: duo.against }] as side}
                        <div class="side">
                            <span class="eyebrow">{side.title}</span>
                            <ul class="rows">
                                {#each side.list as r}
                                    <li class="list-row">
                                        <img class="lead-tile" src={tileUrl(r.champion)} alt="" loading="lazy" />
                                        <div class="row-main">
                                            <span class="row-title">{r.champion}</span>
                                            <span class="row-meta">{r.wins}W {r.losses}L</span>
                                        </div>
                                        <span class="num" class:pos={(r.winRate ?? 0) >= 50} class:neg={(r.winRate ?? 0) < 50}>{pct(r.winRate)}</span>
                                    </li>
                                {/each}
                            </ul>
                        </div>
                    {/each}
                </div>
            {:else if games.length}
                <p class="hint">
                    <Info size={14} aria-hidden="true" />
                    <span>Match Stats doesn't record supports yet, so there's no record per support.</span>
                </p>
            {/if}
        </section>
        {/if}

        <section class="section">
            <div class="section-head"><h3>Setup</h3></div>
            <div class="setup">
                <div class="side">
                    <span class="eyebrow">Rune pages</span>
                    {#if runePages.length}
                        <div class="rows">
                            {#each runePages as p (p.id)}
                                <a class="list-row" href="/features/RunePicker/{p.id}">
                                    <span class="row-lead"><Hexagon size={16} strokeWidth={1.75} aria-hidden="true" /></span>
                                    <div class="row-main">
                                        <span class="row-title truncate">{p.name}</span>
                                        {#if p.role}<span class="row-meta">{p.role}</span>{/if}
                                    </div>
                                    <ChevronRight size={16} strokeWidth={1.75} aria-hidden="true" class="go" />
                                </a>
                            {/each}
                        </div>
                    {:else}
                        <div class="empty inline">
                            <div class="empty-icon"><Hexagon size={16} /></div>
                            <div class="stack-tight">
                                <span class="muted small">No rune page for {champion}.</span>
                                <a class="btn btn-sm" href="/features/RunePicker/new"><Plus size={14} aria-hidden="true" />Create</a>
                            </div>
                        </div>
                    {/if}
                </div>

                <div class="side">
                    <span class="eyebrow">Item sets</span>
                    {#if itemBuilds.length}
                        <div class="rows">
                            {#each itemBuilds as b (b.id)}
                                <a class="list-row" href="/features/ItemSets/{b.id}">
                                    <span class="row-lead"><Backpack size={16} strokeWidth={1.75} aria-hidden="true" /></span>
                                    <div class="row-main">
                                        <span class="row-title truncate">{b.name}</span>
                                        <span class="row-meta">{b.role ?? "any role"}</span>
                                    </div>
                                    <ChevronRight size={16} strokeWidth={1.75} aria-hidden="true" class="go" />
                                </a>
                            {/each}
                        </div>
                    {:else}
                        <div class="empty inline">
                            <div class="empty-icon"><Backpack size={16} /></div>
                            <div class="stack-tight">
                                <span class="muted small">No item set for {champion}.</span>
                                <a class="btn btn-sm" href="/features/ItemSets/new"><Plus size={14} aria-hidden="true" />Create</a>
                            </div>
                        </div>
                    {/if}
                </div>

                <div class="side">
                    <span class="eyebrow">Pick &amp; ban</span>
                    {#if picks.length}
                        <div class="rows">
                            {#each picks as p (p.role)}
                                <a class="list-row" href="/features/AutoPickBan/{p.role}">
                                    <span class="row-lead"><Swords size={16} strokeWidth={1.75} aria-hidden="true" /></span>
                                    <div class="row-main">
                                        <span class="row-title"><span class="cap">{p.role}</span> pick {p.place} of {p.of}</span>
                                        <span class="row-meta">{p.bans.length ? `Bans: ${p.bans.join(", ")}` : "No bans of its own"}</span>
                                    </div>
                                    <ChevronRight size={16} strokeWidth={1.75} aria-hidden="true" class="go" />
                                </a>
                            {/each}
                        </div>
                    {:else}
                        <div class="empty inline">
                            <div class="empty-icon"><Swords size={16} /></div>
                            <div class="stack-tight">
                                <span class="muted small">{champion} isn't in a pick list.</span>
                                <a class="btn btn-sm" href="/features/AutoPickBan/{role}"><Plus size={14} aria-hidden="true" />Create</a>
                            </div>
                        </div>
                    {/if}
                </div>

                {#if championId && IN_GAMES}
                    <SkinSummary {champion} {championId} on:skin={(e) => (skinId = e.detail)} />
                {/if}
            </div>
        </section>

        <section class="section">
            <div class="section-head">
                <h3>Recent games</h3>
                <a class="link" href="/features/MatchStats">Match stats <ArrowRight size={14} aria-hidden="true" /></a>
            </div>
            {#if recent.length}
                <ul class="rows">
                    {#each recent as r (r.g.gameId)}
                        <li class="list-row" class:win={r.g.win} class:loss={!r.g.win}>
                            <span class="row-lead result">{r.g.win ? "W" : "L"}</span>
                            <div class="row-main">
                                <span class="row-title">
                                    {#if r.opponent}<span class="muted vs">vs</span> {r.opponent}{:else}<span class="muted">Opponent unknown</span>{/if}
                                </span>
                                <span class="row-meta">{kda(r.g.me)} · {r.g.me.cs} CS · {date(r.g.playedAt)}</span>
                            </div>
                            <span class="cluster">
                                <ReviewButton gameId={r.g.gameId} kind="btn-sm row-action" />
                                {#if r.video}
                                    <button class="btn btn-sm row-action" on:click={() => watch(r.video, r.g.gameId)}>
                                        <Play size={14} aria-hidden="true" />Watch
                                    </button>
                                {/if}
                            </span>
                        </li>
                    {/each}
                </ul>
            {:else}
                <div class="empty inline">
                    <div class="empty-icon"><ChartColumn size={16} /></div>
                    <p>No games on {champion} yet. <a href="/features/MatchStats">Turn on Match Stats</a> and they show up here.</p>
                </div>
            {/if}
        </section>
    {/if}
</div>

{#if playing}
    <VideoPlayer info={playing.info} gameId={playing.gameId} path={playing.path} start={playing.start} title={playing.title} chapters={playing.chapters}
                 on:close={() => (playing = null)} />
{/if}

<style>
    .stat {
        display: flex;
        align-items: baseline;
        gap: var(--sp-3);
    }

    .rate {
        font-size: var(--fs-sm);
        font-weight: 600;
    }

    .small {
        font-size: var(--fs-sm);
    }

    .chip :global(svg) {
        flex-shrink: 0;
    }

    .sides {
        display: grid;
        grid-template-columns: repeat(2, minmax(0, 1fr));
        gap: var(--sp-6);
    }

    .setup {
        display: grid;
        grid-template-columns: repeat(4, minmax(0, 1fr));
        gap: var(--sp-6);
    }

    .side {
        display: flex;
        flex-direction: column;
        gap: var(--sp-2);
        min-width: 0;
    }

    .tiers {
        list-style: none;
        margin: 0;
        padding: 0;
        display: flex;
        flex-direction: column;
    }

    .tier {
        display: grid;
        grid-template-columns: 56px 1fr;
        gap: var(--sp-3);
        align-items: start;
        padding: var(--sp-3) 0;
    }

    .tier + .tier {
        border-top: 1px solid var(--border);
    }

    .tier .badge {
        justify-content: center;
        margin-top: 4px;
    }

    .tier-body {
        display: flex;
        flex-direction: column;
        gap: var(--sp-2);
        min-width: 0;
    }

    .lead-tile {
        width: 32px;
        height: 32px;
        border-radius: var(--radius-sm);
    }

    a.list-row {
        color: inherit;
        text-decoration: none;
    }

    .list-row :global(.go) {
        color: var(--text-muted);
    }

    .stack-tight {
        display: flex;
        flex-direction: column;
        align-items: flex-start;
        gap: var(--sp-2);
    }

    .cap {
        text-transform: capitalize;
    }

    .result {
        font-family: var(--font-display);
        font-weight: 700;
        font-size: var(--fs-md);
        min-width: 20px;
        justify-content: center;
    }

    .list-row.win .result {
        color: var(--win);
    }

    .list-row.loss .result {
        color: var(--loss);
    }

    .vs {
        font-weight: 500;
    }

    .hint {
        margin: 0;
    }

    @media (max-width: 1200px) {
        .setup {
            grid-template-columns: repeat(2, minmax(0, 1fr));
        }
    }

    @media (max-width: 900px) {
        .sides,
        .setup {
            grid-template-columns: 1fr;
        }
    }
</style>
