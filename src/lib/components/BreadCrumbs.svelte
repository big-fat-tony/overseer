<script>
    import { page } from "$app/stores";
    import { onMount } from "svelte";
    import { listRunePages } from "$lib/commands.js";
    import { ChevronRight } from "@lucide/svelte";

    let runePages = [];

    onMount(async () => {
        runePages = await listRunePages().catch(() => []);
    });

    $: segments = $page.url.pathname
        .split("/")
        .filter(Boolean)
        .map((s, i, arr) => {
            const href = "/" + arr.slice(0, i + 1).join("/");
            let label = s.replace(/-/g, " ");

            label = label.charAt(0).toUpperCase() + label.slice(1);

            // Rune page special-case: replace UUID with rune name
            if (arr[1] === "RunePicker" && i === 2) {
                const match = runePages.find(p => p.id === s);
                if (match) label = match.name;
            }

            return { label, href, isLast: i === arr.length - 1 };
        });
</script>

<nav class="crumbs" aria-label="Breadcrumb">
    {#each segments as seg, i}
        {#if seg.isLast}
            <span class="crumb current" aria-current="page">{seg.label}</span>
        {:else}
            <a class="crumb" href={seg.href}>{seg.label}</a>
            <ChevronRight size={14} aria-hidden="true" />
        {/if}
    {/each}
</nav>

<style>
    .crumbs {
        display: flex;
        align-items: center;
        gap: var(--sp-1);
        font-size: var(--fs-sm);
        color: var(--text-faint);
    }

    .crumb {
        color: var(--text-muted);
        white-space: nowrap;
    }

    a.crumb:hover {
        color: var(--text);
    }

    .crumb.current {
        color: var(--text);
        font-weight: 600;
    }
</style>
