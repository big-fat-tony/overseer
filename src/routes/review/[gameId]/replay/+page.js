import { replayAsked } from "$lib/review/prepare.js"

/** @type {import("./$types").PageLoad} */
export const load = ({ url, params }) => replayAsked(url, params.gameId)
