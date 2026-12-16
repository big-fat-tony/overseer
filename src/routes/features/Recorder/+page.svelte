<script>
    import { onMount, onDestroy } from "svelte"
    import { open } from "@tauri-apps/plugin-dialog"
    import { useFeatureSettings } from "$lib/features/useFeatureSettings.js"
    import { recorderStatus, recorderDefaultFolder, revealInExplorer } from "$lib/commands.js"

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

    const { settings, loaded, saveSetting } = useFeatureSettings("Recorder")

    let defaultFolder = ""
    let status = null
    let timer

    $: folder = $settings.folder || defaultFolder
    $: quality = $settings.quality ?? "medium"
    $: resolution = $settings.resolution ?? "1080p"
    $: fps = $settings.fps ?? 30
    $: rankedOnly = $settings.rankedOnly ?? false

    async function refresh() {
        status = await recorderStatus()
    }

    onMount(async () => {
        defaultFolder = await recorderDefaultFolder()
        await refresh()
        timer = setInterval(refresh, 2000)
    })

    onDestroy(() => clearInterval(timer))

    async function chooseFolder() {
        const picked = await open({ directory: true, defaultPath: folder })
        if (typeof picked === "string") saveSetting("folder", picked)
    }
</script>

{#if $loaded}
    <div class="settings-card">
        <h2>Game Recorder</h2>
        <p class="muted">
            Records each game you play to MP4, with your kills, deaths, assists, objectives and
            towers as chapters. Changes apply from the next game.
        </p>

        <div class="field">
            <span class="label">Folder</span>
            <div class="row">
                <input class="path" readonly value={folder} title={folder} />
                <button on:click={chooseFolder}>Change…</button>
                <button on:click={() => revealInExplorer(folder)}>Open</button>
            </div>
        </div>

        <div class="field">
            <span class="label">Quality</span>
            <div class="segmented">
                {#each qualities as q}
                    <button
                            class:selected={quality === q.id}
                            title={q.hint}
                            on:click={() => saveSetting("quality", q.id)}>{q.label}</button>
                {/each}
            </div>
        </div>

        <div class="field">
            <span class="label">Resolution</span>
            <div class="segmented">
                {#each resolutions as r}
                    <button class:selected={resolution === r} on:click={() => saveSetting("resolution", r)}>
                        {r === "native" ? "Native" : r}
                    </button>
                {/each}
            </div>
        </div>

        <div class="field">
            <span class="label">Frame rate</span>
            <div class="segmented">
                {#each [30, 60] as f}
                    <button class:selected={fps === f} on:click={() => saveSetting("fps", f)}>{f} fps</button>
                {/each}
            </div>
        </div>

        <div class="field">
            <label class="check">
                <input type="checkbox" checked={rankedOnly} on:change={(e) => saveSetting("rankedOnly", e.currentTarget.checked)} />
                <span>Record ranked games only</span>
            </label>
            <div class="muted small">Solo/duo and flex. Takes effect from the next game.</div>
        </div>

        {#if status}
            <div class="status">
                <span class="dot {status.state}"></span>
                <span>{stateLabels[status.state] ?? status.state}</span>
            </div>
            {#if status.currentFile}
                <div class="muted small">{status.currentFile}</div>
            {/if}
            {#if status.lastMessage}
                <div class="muted small">
                    Last game: {status.lastMessage}
                    {#if status.lastFile}
                        <button class="link" on:click={() => revealInExplorer(status.lastFile)}>Show</button>
                    {/if}
                </div>
            {/if}
        {/if}
    </div>
{/if}

<style>
    .check {
        display: flex;
        gap: 8px;
        align-items: center;
        cursor: pointer;
    }

    .settings-card {
        background: var(--surface);
        border-radius: var(--radius);
        box-shadow: var(--shadow);
        border: 1px solid var(--border);
        padding: 24px;
        display: flex;
        flex-direction: column;
        gap: 18px;
        max-width: 560px;
        margin: 0 auto;
    }

    h2 {
        margin: 0;
    }

    .field {
        display: flex;
        flex-direction: column;
        gap: 8px;
    }

    .label {
        font-weight: 600;
        color: var(--text);
    }

    .row {
        display: flex;
        gap: 8px;
    }

    .path {
        flex: 1;
        min-width: 0;
        background: var(--bg);
        color: var(--text);
        border: 1px solid var(--border-strong);
        border-radius: 6px;
        padding: 6px 10px;
    }

    button {
        background: var(--bg);
        color: var(--text);
        border: 1px solid var(--border-strong);
        border-radius: 6px;
        padding: 6px 12px;
        cursor: pointer;
    }

    button:hover {
        border-color: var(--accent);
    }

    .segmented {
        display: flex;
        gap: 6px;
        flex-wrap: wrap;
    }

    .segmented .selected {
        border-color: var(--accent);
        color: var(--accent);
    }

    .status {
        display: flex;
        align-items: center;
        gap: 8px;
        border-top: 1px solid var(--border);
        padding-top: 14px;
    }

    .dot {
        width: 10px;
        height: 10px;
        border-radius: 50%;
        background: var(--text-muted);
    }

    .dot.waiting {
        background: var(--accent);
    }

    .dot.recording {
        background: #e04646;
    }

    .dot.saving {
        background: #4f9be0;
    }

    .muted {
        color: var(--text-muted);
        margin: 0;
    }

    .small {
        font-size: 0.85rem;
        word-break: break-all;
    }

    .link {
        border: none;
        background: none;
        color: var(--accent);
        padding: 0 4px;
    }
</style>
