<script>
    import { onMount } from "svelte"
    import { goto } from "$app/navigation"
    import { listItemBuilds } from "$lib/commands.js"
    import { loadItemCatalog, itemIconUrl } from "$lib/items/catalog.js"

    let builds = []
    let catalog = null

    onMount(async () => {
        builds = await listItemBuilds()
        catalog = await loadItemCatalog().catch(() => null)
    })

    const firstItems = (build) => (build.blocks.find(b => b.items.length)?.items ?? []).slice(0, 6)
</script>

<main class="build-list">
    <section class="header">
        <div>
            <h1>Champion Builds</h1>
            <p class="sub">When you pick a champion, its items and skill order go into the shop's Recommended tab, and its summoner spells are set.</p>
        </div>
        <button class="new-button" on:click={() => goto("/features/ItemSets/new")}>
            New Build
        </button>
    </section>

    <section class="items">
        {#each builds as build (build.id)}
            <div
                    class="item"
                    role="button"
                    tabindex="0"
                    on:click={() => goto(`/features/ItemSets/${build.id}`)}
                    on:keydown={(e) => e.key === "Enter" && goto(`/features/ItemSets/${build.id}`)}
            >
                <div class="info">
                    <h3>{build.name}</h3>
                    <p>{build.champions.join(", ")} · {build.role ?? "any role"}</p>
                </div>

                {#if catalog}
                    <div class="icons">
                        {#each firstItems(build) as id}
                            <img src={itemIconUrl(catalog.version, id)} alt={catalog.byId.get(id)?.name ?? id} />
                        {/each}
                    </div>
                {/if}
            </div>
        {:else}
            <p class="sub">No item builds yet.</p>
        {/each}
    </section>
</main>

<style>
    .build-list {
        padding: 2rem;
        display: grid;
        gap: 1.5rem;
    }

    .header {
        display: flex;
        justify-content: space-between;
        align-items: center;
        gap: 1rem;
    }

    .sub {
        color: var(--text-muted);
        margin: 0.2rem 0 0;
    }

    .items {
        display: grid;
        gap: 1rem;
    }

    .item {
        padding: 1rem;
        border-radius: 12px;
        border: 1px solid rgba(255, 255, 255, 0.08);
        background: rgba(255, 255, 255, 0.03);
        cursor: pointer;
        display: flex;
        justify-content: space-between;
        align-items: center;
        gap: 1rem;
    }

    .info {
        display: grid;
        gap: 0.1rem;
    }

    .info p {
        margin: 0;
        color: var(--text-muted);
    }

    h3 {
        margin: 0;
    }

    .icons {
        display: flex;
        gap: 4px;
    }

    .icons img {
        width: 32px;
        height: 32px;
        border-radius: 4px;
        border: 1px solid var(--border-strong);
    }

    .new-button {
        padding: 0.6rem 1.2rem;
        border-radius: 999px;
        border: none;
        background: var(--accent);
        color: var(--surface);
        font-weight: 600;
        cursor: pointer;
        white-space: nowrap;
    }
</style>
