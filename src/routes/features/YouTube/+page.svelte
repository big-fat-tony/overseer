<script>
    import { onMount, onDestroy } from "svelte"
    import { openUrl } from "@tauri-apps/plugin-opener"
    import { ask } from "@tauri-apps/plugin-dialog"
    import { useFeatureSettings } from "$lib/features/useFeatureSettings.js"
    import { keyStatus } from "$lib/youtube/riotKey.js"
    import {
        youtubeStatus,
        youtubeSaveClient,
        youtubeSaveRiotKey,
        youtubeSignIn,
        youtubeSignOut,
        youtubeRecordings,
        youtubeUpload,
        youtubeRetry,
        youtubeReupload,
        youtubeRemove,
        youtubePlay,
        youtubeCleanupPreview,
        youtubeCleanup,
        youtubeCheckUploads,
        youtubeEditLocally,
        revealInExplorer,
    } from "$lib/commands.js"

    const { settings, loaded, saveSetting } = useFeatureSettings("YouTube")

    let status = null
    let recordings = []
    let clientId = ""
    let clientSecret = ""
    let clientEdited = false
    let showSetup = false
    let showRiot = false
    let riotKey = ""
    let error = ""
    let notice = ""
    let statusTimer
    let listTimer

    $: privacy = ["unlisted", "public"].includes($settings.privacy) ? $settings.privacy : "private"
    $: autoUpload = $settings.autoUpload ?? true
    $: editVideo = $settings.editVideo ?? true
    $: replaceOriginal = $settings.replaceOriginal ?? true
    $: whilePlaying = $settings.whilePlaying ?? false
    $: rankedOnly = $settings.rankedOnly ?? false
    $: mainAccount = $settings.mainAccount ?? ""
    $: configured = status && status.clientId && status.hasClientSecret
    $: if (status && !clientEdited) clientId = status.clientId

    async function refreshStatus() {
        try {
            status = await youtubeStatus()
        } catch (e) {
            error = String(e)
        }
    }

    async function refreshList() {
        try {
            recordings = await youtubeRecordings()
        } catch (e) {
            error = String(e)
        }
    }

    onMount(async () => {
        await refreshStatus()
        await refreshList()
        if (!configured) showSetup = true
        statusTimer = setInterval(refreshStatus, 1000)
        listTimer = setInterval(refreshList, 4000)
    })

    onDestroy(() => {
        clearInterval(statusTimer)
        clearInterval(listTimer)
    })

    async function run(fn) {
        error = ""
        notice = ""
        try {
            return await fn()
        } catch (e) {
            error = String(e)
        } finally {
            await refreshStatus()
            await refreshList()
        }
    }

    function saveClient() {
        run(async () => {
            await youtubeSaveClient(clientId, clientSecret)
            clientSecret = ""
            clientEdited = false
            notice = "Saved. The secret is kept in Windows Credential Manager."
        })
    }

    function saveRiotKey() {
        run(async () => {
            const retried = await youtubeSaveRiotKey(riotKey)
            notice = riotKey.trim()
                ? "Riot API key checked and saved in Windows Credential Manager." +
                  (retried ? ` Retrying ${retried} upload${retried === 1 ? "" : "s"} that stopped on Riot.` : "")
                : "Riot API key removed."
            riotKey = ""
        })
    }

    // a development key works for 24 hours after Riot issues it; the age ticks while the page is open
    let nowMs = Date.now()
    const clockTimer = setInterval(() => (nowMs = Date.now()), 30000)
    onDestroy(() => clearInterval(clockTimer))
    $: riotKeyLine = status?.riotKeySavedAt ? keyStatus(status.riotKeySavedAt, nowMs) : ""

    function signIn() {
        run(async () => {
            const channel = await youtubeSignIn()
            notice = `Signed in to ${channel}.`
        })
    }

    function signOut() {
        run(() => youtubeSignOut())
    }

    function upload(row) {
        run(async () => {
            const r = await youtubeUpload(row.path)
            if (r.startsWith("http")) notice = "Already uploaded."
        })
    }

    let cleaning = false

    // recordings on this computer not on this channel and not waiting in the queue
    // (failed ones included: YouTube may have removed them)
    $: notUploaded = recordings.filter(
        (r) =>
            r.exists &&
            !r.recording &&
            (!r.upload || r.upload.state === "failed") &&
            !(rankedOnly && r.ranked === false),
    )

    async function reupload(row) {
        const ok = await ask(
            `Upload "${row.title}" again as a new video?\n\n` +
                `The current one stays on YouTube: delete it in YouTube Studio. The new upload uses today's settings ` +
                `(the edit, the visibility) and counts towards the daily limit.`,
            { title: "Upload again", kind: "info" },
        )
        if (ok) run(() => youtubeReupload(row.path))
    }

    async function editLocally(row) {
        const ok = await ask(
            `Edit "${row.title}" on this computer?\n\n` +
                `The loading screen is cut off and the panels are drawn in, as on YouTube. The edited video replaces ` +
                `the recording under the same name: the original can't be brought back.`,
            { title: "Edit the recording", kind: "warning" },
        )
        if (ok) run(() => youtubeEditLocally(row.path))
    }

    function canEdit(row) {
        const busy = ["processing", "uploading"].includes(row.upload?.state)
        return row.exists && !row.recording && !row.edited && !busy && (!row.localEdit || row.localEdit.state === "failed")
    }

    const localLabels = { queued: "Edit queued", editing: "Editing", failed: "Edit failed" }

    async function uploadAll() {
        const rows = [...notUploaded].sort((a, b) => a.modified - b.modified) // oldest first
        if (!rows.length) return
        const days = Math.ceil(rows.length / 6)
        const ok = await ask(
            `Queue ${rows.length} recording${rows.length === 1 ? "" : "s"} for upload, oldest first?\n\n` +
                `YouTube allows about 6 uploads a day, so this takes ${days === 1 ? "about a day" : `about ${days} days`}; ` +
                `the rest wait for the next day by themselves.`,
            { title: "Upload all", kind: "info" },
        )
        if (!ok) return
        run(async () => {
            for (const r of rows) await youtubeUpload(r.path)
            notice = `Queued ${rows.length} recording${rows.length === 1 ? "" : "s"}.`
        })
    }

    let checking = false
    async function checkUploads() {
        checking = true
        await run(async () => {
            const gone = await youtubeCheckUploads()
            notice = gone
                ? `${gone} video${gone === 1 ? " is" : "s are"} no longer on YouTube: marked failed below, so you can upload ${gone === 1 ? "it" : "them"} again.`
                : "Every uploaded video is still on YouTube."
        })
        checking = false
    }

    async function freeSpace() {
        error = ""
        notice = ""
        cleaning = true
        try {
            const plan = await youtubeCleanupPreview()
            const kept = plan.keep.map((k) => `• ${k.title || k.path}: ${k.reason}`).join("\n")
            if (plan.delete.length === 0) {
                notice = plan.keep.length
                    ? `Nothing can be deleted yet.\n${kept}`
                    : "No uploaded recordings left on disk."
                return
            }
            const total = plan.delete.reduce((n, i) => n + i.size, 0)
            const message =
                `Delete ${plan.delete.length} uploaded recording${plan.delete.length === 1 ? "" : "s"} from this computer to free ${mb(total)}?\n\n` +
                `They stay on YouTube. This cannot be undone.` +
                (kept ? `\n\nKept for now:\n${kept}` : "")
            const yes = await ask(message, { title: "Free up space", kind: "warning", okLabel: "Delete", cancelLabel: "Cancel" })
            if (!yes) return
            const done = await youtubeCleanup(plan.delete.map((i) => i.path))
            notice = `Deleted ${done.deleted} recording${done.deleted === 1 ? "" : "s"}, freed ${mb(done.bytes)}.`
            if (done.errors.length) error = done.errors.join("\n")
        } catch (e) {
            error = String(e)
        } finally {
            cleaning = false
            await refreshList()
        }
    }

    const stateLabels = {
        queued: "Queued",
        processing: "Processing",
        uploading: "Uploading",
        done: "Uploaded",
        failed: "Failed",
    }

    function mb(bytes) {
        if (bytes >= 1024 ** 3) return (bytes / 1024 ** 3).toFixed(2) + " GB"
        return (bytes / 1024 ** 2).toFixed(0) + " MB"
    }

    function pct(sent, total) {
        return total ? Math.floor((sent / total) * 100) : 0
    }

    function when(secs) {
        if (!secs) return ""
        return new Date(secs * 1000).toLocaleString(undefined, {
            dateStyle: "medium",
            timeStyle: "short",
        })
    }

    function rowState(row) {
        if (row.recording) return "recording"
        return row.upload?.state ?? "none"
    }

    function waitNote(u) {
        if (!u || u.state !== "queued" || !u.retryAfter) return ""
        const s = u.retryAfter - Date.now() / 1000
        if (s <= 0) return ""
        return `next try ${new Date(u.retryAfter * 1000).toLocaleTimeString(undefined, { timeStyle: "short" })}`
    }
