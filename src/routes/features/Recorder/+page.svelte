<script>
    import { onMount, onDestroy } from "svelte"
    import { open } from "@tauri-apps/plugin-dialog"
    import { useFeatureSettings } from "$lib/features/useFeatureSettings.js"
    import { recorderStatus, recorderDefaultFolder, recorderMouseTrouble, recorderMouseKeysTrouble, replayRetry, revealInExplorer } from "$lib/commands.js"
    import { trouble } from "$lib/stores/replays.js"
    import PageHead from "$lib/components/PageHead.svelte"
    import { CircleDot, FolderOpen, Pencil, Clapperboard, TriangleAlert, RotateCw } from "@lucide/svelte"

    const qualities = [
        { id: "low", label: "Low", hint: "small files" },
        { id: "medium", label: "Medium", hint: "balanced" },
        { id: "high", label: "High", hint: "large files" },
        { id: "max", label: "Max", hint: "very large files" },
    ]
    const resolutions = ["native", "1440p", "1080p", "720p"]
    const stateLabels = {
        off: "Off: turn the Game Recorder on in Features",
        waiting: "Waiting for a game",
        recording: "Recording",
        saving: "Saving and writing chapters",
    }
    /** The status dot of each recorder state. */
    /** @type {Record<string, string>} */
    const stateDots = { waiting: "on", recording: "live", saving: "saving" }

    const { settings, loaded, saveSetting } = useFeatureSettings("Recorder")

    let defaultFolder = ""
    let status = null
    /** @type {string | null} */
    let mouseTrouble = null
    /** @type {string | null} */
    let keysTrouble = null
    let timer

    $: folder = $settings.folder || defaultFolder
    $: quality = $settings.quality ?? "medium"
    $: resolution = $settings.resolution ?? "1080p"
    $: fps = $settings.fps ?? 30
    $: rankedOnly = $settings.rankedOnly ?? false
    $: mouse = $settings.mouse ?? false
    $: downloadReplay = $settings.downloadReplay ?? true

    async function refresh() {
        status = await recorderStatus()
        mouseTrouble = await recorderMouseTrouble()
        keysTrouble = await recorderMouseKeysTrouble()
    }

    onMount(async () => {
        defaultFolder = await recorderDefaultFolder()
        await refresh()
        timer = setInterval(refresh, 2000)
    })

    onDestroy(() => clearInterval(timer))

    /** @param {number} ms */
    const retryTime = (ms) => new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })

    async function chooseFolder() {
        const picked = await open({ directory: true, defaultPath: folder })
        if (typeof picked === "string") saveSetting("folder", picked)
    }
</script>

