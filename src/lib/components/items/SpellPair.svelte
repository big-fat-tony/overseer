<script>
    import { SPELLS, spellIconUrl } from "$lib/items/spells.js"

    /** Two spell ids. Choosing a spell that's in the other slot swaps them. */
    export let value = [21, 4]
    export let version = null

    function set(index, id) {
        const next = [...value]
        const other = next.indexOf(id)
        if (other !== -1 && other !== index) next[other] = next[index]
        next[index] = id
        value = next
    }
</script>

<div class="pair">
    {#each value as id, i}
        <label class="slot">
            {#if version}
                <img src={spellIconUrl(version, id)} alt="" />
            {/if}
            <select class="input" value={id} on:change={(e) => set(i, Number(e.currentTarget.value))} aria-label={`Spell ${i + 1}`}>
                {#each SPELLS as s}<option value={s.id}>{s.name}</option>{/each}
            </select>
        </label>
    {/each}
</div>

<style>
    .pair {
        display: flex;
        flex-wrap: wrap;
        gap: var(--sp-3);
    }

    .slot {
        display: flex;
        align-items: center;
        gap: var(--sp-2);
    }

    img {
        width: 28px;
        height: 28px;
        border-radius: var(--radius-sm);
        border: 1px solid var(--border);
    }

    select {
        width: auto;
        min-width: 120px;
    }
</style>
