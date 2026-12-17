<script>
    import { useFeatureSettings } from "$lib/features/useFeatureSettings.js"
    import PageHead from "$lib/components/PageHead.svelte"
    import { CircleCheckBig } from "@lucide/svelte"

    let delay = 0
    const { settings, loaded, saveSetting } = useFeatureSettings("MatchReady")

    $: if ($loaded) {
        delay = $settings.delayMs ?? 0
    }
</script>

<div class="page">
    <PageHead icon={CircleCheckBig} title="Accept match" feature="MatchReady"
              sub="Accepts the ready check for you when a match is found." />

    {#if $loaded}
        <section class="section">
            <div class="section-head"><h3>Timing</h3></div>
            <div class="field slider">
                <label for="delay-slider">Auto-accept delay</label>
                <input
                        id="delay-slider"
                        type="range"
                        min="0"
                        max="11000"
                        bind:value={delay}
                        on:input={() => saveSetting("delayMs", delay)}
                />
                <span class="value num">{delay} ms</span>
                <span class="field-help">How long to wait after the ready check pops before accepting.</span>
            </div>
        </section>
    {/if}
</div>

<style>
    .slider {
        display: grid;
        grid-template-columns: 1fr auto;
        gap: 6px var(--sp-3);
        align-items: center;
        max-width: 420px;
    }

    .slider label, .slider .field-help {
        grid-column: 1 / -1;
    }

    .slider input {
        width: 100%;
        margin: 0;
    }

    .value {
        min-width: 8ch;
        text-align: right;
        font-weight: 600;
        font-size: var(--fs-base);
    }
</style>
