<script>
    // What is new, version by version: new, better, fixed, and with each what to test.
    import { dateName, grouped, versionName } from "$lib/news.js"
    import { ListChecks, TriangleAlert } from "@lucide/svelte"

    /** @type {import("$lib/news.js").Release[]} */
    export let releases = []

    const BADGE = { new: "accent", better: "info", fixed: "ok" }
</script>

{#each releases as r (r.version)}
    <section class="section">
        <div class="section-head">
            <h3>{versionName(r.version)}</h3>
            {#if r.date}<span class="muted small num">{dateName(r.date)}</span>{/if}
        </div>
        {#if r.summary}<p>{r.summary}</p>{/if}
        {#each grouped(r.entries) as g (g.kind)}
            <div class="group">
                <h4><span class="badge {BADGE[g.kind]}">{g.title}</span></h4>
                <ul>
                    {#each g.entries as e}
                        <li>
                            <div>{e.text} {#if e.where}<span class="muted small">{e.where}</span>{/if}</div>
                            {#if e.test}
                                <div class="test">
                                    <ListChecks size={14} strokeWidth={2} aria-hidden="true" />
                                    <span><b>What to test:</b> {e.test}</span>
                                </div>
                            {/if}
                            {#if e.known}
                                <div class="known muted small">
                                    <TriangleAlert size={14} strokeWidth={2} aria-hidden="true" />
                                    <span>Known: {e.known}</span>
                                </div>
                            {/if}
                        </li>
                    {/each}
                </ul>
            </div>
        {:else}
            <p class="muted">This version came without notes.</p>
        {/each}
    </section>
{/each}

<style>
    .group {
        display: grid;
        grid-template-columns: 72px minmax(0, 1fr);
        gap: var(--sp-3);
    }
    .group + .group {
        margin-top: var(--sp-2);
    }
    h4 {
        margin: 0;
        font-size: var(--fs-base);
        line-height: 1.5;
    }
    ul {
        display: flex;
        flex-direction: column;
        gap: var(--sp-4);
        margin: 0;
        padding: 0;
        list-style: none;
    }
    li {
        max-width: 72ch;
        overflow-wrap: anywhere;
    }
    li .small {
        margin-left: var(--sp-1);
    }
    .test,
    .known {
        display: flex;
        align-items: flex-start;
        gap: var(--sp-2);
        margin: var(--sp-1) 0 0;
    }
    .test {
        padding: var(--sp-2) var(--sp-3);
        border-left: 2px solid var(--accent);
        background: var(--accent-soft);
        font-size: var(--fs-sm);
    }
    .test b {
        color: var(--accent);
        font-weight: 600;
    }
    .test > :global(svg),
    .known > :global(svg) {
        flex: none;
        margin-top: 2px;
    }
    .test > :global(svg) {
        color: var(--accent);
    }
    @media (max-width: 1000px) {
        .group {
            grid-template-columns: minmax(0, 1fr);
            gap: var(--sp-2);
        }
    }
</style>
