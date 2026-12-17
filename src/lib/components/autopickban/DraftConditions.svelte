<script>
    import { createEventDispatcher } from "svelte";
    import ScoreTiers from "$lib/components/autopickban/ScoreTiers.svelte";
    import { ChevronRight, ChevronDown, Info, ListOrdered } from "@lucide/svelte";

    /** The role's pick list, in order. */
    export let picks = [];
    /** { championName: { allyCcSupport, ..., blind, vs: {name: score}, withSupport: {name: score} } } for this role. */
    export let conditions = {};
    /** Conditions are switched off: picks go by list order. */
    export let ignored = false;

    const dispatch = createEventDispatcher();

    const FIELDS = [
        { key: "allyCcSupport", label: "Our CC support", hint: "1 when our support has lockdown" },
        { key: "allyFrontline", label: "Our frontline", hint: "per teammate tank or fighter" },
        { key: "enemyDive", label: "Enemy dive", hint: "per enemy assassin or diver" },
        { key: "enemyTanks", label: "Enemy tanks", hint: "per enemy tank" },
        { key: "blind", label: "Blind", hint: "1 until an enemy marksman locks in" },
    ];

    const EMPTY = { allyCcSupport: 0, allyFrontline: 0, enemyDive: 0, enemyTanks: 0, blind: 0, vs: {}, withSupport: {}, lane: {} };

    /** The 2v2 lane types, as "our support - their support". */
    const LANES = [
        { key: "ranged-ranged", label: "Ranged vs ranged", hint: "win the push, bait spells" },
        { key: "ranged-melee", label: "Ranged vs melee", hint: "poke and short trades" },
        { key: "melee-melee", label: "Melee vs melee", hint: "all-in windows" },
        { key: "melee-ranged", label: "Melee vs ranged", hint: "stay healthy, then all in" },
    ];

    function setLane(champ, lane, raw) {
        const n = Number(raw);
        if (!Number.isFinite(n)) return;
        const current = { ...(conditions[champ]?.lane ?? {}) };
        if (n === 0) delete current[lane];
        else current[lane] = n;
        setValue(champ, "lane", current);
    }

    /** Which champions have their matchup lists open. */
    let open = {};

    function set(champ, key, raw) {
        const n = Number(raw);
        if (!Number.isFinite(n)) return;
        setValue(champ, key, n);
    }

    function setValue(champ, key, value) {
        const current = { ...EMPTY, ...conditions[champ] };
        dispatch("update", { ...conditions, [champ]: { ...current, [key]: value } });
    }

    const count = (m) => Object.keys(m ?? {}).length;
</script>

