<script>
    import { createEventDispatcher } from "svelte";
    import ChampionPicker from "$lib/components/ChampionPicker.svelte";
    import { Plus, X } from "@lucide/svelte";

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
            <input class="input input-num input-sm" type="number" step="0.5" min="-10" max="10"
                   bind:value={tier.score} aria-label="Score" />
            <div class="names">
                <ChampionPicker bind:selectedChampions={tier.names} {placeholder} />
            </div>
            <button type="button" class="btn btn-ghost btn-icon btn-sm" aria-label="Remove this tier"
                    title="Remove this tier" on:click={() => removeTier(i)}>
                <X size={14} strokeWidth={2} aria-hidden="true" />
            </button>
        </div>
    {/each}
    <button type="button" class="btn btn-sm add" on:click={addTier}>
        <Plus size={14} strokeWidth={2} aria-hidden="true" />Add tier
    </button>
</div>

<style>
    .tiers {
        display: flex;
        flex-direction: column;
        gap: var(--sp-2);
    }

    .tier {
        display: grid;
        grid-template-columns: 72px minmax(0, 1fr) auto;
        gap: var(--sp-2);
        align-items: start;
    }

    .tier .input {
        width: 100%;
        font-weight: 600;
    }

    .names {
        min-width: 0;
    }

    .pos .input {
        color: var(--pos);
    }

    .neg .input {
        color: var(--neg);
    }

    .add {
        align-self: flex-start;
    }
</style>
