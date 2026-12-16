<script>
    import { createEventDispatcher } from "svelte";
    import PreferenceSection from "./PreferenceSection.svelte";
    import ChampionSearch from "./ChampionSearch.svelte";

    export let role;
    export let picks = [];
    export let bans = [];
    /** { pickName: [banNames] } for this role. */
    export let banByPick = {};

    /** Which ban list is shown: null for the role's own list, else a pick's name. */
    let banFor = null;
    $: if (banFor !== null && !picks.includes(banFor)) banFor = null;
    $: shownBans = banFor === null ? bans : (banByPick[banFor] ?? []);

    const dispatch = createEventDispatcher();

    const updatePicks = (e) => dispatch("updatePick", e.detail);
    const setBans = (list) => {
        if (banFor === null) dispatch("updateBan", list);
        else dispatch("updateBanByPick", { ...banByPick, [banFor]: list });
    };

    const updateBans = (e) => setBans(e.detail);

    const addPick = (champ) => {
        const name = champ[0];
        if (!picks.includes(name)) dispatch("updatePick", [...picks, name]);
    };

    const addBan = (champ) => {
        const name = champ[0];
        if (!shownBans.includes(name)) setBans([...shownBans, name]);
    };
</script>

<article class="role-card">
    <div class="role-header">
        <div class="role-meta">
            <div class="role-name">{role}</div>
            <div class="role-counts">
                <span>{picks.length} picks</span>
                <span>•</span>
                <span>{bans.length} bans</span>
            </div>
        </div>
    </div>

    <div class="layout">
        <div class="pick-area">
            <PreferenceSection
                    type="Pick"
                    data={picks}
                    add={addPick}
                    on:update={updatePicks}
            >
                <ChampionSearch
                        slot="input"
                        on:select={(e) => addPick(e.detail)}
                />
            </PreferenceSection>
        </div>

        <div class="ban-area">
            <div class="ban-for">
                <span class="ban-for-label">Bans when playing</span>
                <div class="ban-for-options">
                    <button type="button" class:active={banFor === null} on:click={() => (banFor = null)}>
                        Any pick
                    </button>
                    {#each picks as p}
                        <button type="button" class:active={banFor === p} on:click={() => (banFor = p)}>
                            {p}{#if banByPick[p]?.length}<span class="count">{banByPick[p].length}</span>{/if}
                        </button>
                    {/each}
                </div>
                <p class="ban-for-hint">
                    {#if banFor === null}
                        Used for every pick, after that pick's own bans.
                    {:else}
                        Tried first when {banFor} is your hovered or planned pick, then the Any pick list.
                    {/if}
                </p>
            </div>
            <PreferenceSection
                    type="Ban"
                    data={shownBans}
                    add={addBan}
                    on:update={updateBans}
            >
                <ChampionSearch
                        slot="input"
                        on:select={(e) => addBan(e.detail)}
                />
            </PreferenceSection>
        </div>
    </div>
</article>

<style>
    .role-card {
        background: var(--surface-translucent);
        backdrop-filter: blur(16px);
        border-radius: 18px;
        border: 1px solid var(--border);
        box-shadow: var(--shadow);
        overflow: hidden;
        display: flex;
        flex-direction: column;
        height: 100%;
    }

    .role-header {
        padding: 16px 20px;
        display: flex;
        align-items: center;
        justify-content: space-between;
    }

    .role-meta {
        display: flex;
        flex-direction: column;
        gap: 4px;
    }

    .role-name {
        font-size: 1.1rem;
        font-weight: 700;
    }

    .role-counts {
        font-size: .8rem;
        opacity: .7;
        display: flex;
        gap: 6px;
        align-items: center;
    }

    .layout {
        flex: 1;
        display: grid;
        grid-template-areas: "pick ban";
        grid-template-columns: 1fr 1fr;
        gap: 24px;
        padding: 0 20px 20px 20px;
        overflow-y: auto;
    }

    .pick-area {
        grid-area: pick;
        display: flex;
        flex-direction: column;
    }

    .ban-area {
        grid-area: ban;
        display: flex;
        flex-direction: column;
        gap: 12px;
    }

    .ban-for {
        display: grid;
        gap: 8px;
    }

    .ban-for-label {
        font-size: .8rem;
        letter-spacing: .05em;
        text-transform: uppercase;
        opacity: .65;
    }

    .ban-for-options {
        display: flex;
        flex-wrap: wrap;
        gap: 6px;
    }

    .ban-for-options button {
        color: var(--text);
        background: var(--surface-translucent);
        border: 1px solid var(--border);
        border-radius: 999px;
        padding: 4px 12px;
        font-size: .85rem;
        cursor: pointer;
        display: inline-flex;
        align-items: center;
        gap: 6px;
    }

    .ban-for-options button.active {
        border-color: var(--accent);
        background: #512323;
    }

    .count {
        font-size: .7rem;
        opacity: .75;
    }

    .ban-for-hint {
        margin: 0;
        font-size: .8rem;
        opacity: .6;
    }

    @media(max-width: 700px) {
        .layout {
            grid-template-areas:
                "pick"
                "ban";
            grid-template-columns: 1fr;
        }
    }
</style>
