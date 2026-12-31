<script>
    import { onMount } from "svelte"
    import { enableFeature, disableFeature } from "$lib/commands.js"
    import { features } from "$lib/stores/features.js"
    import { clearLogs } from "$lib/stores/logs.js"
    import { logFeatureIds } from "$lib/features/constants.js"
    import { NAV } from "$lib/nav.js"
    import PageHead from "$lib/components/PageHead.svelte"
    import {
        LayoutGrid, ChartColumn, CircleCheckBig, Timer, Swords, Hexagon, Backpack, ScanEye,
        CircleDot, Upload, ScrollText, SquareTerminal, Circle, ArrowRight, NotebookPen, UserSearch, Shirt,
    } from "@lucide/svelte"

    let loading = false

    onMount(() => {
        features.refresh()
    })

    async function toggle(feature, event) {
        const checked = event.currentTarget.checked
        loading = true

        try {
            if (checked) {
                await enableFeature(feature.id)
            } else {
                await disableFeature(feature.id)
                if (logFeatureIds.includes(feature.id)) clearLogs()
            }

            await features.refresh()
        } finally {
            loading = false
        }
    }

    /** nav.js names its icons; these are the Lucide components. */
    /** @type {Record<string, any>} */
    const ICONS = {
        ChartColumn, CircleCheckBig, Timer, Swords, Hexagon, Backpack, ScanEye, CircleDot, Upload,
        ScrollText, SquareTerminal, NotebookPen, UserSearch, Shirt,
    }
    /** The sidebar entry of each feature, by feature id: its icon and label. */
    const navOf = Object.fromEntries(
        NAV.flatMap((s) => s.items).filter((i) => i.feature).map((i) => [i.feature, i]),
    )
    const iconOf = (/** @type {string} */ id) => ICONS[navOf[id]?.icon] ?? Circle

    /** One line on what each feature does. */
    /** @type {Record<string, string>} */
    const ABOUT = {
        MatchStats: "Saves every game's stats and timeline for review",
        MatchReady: "Accepts the match when the queue pops",
        DodgeTimer: "Tracks dodge penalties per account",
        LobbyReveal: "Shows your running pick and your champ select team, with rank and recent form",
        AutoPickBan: "Picks and bans from your champion pool in champ select",
        RunePicker: "Sets your rune page for the champion you lock in",
        ItemSets: "Pushes your item sets to the client",
        Hud: "Shows matchup notes in an overlay during the game",
        Review: "Opens a review after every game and holds the queue until it's done",
        Recorder: "Records every game to a video file",
        YouTube: "Uploads recordings to your YouTube channel",
        LeagueLog: "Logs every client event, for debugging",
        IngameLog: "Logs the in-game API, for debugging",
        WadSwap: "Puts the skins you chose into your games, and shows everyone else in their default skins",
    }

    $: onCount = $features.filter((f) => f.enabled).length
</script>

<div class="page">
    <PageHead icon={LayoutGrid} title="All features"
              sub={$features.length ? `${onCount} of ${$features.length} on` : ""} />

    <section class="section">
        <ul class="rows">
            {#each $features as feature (feature.id)}
                <li class="list-row">
                    <span class="row-lead" class:on={feature.enabled}>
                        <svelte:component this={iconOf(feature.id)} size={16} strokeWidth={1.75} aria-hidden="true" />
                    </span>
                    <a href={`/features/${feature.id}`} class="row-main name">
                        <span class="row-title">{feature.name}</span>
                        {#if ABOUT[feature.id]}<span class="row-meta">{ABOUT[feature.id]}</span>{/if}
                        <span class="go"><ArrowRight size={14} aria-hidden="true" /></span>
                    </a>
                    <label class="check" title={feature.enabled ? "Turn off" : "Turn on"}>
                        <span class="muted small">{feature.enabled ? "On" : "Off"}</span>
                        <input
                                type="checkbox"
                                class="switch"
                                role="switch"
                                aria-label="{feature.name} on or off"
                                checked={feature.enabled}
                                disabled={loading}
                                on:change={(e) => toggle(feature, e)}
                        />
                    </label>
                </li>
            {/each}
        </ul>
    </section>
</div>

<style>
    .row-lead.on {
        color: var(--accent);
    }
    .name {
        color: var(--text);
    }
    .name:hover {
        text-decoration: none;
    }
    .go {
        display: inline-flex;
        align-self: center;
        color: var(--text-faint);
        opacity: 0;
        transition: opacity var(--dur-fast) var(--ease);
    }
    .list-row:hover .go {
        opacity: 1;
    }
    .check .small {
        min-width: 2.2em;
        text-align: right;
    }
</style>
