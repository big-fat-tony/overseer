<script>
    export let role = null
    /** Show an "any" choice that sets role to null. */
    export let allowAny = false

    const roles = [
        "top",
        "jungle",
        "mid",
        "bottom",
        "support"
    ]

    function choose(r) {
        role = r
    }
</script>

<div class="segmented role-picker" role="group" aria-label="Role">
    {#if allowAny}
        <button
                type="button"
                class:selected={role === null}
                aria-pressed={role === null}
                on:click={() => choose(null)}
        >
            any
        </button>
    {/if}
    {#each roles as r}
        <button
                type="button"
                class:selected={role === r}
                aria-pressed={role === r}
                on:click={() => choose(r)}
        >
            {r}
        </button>
    {/each}
</div>

<style>
    .role-picker {
        flex-wrap: wrap;
        align-self: start;
    }

    .role-picker button {
        text-transform: capitalize;
    }
</style>
