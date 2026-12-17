<script>
    import { page } from "$app/stores";
    import { goto } from "$app/navigation";
    import { useFeatureSettings } from "$lib/features/useFeatureSettings.js";
    import RoleCard from "$lib/components/autopickban/RoleCard.svelte";
    import DraftConditions from "$lib/components/autopickban/DraftConditions.svelte";
    import { defaultPickConditions } from "$lib/commands.js";
    import PageHead from "$lib/components/PageHead.svelte";
    import { Swords, ArrowLeft } from "@lucide/svelte";

    const { settings, loaded, saveSetting } = useFeatureSettings("AutoPickBan");

    let role;
    let pick = {};
    let ban = {};
    let banByPick = {};
    /** Every role's conditions: the saved ones, or the built-in defaults until any are saved. */
    let conditions = {};
    let defaults = {};
    defaultPickConditions().then((d) => (defaults = d ?? {}));

    $: role = $page.params.role;

    $: if ($loaded) {
        pick = $settings.pickPreferences ?? {};
        ban = $settings.banPreferences ?? {};
        banByPick = $settings.banByPick ?? {};
        conditions = $settings.pickConditions ?? defaults;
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

    // Saves every role's conditions at once: the setting replaces the defaults as a whole.
    const updateConditions = (role, data) => {
        conditions = { ...conditions, [role]: data };
        saveSetting("pickConditions", conditions);
    };

    const goBack = () => goto("/features/AutoPickBan");
</script>

<div class="page">
    <PageHead icon={Swords} title={role ?? ""} sub="Pick order, bans and draft conditions for this role.">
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

        <DraftConditions
                picks={pick[role] ?? []}
                conditions={conditions[role] ?? {}}
                ignored={$settings.ignorePickConditions ?? false}
                on:update={(e) => updateConditions(role, e.detail)}
        />
    {/if}
</div>

