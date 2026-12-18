<script>
    // What Overseer would pick right now: every pool champion's running score for our position,
    // live from the `pick-preview` event.
    import { onMount, onDestroy } from "svelte"
    import { invoke } from "@tauri-apps/api/core"
    import { listen } from "@tauri-apps/api/event"
    import { tileUrl } from "$lib/championArt.js"
    import { tierOf } from "$lib/pool/ratings.js"
    import { sortCandidates, barPercent, signed, unavailableLabel, supportText, isUnrated } from "$lib/pool/pickPreview.js"
    import { Trophy, Lock, Swords, Info } from "@lucide/svelte"

    /** Champion names by id. @type {Map<number, string>} */
    export let champions = new Map()

    /** @type {any} */
    let preview = null
    let loaded = false
    /** @type {(() => void) | null} */
    let unlisten = null
    let destroyed = false

    onMount(async () => {
        const off = await listen("pick-preview", (e) => {
            preview = e.payload ?? null
            loaded = true
        })
        if (destroyed) off()
        else unlisten = off
        try {
            const now = await invoke("pick_preview_current")
            // an event may have come in meanwhile; it is newer
            if (!loaded) preview = now ?? null
        } catch {
            // stays empty until the next event
        } finally {
            loaded = true
        }
    })
    onDestroy(() => {
        destroyed = true
        unlisten?.()
    })

    const ROLES = /** @type {Record<string, string>} */ ({
        top: "Top", jungle: "Jungle", middle: "Mid", mid: "Mid", bottom: "Bot", utility: "Support", support: "Support",
    })

    const nameOf = (/** @type {number} */ id) => champions.get(id)
    const label = (/** @type {number} */ id) => champions.get(id) ?? `Champion ${id}`

    $: rows = sortCandidates(preview?.candidates)
    $: picked = rows.find((c) => c.championId === preview?.pick) ?? null
    $: support = preview ? supportText(preview, nameOf) : ""
    $: role = preview?.role ? (ROLES[String(preview.role).toLowerCase()] ?? preview.role) : ""
</script>