</script>

{#if $loaded && status}
    <div class="page">
        <div class="settings-card">
            <h2>YouTube Uploads</h2>
            <p class="muted">
                Uploads the Game Recorder's games to your own YouTube channel as private, unlisted or public
                videos, with the matchup, result and KDA in the title and the recorder's chapters as
                timestamps. Uploads pause while a game is being recorded, unless you turn that off below.
            </p>

            {#if !status.running}
                <div class="banner">Turn YouTube Uploads on in Features to start uploading. You can still queue recordings here.</div>
            {/if}

            <!-- account -->
            <div class="field">
                <span class="label">Account</span>
                {#if status.signedIn}
                    <div class="row center">
                        <span class="dot ok"></span>
                        <span>Signed in{status.channelTitle ? ` as ${status.channelTitle}` : ""}</span>
                        {#if status.channelId}
                            <button class="link" on:click={() => openUrl(`https://studio.youtube.com/channel/${status.channelId}/videos`)}>YouTube Studio</button>
                        {/if}
                        <span class="spacer"></span>
                        <button on:click={signOut}>Sign out</button>
                    </div>
                {:else if status.signingIn}
                    <div class="row center">
                        <span class="dot busy"></span>
                        <span>Finish signing in in your browser…</span>
                        {#if status.signInUrl}
                            <button class="link" on:click={() => openUrl(status.signInUrl)}>Open the page again</button>
                        {/if}
                    </div>
                {:else}
                    <div class="row center">
                        <span class="dot"></span>
                        <span>Not signed in</span>
                        <span class="spacer"></span>
                        <button disabled={!configured} on:click={signIn}>Sign in with Google</button>
                    </div>
                    {#if !configured}
                        <div class="muted small">Enter your OAuth client below first.</div>
                    {/if}
                {/if}
                {#if status.message}
                    <div class="error small">{status.message}</div>
                {/if}
            </div>

            <div class="field">
                <span class="label">Visibility</span>
                <div class="segmented">
                    <button class:selected={privacy === "private"} on:click={() => saveSetting("privacy", "private")}>Private</button>
                    <button class:selected={privacy === "unlisted"} on:click={() => saveSetting("privacy", "unlisted")}>Unlisted</button>
                    <button class:selected={privacy === "public"} on:click={() => saveSetting("privacy", "public")}>Public</button>
                </div>
                <div class="muted small">
                    Applies to recordings queued from now on. If YouTube keeps uploads private anyway, your Google Cloud
                    project needs YouTube's API audit first.
                </div>
            </div>

            <div class="field">
                <label class="check">
                    <input type="checkbox" checked={autoUpload} on:change={(e) => saveSetting("autoUpload", e.currentTarget.checked)} />
                    <span>Upload each game automatically after it is recorded</span>
                </label>
                <div class="muted small">YouTube's API allows about 6 uploads a day on a new project; extra games wait for the next day.</div>
            </div>

            <div class="field">
                <label class="check">
                    <input type="checkbox" checked={editVideo} on:change={(e) => saveSetting("editVideo", e.currentTarget.checked)} />
                    <span>Edit the video before uploading</span>
                </label>
                <div class="muted small">
                    Cuts off the loading screen, shows the lane's runes and lane gold for the first seconds, and item notices
                    during the game. Needs a Riot API key for the panels.
                </div>
            </div>

            <div class="field">
                <label class="check">
                    <input type="checkbox" checked={replaceOriginal} disabled={!editVideo}
                           on:change={(e) => saveSetting("replaceOriginal", e.currentTarget.checked)} />
                    <span>Replace the recording on this computer with the edited video</span>
                </label>
                <div class="muted small">
                    The edited video overwrites the original recording (same file name), so playing it here shows the cut and
                    the panels too. The loading screen and the unedited video are gone for good. Off: the edit is a temporary
                    copy, deleted after the upload, and your recording is not changed. A recording is only ever edited once;
                    use Edit on a recording to edit one without uploading it.
                </div>
            </div>

            <div class="field">
                <label class="check">
                    <input type="checkbox" checked={whilePlaying} on:change={(e) => saveSetting("whilePlaying", e.currentTarget.checked)} />
                    <span>Keep editing and uploading while I play</span>
                </label>
                <div class="muted small">Off: everything pauses while a game is recorded, so it does not use your bandwidth or graphics card mid-game.</div>
            </div>

            <div class="field">
                <label class="check">
                    <input type="checkbox" checked={rankedOnly} on:change={(e) => saveSetting("rankedOnly", e.currentTarget.checked)} />
                    <span>Upload ranked games only</span>
                </label>
                <div class="muted small">For automatic uploads and Upload all. The Upload button on a recording still uploads any game.</div>
            </div>

            <div class="field">
                <label class="label" for="main-account">Main account</label>
                <input id="main-account" type="text" placeholder="Name#TAG" value={mainAccount}
                       on:change={(e) => saveSetting("mainAccount", e.currentTarget.value.trim())} />
                <div class="muted small">
                    Games played on any other account get an "ALT" badge on the cover and a line in the description.
                    Leave empty to mark nothing. Recordings made before this version don't know their account.
                </div>
            </div>

            {#if status.current?.stage}
                <div class="progress-box">
                    <div class="row center">
                        <strong class="grow ellipsis" title={status.current.title}>{status.current.title}</strong>
                    </div>
                    <div class="muted small">{status.current.stage}</div>
                </div>
            {:else if status.current}
                <div class="progress-box">
                    <div class="row center">
                        <strong class="grow ellipsis" title={status.current.title}>{status.current.title}</strong>
                        <span>{pct(status.current.sent, status.current.total)}%</span>
                    </div>
                    <div class="bar"><div style="width: {pct(status.current.sent, status.current.total)}%"></div></div>
                    <div class="muted small">
                        {mb(status.current.sent)} of {mb(status.current.total)}
                        {#if status.current.bytesPerSec > 0}· {(status.current.bytesPerSec / 1024 ** 2).toFixed(1)} MB/s{/if}
                    </div>
                </div>
            {/if}
            {#if status.preparing}
                <div class="progress-box">
                    <div class="row center">
                        <span class="muted small">Next:</span>
                        <strong class="grow ellipsis" title={status.preparing.title}>{status.preparing.title}</strong>
                    </div>
                    <div class="muted small">{status.preparing.stage ?? "Getting it ready"}</div>
                </div>
            {/if}
            {#if status.current || status.preparing}
            {:else if status.pausedForGame && status.queued > 0}
                <div class="muted">Uploads paused while a game is recorded ({status.queued} waiting).</div>
            {:else if status.queued > 0}
                <div class="muted">{status.queued} waiting to upload{status.signedIn ? "" : " (sign in to start)"}.</div>
            {/if}

            {#if error}<div class="error small">{error}</div>{/if}
            {#if notice}<div class="notice small">{notice}</div>{/if}

            <!-- OAuth client -->
            <div class="setup">
                <button class="link" on:click={() => (showSetup = !showSetup)}>
                    {showSetup ? "▾" : "▸"} Google OAuth client {configured ? "(set)" : "(needed)"}
                </button>
                {#if showSetup}
                    <ol class="small steps">
                        <li>In <button class="link" on:click={() => openUrl("https://console.cloud.google.com/projectcreate")}>Google Cloud Console</button>, create a project (any name).</li>
                        <li>Under APIs &amp; Services → Library, enable <b>YouTube Data API v3</b>.</li>
                        <li>Under Google Auth Platform (OAuth consent screen): user type <b>External</b>, add yourself as a test user, then <b>Publish app</b> so the sign-in does not expire after 7 days.</li>
                        <li>Under Clients, create an OAuth client of type <b>Desktop app</b> and paste its client ID and secret here.</li>
                    </ol>
                    <div class="field">
                        <span class="label small-label">Client ID</span>
                        <input class="text" bind:value={clientId} on:input={() => (clientEdited = true)} placeholder="1234-abc.apps.googleusercontent.com" />
                    </div>
                    <div class="field">
                        <span class="label small-label">Client secret</span>
                        <input
                                class="text"
                                type="password"
                                bind:value={clientSecret}
                                on:input={() => (clientEdited = true)}
                                placeholder={status.hasClientSecret ? "saved (leave empty to keep)" : "GOCSPX-…"} />
                    </div>
                    <div class="row">
                        <button on:click={saveClient} disabled={!clientId}>Save</button>
                    </div>
                {/if}
            </div>
        </div>

        <div class="settings-card">
            <div class="setup">
                <button class="link" on:click={() => (showRiot = !showRiot)}>
                    {showRiot ? "▾" : "▸"} Riot API key for video overlays
                    {status.hasRiotKey ? (riotKeyLine ? `(${riotKeyLine})` : "(set)") : "(not set)"}
                </button>
                {#if showRiot}
                    <p class="small muted">
                        The full match data (every player's rune shards, when items were bought) comes from Riot's API.
                        Get a key at <button class="link" on:click={() => openUrl("https://developer.riotgames.com/")}>developer.riotgames.com</button>.
                        A development key lasts 24 hours, so paste a fresh one when it runs out.
                    </p>
                    <div class="field">
                        <span class="label small-label">API key</span>
                        <input class="text" type="password" bind:value={riotKey}
                               placeholder={status.hasRiotKey ? "saved (paste a new key to replace it)" : "RGAPI-…"} />
                    </div>
                    <div class="row">
                        <button on:click={saveRiotKey} disabled={!riotKey.trim()}>Check and save</button>
                        {#if status.hasRiotKey}<button on:click={() => { riotKey = ""; run(() => youtubeSaveRiotKey("")) }}>Remove</button>{/if}
                    </div>
                {/if}
            </div>
        </div>

        <div class="settings-card">
            <div class="row center">
                <h3 class="grow">Recordings</h3>
                {#if recordings.some((r) => r.upload?.state === "done")}
                    <button disabled={checking || !status.signedIn}
                            title="Ask YouTube whether every uploaded video is still there; deleted ones can be uploaded again"
                            on:click={checkUploads}>{checking ? "Checking…" : "Check YouTube"}</button>
                {/if}
                {#if notUploaded.length > 0}
                    <button disabled={!status.signedIn} title="Queue every recording not on this channel, failed ones included" on:click={uploadAll}
                        >Upload all ({notUploaded.length})</button>
                {/if}
                {#if recordings.some((r) => r.exists && r.upload?.state === "done")}
                    <button
                            disabled={cleaning || !status.signedIn}
                            title="Delete recordings that are safely on YouTube from this computer"
                            on:click={freeSpace}>{cleaning ? "Checking YouTube…" : "Free up space…"}</button>
                {/if}
            </div>
            {#if recordings.length === 0}
                <p class="muted">No recordings found in the Game Recorder's folder yet.</p>
            {/if}
            <div class="list">
                {#each recordings as row (row.path)}
                    <div class="item">
                        <div class="grow info">
                            <div class="ellipsis" title={row.title}><strong>{row.title}</strong></div>
                            <div class="muted small ellipsis" title={row.path}>
                                {row.name} · {mb(row.size)} · {when(row.modified)}
                                {#if !row.exists}· {#if row.upload?.state === "done"}<span>deleted from this computer</span>{:else}<span class="error">file missing</span>{/if}{/if}
                            </div>
                            {#if row.upload?.state === "uploading" || (row.upload?.state === "queued" && row.upload.bytesSent > 0)}
                                <div class="bar thin"><div style="width: {pct(row.upload.bytesSent, row.upload.size)}%"></div></div>
                            {/if}
                            {#if row.upload?.message && row.upload.state !== "done"}
                                <div class="small {row.upload.state === 'failed' ? 'error' : 'muted'}">{row.upload.message}</div>
                            {/if}
                            {#if row.localEdit?.message}
                                <div class="small {row.localEdit.state === 'failed' ? 'error' : 'muted'}">{row.localEdit.message}</div>
                            {/if}
                        </div>
                        <div class="actions">
                            {#if row.edited}
                                <span class="badge edited" title="The file on this computer is the edited video">Edited</span>
                            {:else if row.localEdit}
                                <span class="badge {row.localEdit.state === 'failed' ? 'failed' : 'processing'}">{localLabels[row.localEdit.state]}</span>
                            {/if}
                            {#if rowState(row) !== "none"}
                                <span class="badge {rowState(row)}">
                                    {rowState(row) === "recording" ? "Recording" : stateLabels[rowState(row)]}
                                    {#if waitNote(row.upload)}<span class="muted"> · {waitNote(row.upload)}</span>{/if}
                                </span>
                            {/if}
                            {#if row.url}
                                <button on:click={() => openUrl(row.url)}>Watch</button>
                            {:else if rowState(row) === "none" && row.exists}
                                <button on:click={() => upload(row)}>Upload</button>
                            {/if}
                            {#if row.upload?.state === "failed"}
                                <button on:click={() => run(() => youtubeRetry(row.path))}>Retry</button>
                            {/if}
                            {#if row.upload?.state === "done" && row.exists}
                                <button class="link" title="Upload this recording again as a new video" on:click={() => reupload(row)}>Re-upload</button>
                            {/if}
                            {#if row.upload && row.upload.state !== "done"}
                                <button title="Take off the queue" on:click={() => run(() => youtubeRemove(row.path))}>✕</button>
                            {/if}
                            {#if canEdit(row)}
                                <button class="link" disabled={!status.running}
                                        title="Cut the loading screen and draw the panels into this recording on disk, replacing the original, without uploading it"
                                        on:click={() => editLocally(row)}>Edit</button>
                            {/if}
                            {#if row.exists}
                                <button class="link" title="Play in your video player" on:click={() => run(() => youtubePlay(row.path))}>Play</button>
                                <button class="link" title="Show in File Explorer" on:click={() => revealInExplorer(row.path)}>Folder</button>
                            {/if}
                        </div>
                    </div>
                {/each}
            </div>
        </div>
    </div>
{/if}

<style>
    .page {
        display: flex;
        flex-direction: column;
        gap: 18px;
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
        max-width: 720px;
        width: 100%;
        box-sizing: border-box;
        margin: 0 auto;
    }

    h2, h3 {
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

    .small-label {
        font-weight: 500;
        font-size: 0.9rem;
    }

    .row {
        display: flex;
        gap: 8px;
    }

    .center {
        align-items: center;
    }

    .spacer, .grow {
        flex: 1;
        min-width: 0;
    }

    .text {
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

    button:hover:not(:disabled) {
        border-color: var(--accent);
    }

    button:disabled {
        opacity: 0.5;
        cursor: default;
    }

    .link {
        border: none;
        background: none;
        color: var(--accent);
        padding: 0 4px;
    }

    .segmented {
        display: flex;
        gap: 6px;
    }

    .segmented .selected {
        border-color: var(--accent);
        color: var(--accent);
    }

    .check {
        display: flex;
        gap: 8px;
        align-items: center;
        cursor: pointer;
    }

    .banner {
        border: 1px solid var(--accent);
        border-radius: 6px;
        padding: 8px 12px;
    }

    .dot {
        width: 10px;
        height: 10px;
        border-radius: 50%;
        background: var(--text-muted);
        flex: none;
    }

    .dot.ok {
        background: #3fb871;
    }

    .dot.busy {
        background: #4f9be0;
    }

    .progress-box {
        border-top: 1px solid var(--border);
        padding-top: 14px;
        display: flex;
        flex-direction: column;
        gap: 6px;
    }

    .bar {
        height: 8px;
        border-radius: 4px;
        background: var(--bg);
        border: 1px solid var(--border);
        overflow: hidden;
    }

    .bar.thin {
        height: 4px;
        margin-top: 4px;
    }

    .bar > div {
        height: 100%;
        background: var(--accent);
        transition: width 0.5s;
    }

    .setup {
        border-top: 1px solid var(--border);
        padding-top: 14px;
        display: flex;
        flex-direction: column;
        gap: 12px;
    }

    .setup > .link {
        align-self: flex-start;
        padding: 0;
        font-weight: 600;
    }

    .steps {
        margin: 0;
        padding-left: 20px;
        display: flex;
        flex-direction: column;
        gap: 4px;
        color: var(--text-muted);
    }

    .list {
        display: flex;
        flex-direction: column;
    }

    .item {
        display: flex;
        gap: 12px;
        align-items: center;
        padding: 10px 0;
        border-top: 1px solid var(--border);
    }

    .info {
        display: flex;
        flex-direction: column;
        gap: 2px;
    }

    .actions {
        display: flex;
        gap: 6px;
        align-items: center;
        flex: none;
    }

    .badge {
        font-size: 0.8rem;
        padding: 2px 8px;
        border-radius: 10px;
        border: 1px solid var(--border-strong);
        white-space: nowrap;
    }

    .badge.done {
        border-color: #3fb871;
        color: #3fb871;
    }

    .badge.uploading, .badge.queued, .badge.processing {
        border-color: #4f9be0;
        color: #4f9be0;
    }

    .badge.edited {
        border-color: #a07be0;
        color: #a07be0;
    }

    .badge.failed, .badge.recording {
        border-color: #e04646;
        color: #e04646;
    }

    .ellipsis {
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }

    .muted {
        color: var(--text-muted);
        margin: 0;
    }

    .small {
        font-size: 0.85rem;
    }

    .error {
        color: #e04646;
    }

    .notice {
        color: #3fb871;
        white-space: pre-line;
    }

    .error {
        white-space: pre-line;
    }
</style>
