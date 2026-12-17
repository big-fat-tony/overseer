<script>
    // One account's dodge standing: queue lockout, level, when it drops, what the next dodge costs.
    import { dodgeStatus, leftText, minutesText } from "$lib/dodge/penalty.js"
    import { Lock, CircleCheck } from "@lucide/svelte"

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
        <div class="locked">
            <Lock size={compact ? 14 : 16} strokeWidth={compact ? 2 : 1.75} aria-hidden="true" />
            <span>Queue locked · <strong class="num">{leftText(s.lockedUntil - now)}</strong> left</span>
        </div>
    {/if}
    <div class="row">
        <span class="badge" class:win={s.level === 0} class:warn={s.level === 1} class:loss={s.level >= 2}>
            {#if s.level}Level {Math.min(s.level, 3)}{#if s.level > 3}+{/if}{:else}Clean{/if}
        </span>
        <div class="next">
            Next dodge: <strong class="num">{minutesText(s.next.lockoutMin)}</strong> lockout, <strong class="num neg">−{s.next.lp} LP</strong> in ranked
            {#if s.level === 0}<span class="safe pos"><CircleCheck size={14} strokeWidth={2} aria-hidden="true" />safe to dodge once</span>{/if}
        </div>
    </div>
    {#if s.level}
        <p class="meta">
            {#if s.level > 1}Drops to level {s.level - 1} in {leftText(dropsAt - now)} ({when(dropsAt)}) ·{/if}
            clean in {leftText(cleanAt - now)} ({when(cleanAt)})
            {#if s.lastDay.count}· {s.lastDay.count} dodge{s.lastDay.count === 1 ? "" : "s"} in 24 h{#if s.lastDay.lp}, −{s.lastDay.lp} LP{/if}{/if}
        </p>
    {/if}
</div>

<style>
    .dodge { display: flex; flex-direction: column; gap: var(--sp-2); }
    .row { display: flex; align-items: center; gap: var(--sp-3); flex-wrap: wrap; }
    .next { font-size: var(--fs-base); }
    .safe { display: inline-flex; align-items: center; gap: 6px; margin-left: var(--sp-2); font-size: var(--fs-sm); font-weight: 600; }
    .locked {
        display: flex;
        align-items: center;
        gap: var(--sp-2);
        padding: var(--sp-2) var(--sp-3);
        border-radius: var(--radius-sm);
        border-left: 3px solid var(--danger);
        background: var(--loss-soft);
        color: var(--text);
    }
    .locked :global(svg) { color: var(--danger); flex-shrink: 0; }
    .meta { margin: 0; font-size: var(--fs-sm); color: var(--text-muted); }
    .compact { gap: 6px; }
    .compact .row { gap: var(--sp-2); }
    .compact .next { font-size: var(--fs-sm); }
    .compact .locked { padding: var(--sp-1) var(--sp-2); font-size: var(--fs-sm); }
</style>
