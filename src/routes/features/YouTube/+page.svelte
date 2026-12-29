<script>
    import { onMount, onDestroy } from "svelte"
    import { openUrl } from "@tauri-apps/plugin-opener"
    import { ask } from "@tauri-apps/plugin-dialog"
    import { useFeatureSettings } from "$lib/features/useFeatureSettings.js"
    import { keyStatus } from "$lib/youtube/riotKey.js"
    import { retryUpload } from "$lib/youtube/retry.js"
    import {
        youtubeStatus,
        youtubeSaveClient,
        youtubeSaveRiotKey,
        youtubeSignIn,
        youtubeSignOut,
        youtubeRecordings,
        youtubeUpload,
        youtubeReupload,
        youtubeRemove,
        youtubePlay,
        youtubeCleanupPreview,
        youtubeCleanup,
        youtubeCheckUploads,
        youtubeEditLocally,
        revealInExplorer,
    } from "$lib/commands.js"
    import PageHead from "$lib/components/PageHead.svelte"
    import {
        Upload, LogIn, LogOut, ExternalLink, ChevronRight, ChevronDown, Play, FolderOpen, RotateCw,
        X, Pencil, Trash2, Save, KeyRound, TriangleAlert, CircleX, CircleCheck, Clapperboard,
        LoaderCircle, RefreshCw, ArrowRight,
    } from "@lucide/svelte"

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

    // the Riot key's own feedback, shown under its buttons: the page's notices are far above
    let riotBusy = false
    let riotError = ""
    let riotNotice = ""
    async function saveRiotKey(/** @type {string} */ key) {
        if (riotBusy) return
        riotBusy = true
        riotError = ""
        riotNotice = ""
        try {
            const retried = await youtubeSaveRiotKey(key)
            riotNotice = key.trim()
                ? "Riot accepted the key; it's saved in Windows Credential Manager." +
                  (retried ? ` Retrying ${retried} upload${retried === 1 ? "" : "s"} that stopped on Riot.` : "")
                : "Riot API key removed."
            riotKey = ""
        } catch (e) {
            riotError = String(e)
        } finally {
            riotBusy = false
            await refreshStatus()
        }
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

    // the colour of each upload state's badge and dot
    /** @type {Record<string, string>} */
    const stateTones = { queued: "info", processing: "info", uploading: "info", done: "ok", failed: "error", recording: "live" }
</script>

<div class="page">
    <PageHead icon={Upload} title="YouTube Uploads" feature="YouTube"
              sub="Uploads the Game Recorder's games to your channel, with matchup, result, KDA and chapters." />

    {#if $loaded && status}
        {#if !status.running}
            <div class="notice warn">
                <TriangleAlert size={16} aria-hidden="true" />
                <span>Turn YouTube Uploads on in Features to start uploading. You can still queue recordings here.</span>
            </div>
        {/if}
        {#if error}<div class="notice error pre"><CircleX size={16} aria-hidden="true" /><span>{error}</span></div>{/if}
        {#if notice}<div class="notice ok pre"><CircleCheck size={16} aria-hidden="true" /><span>{notice}</span></div>{/if}

        <!-- account and what is uploading now -->
        <section class="section">
            <div class="section-head"><h3>Account</h3></div>
            <ul class="rows">
                <li class="list-row">
                    {#if status.signedIn}
                        <span class="row-lead"><span class="dot on"></span></span>
                        <div class="row-main">
                            <span class="row-title truncate">Signed in{status.channelTitle ? ` as ${status.channelTitle}` : ""}</span>
                            {#if status.channelId}
                                <button class="textlink" on:click={() => openUrl(`https://studio.youtube.com/channel/${status.channelId}/videos`)}>
                                    YouTube Studio <ExternalLink size={14} aria-hidden="true" />
                                </button>
                            {/if}
                        </div>
                        <button class="btn btn-ghost btn-sm" on:click={signOut}><LogOut size={14} aria-hidden="true" />Sign out</button>
                    {:else if status.signingIn}
                        <span class="row-lead"><LoaderCircle size={16} class="spin" aria-hidden="true" /></span>
                        <div class="row-main">
                            <span class="row-title">Finish signing in in your browser…</span>
                            {#if status.signInUrl}
                                <button class="textlink" on:click={() => openUrl(status.signInUrl)}>
                                    Open the page again <ExternalLink size={14} aria-hidden="true" />
                                </button>
                            {/if}
                        </div>
                        <span></span>
                    {:else}
                        <span class="row-lead"><span class="dot"></span></span>
                        <div class="row-main">
                            <span class="row-title">Not signed in</span>
                            {#if !configured}<span class="row-meta">Enter your OAuth client below first.</span>{/if}
                        </div>
                        <button class="btn btn-primary btn-sm" disabled={!configured} on:click={signIn}>
                            <LogIn size={14} aria-hidden="true" />Sign in with Google
                        </button>
                    {/if}
                </li>
            </ul>
            {#if status.message}
                <div class="notice error pre"><CircleX size={16} aria-hidden="true" /><span>{status.message}</span></div>
            {/if}

            {#if status.current?.stage}
                <div class="inset progress">
                    <strong class="truncate" title={status.current.title}>{status.current.title}</strong>
                    <span class="muted small">{status.current.stage}</span>
                </div>
            {:else if status.current}
                <div class="inset progress">
                    <div class="progress-head">
                        <strong class="truncate" title={status.current.title}>{status.current.title}</strong>
                        <span class="num">{pct(status.current.sent, status.current.total)}%</span>
                    </div>
                    <div class="bar"><div style="width: {pct(status.current.sent, status.current.total)}%"></div></div>
                    <span class="muted small num">
                        {mb(status.current.sent)} of {mb(status.current.total)}
                        {#if status.current.bytesPerSec > 0}· {(status.current.bytesPerSec / 1024 ** 2).toFixed(1)} MB/s{/if}
                    </span>
                </div>
            {/if}
            {#if status.preparing}
                <div class="inset progress">
                    <div class="progress-head">
                        <span class="muted small">Next:</span>
                        <strong class="truncate" title={status.preparing.title}>{status.preparing.title}</strong>
                    </div>
                    <span class="muted small">{status.preparing.stage ?? "Getting it ready"}</span>
                </div>
            {/if}
            {#if status.current || status.preparing}<!-- progress shown above -->
            {:else if status.pausedForGame && status.queued > 0}
                <p class="muted small">Uploads paused while a game is recorded ({status.queued} waiting).</p>
            {:else if status.queued > 0}
                <p class="muted small">{status.queued} waiting to upload{status.signedIn ? "" : " (sign in to start)"}.</p>
            {/if}
        </section>

        <!-- the upload queue -->
        <section class="section">
            <div class="section-head">
                <h3>Recordings</h3>
                <div class="cluster">
                    {#if recordings.some((r) => r.upload?.state === "done")}
                        <button class="btn btn-ghost btn-sm" disabled={checking || !status.signedIn}
                                title="Ask YouTube whether every uploaded video is still there; deleted ones can be uploaded again"
                                on:click={checkUploads}>
                            {#if checking}<LoaderCircle size={14} class="spin" aria-hidden="true" />{:else}<RotateCw size={14} aria-hidden="true" />{/if}
                            {checking ? "Checking…" : "Check YouTube"}
                        </button>
                    {/if}
                    {#if recordings.some((r) => r.exists && r.upload?.state === "done")}
                        <button class="btn btn-ghost btn-sm"
                                disabled={cleaning || !status.signedIn}
                                title="Delete recordings that are safely on YouTube from this computer"
                                on:click={freeSpace}>
                            {#if cleaning}<LoaderCircle size={14} class="spin" aria-hidden="true" />{:else}<Trash2 size={14} aria-hidden="true" />{/if}
                            {cleaning ? "Checking YouTube…" : "Free up space…"}
                        </button>
                    {/if}
                    {#if notUploaded.length > 0}
                        <button class="btn btn-sm" disabled={!status.signedIn} title="Queue every recording not on this channel, failed ones included" on:click={uploadAll}>
                            <Upload size={14} aria-hidden="true" />Upload all ({notUploaded.length})
                        </button>
                    {/if}
                </div>
            </div>
            {#if recordings.length === 0}
                <div class="empty">
                    <div class="empty-icon"><Clapperboard size={28} strokeWidth={1.5} /></div>
                    <div class="empty-title">No recordings yet</div>
                    <p>No recordings found in the Game Recorder's folder yet.</p>
                    <a class="btn" href="/features/Recorder">Open Recorder<ArrowRight size={16} aria-hidden="true" /></a>
                </div>
            {:else}
                <ul class="rows">
                    {#each recordings as row (row.path)}
                        {@const state = rowState(row)}
                        <li class="list-row rec">
                            <span class="row-lead">
                                <span class="dot {stateTones[state] ?? ''}"
                                      title={state === "none" ? "Not uploaded" : state === "recording" ? "Recording" : stateLabels[state]}></span>
                            </span>
                            <div class="rec-main">
                                <span class="row-title truncate" title={row.title}>{row.title}</span>
                                <span class="row-meta" title={row.path}>
                                    {row.name} · {mb(row.size)} · {when(row.modified)}
                                    {#if !row.exists}· {#if row.upload?.state === "done"}<span>deleted from this computer</span>{:else}<span class="error">file missing</span>{/if}{/if}
                                </span>
                                {#if row.upload?.state === "uploading" || (row.upload?.state === "queued" && row.upload.bytesSent > 0)}
                                    <div class="bar thin"><div style="width: {pct(row.upload.bytesSent, row.upload.size)}%"></div></div>
                                {/if}
                                {#if row.upload?.message && row.upload.state !== "done"}
                                    <span class="small pre {row.upload.state === 'failed' ? 'error' : 'muted'}">{row.upload.message}</span>
                                {/if}
                                {#if row.localEdit?.message}
                                    <span class="small pre {row.localEdit.state === 'failed' ? 'error' : 'muted'}">{row.localEdit.message}</span>
                                {/if}
                            </div>
                            <div class="rec-actions">
                                {#if row.edited}
                                    <span class="badge" title="The file on this computer is the edited video">Edited</span>
                                {:else if row.localEdit}
                                    <span class="badge {row.localEdit.state === 'failed' ? 'error' : 'info'}">{localLabels[row.localEdit.state]}</span>
                                {/if}
                                {#if state !== "none"}
                                    <span class="badge {state === 'recording' ? 'error' : stateTones[state]}">
                                        {state === "recording" ? "Recording" : stateLabels[state]}
                                    </span>
                                    {#if waitNote(row.upload)}<span class="muted small">{waitNote(row.upload)}</span>{/if}
                                {/if}
                                {#if row.url}
                                    <button class="btn btn-sm" on:click={() => openUrl(row.url)}><ExternalLink size={14} aria-hidden="true" />Watch</button>
                                {:else if state === "none" && row.exists}
                                    <button class="btn btn-sm" on:click={() => upload(row)}><Upload size={14} aria-hidden="true" />Upload</button>
                                {/if}
                                {#if row.upload?.state === "failed"}
                                    <button class="btn btn-sm" on:click={() => run(() => retryUpload(row.note))}><RotateCw size={14} aria-hidden="true" />Retry</button>
                                {/if}
                                <span class="icons">
                                    {#if row.upload?.state === "done" && row.exists}
                                        <button class="btn btn-ghost btn-icon btn-sm" aria-label="Re-upload" title="Upload this recording again as a new video" on:click={() => reupload(row)}>
                                            <RefreshCw size={14} aria-hidden="true" />
                                        </button>
                                    {/if}
                                    {#if canEdit(row)}
                                        <button class="btn btn-ghost btn-icon btn-sm" disabled={!status.running} aria-label="Edit"
                                                title="Cut the loading screen and draw the panels into this recording on disk, replacing the original, without uploading it"
                                                on:click={() => editLocally(row)}>
                                            <Pencil size={14} aria-hidden="true" />
                                        </button>
                                    {/if}
                                    {#if row.exists}
                                        <button class="btn btn-ghost btn-icon btn-sm" aria-label="Play" title="Play in your video player" on:click={() => run(() => youtubePlay(row.path))}>
                                            <Play size={14} aria-hidden="true" />
                                        </button>
                                        <button class="btn btn-ghost btn-icon btn-sm" aria-label="Show in File Explorer" title="Show in File Explorer" on:click={() => revealInExplorer(row.path)}>
                                            <FolderOpen size={14} aria-hidden="true" />
                                        </button>
                                    {/if}
                                    {#if row.upload && row.upload.state !== "done"}
                                        <button class="btn btn-ghost btn-icon btn-sm" aria-label="Take off the queue" title="Take off the queue" on:click={() => run(() => youtubeRemove(row.path))}>
                                            <X size={14} aria-hidden="true" />
                                        </button>
                                    {/if}
                                </span>
                            </div>
                        </li>
                    {/each}
                </ul>
            {/if}
        </section>

        <!-- upload settings -->
        <section class="section settings">
            <div class="section-head"><h3>Upload settings</h3></div>

            <div class="field">
                <span class="field-label">Visibility</span>
                <div class="segmented">
                    <button aria-pressed={privacy === "private"} on:click={() => saveSetting("privacy", "private")}>Private</button>
                    <button aria-pressed={privacy === "unlisted"} on:click={() => saveSetting("privacy", "unlisted")}>Unlisted</button>
                    <button aria-pressed={privacy === "public"} on:click={() => saveSetting("privacy", "public")}>Public</button>
                </div>
                <span class="field-help">
                    Applies to recordings queued from now on. If YouTube keeps uploads private anyway, your Google Cloud
                    project needs YouTube's API audit first.
                </span>
            </div>

            <div class="field">
                <label class="check">
                    <input type="checkbox" class="switch" role="switch" checked={autoUpload} on:change={(e) => saveSetting("autoUpload", e.currentTarget.checked)} />
                    <span>Upload each game automatically after it is recorded</span>
                </label>
                <span class="field-help">YouTube's API allows about 6 uploads a day on a new project; extra games wait for the next day.</span>
            </div>

            <div class="field">
                <label class="check">
                    <input type="checkbox" class="switch" role="switch" checked={editVideo} on:change={(e) => saveSetting("editVideo", e.currentTarget.checked)} />
                    <span>Edit the video before uploading</span>
                </label>
                <span class="field-help">
                    Cuts off the loading screen, shows the lane's runes and lane gold for the first seconds, and item notices
                    during the game. Needs a Riot API key for the panels. The edit is a copy for YouTube, deleted after the
                    upload: your recording stays as it is, and the player here shows the HUD notes and stats over it.
                </span>
            </div>

            <div class="field">
                <label class="check">
                    <input type="checkbox" class="switch" role="switch" checked={whilePlaying} on:change={(e) => saveSetting("whilePlaying", e.currentTarget.checked)} />
                    <span>Keep editing and uploading while I play</span>
                </label>
                <span class="field-help">Off: everything pauses while a game is recorded, so it does not use your bandwidth or graphics card mid-game.</span>
            </div>

            <div class="field">
                <label class="check">
                    <input type="checkbox" class="switch" role="switch" checked={rankedOnly} on:change={(e) => saveSetting("rankedOnly", e.currentTarget.checked)} />
                    <span>Upload ranked games only</span>
                </label>
                <span class="field-help">For automatic uploads and Upload all. The Upload button on a recording still uploads any game.</span>
            </div>

            <div class="field">
                <label for="main-account">Main account</label>
                <input id="main-account" class="input account" type="text" placeholder="Name#TAG" value={mainAccount}
                       on:change={(e) => saveSetting("mainAccount", e.currentTarget.value.trim())} />
                <span class="field-help">
                    Games played on any other account get an "ALT" badge on the cover and a line in the description.
                    Leave empty to mark nothing. Recordings made before this version don't know their account.
                </span>
            </div>
        </section>

        <!-- setup: OAuth client and Riot key -->
        <section class="section settings">
            <div class="section-head"><h3>Setup</h3></div>

            <div class="setup">
                <button class="disclosure" aria-expanded={showSetup} on:click={() => (showSetup = !showSetup)}>
                    {#if showSetup}<ChevronDown size={16} aria-hidden="true" />{:else}<ChevronRight size={16} aria-hidden="true" />{/if}
                    <span>Google OAuth client</span>
                    <span class="badge {configured ? 'ok' : 'warn'}">{configured ? "Set" : "Needed"}</span>
                </button>
                {#if showSetup}
                    <div class="setup-body">
                        <ol class="steps">
                            <li>In <button class="textlink" on:click={() => openUrl("https://console.cloud.google.com/projectcreate")}>Google Cloud Console</button>, create a project (any name).</li>
                            <li>Under APIs &amp; Services → Library, enable <b>YouTube Data API v3</b>.</li>
                            <li>Under Google Auth Platform (OAuth consent screen): user type <b>External</b>, add yourself as a test user, then <b>Publish app</b> so the sign-in does not expire after 7 days.</li>
                            <li>Under Clients, create an OAuth client of type <b>Desktop app</b> and paste its client ID and secret here.</li>
                        </ol>
                        <div class="field">
                            <label for="yt-client-id">Client ID</label>
                            <input id="yt-client-id" class="input" bind:value={clientId} on:input={() => (clientEdited = true)} placeholder="1234-abc.apps.googleusercontent.com" />
                        </div>
                        <div class="field">
                            <label for="yt-client-secret">Client secret</label>
                            <input
                                    id="yt-client-secret"
                                    class="input"
                                    type="password"
                                    bind:value={clientSecret}
                                    on:input={() => (clientEdited = true)}
                                    placeholder={status.hasClientSecret ? "saved (leave empty to keep)" : "GOCSPX-…"} />
                        </div>
                        <div class="cluster">
                            <button class="btn" on:click={saveClient} disabled={!clientId}><Save size={16} aria-hidden="true" />Save</button>
                        </div>
                    </div>
                {/if}
            </div>

            <div class="setup">
                <button class="disclosure" aria-expanded={showRiot} on:click={() => (showRiot = !showRiot)}>
                    {#if showRiot}<ChevronDown size={16} aria-hidden="true" />{:else}<ChevronRight size={16} aria-hidden="true" />{/if}
                    <span>Riot API key for video overlays</span>
                    <span class="badge {status.hasRiotKey ? 'ok' : ''}">{status.hasRiotKey ? (riotKeyLine || "Set") : "Not set"}</span>
                </button>
                {#if showRiot}
                    <div class="setup-body">
                        <p class="small muted">
                            The full match data (every player's rune shards, when items were bought) comes from Riot's API.
                            Get a key at <button class="textlink" on:click={() => openUrl("https://developer.riotgames.com/")}>developer.riotgames.com</button>.
                            A development key lasts 24 hours, so paste a fresh one when it runs out; a personal or
                            production key doesn't expire.
                        </p>
                        <form class="stack" on:submit|preventDefault={() => saveRiotKey(riotKey)}>
                            <div class="field">
                                <label for="yt-riot-key">API key</label>
                                <input id="yt-riot-key" class="input" type="password" bind:value={riotKey} disabled={riotBusy}
                                       autocomplete="off" spellcheck="false"
                                       placeholder={status.hasRiotKey ? "saved (paste a new key to replace it)" : "RGAPI-…"} />
                            </div>
                            <div class="cluster">
                                <button class="btn" type="submit" disabled={!riotKey.trim() || riotBusy}>
                                    {#if riotBusy}<LoaderCircle size={16} class="spin" aria-hidden="true" />Checking with Riot…{:else}<KeyRound size={16} aria-hidden="true" />Check and save{/if}
                                </button>
                                {#if status.hasRiotKey}
                                    <button class="btn btn-danger" type="button" disabled={riotBusy} on:click={() => saveRiotKey("")}>
                                        <Trash2 size={16} aria-hidden="true" />Remove
                                    </button>
                                {/if}
                            </div>
                        </form>
                        {#if riotError}<div class="notice error pre" role="alert"><CircleX size={16} aria-hidden="true" /><span>{riotError}</span></div>{/if}
                        {#if riotNotice}<div class="notice ok pre" role="status"><CircleCheck size={16} aria-hidden="true" /><span>{riotNotice}</span></div>{/if}
                    </div>
                {/if}
            </div>
        </section>
    {:else}
        <div class="skeleton" style="height: 64px"></div>
        <div class="skeleton" style="height: 240px"></div>
    {/if}
</div>

<style>
    .settings {
        max-width: 720px;
        gap: var(--sp-5);
    }

    .pre {
        white-space: pre-line;
    }

    .row-main {
        flex-wrap: wrap;
    }

    /* a link-styled button inside a sentence or row */
    .textlink {
        display: inline-flex;
        align-items: center;
        gap: var(--sp-1);
        padding: 0;
        border: 0;
        background: none;
        font: inherit;
        font-weight: 600;
        line-height: inherit;
        color: var(--accent);
        vertical-align: baseline;
    }
    .textlink:hover {
        background: none;
        color: var(--accent-hover);
        text-decoration: underline;
        text-underline-offset: 3px;
    }

    .progress {
        display: flex;
        flex-direction: column;
        gap: var(--sp-2);
    }
    .progress-head {
        display: flex;
        align-items: center;
        gap: var(--sp-2);
    }
    .progress-head strong {
        flex: 1;
    }

    .bar {
        height: 6px;
        border-radius: var(--radius-full);
        background: var(--surface);
        overflow: hidden;
    }
    .bar.thin {
        height: 3px;
        margin-top: var(--sp-1);
        background: var(--surface-3);
    }
    .bar > div {
        height: 100%;
        background: var(--accent);
        transition: width 0.5s var(--ease);
    }

    /* upload queue rows */
    .rec {
        align-items: start;
    }
    .rec .row-lead {
        padding-top: 7px;
    }
    .rec-main {
        min-width: 0;
        display: flex;
        flex-direction: column;
        gap: 2px;
    }
    .rec-actions {
        display: flex;
        align-items: center;
        justify-content: flex-end;
        flex-wrap: wrap;
        gap: var(--sp-2);
    }
    .icons {
        display: inline-flex;
        gap: 2px;
    }

    .dot.info {
        background: var(--info);
    }
    .badge.ok {
        background: var(--ok);
        color: var(--on-accent);
    }
    .badge.info {
        background: var(--info);
        color: var(--on-accent);
    }
    .badge.error {
        background: var(--danger);
        color: var(--on-accent);
    }

    .account {
        max-width: 280px;
    }

    .setup {
        display: flex;
        flex-direction: column;
        gap: var(--sp-3);
    }
    .disclosure {
        align-self: flex-start;
        background: transparent;
        border-color: transparent;
        padding-left: var(--sp-1);
        font-size: var(--fs-base);
        color: var(--text);
    }
    .disclosure:hover {
        background: var(--surface-2);
        border-color: transparent;
    }
    .setup-body {
        display: flex;
        flex-direction: column;
        gap: var(--sp-3);
        padding-left: var(--sp-6);
    }
    .steps {
        margin: 0;
        padding-left: var(--sp-5);
        display: flex;
        flex-direction: column;
        gap: var(--sp-1);
        font-size: var(--fs-sm);
        color: var(--text-muted);
    }
</style>
