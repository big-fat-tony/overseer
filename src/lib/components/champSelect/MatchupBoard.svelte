<script>
    // The bot lane matchup, built up as picks lock: a box for each of the four bot laners (their
    // notes, and range), and once we and an enemy are known, what the lane looks like.
    import HudCard from "$lib/components/hud/HudCard.svelte"
    import PlanCard from "$lib/components/hud/PlanCard.svelte"
    import RangeCard from "$lib/components/hud/RangeCard.svelte"
    import { rangeTag, laneBox } from "$lib/hud/lane.js"
    import { Swords } from "@lucide/svelte"

    /** HudCards from the backend: notes cards, plan, and `lane` */
    /** @type {any} */
    export let cards = null

    $: lane = cards?.lane ?? {}
    $: box = laneBox(lane)
    $: ownTips = cards?.own?.lane ?? []

    // each slot: its notes card, its lane pick, and how the box reads
    $: slots = [
        { key: "own", kind: "own", badge: "You", pick: lane.own, card: cards?.own,
          headline: ownTips[0] ?? "", actions: ownTips.slice(1), wants: [] },
        { key: "allySupport", kind: "ally", badge: "Your support", pick: lane.allySupport, card: cards?.allySupport,
          headline: "", actions: cards?.allySupport?.playWith ?? [], wants: cards?.allySupport?.wants ?? [] },
        { key: "enemyAdc", kind: "enemy", badge: "Enemy ADC", pick: lane.enemyAdc, card: cards?.enemyAdc,
          headline: "", actions: cards?.enemyAdc?.playAround ?? [], wants: cards?.enemyAdc?.wants ?? [] },
        { key: "enemySupport", kind: "enemy", badge: "Enemy support", pick: lane.enemySupport, card: cards?.enemySupport,
          headline: "", actions: cards?.enemySupport?.playAround ?? [], wants: cards?.enemySupport?.wants ?? [] },
    ].map((s) => ({ ...s, champion: s.card?.champion ?? s.pick?.champion ?? "" }))
</script>

<section class="matchup">
    <header>
        <h2><Swords size={18} strokeWidth={2} aria-hidden="true" />Bot lane</h2>
        <span class="muted">Fills in as picks lock</span>
    </header>

    {#if box}
        <div class="lane">
            <div class="lane-range"><RangeCard {lane} /></div>
            <div class="lane-support">
                {#if box.support}
                    <span class="lane-title">{box.support.title}</span>
                    <p>{box.support.line}</p>
                {:else}
                    <span class="lane-title faint">Supports</span>
                    <p class="faint">Once both supports lock: who has the engage.</p>
                {/if}
            </div>
        </div>
    {/if}

    {#if cards?.plan}
        <div class="plan"><PlanCard plan={cards.plan} /></div>
    {/if}

    <div class="boxes">
        {#each slots as s, i (s.key)}
            {#if s.champion}
                {#key s.champion}
                    <HudCard kind={s.kind} badge={s.badge} champion={s.champion} tag={rangeTag(s.pick)}
                             headline={s.headline} wants={s.wants} actions={s.actions}
                             empty="No notes for {s.champion} yet" delay={0} />
                {/key}
            {:else}
                <div class="pending"><span class="badge">{s.badge}</span><span class="faint">Not locked yet</span></div>
            {/if}
        {/each}
    </div>
</section>

<style>
    .matchup { display: flex; flex-direction: column; gap: var(--sp-3); }
    header { display: flex; align-items: baseline; gap: var(--sp-3); }
    h2 {
        margin: 0; display: flex; align-items: center; gap: var(--sp-2);
        font-family: var(--font-display); font-size: var(--fs-h2); text-transform: uppercase; letter-spacing: 0.04em;
    }
    .muted { color: var(--text-muted); font-size: var(--fs-sm); }
    .faint { color: var(--text-faint); }

    .lane { display: grid; grid-template-columns: minmax(280px, 1fr) 1.2fr; gap: var(--sp-3); }
    .lane-support {
        display: flex; flex-direction: column; justify-content: center; gap: 4px;
        padding: var(--sp-3); border: 1px solid var(--border); border-radius: var(--radius-sm); background: var(--surface);
    }
    .lane-title { font-weight: 800; font-size: var(--fs-micro); letter-spacing: 0.1em; text-transform: uppercase; color: var(--accent); }
    .lane-title.faint { color: var(--text-faint); }
    .lane-support p { margin: 0; font-size: var(--fs-base); font-weight: 600; }
    .lane-support p.faint { font-weight: 400; font-size: var(--fs-sm); }

    .boxes { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: var(--sp-3); align-items: start; }
    .pending {
        min-height: 120px; display: flex; flex-direction: column; gap: 6px; justify-content: center; align-items: flex-start;
        padding: var(--sp-3); border: 1px dashed var(--border); border-radius: 10px; font-size: var(--fs-sm);
    }
    .pending .badge {
        font-size: 10px; font-weight: 800; letter-spacing: 0.12em; text-transform: uppercase; color: var(--text-muted);
    }

    @media (max-width: 1100px) {
        .boxes { grid-template-columns: repeat(2, minmax(0, 1fr)); }
        .lane { grid-template-columns: 1fr; }
    }
</style>
