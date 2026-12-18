<script>
    import { page } from "$app/stores";
    import { goto } from "$app/navigation";
    import { useFeatureSettings } from "$lib/features/useFeatureSettings.js";
    import RoleCard from "$lib/components/autopickban/RoleCard.svelte";
    import PickRatings from "$lib/components/autopickban/PickRatings.svelte";
    import { defaultPickConditions } from "$lib/commands.js";
    import { savedRatings } from "$lib/pool/ratings.js";
    import PageHead from "$lib/components/PageHead.svelte";
    import { Swords, ArrowLeft } from "@lucide/svelte";

    const { settings, loaded, saveSetting } = useFeatureSettings("AutoPickBan");

    let role;
    let pick = {};
    let ban = {};
    let banByPick = {};
    /** Every role's saved ratings (only the edited champions: they replace their defaults). */
    let saved = {};
    /** The built-in ratings: role -> champion -> Rating. */
    let defaults = {};
    defaultPickConditions().then((d) => (defaults = d ?? {}));

    $: role = $page.params.role;

    $: if ($loaded) {
        pick = $settings.pickPreferences ?? {};
        ban = $settings.banPreferences ?? {};
        banByPick = $settings.banByPick ?? {};
        saved = $settings.pickConditions ?? {};
    }

    const updatePick = (role, data) => {
        pick = { ...pick, [role]: data };
        saveSetting("pickPreferences", pick);
    };

    const updateBan = (role, data) => {
        ban = { ...ban, [role]: data };
        saveSetting("banPreferences", ban);
    };

    const updateBanByPick = (role, data) => {
        banByPick = { ...banByPick, [role]: data };
        saveSetting("banByPick", banByPick);
    };

    // Saves the edited champions only; each replaces its default entry, the rest keep theirs.
    // Old-format entries of the role are dropped on save.
    const updateRatings = (role, data) => {
        saved = { ...saved, [role]: data };
        saveSetting("pickConditions", saved);
    };

    const goBack = () => goto("/features/AutoPickBan");
</script>

<div class="page">
    <PageHead icon={Swords} title={role ?? ""} sub="Pick order, bans and pick ratings for this role.">
        <button slot="actions" type="button" class="btn btn-ghost" on:click={goBack}>
            <ArrowLeft size={16} strokeWidth={1.75} aria-hidden="true" />Back
        </button>
    </PageHead>

    {#if $loaded}
        <RoleCard
                role={role}
                open={true}
                picks={pick[role] ?? []}
                bans={ban[role] ?? []}
                banByPick={banByPick[role] ?? {}}
                on:updatePick={(e) => updatePick(role, e.detail)}
                on:updateBan={(e) => updateBan(role, e.detail)}
                on:updateBanByPick={(e) => updateBanByPick(role, e.detail)}
        />

        <PickRatings
                picks={pick[role] ?? []}
                defaults={defaults[role] ?? {}}
                saved={savedRatings(saved[role])}
                ignored={$settings.ignorePickConditions ?? false}
                on:update={(e) => updateRatings(role, e.detail)}
        />
    {/if}
</div>

