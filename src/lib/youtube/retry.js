import { ask } from "@tauri-apps/plugin-dialog"
import { youtubeRetry } from "$lib/commands.js"

/** Tries a failed upload again. If its row asks something, only when the user says yes. */
export async function retryUpload(/** @type {{path: string, why: string, question?: string | null}} */ note) {
    const { path, why, question } = note
    const buttons = { okLabel: "Upload", cancelLabel: "Cancel" }
    if (question && !(await ask(`${why}\n\n${question}`, { title: "Upload", kind: "warning", ...buttons }))) return
    await youtubeRetry(path, !!question)
}
