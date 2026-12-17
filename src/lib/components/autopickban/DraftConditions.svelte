<script>
    import { createEventDispatcher } from "svelte";
    import ScoreTiers from "$lib/components/autopickban/ScoreTiers.svelte";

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

<section class="conditions" class:ignored>
    <header>
        <h3>Draft conditions</h3>
        <p>
            {#if ignored}
                Off: picks go by list order. Turn them on with "Force list order" on the Pick &amp; ban page.
            {:else}
                Each free champion is scored on the draft so far: every weight times its count, added up,
                plus its score against each enemy locked in, with our support, and for the lane type. The highest score is
                picked; on a tie, the one higher in your list. Positive means the champion wants more of
                it, negative less.
            {/if}
        </p>
    </header>

    {#if picks.length === 0}
        <p class="empty">Add picks to this role to set their conditions.</p>
    {:else}
        <div class="grid" style="--cols: {FIELDS.length}">
            <span></span>
            {#each FIELDS as f}
                <span class="head" title={f.hint}>{f.label}<small>{f.hint}</small></span>
            {/each}

            {#each picks as champ}
                <button type="button" class="champ" on:click={() => (open = { ...open, [champ]: !open[champ] })}
                        title="Lane matchups and support synergy">
                    <span class="caret">{open[champ] ? "▾" : "▸"}</span>{champ}
                    <small>{count(conditions[champ]?.vs)} matchups · {count(conditions[champ]?.withSupport)} supports · {count(conditions[champ]?.lane)} lane types</small>
                </button>
                {#each FIELDS as f}
                    <label class="cell" class:pos={(conditions[champ]?.[f.key] ?? 0) > 0} class:neg={(conditions[champ]?.[f.key] ?? 0) < 0}>
                        <input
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
                    <div class="lanes">
                        <h4>Lane type <small>our support vs theirs: engage ("melee") or poke and sustain ("ranged"). While one is unknown, the possible types are averaged.</small></h4>
                        <div class="lane-row">
                            {#each LANES as l}
                                {@const v = conditions[champ]?.lane?.[l.key] ?? 0}
                                <label class="cell lane" class:pos={v > 0} class:neg={v < 0}>
                                    <span>{l.label}<small>{l.hint}</small></span>
                                    <input type="number" step="0.5" min="-10" max="10" value={v}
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
                {/if}
            {/each}
        </div>
    {/if}
</section>

<style>
    .conditions {
        margin-top: 20px;
        padding: 16px 18px;
        border: 1px solid var(--border);
        border-radius: var(--radius);
        background: var(--surface);
        display: flex;
        flex-direction: column;
        gap: 12px;
    }

    .conditions.ignored .grid {
        opacity: .45;
    }

    h3 {
        margin: 0;
        font-size: 1.05rem;
    }

    header p, .empty {
        margin: 4px 0 0;
        font-size: .8rem;
        opacity: .7;
    }

    .grid {
        display: grid;
        grid-template-columns: minmax(110px, 1fr) repeat(var(--cols), minmax(90px, 1fr));
        gap: 8px 10px;
        align-items: center;
    }

    .head {
        font-size: .8rem;
        font-weight: 600;
        display: flex;
        flex-direction: column;
    }

    .head small {
        font-weight: 400;
        opacity: .6;
        font-size: .7rem;
    }

    .champ {
        font-weight: 600;
        background: none;
        border: none;
        color: var(--text);
        text-align: left;
        cursor: pointer;
        padding: 0;
        display: flex;
        flex-direction: column;
        font-size: .95rem;
    }

    .champ .caret {
        display: inline-block;
        width: 1em;
        opacity: .6;
    }

    .champ small {
        font-weight: 400;
        font-size: .7rem;
        opacity: .6;
    }

    .lanes {
        grid-column: 1 / -1;
        padding-top: 6px;
    }

    .lane-row {
        display: grid;
        grid-template-columns: repeat(4, 1fr);
        gap: 10px;
    }

    .lane {
        display: flex;
        flex-direction: column;
        gap: 4px;
        font-size: .8rem;
        font-weight: 600;
    }

    .lane small {
        display: block;
        font-weight: 400;
        font-size: .7rem;
        opacity: .6;
    }

    .lists {
        grid-column: 1 / -1;
        display: grid;
        grid-template-columns: 1fr 1fr;
        gap: 16px;
        padding: 10px 0 14px;
        border-bottom: 1px solid var(--border);
    }

    h4 {
        margin: 0 0 6px;
        font-size: .85rem;
    }

    h4 small {
        font-weight: 400;
        opacity: .6;
    }

    .cell input {
        width: 100%;
        box-sizing: border-box;
        padding: 6px 8px;
        border-radius: var(--radius);
        border: 1px solid var(--border);
        background: var(--bg);
        color: var(--text);
        font-size: .9rem;
    }

    .cell input:focus {
        border-color: var(--accent);
        outline: none;
    }

    .pos input {
        color: #4caf7a;
        font-weight: 600;
    }

    .neg input {
        color: #e06c6c;
        font-weight: 600;
    }
</style>
