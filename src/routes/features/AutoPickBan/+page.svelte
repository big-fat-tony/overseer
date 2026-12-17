<script>
    import {ROLES} from "$lib/constants/roles.js";
    import {useFeatureSettings} from "$lib/features/useFeatureSettings.js";
    import {goto} from "$app/navigation";
    import {championKey} from "$lib/championArt.js";
    import PageHead from "$lib/components/PageHead.svelte";
    import {Swords, ChevronRight, Info} from "@lucide/svelte";

    const {settings, loaded, saveSetting} = useFeatureSettings("AutoPickBan");

    // seconds to wait, once it is your turn, before locking in
    let hoverDelay = 0;
    let pickDelay = 0;
    let banDelay = 0;
    let delaysRead = false;
    $: if ($loaded && !delaysRead) {
        hoverDelay = ($settings.hoverDelayMs ?? 0) / 1000;
        pickDelay = ($settings.pickDelayMs ?? 0) / 1000;
        banDelay = ($settings.banDelayMs ?? 0) / 1000;
        delaysRead = true;
    }

    let pick = {};
    let ban = {};

    $: if ($loaded) {
        pick = $settings.pickPreferences ?? {};
        ban = $settings.banPreferences ?? {};
    }

    const openRole = (role) => goto(`/features/AutoPickBan/${role}`);

    /** Data Dragon's square tile for a champion name. */
    const tile = (name) => {
        const key = championKey(name);
        return key ? `https://ddragon.leagueoflegends.com/cdn/img/champion/tiles/${key}_0.jpg` : "";
    };
</script>

<div class="page">
    <PageHead icon={Swords} title="Pick & ban" feature="AutoPickBan"
              sub="Picks and bans for your assigned role in champ select; a role with no list is left alone." />

    {#if $loaded}
        <section class="section">
            <div class="section-head"><h3>Timing</h3></div>

            <div class="timing">
                <div class="field slider">
                    <label for="hover-delay">Wait before hovering</label>
                    <input id="hover-delay" type="range" min="0" max="25" step="0.5" bind:value={hoverDelay}
                           on:change={() => saveSetting("hoverDelayMs", Math.round(hoverDelay * 1000))} />
                    <span class="value num" class:muted={!hoverDelay}>{hoverDelay ? `${hoverDelay} s` : "none"}</span>
                </div>
                <div class="field slider">
                    <label for="pick-delay">Wait before picking</label>
                    <input id="pick-delay" type="range" min="0" max="25" step="0.5" bind:value={pickDelay}
                           on:change={() => saveSetting("pickDelayMs", Math.round(pickDelay * 1000))} />
                    <span class="value num" class:muted={!pickDelay}>{pickDelay ? `${pickDelay} s` : "none"}</span>
                </div>
                <div class="field slider">
                    <label for="ban-delay">Wait before banning</label>
                    <input id="ban-delay" type="range" min="0" max="25" step="0.5" bind:value={banDelay}
                           on:change={() => saveSetting("banDelayMs", Math.round(banDelay * 1000))} />
                    <span class="value num" class:muted={!banDelay}>{banDelay ? `${banDelay} s` : "none"}</span>
                </div>
            </div>

            <label class="check force">
                <input type="checkbox" class="switch" role="switch" checked={$settings.ignorePickConditions ?? false}
                       on:change={(e) => saveSetting("ignorePickConditions", e.currentTarget.checked)} />
                <span class="force-text">
                    <span class="force-title">Force list order</span>
                    <span class="field-help">Pick the first free champion in your list and ignore the draft conditions.</span>
                </span>
            </label>

            <p class="hint">
                <Info size={14} strokeWidth={2} aria-hidden="true" />
                <span>Hovering waits from the start of the planning phase, picks and bans from the start of
                your turn. It always locks in at least 3 seconds before the timer runs out, and picks what fits
                the champ select as it is by then.</span>
            </p>
        </section>

        <section class="section">
            <div class="section-head"><h3>Roles</h3></div>

            <div class="roles-grid">
                {#each ROLES as role}
                    <button type="button" class="card interactive role-card" on:click={() => openRole(role)}>
                        <div class="role-top">
                            <span class="role-name">{role}</span>
                            <ChevronRight size={16} strokeWidth={1.75} aria-hidden="true" />
                        </div>

                        <div class="line">
                            <span class="label">Picks</span>
                            <div class="cluster">
                                {#each (pick[role] ?? []).slice(0, 3) as p}
                                    <span class="chip"><img src={tile(p)} alt="" loading="lazy" />{p}</span>
                                {/each}
                                {#if (pick[role]?.length ?? 0) > 3}
                                    <span class="more muted">+{pick[role].length - 3}</span>
                                {/if}
                                {#if !(pick[role]?.length)}<span class="none">None</span>{/if}
                            </div>
                        </div>

                        <div class="line">
                            <span class="label">Bans</span>
                            <div class="cluster">
                                {#each (ban[role] ?? []).slice(0, 3) as b}
                                    <span class="chip ban"><img src={tile(b)} alt="" loading="lazy" />{b}</span>
                                {/each}
                                {#if (ban[role]?.length ?? 0) > 3}
                                    <span class="more muted">+{ban[role].length - 3}</span>
                                {/if}
                                {#if !(ban[role]?.length)}<span class="none">None</span>{/if}
                            </div>
                        </div>
                    </button>
                {/each}
            </div>
        </section>
    {/if}
</div>

<style>
    .timing {
        display: grid;
        grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
        gap: var(--sp-4) var(--sp-6);
    }

    .slider {
        display: grid;
        grid-template-columns: 1fr auto;
        gap: 6px var(--sp-3);
        align-items: center;
    }

    .slider label {
        grid-column: 1 / -1;
    }

    .slider input {
        width: 100%;
        margin: 0;
    }

    .value {
        min-width: 4ch;
        text-align: right;
        font-weight: 600;
        font-size: var(--fs-sm);
    }

    .force {
        align-items: flex-start;
        align-self: flex-start;
    }

    .force .switch {
        margin-top: 2px;
    }

    .force-text {
        display: flex;
        flex-direction: column;
        gap: 2px;
    }

    .force-title {
        font-weight: 600;
    }

    .hint {
        margin: 0;
    }

    .roles-grid {
        display: grid;
        gap: var(--sp-4);
        grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    }

    /* the card is a <button>: undo the button's own height/centring */
    .role-card {
        height: auto;
        align-items: stretch;
        justify-content: flex-start;
        text-align: left;
        font: inherit;
        color: var(--text);
        padding: var(--sp-4);
    }

    .role-top {
        display: flex;
        align-items: center;
        justify-content: space-between;
        color: var(--text-muted);
    }

    .role-name {
        font-family: var(--font-display);
        font-size: var(--fs-h2);
        font-weight: 700;
        text-transform: uppercase;
        letter-spacing: 0.02em;
        color: var(--text);
    }

    .line {
        display: grid;
        grid-template-columns: 40px 1fr;
        gap: var(--sp-2);
        align-items: center;
    }

    .label {
        font-size: var(--fs-micro);
        font-weight: 700;
        letter-spacing: 0.1em;
        text-transform: uppercase;
        color: var(--text-muted);
    }

    .chip.ban {
        border-left: 2px solid var(--loss);
    }

    .more {
        font-size: var(--fs-sm);
    }

    .none {
        font-size: var(--fs-sm);
        color: var(--text-muted);
    }
</style>
