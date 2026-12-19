// Which OS the app runs on, for the few places that differ: on macOS windows get the native
// title bar and buttons; on Windows they are drawn by the app (WindowControls).

export const IS_MAC = typeof navigator !== "undefined" && /Mac/.test(navigator.userAgent)
