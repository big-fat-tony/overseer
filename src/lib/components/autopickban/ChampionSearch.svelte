<script>
    import { onMount } from "svelte";
    import { createEventDispatcher } from "svelte";
    import { listChampions } from "$lib/commands.js";
    import { tileUrl } from "$lib/championArt.js";
    import { Search } from "@lucide/svelte";

    const dispatch = createEventDispatcher();

    let champions = [];
    let query = "";
    let filtered = [];
    let open = false;

    onMount(async () => {
        champions = await listChampions();
        filtered = champions;
    });

    const search = () => {
        filtered = champions.filter(([n]) =>
            n.toLowerCase().includes(query.toLowerCase())
        );
        open = query.length > 0;
    };

    const pick = (champ) => {
        query = champ[0];
        open = false;
        dispatch("select", champ);
    };

    const tile = (name) => tileUrl(name);
</script>

<div class="autocomplete">
    <div class="input-wrap">
        <Search size={16} strokeWidth={1.75} aria-hidden="true" />
        <input
                class="input"
                type="text"
                placeholder="Add a champion…"
                aria-label="Add a champion"
                bind:value={query}
                on:input={search}
                on:focus={() => (open = true)}
        />
    </div>

    {#if open}
        <ul class="dropdown">
            {#each filtered as champ}
                <li>
                    <button type="button" class="option" on:click={() => pick(champ)}>
                        <img src={tile(champ[0])} alt="" loading="lazy" />{champ[0]}
                    </button>
                </li>
            {/each}
        </ul>
    {/if}
</div>

<style>
    .autocomplete {
        position: relative;
    }

    .dropdown {
        position: absolute;
        top: calc(100% + var(--sp-1));
        left: 0;
        right: 0;
        margin: 0;
        list-style: none;
        background: var(--surface-3);
        border: 1px solid var(--border-strong);
        border-radius: var(--radius);
        padding: var(--sp-1);
        max-height: 240px;
        overflow-y: auto;
        box-shadow: var(--shadow);
        animation: fadeSlide var(--dur, 200ms) var(--ease);
        z-index: 30;
    }

    /* menu items: flat, left-aligned, not the default button look */
    .option {
        width: 100%;
        height: auto;
        justify-content: flex-start;
        gap: var(--sp-2);
        padding: var(--sp-1) var(--sp-2);
        background: transparent;
        border: 0;
        border-radius: var(--radius-sm);
        font-size: var(--fs-base);
        font-weight: 500;
        color: var(--text);
    }

    .option:hover, .option:focus-visible {
        background: var(--accent-soft);
        color: var(--text);
    }

    .option img {
        width: 22px;
        height: 22px;
        border-radius: 2px;
    }

    @keyframes fadeSlide {
        from { opacity: 0; transform: translateY(4px); }
        to { opacity: 1; transform: translateY(0); }
    }
</style>
