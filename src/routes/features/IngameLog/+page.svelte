<script>
    import { ingameLogs } from "$lib/stores/logs.js";
    import JsonLogViewer from "$lib/components/JsonLogViewer.svelte";
</script>

<h1>In-Game Event Log</h1>

<JsonLogViewer entries={$ingameLogs} />
