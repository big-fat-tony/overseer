<script>
    // Dodging real skill shots in 3D. All of it is in the viewer's module (viewer/crates/train and
    // web/src/train.rs, WebAssembly), which loads only when this page or a replay opens.
    import { onMount, onDestroy } from "svelte"
    import { convertFileSrc } from "@tauri-apps/api/core"
    import { dodgeChroma, dodgeChromas, dodgeMouse, dodgeScreen, viewerHeads, viewerSounds, viewerState, wadSwapSkins } from "$lib/commands.js"
    import { viewerOptions } from "$lib/review/prepare.js"
    import OwnFigures from "$lib/components/review/OwnFigures.svelte"
    import { ownGames } from "$lib/review/library.js"
    import { mouseKeeper } from "$lib/dodge/mouse.js"
    import { TriangleAlert } from "@lucide/svelte"

    /** @type {HTMLElement} */
    let host
    /** @type {any} */
    let trainer = null
    let gone = false
    /** @type {ReturnType<typeof mouseKeeper> | null} */
    let mouse = null
    /** Why there is nothing to see. */
    let trouble = ""

    // convertFileSrc also encodes the slashes, so it only gives the address of the scheme
    const at = (/** @type {string} */ path) => convertFileSrc("", "viewer").replace(/\/$/, "") + "/" + path

    /** @type {any} */
    let made
    /** Overseer's own figures are shown although League's models are here. */
    let ownInstead = false

    onMount(async () => {
        try {
            // built by `pnpm viewer` into static/, not a module of this app
            const code = "/viewer/ovr_web.js"
            made = await import(/* @vite-ignore */ code)
            await made.default()
        } catch (e) {
            trouble = "The 3D viewer is not part of this build."
            return
        }
        await start()
    })
    async function start() {
        try {
            // (first, as the trainer reads it: which chromas there are)
            await dodgeChromas().catch(() => {})
            const [files, game] = await Promise.all([viewerState(), dodgeScreen().catch(() => null)])
            // the shots that hit the player in their last games can be played again
            const games = ownGames(files.games ?? [], [])
            const heads = await viewerHeads(games.map((g) => g.gameId)).catch(() => [])
            const list = ownGames(games, heads).map((g) => ({ url: at(`games/${g.gameId}`), title: g.title }))
            if (gone) return
            mouse = mouseKeeper(dodgeMouse)
            trainer = new made.Trainer(host, { ...viewerOptions(files, at), volume: game?.volume, cursor: game?.cursor, keys: game?.keys, skins: wadSwapSkins, chroma: dodgeChroma, sounds: viewerSounds, games: list, runs: mouse.runs })
            ownInstead = files.ownInstead
        } catch (e) {
            trouble = `The trainer could not start: ${e}`
        }
    }
    function end() {
        // (first, and whatever the trainer does then)
        mouse?.close()
        trainer?.destroy()
        mouse = trainer = null
    }
    /** League's models were chosen: the trainer again, with them. */
    function withLeagues() {
        ownInstead = false
        end()
        start()
    }
    onDestroy(() => {
        gone = true
        end()
    })
</script>

<div class="trainer" class:with-line={ownInstead && !trouble}>
    {#if trouble}
        <div class="empty">
            <div class="empty-icon"><TriangleAlert size={24} aria-hidden="true" /></div>
            <h2>Nothing to show</h2>
            <p>{trouble}</p>
        </div>
    {/if}
    <div class="host" class:hidden={!!trouble} bind:this={host}></div>
    {#if ownInstead && !trouble}<div class="line"><OwnFigures on:change={withLeagues} /></div>{/if}
</div>

<style>
    .trainer {
        position: relative;
        height: 100%;
        display: flex;
        flex-direction: column;
    }
    .host {
        flex: 1;
        min-height: 0;
    }
    /* under the start screen, which leaves it its room, and never during a round */
    .line {
        position: absolute;
        bottom: var(--sp-2);
        left: 50%;
        transform: translateX(-50%);
        width: min(680px, calc(100% - 24px));
    }
    .with-line :global(.ovr-train-panel:not(.aside)) {
        max-height: calc(100% - 128px);
    }
    .trainer:has(:global(.ovr-train.playing), :global(.ovr-train-hud.on), :global(.ovr-train-panel.aside.on)) .line {
        display: none;
    }
    .hidden {
        display: none;
    }
    .trainer > .empty {
        margin: auto;
    }
</style>
