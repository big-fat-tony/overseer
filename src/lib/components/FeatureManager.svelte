<script>
    import { listFeatures } from "$lib/commands.js";
    import FeatureListItem from "./FeatureListItem.svelte";

    let features = [];

    async function load() {
        features = await listFeatures();
    }

    load();
</script>

<section class="section">
    <div class="section-head"><h3>Features</h3></div>

    <ul class="rows">
        {#each features as feature}
            <FeatureListItem {feature} />
        {/each}
    </ul>
</section>
