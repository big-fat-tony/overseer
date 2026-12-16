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
            <select value={id} on:change={(e) => set(i, Number(e.currentTarget.value))} aria-label={`Spell ${i + 1}`}>
                {#each SPELLS as s}<option value={s.id}>{s.name}</option>{/each}
            </select>
        </label>
    {/each}
</div>

<style>
    .pair {
        display: flex;
        gap: 0.6rem;
    }

    .slot {
        display: flex;
        align-items: center;
        gap: 0.35rem;
    }

    img {
        width: 28px;
        height: 28px;
        border-radius: 4px;
        border: 1px solid var(--border-strong);
    }

    select {
        padding: 6px 8px;
        border-radius: 6px;
        border: 1px solid var(--border-strong);
        background: var(--surface);
        color: var(--text);
        font-weight: 600;
    }
</style>
