<script>
    import { onMount } from "svelte"
    import { goto } from "$app/navigation"
    import { listItemBuilds } from "$lib/commands.js"
    import { loadItemCatalog, itemIconUrl } from "$lib/items/catalog.js"
    import PageHead from "$lib/components/PageHead.svelte"
    import { Backpack, Plus, ChevronRight } from "@lucide/svelte"

    let builds = []
    let catalog = null
    let loaded = false

    onMount(async () => {
        builds = await listItemBuilds()
        loaded = true
        catalog = await loadItemCatalog().catch(() => null)
    })

    const firstItems = (build) => (build.blocks.find(b => b.items.length)?.items ?? []).slice(0, 6)
    const newBuild = () => goto("/features/ItemSets/new")
</script>

<div class="page">
    <PageHead
            icon={Backpack}
            title="Item sets"
            sub="When you pick a champion, its items and skill order go into the shop's Recommended tab, and its summoner spells are set."
            feature="ItemSets"
    >
        <button slot="actions" class="btn btn-primary" on:click={newBuild}>
            <Plus size={16} strokeWidth={1.75} aria-hidden="true" />New Build
        </button>
    </PageHead>

    <section class="section">
        <div class="section-head"><h3>Champion builds</h3></div>

        {#if builds.length}
            <div class="rows">
                {#each builds as build (build.id)}
                    <a class="list-row" href={`/features/ItemSets/${build.id}`}>
                        <Backpack size={16} strokeWidth={1.75} aria-hidden="true" class="lead" />

                        <div class="row-main">
                            <span class="row-title">{build.name}</span>
                            <span class="row-meta">{build.champions.join(", ")} · {build.role ?? "any role"}</span>
                        </div>

                        <div class="trail">
                            {#if catalog}
                                <div class="icons">
                                    {#each firstItems(build) as id}
                                        <img src={itemIconUrl(catalog.version, id)} alt={catalog.byId.get(id)?.name ?? id} />
                                    {/each}
                                </div>
                            {/if}
                            <ChevronRight size={16} strokeWidth={1.75} aria-hidden="true" class="go" />
                        </div>
                    </a>
                {/each}
            </div>
        {:else if loaded}
            <div class="empty">
                <div class="empty-icon"><Backpack size={28} strokeWidth={1.5} aria-hidden="true" /></div>
                <div class="empty-title">No item builds yet</div>
                <p>Make a build and assign it to champions; it goes into the shop when you pick one.</p>
                <button class="btn" on:click={newBuild}><Plus size={16} strokeWidth={1.75} aria-hidden="true" />New Build</button>
            </div>
        {/if}
    </section>
</div>

<style>
    a.list-row {
        color: inherit;
        text-decoration: none;
    }

    .list-row :global(.lead),
    .list-row :global(.go) {
        color: var(--text-muted);
    }

    .trail {
        display: flex;
        align-items: center;
        gap: var(--sp-3);
    }

    .icons {
        display: flex;
        gap: var(--sp-1);
    }

    .icons img {
        width: 28px;
        height: 28px;
        border-radius: var(--radius-sm);
        border: 1px solid var(--border);
    }
</style>
