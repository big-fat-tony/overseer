<script>
    import { leagueLogs } from "$lib/stores/logs.js";
    import JsonLogViewer from "$lib/components/JsonLogViewer.svelte";
</script>

<h1>League Event Log</h1>

<JsonLogViewer entries={$leagueLogs} />
