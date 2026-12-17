<script>
    /** { blueprint: {name, goal, points, level1}?, winCons: [{who, champion, text}], level1: [], allIn } */
    export let plan;
    export let delay = 0;

    const WHO = {
        you: ["You", "own"],
        yourSupport: ["Your support", "ally"],
        enemyAdc: ["Enemy ADC", "enemy"],
        enemySupport: ["Enemy support", "enemy"],
    };
</script>

<article class="plan" style="--delay: {delay}s">
    <section class="lane">
        <span class="badge">Game plan</span>
        <h2>{plan.blueprint?.name ?? "Your lane"}</h2>
        {#if plan.blueprint?.goal}<p class="goal">{plan.blueprint.goal}</p>{/if}
        {#if plan.blueprint?.points?.length}
            <ul>
                {#each plan.blueprint.points.slice(0, 3) as p}<li>{p}</li>{/each}
            </ul>
        {/if}
    </section>

    <section class="wincons">
        <span class="label">Win conditions</span>
        {#each plan.winCons as w}
            <div class="wincon {WHO[w.who]?.[1] ?? 'enemy'}">
                <div class="who">
                    <span>{WHO[w.who]?.[0] ?? w.who}</span>
                    <strong>{w.champion}</strong>
                    {#if w.trade}<em class="trade {w.trade}">{w.trade}</em>{/if}
                </div>
                <p>{w.text}</p>
            </div>
        {/each}
    </section>

    <section class="hypothesis">
        <span class="label">Level 1 hypothesis</span>
        {#each plan.level1 as l}
            <p class="line"><span class="arrow" aria-hidden="true">➜</span>{l}</p>
        {/each}
        {#if plan.allIn}<p class="allin">{plan.allIn}</p>{/if}
    </section>
</article>

<style>
    .plan {
        height: var(--hud-h, 100vh);
        box-sizing: border-box;
        display: grid;
        grid-template-columns: 1.05fr 1.35fr 1fr;
        gap: 0;
        color: #f5f1e8;
        font-family: var(--font-ui);
        background:
            radial-gradient(120% 140% at 0% 0%, rgba(240, 178, 50, 0.16), transparent 55%),
            linear-gradient(180deg, #121821, #0b0f14);
        border: 1px solid rgba(240, 178, 50, 0.55);
        box-shadow: inset 0 0 30px rgba(240, 178, 50, 0.08);
        animation: arrive 0.45s cubic-bezier(0.2, 0.8, 0.2, 1) both;
        animation-delay: var(--delay);
        overflow: hidden;
    }

    @keyframes arrive {
        from {
            opacity: 0;
            transform: translateY(-12px);
        }
        to {
            opacity: 1;
            transform: none;
        }
    }

    section {
        padding: 14px 16px;
        display: flex;
        flex-direction: column;
        gap: 7px;
        min-width: 0;
    }

    section + section {
        border-left: 1px solid rgba(255, 255, 255, 0.08);
    }

    .badge {
        align-self: flex-start;
        font-size: 10px;
        font-weight: 800;
        letter-spacing: 0.12em;
        text-transform: uppercase;
        color: #0b0f14;
        background: #f0b232;
        padding: 2px 7px;
        border-radius: 3px;
    }

    h2 {
        margin: 0;
        font-family: var(--font-display);
        font-size: 30px;
        font-weight: 900;
        text-transform: uppercase;
        line-height: 1.05;
        color: #ffd479;
    }

    .goal {
        margin: 0;
        max-width: none;
        font-size: 14.5px;
        font-weight: 700;
        line-height: 1.3;
        border-left: 3px solid #f0b232;
        padding-left: 8px;
    }

    ul {
        margin: 0;
        padding: 0;
        list-style: none;
        display: flex;
        flex-direction: column;
        gap: 4px;
    }

    li {
        font-size: 12.5px;
        font-weight: 600;
        color: #d9d3c6;
        padding-left: 12px;
        position: relative;
        line-height: 1.3;
    }

    li::before {
        content: "";
        position: absolute;
        left: 0;
        top: 0.5em;
        width: 5px;
        height: 5px;
        border-radius: 50%;
        background: #f0b232;
    }

    .label {
        font-size: 10px;
        font-weight: 800;
        letter-spacing: 0.14em;
        text-transform: uppercase;
        color: #f0c45c;
    }

    .wincon {
        --accent: #ff5a5f;
        display: grid;
        grid-template-columns: 112px 1fr;
        gap: 10px;
        align-items: center;
        padding: 5px 8px;
        border-radius: 6px;
        background: color-mix(in srgb, var(--accent) 10%, transparent);
        border-left: 3px solid var(--accent);
    }

    .wincon.own {
        --accent: #3ddc97;
    }

    .wincon.ally {
        --accent: #4aa3ff;
    }

    .who {
        display: flex;
        flex-direction: column;
        line-height: 1.1;
    }

    .who span {
        font-size: 9.5px;
        font-weight: 800;
        letter-spacing: 0.1em;
        text-transform: uppercase;
        color: var(--accent);
    }

    .who strong {
        font-family: var(--font-display);
        font-size: 16px;
        font-weight: 900;
        text-transform: uppercase;
    }

    .trade {
        align-self: flex-start;
        margin-top: 2px;
        font-size: 8.5px;
        font-style: normal;
        font-weight: 800;
        letter-spacing: 0.1em;
        text-transform: uppercase;
        padding: 1px 5px;
        border-radius: 3px;
        background: rgba(255, 255, 255, 0.1);
        color: #e9e3d6;
    }

    .trade.extended {
        background: rgba(240, 178, 50, 0.22);
        color: #ffd479;
    }

    .wincon p {
        margin: 0;
        max-width: none;
        font-size: 12.5px;
        font-weight: 600;
        line-height: 1.25;
    }

    .line {
        margin: 0;
        max-width: none;
        display: flex;
        gap: 7px;
        font-size: 14px;
        font-weight: 700;
        line-height: 1.3;
    }

    .arrow {
        color: #f0b232;
        font-weight: 900;
        flex-shrink: 0;
    }

    .allin {
        margin: auto 0 0;
        font-size: 11.5px;
        color: #b9b2a4;
        line-height: 1.3;
        font-style: italic;
    }
</style>
