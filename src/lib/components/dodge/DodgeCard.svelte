<script>
    // One account's dodge standing: queue lockout, level, when it drops, what the next dodge costs.
    import { dodgeStatus, leftText, minutesText } from "$lib/dodge/penalty.js"

    /** @type {{ at: number, queueId?: number, lockoutS?: number, manual?: boolean }[]} */
    export let dodges = []
    export let now = Date.now()
    export let compact = false

    $: s = dodgeStatus(dodges, now)
    $: dropsAt = s.dropsAt ?? now
    $: cleanAt = s.cleanAt ?? now
    const when = (/** @type {number} */ ms) =>
        new Date(ms).toLocaleString(undefined, { weekday: "short", hour: "2-digit", minute: "2-digit" })
</script>

<div class="dodge" class:compact>
    {#if s.lockedUntil}
        <div class="locked">Queue locked · <strong>{leftText(s.lockedUntil - now)}</strong> left</div>
    {/if}
    <div class="row">
        <div class="level" class:l1={s.level === 1} class:l2={s.level === 2} class:l3={s.level >= 3}>
            {#if s.level}Level {Math.min(s.level, 3)}{#if s.level > 3}+{/if}{:else}Clean{/if}
        </div>
        <div class="next">
            Next dodge: <strong>{minutesText(s.next.lockoutMin)}</strong> lockout, <strong>−{s.next.lp} LP</strong> in ranked
            {#if s.level === 0}<span class="ok">· safe to dodge once</span>{/if}
        </div>
    </div>
    {#if s.level}
        <p class="muted small">
            {#if s.level > 1}Drops to level {s.level - 1} in {leftText(dropsAt - now)} ({when(dropsAt)}) ·{/if}
            clean in {leftText(cleanAt - now)} ({when(cleanAt)})
            {#if s.lastDay.count}· {s.lastDay.count} dodge{s.lastDay.count === 1 ? "" : "s"} in 24 h{#if s.lastDay.lp}, −{s.lastDay.lp} LP{/if}{/if}
        </p>
    {/if}
</div>

<style>
    .dodge { display: flex; flex-direction: column; gap: 6px; }
    .row { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
    .level {
        font-weight: 700;
        padding: 4px 10px;
        border-radius: 999px;
        background: color-mix(in srgb, #3fb950 18%, transparent);
        color: #3fb950;
        white-space: nowrap;
    }
    .level.l1 { background: color-mix(in srgb, #d29922 18%, transparent); color: #d29922; }
    .level.l2, .level.l3 { background: color-mix(in srgb, #f85149 18%, transparent); color: #f85149; }
    .locked {
        padding: 6px 10px;
        border-radius: 6px;
        background: color-mix(in srgb, #f85149 15%, transparent);
        color: #f85149;
    }
    .ok { color: #3fb950; }
    .muted { color: var(--text-muted, #8b949e); }
    .small { font-size: 0.85rem; margin: 0; }
    .compact .row { gap: 8px; }
</style>
