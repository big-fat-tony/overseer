<script>
    // Decoded games of other players: found by rank, patch and champion.
    import { onMount } from "svelte"
    import { viewerHeads } from "$lib/commands.js"
    import { choices, pick, rows } from "$lib/review/library.js"
    import { ChevronRight, LoaderCircle, Rotate3d, Search } from "@lucide/svelte"

    /** @type {import("$lib/review/library.js").Game[]} */
    export let games = []

    const FEW = 20
    /** @type {import("$lib/review/library.js").Head[] | null} */
    let heads = null
    let rank = ""
    let patch = ""
    let champion = ""
    let shown = FEW

    onMount(async () => {
        try {
            heads = await viewerHeads(games.map((g) => g.gameId))
        } catch (e) {
            // the games can be opened all the same
            heads = []
        }
    })

    $: all = heads ? rows(games, heads) : []
    $: there = choices(all)
    $: found = pick(all, { rank, patch, champion })
    // (another search begins at the top)
    $: (rank, patch, champion), (shown = FEW)
</script>

<div class="field-row">
    <div class="field">
        <label for="others-champion">Champion</label>
        <div class="input-wrap">
            <Search size={16} aria-hidden="true" />
            <input id="others-champion" class="input" type="search" placeholder="Ashe, Braum" bind:value={champion} />
        </div>
    </div>
    <div class="field">
        <label for="others-rank">Rank</label>
        <select id="others-rank" class="input" bind:value={rank}>
            <option value="">All ranks</option>
            {#each there.ranks as r}<option value={r}>{r}</option>{/each}
            {#if there.noRank && there.ranks.length}<option value="none">Not known</option>{/if}
        </select>
    </div>
    <div class="field">
        <label for="others-patch">Patch</label>
        <select id="others-patch" class="input" bind:value={patch}>
            <option value="">All patches</option>
            {#each there.patches as p}<option value={p}>{p}</option>{/each}
        </select>
    </div>
</div>

{#if !heads}
    <p class="muted small" role="status"><LoaderCircle size={14} class="spin" aria-hidden="true" /> Reading the games</p>
{:else if !found.length}
    <p class="muted small" role="status">No game fits.</p>
{:else}
    <ul class="rows">
        {#each found.slice(0, shown) as g (g.gameId)}
            <li>
                <a class="list-row" href="/review/{g.gameId}/replay">
                    <span class="row-lead"><Rotate3d size={16} aria-hidden="true" /></span>
                    <div class="row-main">
                        <span class="row-title">{g.title}</span>
                        <span class="row-meta">{g.about}</span>
                    </div>
                    <ChevronRight size={16} aria-hidden="true" class="muted" />
                </a>
            </li>
        {/each}
    </ul>
    {#if found.length > shown}
        <div class="cluster">
            <button class="btn btn-sm btn-ghost" on:click={() => (shown += 50)}>Show more</button>
            <span class="muted small">{shown} of {found.length}</span>
        </div>
    {/if}
{/if}

<style>
    .small {
        font-size: var(--fs-sm);
        margin: 0;
    }
</style>
