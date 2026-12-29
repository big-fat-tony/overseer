<script>
    import Replay3d from "$lib/components/review/Replay3d.svelte"

    /** @type {import("./$types").PageData} */
    export let data
</script>

<!-- SvelteKit keeps the page when only the address changes: another replay is begun anew -->
{#key data.key}
    <Replay3d gameId={data.gameId} start={data.start} videoPath={data.videoPath} speed={data.speed} play={data.play} />
{/key}