<div class="preview card">
    {#if !loaded}
        <div class="skeleton" style="height: 120px"></div>
    {:else if !preview}
        <div class="empty">
            <div class="empty-icon"><Swords size={28} strokeWidth={1.5} aria-hidden="true" /></div>
            <div class="empty-title">Shows once champ select starts</div>
            <p>Each champion in your pool gets its score for your position, and the one Overseer would pick.</p>
        </div>
    {:else}
        <div class="head">
            <span class="eyebrow">
                {#if preview.locked}
                    <Lock size={14} strokeWidth={2} aria-hidden="true" />Locked in
                {:else}
                    <Trophy size={14} strokeWidth={2} aria-hidden="true" />Your pick right now
                {/if}
                {#if role}<span class="role">· {role}</span>{/if}
            </span>
            <div class="pick">
                {#if preview.pick != null}
                    {#if nameOf(preview.pick)}<img class="pick-icon" src={tileUrl(nameOf(preview.pick))} alt="" />{/if}
                    <span class="pick-name">{label(preview.pick)}</span>
                    {#if picked && !preview.ignored}
                        <span class="pick-score">{tierOf(picked.score)} {Math.round(picked.score)}</span>
                    {/if}
                {:else}
                    <span class="pick-name none">Nothing to pick</span>
                {/if}
            </div>
            <span class="meta">{support}</span>
            {#if preview.ignored}
                <span class="meta note"><Info size={14} strokeWidth={2} aria-hidden="true" />Ratings off: picking in pool order</span>
            {/if}
        </div>

        {#if rows.length}
            <ul class="list">
                {#each rows as c (c.championId)}
                    {@const name = nameOf(c.championId)}
                    {@const isPick = c.championId === preview.pick}
                    {@const why = unavailableLabel(c.unavailable)}
                    <li class="cand" class:is-pick={isPick} class:off={!!why}>
                        <span class="lead">
                            {#if name}<img src={tileUrl(name)} alt="" />{:else}<span class="ph"></span>{/if}
                        </span>
                        <div class="main">
                            <span class="name">
                                {label(c.championId)}
                                {#if isPick}<Trophy size={14} strokeWidth={2} aria-label="Pick" />{/if}
                                {#if why}<span class="why">{why}</span>{/if}
                            </span>
                            <span class="breakdown">
                                rating {Math.round(c.rating)}{#if isUnrated(c.rating)} (no tier){/if}
                                {#if Math.round(c.adjust) !== 0}
                                    · adjust <span class:pos={c.adjust > 0} class:neg={c.adjust < 0}>{signed(c.adjust)}</span>
                                {/if}
                            </span>
                        </div>
                        <div class="bar" aria-hidden="true"><span style="width: {barPercent(c.score)}%"></span></div>
                        <span class="score">
                            <span class="chip tier">{tierOf(c.score)}</span>
                            <span class="num">{Math.round(c.score)}</span>
                        </span>
                        <span class="gap">
                            {#if !isPick && picked && !why && !preview.ignored}
                                {signed(c.score - picked.score)}
                            {/if}
                        </span>
                    </li>
                {/each}
            </ul>
        {:else}
            <p class="meta">No champions in your pool for this position.</p>
        {/if}
    {/if}
</div>

<style>
    .preview { display: flex; flex-direction: column; gap: var(--sp-4); }
    .head { display: flex; flex-direction: column; gap: var(--sp-1); }
    .eyebrow { display: inline-flex; align-items: center; gap: 6px; }
    .role { color: var(--text-muted); }
    .pick { display: flex; align-items: center; gap: var(--sp-3); }
    .pick-icon { width: 40px; height: 40px; border-radius: var(--radius-sm); }
    .pick-name {
        font-family: var(--font-display); font-weight: 700; font-size: var(--fs-h1);
        text-transform: uppercase; line-height: 1.1;
    }
    .pick-name.none { color: var(--text-muted); }
    .pick-score { font-family: var(--font-display); font-weight: 700; font-size: var(--fs-h2); color: var(--accent); }
    .meta { font-size: var(--fs-sm); color: var(--text-muted); margin: 0; }
    .note { display: inline-flex; align-items: center; gap: 6px; color: var(--warn); }

    .list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; }
    .cand {
        display: grid;
        grid-template-columns: 32px minmax(0, 1fr) minmax(40px, 160px) auto minmax(0, auto);
        align-items: center;
        gap: var(--sp-3);
        padding: var(--sp-2) var(--sp-3);
        border-top: 1px solid var(--border);
        border-radius: var(--radius-sm);
    }
    .cand:first-child { border-top: 0; }
    .cand.is-pick { background: var(--accent-soft); box-shadow: inset 3px 0 0 var(--accent); border-top-color: transparent; }
    .cand.is-pick + .cand { border-top-color: transparent; }
    .cand.off { opacity: 0.55; }
    .lead img, .ph { width: 32px; height: 32px; border-radius: var(--radius-sm); display: block; }
    .ph { background: var(--surface-2); }
    .main { display: flex; flex-direction: column; min-width: 0; }
    .name { display: inline-flex; align-items: center; gap: 6px; font-weight: 600; }
    .is-pick .name { color: var(--accent-hover); }
    .why {
        font-size: var(--fs-micro); font-weight: 700; text-transform: uppercase; letter-spacing: 0.1em;
        color: var(--text-muted);
    }
    .breakdown { font-size: var(--fs-sm); color: var(--text-muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .bar { height: 6px; background: var(--surface-3); border-radius: var(--radius-full); overflow: hidden; }
    .bar span { display: block; height: 100%; background: var(--text-muted); }
    .is-pick .bar span { background: var(--accent); }
    .score { display: inline-flex; align-items: center; justify-content: flex-end; gap: var(--sp-2); }
    .tier { min-width: 26px; justify-content: center; font-weight: 700; }
    .num { font-weight: 600; }
    .gap { text-align: right; font-size: var(--fs-sm); color: var(--text-muted); white-space: nowrap; }
</style>
