<script>
    import { onMount } from "svelte"
    import { listChampions } from "$lib/commands.js"
    import { tileUrl } from "$lib/championArt.js"
    import { X, Search } from "@lucide/svelte"

    export let selectedChampions = []
    export let placeholder = "Assign to champions..."

    let champions = []
    let query = ""
    let filtered = []
    let open = false
    const icon = (name) => tileUrl(name) || null

    onMount(async () => {
        champions = await listChampions()
        filtered = champions
    })

    const search = () => {
        filtered = champions.filter(([n]) =>
            n.toLowerCase().includes(query.toLowerCase())
        )
        open = query.length > 0
    }

    const pick = (champ) => {
        const name = champ[0]
        if (!selectedChampions.includes(name)) {
            selectedChampions = [...selectedChampions, name]
        }
        query = ""
        open = false
        filtered = champions
    }

    const remove = (name) => {
        selectedChampions = selectedChampions.filter(c => c !== name)
    }
</script>

<div class="champ-picker">

    {#if selectedChampions.length}
        <div class="cluster">
            {#each selectedChampions as champ}
                <span class="chip">
                    {#if icon(champ)}<img src={icon(champ)} alt="" />{/if}
                    {champ}
                    <button type="button" aria-label={`Remove ${champ}`} title="Remove" on:click={() => remove(champ)}>
                        <X size={12} strokeWidth={2} aria-hidden="true" />
                    </button>
                </span>
            {/each}
        </div>
    {/if}

    <div class="autocomplete">
        <div class="input-wrap">
            <Search size={16} strokeWidth={1.75} aria-hidden="true" />
            <input
                    class="input"
                    type="text"
                    bind:value={query}
                    on:input={search}
                    on:focus={() => open = true}
                    {placeholder}
            />
        </div>

        {#if open}
            <ul class="dropdown">
                {#each filtered as champ}
                    <li>
                        <button
                                type="button"
                                class="option"
                                on:click={() => pick(champ)}
                        >
                            {#if icon(champ[0])}<img src={icon(champ[0])} alt="" loading="lazy" />{/if}
                            {champ[0]}
                        </button>
                    </li>
                {/each}
            </ul>
        {/if}
    </div>

</div>

<style>
    .champ-picker {
        display: grid;
        gap: var(--sp-2);
    }

    .chip > button {
        display: inline-grid;
        place-items: center;
    }

    .autocomplete {
        position: relative;
    }

    .dropdown {
        position: absolute;
        top: calc(100% + var(--sp-1));
        left: 0;
        right: 0;
        list-style: none;
        margin: 0;
        padding: var(--sp-1);
        background: var(--surface-3);
        border: 1px solid var(--border-strong);
        border-radius: var(--radius);
        max-height: 220px;
        overflow-y: auto;
        box-shadow: var(--shadow);
        z-index: 30;
    }

    .option {
        display: flex;
        align-items: center;
        justify-content: flex-start;
        gap: var(--sp-2);
        width: 100%;
        height: 32px;
        padding: 0 var(--sp-2);
        text-align: left;
        background: transparent;
        border: 0;
        border-radius: var(--radius-sm);
        color: var(--text);
        font-weight: 500;
    }

    .option:hover,
    .option:focus-visible {
        background: var(--accent-soft);
        color: var(--accent-hover);
    }

    .option img {
        width: 22px;
        height: 22px;
        border-radius: 2px;
    }
</style>
