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

<div class="layout">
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

    <div class="ban-area">
        <div class="ban-for">
            <span class="eyebrow">Bans when playing</span>
            <div class="cluster">
                <button type="button" class="chip" aria-pressed={banFor === null} on:click={() => (banFor = null)}>
                    Any pick
                </button>
                {#each picks as p}
                    <button type="button" class="chip" aria-pressed={banFor === p} on:click={() => (banFor = p)}>
                        {p}{#if banByPick[p]?.length}<span class="count num">{banByPick[p].length}</span>{/if}
                    </button>
                {/each}
            </div>
            <p class="field-help">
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

<style>
    .layout {
        display: grid;
        grid-template-columns: 1fr 1fr;
        gap: var(--sp-8);
        align-items: start;
    }

    .ban-area {
        display: flex;
        flex-direction: column;
        gap: var(--sp-4);
        min-width: 0;
    }

    .ban-for {
        display: flex;
        flex-direction: column;
        gap: var(--sp-2);
    }

    .ban-for .field-help {
        margin: 0;
    }

    .count {
        font-size: var(--fs-micro);
        font-weight: 700;
        color: var(--text-muted);
    }

    @media (max-width: 760px) {
        .layout {
            grid-template-columns: 1fr;
        }
    }
</style>
