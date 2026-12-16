<script>
    import { onMount } from "svelte"
    import { page } from "$app/stores"
    import { goto } from "$app/navigation"
    import ItemBuildEditor from "$lib/components/items/ItemBuildEditor.svelte"
    import { listItemBuilds } from "$lib/commands.js"

    let existing = null

    onMount(async () => {
        const all = await listItemBuilds()
        existing = all.find(b => b.id === $page.params.id)

        if (!existing) goto("/features/ItemSets")
    })
</script>

{#if existing}
    <ItemBuildEditor mode="edit" existingBuild={existing} />
{:else}
    <p>Loading...</p>
{/if}
