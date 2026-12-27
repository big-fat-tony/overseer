<script>
    // Opens a game in the 3D viewer. Always there: the page it opens gets what is missing.
    import { Rotate3d } from "@lucide/svelte"
    import { replayUrl } from "$lib/review/prepare.js"

    /** @type {number | null | undefined} */
    export let gameId
    /** the recording it stands beside, for games overseer can't tell from it. @type {string | undefined} */
    export let video = undefined
    /** seconds into the game. @type {number | undefined} */
    export let t = undefined
    /** "Review in 3D" beside the written review */
    export let label = "Review"
    /** more classes of the button */
    export let kind = "btn-sm"
    export let size = 14
</script>

<a class="btn {kind}" href={replayUrl(gameId, { video, t })} title="Watch this game again in 3D"><Rotate3d {size} aria-hidden="true" />{label}</a>
