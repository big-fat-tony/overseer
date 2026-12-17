<script>
    import { listFeatures } from "$lib/commands.js";
    import PageHead from "$lib/components/PageHead.svelte";
    import { SlidersHorizontal, CircleX } from "@lucide/svelte";

    export let params;
    let feature = null;

    async function load() {
        const all = await listFeatures();
        feature = all.find((f) => f.id === params.id) ?? null;
    }

    load();
</script>

<div class="page">
    {#if feature}
        <PageHead icon={SlidersHorizontal} title={feature.name} sub="ID: {feature.id}" feature={feature.id} />
        <div class="empty">
            <div class="empty-icon"><SlidersHorizontal size={28} strokeWidth={1.5} /></div>
            <div class="empty-title">Enabled: {feature.enabled ? "Yes" : "No"}</div>
            <p>(No custom UI implemented for this feature yet.)</p>
        </div>
    {:else}
        <div class="notice error"><CircleX size={16} aria-hidden="true" /><span>Unknown feature: {params.id}</span></div>
    {/if}
</div>
