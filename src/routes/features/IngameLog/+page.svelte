<script>
    import { onMount } from "svelte";
    import { ingameLogs, watchLogs } from "$lib/stores/logs.js";
    import JsonLogViewer from "$lib/components/JsonLogViewer.svelte";
    import PageHead from "$lib/components/PageHead.svelte";
    import { SquareTerminal } from "@lucide/svelte";

    onMount(() => watchLogs("ingame"));
</script>

<div class="page log-page">
    <PageHead icon={SquareTerminal} title="In-Game Event Log" sub="Every in-game API event, newest first" feature="IngameLog" />

    <JsonLogViewer entries={$ingameLogs} />
</div>

<style>
    .log-page {
        gap: var(--sp-4);
    }
</style>
