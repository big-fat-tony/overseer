<script>
    import { splashUrl } from "$lib/championArt.js";

    /** "own" | "ally" | "enemy": sets the accent colour. */
    export let kind = "enemy";
    export let badge = "";
    export let champion = "";
    /** One big line, for your own champion. */
    export let headline = "";
    /** Short chips: what they want. */
    export let wants = [];
    export let wantsLabel = "Wants";
    /** What to do, as big action lines. */
    export let actions = [];
    /** Seconds before it slides in, so the boxes arrive one after another. */
    export let delay = 0;
    /** Fills its window (a loading screen box) rather than sitting in the panel. */
    export let fill = false;
    /** A short fact beside the badge, e.g. "Ranged · 600". */
    export let tag = "";
    /** Shown when there is nothing else to say. */
    export let empty = "";

    const MAX = 3;
</script>

<article class="card {kind}" class:fill style="--delay: {delay}s">
    <div class="art" style="background-image: url({splashUrl(champion)})"></div>
    <div class="shade"></div>

    <div class="content">
        <header>
            <span class="top"><span class="badge">{badge}</span>{#if tag}<span class="tag">{tag}</span>{/if}</span>
            <h2>{champion}</h2>
        </header>

        {#if headline}
            <p class="headline">{headline}</p>
        {/if}

        {#if wants.length}
            <div class="wants">
                <span class="label">{wantsLabel}</span>
                <div class="chips">
                    {#each wants.slice(0, MAX) as w}<span class="chip">{w}</span>{/each}
                </div>
            </div>
        {/if}

        {#if empty && !headline && !wants.length && !actions.length}
            <p class="empty">{empty}</p>
        {/if}

        {#if actions.length}
            <ol class="actions">
                {#each actions.slice(0, MAX) as a}
                    <li><span class="arrow" aria-hidden="true">➜</span><span>{a}</span></li>
                {/each}
            </ol>
        {/if}
    </div>
</article>

<style>
    .card {
        --accent: #ff5a5f;
        --accent-soft: rgba(255, 90, 95, 0.18);
        position: relative;
        overflow: hidden;
        border-radius: 10px;
        border: 1px solid color-mix(in srgb, var(--accent) 55%, transparent);
        box-shadow: 0 0 0 1px rgba(0, 0, 0, 0.6), 0 6px 22px rgba(0, 0, 0, 0.55),
            inset 0 0 24px var(--accent-soft);
        background: #0b0f14;
        color: #f5f1e8;
        font-family: var(--font-ui);
        animation: arrive 0.45s cubic-bezier(0.2, 0.8, 0.2, 1) both;
        animation-delay: var(--delay);
    }

    .card.own {
        --accent: #3ddc97;
        --accent-soft: rgba(61, 220, 151, 0.16);
    }

    .card.ally {
        --accent: #4aa3ff;
        --accent-soft: rgba(74, 163, 255, 0.16);
    }

    .card.fill {
        height: var(--hud-h, 100vh);
        box-sizing: border-box;
        border-radius: 0;
    }

    @keyframes arrive {
        from {
            opacity: 0;
            transform: translateY(14px) scale(0.98);
        }
        to {
            opacity: 1;
            transform: none;
        }
    }

    .art {
        position: absolute;
        inset: 0;
        background-size: cover;
        background-position: 70% 20%;
        opacity: 0.55;
        transform: scale(1.05);
    }

    .shade {
        position: absolute;
        inset: 0;
        background:
            linear-gradient(90deg, rgba(8, 11, 15, 0.96) 0%, rgba(8, 11, 15, 0.82) 55%, rgba(8, 11, 15, 0.35) 100%),
            linear-gradient(0deg, rgba(8, 11, 15, 0.9) 0%, transparent 60%);
    }

    .content {
        position: relative;
        padding: 11px 13px 12px;
        display: flex;
        flex-direction: column;
        gap: 8px;
    }

    .card.fill .content {
        padding: 14px 16px;
        gap: 10px;
    }

    header {
        display: flex;
        flex-direction: column;
        gap: 2px;
    }

    .top {
        display: flex;
        align-items: center;
        gap: 6px;
    }

    .tag {
        font-size: 11px;
        font-weight: 700;
        letter-spacing: 0.04em;
        color: rgba(245, 241, 232, 0.85);
        font-variant-numeric: tabular-nums;
    }

    .empty {
        margin: 0;
        font-size: 12px;
        font-style: italic;
        color: rgba(245, 241, 232, 0.55);
    }

    .badge {
        align-self: flex-start;
        font-size: 10px;
        font-weight: 800;
        letter-spacing: 0.12em;
        text-transform: uppercase;
        color: #0b0f14;
        background: var(--accent);
        padding: 2px 7px;
        border-radius: 3px;
    }

    h2 {
        margin: 0;
        font-family: var(--font-display);
        color: #f5f1e8;
        font-size: 24px;
        font-weight: 900;
        letter-spacing: 0.02em;
        text-transform: uppercase;
        line-height: 1.05;
        text-shadow: 0 2px 10px rgba(0, 0, 0, 0.9);
    }

    .card.fill h2 {
        font-size: 26px;
    }

    .headline {
        margin: 0;
        max-width: none;
        font-size: 15px;
        font-weight: 700;
        line-height: 1.3;
        color: #fff;
        border-left: 3px solid var(--accent);
        padding-left: 8px;
    }

    .wants {
        display: flex;
        flex-direction: column;
        gap: 4px;
    }

    .label {
        font-size: 9.5px;
        font-weight: 800;
        letter-spacing: 0.14em;
        text-transform: uppercase;
        color: color-mix(in srgb, var(--accent) 80%, white);
        opacity: 0.9;
    }

    .chips {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
    }

    .chip {
        white-space: normal;
        line-height: 1.25;
        color: #f5f1e8;
        font-size: 12px;
        font-weight: 600;
        padding: 3px 8px;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.08);
        border: 1px solid rgba(255, 255, 255, 0.14);
        backdrop-filter: blur(2px);
    }

    .actions {
        list-style: none;
        margin: 0;
        padding: 0;
        display: flex;
        flex-direction: column;
        gap: 5px;
    }

    .actions li {
        display: flex;
        gap: 7px;
        align-items: baseline;
        font-size: 13px;
        font-weight: 600;
        line-height: 1.3;
        text-shadow: 0 1px 4px rgba(0, 0, 0, 0.9);
    }

    .card.fill .actions li {
        font-size: 14px;
    }

    .arrow {
        color: var(--accent);
        font-weight: 900;
        flex-shrink: 0;
    }
</style>
