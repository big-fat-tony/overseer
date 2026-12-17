<script>
    import { createEventDispatcher } from "svelte";
    import ChampionPicker from "$lib/components/ChampionPicker.svelte";

    /** { championName: score } */
    export let scores = {};
    export let placeholder = "Add champions...";

    const dispatch = createEventDispatcher();

    let tiers = [];
    let synced = "";

    // Champions with the same score form one tier, highest first.
    function toTiers(map) {
        const byScore = new Map();
        for (const [name, score] of Object.entries(map ?? {})) {
            byScore.set(score, [...(byScore.get(score) ?? []), name]);
        }
        return [...byScore.entries()]
            .sort((a, b) => b[0] - a[0])
            .map(([score, names]) => ({ score, names }));
    }

    /** The same scores always give the same text, whatever order the keys came in. */
    const canon = (map) => JSON.stringify(Object.entries(map ?? {}).sort(([a], [b]) => a.localeCompare(b)));

    function toScores(list) {
        const out = {};
        for (const t of list) {
            const n = Number(t.score);
            if (!Number.isFinite(n)) continue;
            for (const name of t.names) out[name] = n;
        }
        return out;
    }

    $: {
        const incoming = canon(scores);
        if (incoming !== synced) {
            synced = incoming;
            tiers = toTiers(scores);
        }
    }

    $: {
        const next = toScores(tiers);
        const json = canon(next);
        if (json !== synced) {
            synced = json;
            dispatch("change", next);
        }
    }

    function addTier() {
        tiers = [...tiers, { score: 1, names: [] }];
    }

    function removeTier(i) {
        tiers = tiers.filter((_, j) => j !== i);
    }
</script>

<div class="tiers">
    {#each tiers as tier, i}
        <div class="tier" class:pos={tier.score > 0} class:neg={tier.score < 0}>
            <input type="number" step="0.5" min="-10" max="10" bind:value={tier.score} aria-label="Score" />
            <div class="names">
                <ChampionPicker bind:selectedChampions={tier.names} {placeholder} />
            </div>
            <button type="button" title="Remove this tier" on:click={() => removeTier(i)}>✕</button>
        </div>
    {/each}
    <button type="button" class="add" on:click={addTier}>+ Add tier</button>
</div>

<style>
    .tiers {
        display: flex;
        flex-direction: column;
        gap: 6px;
    }

    .tier {
        display: grid;
        grid-template-columns: 70px 1fr auto;
        gap: 8px;
        align-items: start;
    }

    .tier input {
        width: 100%;
        box-sizing: border-box;
        padding: 6px 8px;
        border-radius: var(--radius);
        border: 1px solid var(--border);
        background: var(--bg);
        color: var(--text);
        font-weight: 600;
    }

    .pos input {
        color: #4caf7a;
    }

    .neg input {
        color: #e06c6c;
    }

    button {
        background: none;
        border: 1px solid var(--border);
        border-radius: var(--radius);
        color: var(--text);
        cursor: pointer;
        padding: 5px 9px;
    }

    .add {
        align-self: flex-start;
        font-size: .8rem;
        opacity: .8;
    }
</style>
