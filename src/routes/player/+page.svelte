<script>
    // The pop-out video window: one recording filling its own window (see $lib/videos/popout.js).
    import { onMount, onDestroy } from "svelte"
    import { listen, emitTo } from "@tauri-apps/api/event"
    import { getCurrentWindow } from "@tauri-apps/api/window"
    import VideoPlayer from "$lib/components/VideoPlayer.svelte"
    import { poppedArgs } from "$lib/videos/popout.js"

    let args = poppedArgs()
    /** bumped to remount the player on a new video */
    let key = 0
    /** @type {any} */
    let player
    /** @type {(() => void)[]} */
    const unlisten = []

    onMount(async () => {
        unlisten.push(
            await listen("player-load", (e) => {
                args = e.payload
                key++
                getCurrentWindow().setTitle(args?.title || "Overseer video").catch(() => {})
            }),
            await listen("player-seek", (e) => player?.seekTo(Number(e.payload))),
            await getCurrentWindow().onCloseRequested(() => {
                emitTo("main", "player-closed", null).catch(() => {})
            }),
        )
    })
    onDestroy(() => unlisten.forEach((u) => u()))

    function moment(/** @type {CustomEvent} */ e) {
        emitTo("main", "player-moment", e.detail).catch(() => {})
    }
    function close() {
        emitTo("main", "player-closed", null).catch(() => {})
        getCurrentWindow().close()
    }
</script>

{#if args}
    {#key key}
        <VideoPlayer bind:this={player} path={args.path} start={args.start} title={args.title} chapters={args.chapters ?? []} info={args.info} gameId={args.gameId ?? 0}
                     canMark={!!args.canMark} windowed on:moment={moment} on:close={close} />
    {/key}
{:else}
    <p class="empty">No video to play.</p>
{/if}
