<script>
    import { createEventDispatcher, onMount } from "svelte";
    import { listChampions } from "$lib/commands.js";
    import { tileUrl } from "$lib/championArt.js";
    import {
        PILLARS, TIERS, UNRATED, ADJUST_CAP, tierOf, tierPoints, normalize, ratingWith, setPillar, setSupport,
        mergeRatings, withEdit, worstCase, pickWhenUnknown,
    } from "$lib/pool/ratings.js";
    import { signed } from "$lib/pool/pool.js";
    import { ChevronRight, ChevronDown, Info, ListOrdered, Plus, X, RotateCcw, Pencil } from "@lucide/svelte";

    /** The role's pick list (the pool), in order. */
    export let picks = [];
    /** Built-in ratings for this role: champion name -> Rating. */
    export let defaults = {};
    /** Saved ratings for this role (rating format only): champion name -> Rating. */
    export let saved = {};
    /** Ratings are switched off: picks go by list order. */
    export let ignored = false;

    const dispatch = createEventDispatcher();

    /** Client champion names, for the name fields. @type {string[]} */
    let names = [];
    onMount(async () => {
        try {
            names = ((await listChampions()) ?? []).map(([n]) => n).sort((a, b) => a.localeCompare(b));
        } catch {
            names = [];
        }
    });

    /** Which champions have their details open. */
    let open = {};
    /** The add-row fields per champion: { [champ]: { support, supportRating, enemy, points } }. */
    let adding = {};

    $: ratings = mergeRatings(defaults, saved);
    $: unknownPick = pickWhenUnknown(picks, ratings);

    /** For event handlers; the markup reads `ratings` itself so it updates with it. */
    const ratingOf = (champ) => ratings[champ] ?? normalize(null);
    const statusOf = (champ, saved, defaults) =>
        champ in (saved ?? {}) ? "edited" : champ in (defaults ?? {}) ? "default" : "unrated";

    function edit(champ, rating) {
        dispatch("update", withEdit(saved, defaults, champ, rating));
    }

    const num = (raw) => {
        const n = Number(raw);
        return raw !== "" && Number.isFinite(n) ? Math.round(n) : null;
    };

    function onPillarRating(champ, pillar, raw) {
        const n = num(raw);
        if (n != null) edit(champ, setPillar(ratingOf(champ), pillar, n));
    }

    function onPillarTier(champ, pillar, tier) {
        const p = tierPoints(tier);
        if (p != null) edit(champ, setPillar(ratingOf(champ), pillar, p));
    }

    function onSupportRating(champ, support, raw) {
        const n = num(raw);
        if (n != null) edit(champ, setSupport(ratingOf(champ), support, n));
    }

    function onSupportTier(champ, support, tier) {
        const p = tierPoints(tier);
        if (p != null) edit(champ, setSupport(ratingOf(champ), support, p));
    }

    function onVs(champ, enemy, raw) {
        const n = num(raw);
        if (n == null) return;
        const r = ratingOf(champ);
        edit(champ, { ...r, vs: { ...r.vs, [enemy]: n } });
    }

    function removeVs(champ, enemy) {
        const r = ratingOf(champ);
        const vs = { ...r.vs };
        delete vs[enemy];
        edit(champ, { ...r, vs });
    }

    function onComp(champ, key, raw) {
        const n = num(raw);
        if (n != null) edit(champ, { ...ratingOf(champ), [key]: n });
    }

    /** The client's spelling of a typed name, or null when it isn't a champion. */
    function canonical(typed, list = names) {
        const t = String(typed ?? "").trim().toLowerCase();
        if (!t) return null;
        if (!list.length) return String(typed).trim();
        return list.find((n) => n.toLowerCase() === t) ?? null;
    }

    function addSupport(champ) {
        const a = adding[champ] ?? {};
        const name = canonical(a.support);
        const n = num(a.supportRating ?? "");
        if (!name || n == null) return;
        edit(champ, setSupport(ratingOf(champ), name, n));
        adding = { ...adding, [champ]: { ...a, support: "" } };
    }

    function addVs(champ) {
        const a = adding[champ] ?? {};
        const name = canonical(a.enemy);
        const n = num(a.points ?? "");
        if (!name || n == null) return;
        const r = ratingOf(champ);
        edit(champ, { ...r, vs: { ...r.vs, [name]: n } });
        adding = { ...adding, [champ]: { ...a, enemy: "" } };
    }

    function setAdding(champ, key, value) {
        adding = { ...adding, [champ]: { supportRating: "1700", points: "30", ...adding[champ], [key]: value } };
    }

    function toggle(champ) {
        open = { ...open, [champ]: !open[champ] };
        if (!adding[champ]) adding = { ...adding, [champ]: { support: "", supportRating: "1700", enemy: "", points: "30" } };
    }

    const supportRows = (r) =>
        Object.entries(r.supports ?? {})
            .map(([name, offset]) => ({ name, value: r.base + offset }))
            .sort((a, b) => b.value - a.value || a.name.localeCompare(b.name));
    const vsRows = (r) =>
        Object.entries(r.vs ?? {})
            .map(([name, value]) => ({ name, value }))
            .sort((a, b) => b.value - a.value || a.name.localeCompare(b.name));
    const pillarLabel = (key) => PILLARS.find((p) => p.key === key)?.label ?? key;
