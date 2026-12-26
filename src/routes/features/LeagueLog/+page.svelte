<script>
    import { onMount } from "svelte";
    import { leagueLogs, watchLogs } from "$lib/stores/logs.js";
    import JsonLogViewer from "$lib/components/JsonLogViewer.svelte";
    import PageHead from "$lib/components/PageHead.svelte";
    import { ScrollText } from "@lucide/svelte";

    onMount(() => watchLogs("league"));
</script>

<div class="page log-page">
    <PageHead icon={ScrollText} title="League Event Log" sub="Every event the client sends, newest first" feature="LeagueLog" />

    <JsonLogViewer entries={$leagueLogs} />
</div>

<style>
    .log-page {
        gap: var(--sp-4);
    }
</style>
