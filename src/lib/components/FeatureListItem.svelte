<script>
    import { ArrowRight } from "@lucide/svelte";
    import FeatureToggle from "./FeatureToggle.svelte";

    export let feature; // { id, name, enabled }
</script>

<li class="list-row">
    <span class="row-lead"><span class="dot" class:on={feature.enabled}></span></span>
    <a href={`/features/${feature.id}`} class="row-main name">
        <span class="row-title">{feature.name}</span>
        <ArrowRight size={14} aria-hidden="true" />
    </a>
    <FeatureToggle id={feature.id} enabled={feature.enabled} />
</li>

<style>
    .name {
        color: var(--text);
        align-items: center;
        gap: var(--sp-2);
    }
    .name:hover {
        color: var(--accent-hover);
        text-decoration: none;
    }
</style>
