// The sidebar: sections of pages. `feature` names the feature a page belongs to, for its
// on/off dot.

/**
 * @typedef {{ href: string, label: string, icon: string, feature?: string }} NavItem
 * `icon` names a Lucide icon (see NAV_ICONS in +layout.svelte).
 * @type {{ title: string | null, items: NavItem[] }[]}
 */
export const NAV = [
    {
        title: null,
        items: [{ href: "/", label: "Home", icon: "House" }],
    },
    {
        title: "Review",
        items: [
            { href: "/review", label: "Review", icon: "NotebookPen", feature: "Review" },
            { href: "/videos", label: "Videos", icon: "Clapperboard" },
            { href: "/dodge", label: "Dodge trainer", icon: "Footprints" },
            { href: "/features/MatchStats", label: "Match Stats", icon: "ChartColumn", feature: "MatchStats" },
        ],
    },
    {
        title: "Champ select",
        items: [
            { href: "/pool", label: "Champion pool", icon: "Users" },
            { href: "/features/MatchReady", label: "Accept match", icon: "CircleCheckBig", feature: "MatchReady" },
            { href: "/features/LobbyReveal", label: "Champion select", icon: "UserSearch", feature: "LobbyReveal" },
            { href: "/features/DodgeTimer", label: "Dodge timer", icon: "Timer", feature: "DodgeTimer" },
            { href: "/features/AutoPickBan", label: "Pick & ban", icon: "Swords", feature: "AutoPickBan" },
            { href: "/features/RunePicker", label: "Runes", icon: "Hexagon", feature: "RunePicker" },
            { href: "/features/ItemSets", label: "Item sets", icon: "Backpack", feature: "ItemSets" },
            { href: "/features/WadSwap", label: "Skins", icon: "Shirt", feature: "WadSwap" },
        ],
    },
    {
        title: "Recording",
        items: [
            { href: "/features/Recorder", label: "Recorder", icon: "CircleDot", feature: "Recorder" },
            { href: "/features/YouTube", label: "YouTube", icon: "Upload", feature: "YouTube" },
        ],
    },
    {
        title: "More",
        items: [
            { href: "/features", label: "All features", icon: "LayoutGrid" },
            { href: "/news", label: "What's new", icon: "Sparkles" },
            { href: "/features/LeagueLog", label: "Client log", icon: "ScrollText", feature: "LeagueLog" },
            { href: "/features/IngameLog", label: "In-game log", icon: "SquareTerminal", feature: "IngameLog" },
        ],
    },
]

/** Whether `href` is the current page or a parent of it ("/" only for itself). */
export function isActive(href, path) {
    if (href === "/") return path === "/"
    if (href === "/features") return path === "/features" || path === "/features/"
    return path === href || path.startsWith(href + "/")
}