<div class="page">
    <PageHead icon={CircleDot} title="Game Recorder" feature="Recorder"
              sub="Records each game to MP4, with kills, deaths, assists, objectives and towers as chapters." />

    {#if $loaded}
        {#if status}
            <section class="section">
                <div class="section-head"><h3>Status</h3></div>
                <ul class="rows">
                    <li class="list-row">
                        <span class="row-lead"><span class="dot {stateDots[status.state] ?? ''}"></span></span>
                        <div class="row-main">
                            <span class="row-title">{stateLabels[status.state] ?? status.state}</span>
                            {#if status.currentFile}<span class="row-meta" title={status.currentFile}>{status.currentFile}</span>{/if}
                        </div>
                        <span></span>
                    </li>
                    {#if status.room}
                        <li class="list-row">
                            <span class="row-lead"><TriangleAlert size={16} strokeWidth={1.75} aria-hidden="true" /></span>
                            <div class="row-main"><span class="row-title">{status.room}</span></div>
                            <span></span>
                        </li>
                    {/if}
                    {#if status.lastMessage}
                        <li class="list-row">
                            <span class="row-lead"><Clapperboard size={16} strokeWidth={1.75} aria-hidden="true" /></span>
                            <div class="row-main">
                                <span class="row-meta">Last game: {status.lastMessage}</span>
                            </div>
                            {#if status.lastFile}
                                <button class="btn btn-sm row-action" on:click={() => revealInExplorer(status.lastFile)}>
                                    <FolderOpen size={14} aria-hidden="true" />Show
                                </button>
                            {:else}<span></span>{/if}
                        </li>
                    {/if}
                </ul>
            </section>
        {/if}

        <section class="section settings">
            <div class="section-head"><h3>Settings</h3><span class="muted small">Changes apply from the next game.</span></div>

            <div class="field">
                <span class="field-label">Folder</span>
                <div class="field-row">
                    <input class="input path" readonly value={folder} title={folder} aria-label="Recording folder" />
                    <button class="btn" on:click={chooseFolder}><Pencil size={16} aria-hidden="true" />Change…</button>
                    <button class="btn btn-ghost" on:click={() => revealInExplorer(folder)}><FolderOpen size={16} aria-hidden="true" />Open</button>
                </div>
            </div>

            <div class="field">
                <span class="field-label">Quality</span>
                <div class="segmented">
                    {#each qualities as q}
                        <button
                                aria-pressed={quality === q.id}
                                title={q.hint}
                                on:click={() => saveSetting("quality", q.id)}>{q.label}</button>
                    {/each}
                </div>
            </div>

            <div class="field">
                <span class="field-label">Resolution</span>
                <div class="segmented">
                    {#each resolutions as r}
                        <button aria-pressed={resolution === r} on:click={() => saveSetting("resolution", r)}>
                            {r === "native" ? "Native" : r}
                        </button>
                    {/each}
                </div>
            </div>

            <div class="field">
                <span class="field-label">Frame rate</span>
                <div class="segmented">
                    {#each [30, 60] as f}
                        <button aria-pressed={fps === f} on:click={() => saveSetting("fps", f)}>{f} fps</button>
                    {/each}
                </div>
            </div>

            <div class="field">
                <label class="check">
                    <input type="checkbox" class="switch" role="switch" checked={rankedOnly}
                           on:change={(e) => saveSetting("rankedOnly", e.currentTarget.checked)} />
                    <span>Record ranked games only</span>
                </label>
                <span class="field-help">Solo/duo and flex. Takes effect from the next game.</span>
            </div>

            <div class="field">
                <label class="check">
                    <input type="checkbox" class="switch" role="switch" checked={downloadReplay}
                           on:change={(e) => saveSetting("downloadReplay", e.currentTarget.checked)} />
                    <span>Download the replay after each game</span>
                </label>
                <span class="field-help">Saves the replay (.rofl) of every game you play a minute or two after the game, in Overseer's own folder. The League client uses that folder too; you can change it in the client under Settings, Replays. Recorded games also get a copy beside the video.</span>
                {#if downloadReplay && $trouble}
                    <div class="notice warn" role="status">
                        <TriangleAlert size={16} aria-hidden="true" />
                        <div class="trouble">
                            {#if $trouble.kind === "blocked"}
                                <span>League could not save your last replay in {$trouble.folder}. Windows may be blocking it.</span>
                            {:else}
                                <span>Riot is limiting replay downloads right now.</span>
                            {/if}
                            <span>Next try at {retryTime($trouble.retryAt)}.</span>
                            {#if $trouble.kind === "blocked"}
                                <button class="btn btn-sm" on:click={replayRetry}><RotateCw size={14} aria-hidden="true" />Try again</button>
                            {/if}
                        </div>
                    </div>
                {/if}
            </div>

            <div class="field">
                <label class="check">
                    <input type="checkbox" class="switch" role="switch" checked={mouse}
                           on:change={(e) => saveSetting("mouse", e.currentTarget.checked)} />
                    <span>Save where your mouse is while you play</span>
                </label>
                <span class="field-help">For your own replays, kept on this computer, only while the game is in front. Works with the Recorder off too. At the start of a recording it also saves a few settings of the game: size and side of the minimap, size of the HUD, resolution, window mode, camera settings and how fast the camera scrolls.</span>
                <span class="field-help">It also saves when you press one of the game's keys for the camera (to yourself, to a teammate, lock): what the key does and when, not which key it is. No other key is looked at, except Shift, Ctrl or Alt if yours needs it. If you also type with such a key, like the space bar or a letter, typing it in the game's chat counts too.</span>
                {#if mouseTrouble}
                    <div class="notice warn" role="status">
                        <TriangleAlert size={16} aria-hidden="true" />
                        <span>The mouse of your last game was not saved to the end: {mouseTrouble}.</span>
                    </div>
                {/if}
                {#if mouse && keysTrouble}
                    <div class="notice warn" role="status">
                        <TriangleAlert size={16} aria-hidden="true" />
                        <span>In your last game, {keysTrouble}. Those were not saved.</span>
                    </div>
                {/if}
            </div>
        </section>
    {:else}
        <div class="skeleton" style="height: 220px; max-width: 640px"></div>
    {/if}
</div>

<style>
    .settings {
        max-width: 640px;
        gap: var(--sp-5);
    }
    .segmented {
        align-self: flex-start;
    }
    .field-row {
        flex-wrap: nowrap;
        align-items: center;
    }
    .trouble {
        display: flex;
        flex-direction: column;
        align-items: flex-start;
        gap: var(--sp-2);
        overflow-wrap: anywhere;
    }
    .path {
        flex: 1;
        min-width: 0;
    }
    .dot.saving {
        background: var(--info);
    }
    .row-main :global(.row-meta) {
        max-width: 100%;
    }
    .row-main {
        flex-direction: column;
        align-items: flex-start;
        gap: 0;
    }
</style>
