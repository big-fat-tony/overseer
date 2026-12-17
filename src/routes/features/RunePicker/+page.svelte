<script>
    import { onMount } from "svelte";
    import { listRunePages } from "$lib/commands.js";
    import { goto } from "$app/navigation";
    import { runesData } from "$lib/runes/data.js";
    import { iconUrl } from "$lib/iconUrl.js";
    import PageHead from "$lib/components/PageHead.svelte";
    import { Hexagon, Plus, ChevronRight } from "@lucide/svelte";

    let pages = [];
    let loaded = false;

    onMount(async () => {
        pages = await listRunePages();
        loaded = true;
    });

    function createNew() {
        goto("/features/RunePicker/new");
    }

    function findTree(id) {
        return runesData.find(t => t.id === id);
    }
</script>

<div class="page">
    <PageHead icon={Hexagon} title="Runes" sub="Rune pages set for you when you pick a champion." feature="RunePicker">
        <button slot="actions" class="btn btn-primary" on:click={createNew}>
            <Plus size={16} strokeWidth={1.75} aria-hidden="true" />New Rune Page
        </button>
    </PageHead>

    <section class="section">
        <div class="section-head"><h3>Your pages</h3></div>

        {#if pages.length}
            <div class="rows">
                {#each pages as page}
                    {@const primaryTree = findTree(page.primary_tree_id)}
                    {@const secondaryTree = findTree(page.secondary_tree_id)}

                    <a class="list-row" href={`/features/RunePicker/${page.id}`}>
                        <div class="row-lead trees">
                            {#if primaryTree}
                                <img class="tree primary" src={iconUrl(primaryTree.icon)} alt="primary tree" />
                            {/if}
                            {#if secondaryTree}
                                <img class="tree secondary" src={iconUrl(secondaryTree.icon)} alt="secondary tree" />
                            {/if}
                        </div>

                        <div class="row-main">
                            <span class="row-title">{page.name}</span>
                            {#if page.champions?.length || page.role}
                                <span class="row-meta">
                                    {[page.champions?.length ? page.champions.join(", ") : null, page.role].filter(Boolean).join(" · ")}
                                </span>
                            {/if}
                        </div>

                        <ChevronRight size={16} strokeWidth={1.75} aria-hidden="true" class="go" />
                    </a>
                {/each}
            </div>
        {:else if loaded}
            <div class="empty">
                <div class="empty-icon"><Hexagon size={28} strokeWidth={1.5} aria-hidden="true" /></div>
                <div class="empty-title">No rune pages yet</div>
                <p>Make a page and assign it to champions; it's set when you pick one.</p>
                <button class="btn" on:click={createNew}><Plus size={16} strokeWidth={1.75} aria-hidden="true" />New Rune Page</button>
            </div>
        {/if}
    </section>
</div>

<style>
    a.list-row {
        color: inherit;
        text-decoration: none;
    }

    .trees {
        width: 64px;
    }

    .tree {
        border-radius: 50%;
        background: var(--surface-3);
        object-fit: contain;
    }

    .tree.primary {
        width: 32px;
        height: 32px;
        padding: 3px;
        box-shadow: 0 0 0 1px var(--accent-line);
    }

    .tree.secondary {
        width: 22px;
        height: 22px;
        padding: 2px;
    }

    .list-row :global(.go) {
        color: var(--text-muted);
    }
</style>