<section class="section conditions" class:ignored>
    <div class="section-head"><h3>Draft conditions</h3></div>

    {#if ignored}
        <div class="notice">
            <Info size={16} strokeWidth={1.75} aria-hidden="true" />
            <span>Off: picks go by list order. Turn them on with "Force list order" on the Pick &amp; ban page.</span>
        </div>
    {:else}
        <p class="field-help intro">
            Each free champion is scored on the draft so far: every weight times its count, added up,
            plus its score against each enemy locked in, with our support, and for the lane type. The highest score is
            picked; on a tie, the one higher in your list. Positive means the champion wants more of
            it, negative less.
        </p>
    {/if}

    {#if picks.length === 0}
        <div class="empty inline">
            <div class="empty-icon"><ListOrdered size={16} strokeWidth={1.75} aria-hidden="true" /></div>
            <span>Add picks to this role to set their conditions.</span>
        </div>
    {:else}
        <div class="grid" style="--cols: {FIELDS.length}">
            <span></span>
            {#each FIELDS as f}
                <span class="head" title={f.hint}>{f.label}<small>{f.hint}</small></span>
            {/each}

            {#each picks as champ}
                <button type="button" class="btn btn-ghost champ" aria-expanded={!!open[champ]}
                        on:click={() => (open = { ...open, [champ]: !open[champ] })}
                        title="Lane matchups and support synergy">
                    {#if open[champ]}
                        <ChevronDown size={16} strokeWidth={1.75} aria-hidden="true" />
                    {:else}
                        <ChevronRight size={16} strokeWidth={1.75} aria-hidden="true" />
                    {/if}
                    <span class="champ-text">
                        <span class="champ-name">{champ}</span>
                        <small>{count(conditions[champ]?.vs)} matchups · {count(conditions[champ]?.withSupport)} supports · {count(conditions[champ]?.lane)} lane types</small>
                    </span>
                </button>
                {#each FIELDS as f}
                    <label class="cell" class:pos={(conditions[champ]?.[f.key] ?? 0) > 0} class:neg={(conditions[champ]?.[f.key] ?? 0) < 0}>
                        <input
                                class="input input-num input-sm"
                                type="number"
                                step="0.5"
                                min="-10"
                                max="10"
                                value={(conditions[champ]?.[f.key] ?? 0)}
                                disabled={ignored}
                                aria-label="{champ}: {f.label}"
                                on:change={(e) => set(champ, f.key, e.currentTarget.value)}
                        />
                    </label>
                {/each}
                {#if open[champ]}
                    <div class="inset detail">
                        <div class="lanes">
                            <h4>Lane type <small>our support vs theirs: engage ("melee") or poke and sustain ("ranged"). While one is unknown, the possible types are averaged.</small></h4>
                            <div class="lane-row">
                                {#each LANES as l}
                                    {@const v = conditions[champ]?.lane?.[l.key] ?? 0}
                                    <label class="field lane" class:pos={v > 0} class:neg={v < 0}>
                                        <span class="field-label">{l.label}<small>{l.hint}</small></span>
                                        <input class="input input-num input-sm" type="number" step="0.5" min="-10" max="10" value={v}
                                               disabled={ignored} aria-label="{champ}: {l.label}"
                                               on:change={(e) => setLane(champ, l.key, e.currentTarget.value)} />
                                    </label>
                                {/each}
                            </div>
                        </div>
                        <div class="lists">
                            <div>
                                <h4>Against <small>score when this enemy locks in</small></h4>
                                <ScoreTiers scores={conditions[champ]?.vs ?? {}} placeholder="Add enemies..."
                                            on:change={(e) => setValue(champ, "vs", e.detail)} />
                            </div>
                            <div>
                                <h4>With support <small>score when our support picks this</small></h4>
                                <ScoreTiers scores={conditions[champ]?.withSupport ?? {}} placeholder="Add supports..."
                                            on:change={(e) => setValue(champ, "withSupport", e.detail)} />
                            </div>
                        </div>
                    </div>
                {/if}
            {/each}
        </div>
    {/if}
</section>

<style>
    .conditions.ignored .grid {
        opacity: .45;
    }

    .intro {
        margin: 0;
        max-width: 72ch;
    }

    .grid {
        display: grid;
        grid-template-columns: minmax(180px, 1.6fr) repeat(var(--cols), minmax(88px, 1fr));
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

    .head small, .champ small, h4 small, .lane small {
        display: block;
        font-weight: 400;
        font-size: var(--fs-sm);
        color: var(--text-muted);
        white-space: normal;
        text-transform: none;
        letter-spacing: normal;
    }

    .head small {
        font-size: var(--fs-micro);
        line-height: 14px;
    }

    /* a ghost button that holds two lines: name and counts */
    .champ {
        height: auto;
        justify-content: flex-start;
        align-items: flex-start;
        text-align: left;
        padding: var(--sp-1) var(--sp-2);
        margin-left: calc(-1 * var(--sp-2));
        color: var(--text);
    }

    .champ :global(svg) {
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

    .cell .input {
        width: 100%;
    }

    .pos .input {
        color: var(--pos);
        font-weight: 600;
    }

    .neg .input {
        color: var(--neg);
        font-weight: 600;
    }

    .detail {
        grid-column: 1 / -1;
        display: flex;
        flex-direction: column;
        gap: var(--sp-4);
        padding: var(--sp-4);
        margin-bottom: var(--sp-2);
    }

    h4 {
        margin: 0 0 var(--sp-2);
        font-size: var(--fs-sm);
        font-weight: 700;
        font-family: var(--font-ui);
        text-transform: none;
        letter-spacing: normal;
    }

    .lane-row {
        display: grid;
        grid-template-columns: repeat(4, minmax(0, 1fr));
        gap: var(--sp-3);
    }

    .lane .input {
        width: 100%;
    }

    .lists {
        display: grid;
        grid-template-columns: 1fr 1fr;
        gap: var(--sp-4);
    }
</style>