</script>

<datalist id="pick-rating-champions">
    {#each names as n}<option value={n}></option>{/each}
</datalist>

<section class="section ratings" class:ignored>
    <div class="section-head"><h3>Pick ratings</h3></div>

    {#if ignored}
        <div class="notice">
            <Info size={16} strokeWidth={1.75} aria-hidden="true" />
            <span>Off: picks go by list order. Turn off "Force list order" on the Pick &amp; ban page to use them.</span>
        </div>
    {:else}
        <p class="field-help intro">
            Our support's kind decides the pick: the highest rating with it wins, ties go to list order.
            Enemy matchups and comp nudge it by {ADJUST_CAP} at most. A guide's named support replaces its kind's rating.
        </p>
    {/if}

    {#if picks.length === 0}
        <div class="empty inline">
            <div class="empty-icon"><ListOrdered size={16} strokeWidth={1.75} aria-hidden="true" /></div>
            <span>Add picks to this role to rate them.</span>
        </div>
    {:else}
        {#if unknownPick && !ignored}
            <p class="hint">
                <Info size={14} strokeWidth={2} aria-hidden="true" />
                <span>
                    Support unknown: picks <b>{unknownPick.champion}</b>, the best worst case
                    ({tierOf(unknownPick.value)} {unknownPick.value} with {pillarLabel(unknownPick.pillar).toLowerCase()}).
                </span>
            </p>
        {/if}

        <div class="grid">
            <span class="head">Champion</span>
            {#each PILLARS as p}
                <span class="head">{p.label}<small>{p.hint}</small></span>
            {/each}
            <span class="head">Worst case<small>support unknown</small></span>

            {#each picks as champ (champ)}
                {@const r = ratings[champ] ?? normalize(null)}
                {@const status = statusOf(champ, saved, defaults)}
                {@const worst = worstCase(r)}
                <div class="champ-cell">
                    <button type="button" class="btn btn-ghost champ" aria-expanded={!!open[champ]}
                            on:click={() => toggle(champ)} title="Named supports, matchups and comp">
                        {#if open[champ]}
                            <ChevronDown size={16} strokeWidth={1.75} aria-hidden="true" />
                        {:else}
                            <ChevronRight size={16} strokeWidth={1.75} aria-hidden="true" />
                        {/if}
                        <span class="champ-text">
                            <span class="champ-name">{champ}</span>
                            <small class:edited={status === "edited"}>
                                {#if status === "edited"}<Pencil size={12} strokeWidth={2} aria-hidden="true" />Edited
                                {:else if status === "default"}Default
                                {:else}Unrated{/if}
                                · {Object.keys(r.supports).length} supports · {Object.keys(r.vs).length} matchups
                            </small>
                        </span>
                    </button>
                </div>
                {#each PILLARS as p}
                    {@const v = ratingWith(r, p.key)}
                    {@const missing = typeof r.pillars[p.key] !== "number"}
                    <div class="rate" class:missing title={missing ? `No tier: counts as ${UNRATED}` : `Offset ${signed(v - r.base)} from base ${r.base}`}>
                        <select class="input input-sm tier" value={tierOf(v)} disabled={ignored}
                                aria-label="{champ} with {p.label}: tier"
                                on:change={(e) => onPillarTier(champ, p.key, e.currentTarget.value)}>
                            {#each TIERS as t}<option value={t.tier}>{t.tier}</option>{/each}
                        </select>
                        <input class="input input-num input-sm" type="number" step="10" value={v} disabled={ignored}
                               aria-label="{champ} with {p.label}: rating"
                               on:change={(e) => onPillarRating(champ, p.key, e.currentTarget.value)} />
                    </div>
                {/each}
                <div class="worst">
                    <b>{tierOf(worst.value)} {worst.value}</b>
                    <small>{pillarLabel(worst.pillar)}</small>
                </div>

                {#if open[champ]}
                    {@const a = adding[champ] ?? {}}
                    <div class="inset detail">
                        <div class="meta">
                            <span>Base <b>{r.base}</b></span>
                            {#if status === "edited"}
                                <span class="muted">Edited: saved values replace this champion's defaults.</span>
                                {#if champ in (defaults ?? {})}
                                    <button type="button" class="btn btn-sm btn-danger" disabled={ignored}
                                            on:click={() => edit(champ, null)}>
                                        <RotateCcw size={14} strokeWidth={2} aria-hidden="true" />Reset to default
                                    </button>
                                {:else}
                                    <button type="button" class="btn btn-sm btn-danger" disabled={ignored}
                                            on:click={() => edit(champ, null)}>
                                        <RotateCcw size={14} strokeWidth={2} aria-hidden="true" />Clear ratings
                                    </button>
                                {/if}
                            {:else if status === "default"}
                                <span class="muted">Built-in ratings. Any change saves this champion as edited.</span>
                            {:else}
                                <span class="muted">No built-in ratings: every kind counts as {UNRATED}.</span>
                            {/if}
                        </div>

                        <div class="lists">
                            <div class="block">
                                <h4>Named supports <small>replace the kind's rating when our support is this champion</small></h4>
                                {#each supportRows(r) as s (s.name)}
                                    <div class="line">
                                        <span class="name">{#if tileUrl(s.name)}<img src={tileUrl(s.name)} alt="" loading="lazy" />{/if}{s.name}</span>
                                        <select class="input input-sm tier" value={tierOf(s.value)} disabled={ignored}
                                                aria-label="{champ} with {s.name}: tier"
                                                on:change={(e) => onSupportTier(champ, s.name, e.currentTarget.value)}>
                                            {#each TIERS as t}<option value={t.tier}>{t.tier}</option>{/each}
                                        </select>
                                        <input class="input input-num input-sm" type="number" step="10" value={s.value} disabled={ignored}
                                               aria-label="{champ} with {s.name}: rating"
                                               on:change={(e) => onSupportRating(champ, s.name, e.currentTarget.value)} />
                                        <button type="button" class="btn btn-ghost btn-icon btn-sm" disabled={ignored}
                                                aria-label="Remove {s.name}" title="Remove"
                                                on:click={() => edit(champ, setSupport(r, s.name, null))}>
                                            <X size={14} strokeWidth={2} aria-hidden="true" />
                                        </button>
                                    </div>
                                {:else}
                                    <span class="muted small">None: the kind's rating applies.</span>
                                {/each}
                                <form class="line add" on:submit|preventDefault={() => addSupport(champ)}>
                                    <input class="input input-sm" list="pick-rating-champions" placeholder="Support..."
                                           value={a.support ?? ""} disabled={ignored} aria-label="Support to add"
                                           on:input={(e) => setAdding(champ, "support", e.currentTarget.value)} />
                                    <input class="input input-num input-sm" type="number" step="10" value={a.supportRating ?? "1700"}
                                           disabled={ignored} aria-label="Its rating"
                                           on:input={(e) => setAdding(champ, "supportRating", e.currentTarget.value)} />
                                    <button type="submit" class="btn btn-sm" disabled={ignored || !canonical(a.support, names)}>
                                        <Plus size={14} strokeWidth={2} aria-hidden="true" />Add
                                    </button>
                                </form>
                            </div>

                            <div class="block">
                                <h4>Against <small>points when this enemy is in their bot lane</small></h4>
                                {#each vsRows(r) as m (m.name)}
                                    <div class="line">
                                        <span class="name">{#if tileUrl(m.name)}<img src={tileUrl(m.name)} alt="" loading="lazy" />{/if}{m.name}</span>
                                        <input class="input input-num input-sm" class:pos={m.value > 0} class:neg={m.value < 0}
                                               type="number" step="10" value={m.value} disabled={ignored}
                                               aria-label="{champ} against {m.name}: points"
                                               on:change={(e) => onVs(champ, m.name, e.currentTarget.value)} />
                                        <button type="button" class="btn btn-ghost btn-icon btn-sm" disabled={ignored}
                                                aria-label="Remove {m.name}" title="Remove" on:click={() => removeVs(champ, m.name)}>
                                            <X size={14} strokeWidth={2} aria-hidden="true" />
                                        </button>
                                    </div>
                                {:else}
                                    <span class="muted small">No matchups.</span>
                                {/each}
                                <form class="line add" on:submit|preventDefault={() => addVs(champ)}>
                                    <input class="input input-sm" list="pick-rating-champions" placeholder="Enemy..."
                                           value={a.enemy ?? ""} disabled={ignored} aria-label="Enemy to add"
                                           on:input={(e) => setAdding(champ, "enemy", e.currentTarget.value)} />
                                    <input class="input input-num input-sm" type="number" step="10" value={a.points ?? "30"}
                                           disabled={ignored} aria-label="Points"
                                           on:input={(e) => setAdding(champ, "points", e.currentTarget.value)} />
                                    <button type="submit" class="btn btn-sm" disabled={ignored || !canonical(a.enemy, names)}>
                                        <Plus size={14} strokeWidth={2} aria-hidden="true" />Add
                                    </button>
                                </form>
                            </div>

                            <div class="block">
                                <h4>Enemy comp <small>points per enemy champion</small></h4>
                                {#each [{ key: "enemyDive", label: "Per diver or assassin" }, { key: "enemyTanks", label: "Per tank" }] as f}
                                    <label class="line comp">
                                        <span class="name">{f.label}</span>
                                        <input class="input input-num input-sm" class:pos={r[f.key] > 0} class:neg={r[f.key] < 0}
                                               type="number" step="5" value={r[f.key]} disabled={ignored}
                                               aria-label="{champ}: {f.label}"
                                               on:change={(e) => onComp(champ, f.key, e.currentTarget.value)} />
                                    </label>
                                {/each}
                                <h4 class="sources-head">Sources</h4>
                                {#if r.sources.length}
                                    <div class="cluster">
                                        {#each r.sources as src}<span class="chip">{src}</span>{/each}
                                    </div>
                                {:else}
                                    <span class="muted small">None.</span>
                                {/if}
                            </div>
                        </div>
                    </div>
                {/if}
            {/each}
        </div>
    {/if}
</section>

<style>
    .ratings.ignored .grid {
        opacity: .45;
    }

    .intro, .hint {
        margin: 0;
        max-width: 72ch;
    }

    .grid {
        display: grid;
        grid-template-columns: minmax(200px, 1.6fr) repeat(3, minmax(150px, 1fr)) minmax(96px, auto);
        gap: var(--sp-2) var(--sp-3);
        align-items: center;
    }

    .head {
        font-size: var(--fs-sm);
        font-weight: 600;
        color: var(--text-muted);
        display: flex;
        flex-direction: column;
        align-self: end;
    }

    .head small, .champ small, h4 small, .worst small {
        display: block;
        font-weight: 400;
        font-size: var(--fs-sm);
        color: var(--text-muted);
        text-transform: none;
        letter-spacing: normal;
    }

    .head small {
        font-size: var(--fs-micro);
        line-height: 14px;
    }

    /* a ghost button that holds two lines: name and status */
    .champ {
        height: auto;
        justify-content: flex-start;
        align-items: flex-start;
        text-align: left;
        padding: var(--sp-1) var(--sp-2);
        margin-left: calc(-1 * var(--sp-2));
        color: var(--text);
    }

    .champ > :global(svg) {
        margin-top: 3px;
        color: var(--text-muted);
    }

    .champ-text {
        display: flex;
        flex-direction: column;
        min-width: 0;
    }

    .champ-name {
        font-size: var(--fs-base);
        font-weight: 600;
    }

    .champ small {
        display: inline-flex;
        align-items: center;
        gap: 4px;
    }

    .champ small.edited {
        color: var(--info);
    }

    .rate {
        display: flex;
        gap: var(--sp-1);
    }

    .rate .input-num {
        width: 72px;
    }

    .tier {
        width: 56px;
        font-weight: 700;
    }

    .rate.missing .input {
        color: var(--text-muted);
        font-style: italic;
    }

    .worst {
        display: flex;
        flex-direction: column;
        font-variant-numeric: tabular-nums;
    }

    .detail {
        grid-column: 1 / -1;
        display: flex;
        flex-direction: column;
        gap: var(--sp-4);
        padding: var(--sp-4);
        margin-bottom: var(--sp-2);
    }

    .meta {
        display: flex;
        align-items: center;
        flex-wrap: wrap;
        gap: var(--sp-3);
        font-size: var(--fs-sm);
    }

    .lists {
        display: grid;
        grid-template-columns: repeat(3, minmax(0, 1fr));
        gap: var(--sp-5);
    }

    .block {
        display: flex;
        flex-direction: column;
        gap: var(--sp-2);
        min-width: 0;
    }

    h4 {
        margin: 0 0 var(--sp-1);
        font-size: var(--fs-sm);
        font-weight: 700;
        font-family: var(--font-ui);
        text-transform: none;
        letter-spacing: normal;
    }

    .sources-head {
        margin-top: var(--sp-3);
    }

    .line {
        display: flex;
        align-items: center;
        gap: var(--sp-2);
    }

    .line .name {
        flex: 1;
        min-width: 0;
        display: inline-flex;
        align-items: center;
        gap: 6px;
        font-size: var(--fs-sm);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }

    .line .name img {
        width: 20px;
        height: 20px;
        border-radius: 2px;
    }

    .line .input-num {
        width: 72px;
    }

    .add .input:not(.input-num) {
        flex: 1;
        min-width: 0;
    }

    .input.pos {
        color: var(--pos);
        font-weight: 600;
    }

    .input.neg {
        color: var(--neg);
        font-weight: 600;
    }

    .small {
        font-size: var(--fs-sm);
    }

    @media (max-width: 1000px) {
        .lists {
            grid-template-columns: 1fr;
        }
    }
</style>
