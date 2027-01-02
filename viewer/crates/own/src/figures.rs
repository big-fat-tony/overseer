//! Champions, minions, monsters, towers and wards: figures of few flat faces, and how they move. All of it is thought up here; numbers are round ones,
//! chosen so that it looks right.
//!
//! [`champion`], [`unit`] and [`building`] say which figure stands for somebody, [`model`] makes it, [`timing`] tells how long its movements are.
mod beasts;
mod people;
mod rig;
mod shape;
mod things;

use ovr_scene::{name_hash, Model, Strike, Timing, Timings};
use people::Minion;
use rig::Figure;
use things::Small;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Class {
    Marksman,
    Mage,
    Assassin,
    Fighter,
    Tank,
    Support,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Building {
    Turret,
    Inhibitor,
    Nexus,
}
use Class::*;

const CLASSES: [(Class, &str); 6] =
    [(Marksman, "marksman"), (Mage, "mage"), (Assassin, "assassin"), (Fighter, "fighter"), (Tank, "tank"), (Support, "support")];
/// How each champion mostly fights, by Data Dragon's id. Who is in none of these is a fighter.
const CHAMPIONS: [(Class, &str); 6] = [
    (
        Marksman,
        "akshan aphelios ashe caitlyn corki draven ezreal graves jhin jinx kaisa kalista kindred kogmaw lucian missfortune quinn samira senna sivir \
         smolder teemo tristana twitch varus vayne xayah yunara zeri",
    ),
    (
        Mage,
        "ahri anivia annie aurelionsol aurora azir brand cassiopeia fiddlesticks heimerdinger hwei karthus kennen lillia lissandra lux malzahar mel \
         morgana neeko orianna rumble ryze swain syndra taliyah twistedfate veigar velkoz vex viktor vladimir xerath ziggs zoe zyra",
    ),
    (Assassin, "akali ekko elise evelynn fizz kassadin katarina khazix leblanc masteryi naafiri nidalee nocturne pyke qiyana rengar shaco talon zed"),
    (
        Fighter,
        "aatrox ambessa belveth briar camille darius diana fiora gangplank garen gnar gwen hecarim illaoi irelia jarvaniv jax jayce kayle kayn kled leesin \
         monkeyking mordekaiser nasus nilah olaf pantheon reksai renekton riven sett shyvana sylas trundle tryndamere udyr urgot vi viego volibear warwick \
         xinzhao yasuo yone yorick",
    ),
    (
        Tank,
        "alistar amumu blitzcrank braum chogath drmundo galio gragas ksante leona malphite maokai nautilus nunu ornn poppy rammus rell sejuani shen singed \
         sion skarner tahmkench taric thresh zac",
    ),
    (Support, "bard ivern janna karma lulu milio nami rakan renata seraphine sona soraka yuumi zilean"),
];
pub fn class(id: &str) -> Class {
    let id = id.to_lowercase();
    CHAMPIONS.iter().find(|c| c.1.split_whitespace().any(|n| n == id)).map_or(Fighter, |c| c.0)
}
fn side(red: bool) -> &'static str {
    if red {
        "red"
    } else {
        "blue"
    }
}
/// The figure of a champion, by Data Dragon's id: "own/marksman_blue".
pub fn champion(id: &str, red: bool) -> String {
    let c = class(id);
    format!("own/{}_{}", CLASSES.iter().find(|x| x.0 == c).unwrap().1, side(red))
}
pub fn building(kind: Building, red: bool) -> String {
    let kind = match kind {
        Building::Turret => "turret",
        Building::Inhibitor => "inhibitor",
        Building::Nexus => "nexus",
    };
    format!("own/{kind}_{}", side(red))
}
/// The figure of a unit by the game's name of it, lower case. None: a helper that nobody should see, or nobody knows what it is.
/// `red`: whose it is; None: nobody's.
pub fn unit(name: &str, red: Option<bool>) -> Option<String> {
    let has = |parts: &[&str]| parts.iter().any(|p| name.contains(p));
    let own = |kind: &str| Some(format!("own/{kind}"));
    let of = |kind: &str| Some(format!("own/{kind}_{}", side(red.unwrap_or(name.contains("chaos")))));
    if let Some(rest) = name.strip_prefix("sru_") {
        return match rest {
            r if r.contains("minion") => {
                let red = r.starts_with("chaos");
                ["melee", "ranged", "siege", "super"].iter().find(|k| r.ends_with(**k)).map(|k| format!("own/minion_{k}_{}", side(red)))
            }
            "blue" => own("sentinel"),
            "red" => own("ember"),
            "gromp" => own("toad"),
            "crab" => own("crab"),
            "baron" => own("worm"),
            "riftherald" | "riftherald_mercenary" => own("herald"),
            "riftherald_relic" => of("orb"),
            "horde_mini" => own("grub_small"),
            "horde" => own("grub"),
            r if r.starts_with("krugmini") => own("krug_small"),
            r if r.starts_with("krug") => own("krug"),
            r if r.starts_with("murkwolfmini") => own("wolf_small"),
            r if r.starts_with("murkwolf") => own("wolf"),
            r if r.starts_with("razorbeakmini") => own("bird_small"),
            r if r.starts_with("razorbeak") => own("bird"),
            r if r.starts_with("dragon") => {
                let kind = DRAGONS.iter().find(|d| r.contains(d.0)).map_or("elder", |d| d.0);
                Some(format!("own/dragon_{kind}"))
            }
            r if r.starts_with("plant") => PLANTS.iter().find(|p| r.contains(p.0)).map(|p| format!("own/plant_{}", p.0)),
            _ => None,
        };
    }
    match name {
        "yellowtrinket" | "sightward" => return of("ward"),
        "jammerdevice" => return of("controlward"),
        "bluetrinket" => return of("farward"),
        "turret" => return of("turret"),
        // clones look like whoever made them
        "monkeyking" | "monkeykingclone" | "shaco" | "shacoclone" | "leblanc" | "leblancclone" | "neeko" | "neekoclone" => {
            return Some(champion(name.trim_end_matches("clone"), red.unwrap_or(false)));
        }
        "zedshadow" => return Some(champion("zed", red.unwrap_or(false))),
        "fiddlestickseffigy" => return Some(champion("fiddlesticks", red.unwrap_or(false))),
        "annietibbers" | "ivernminion" => return of("minion_super"),
        _ => {}
    }
    // (longer names first: a trap is no pet, a turret is not its maker)
    if has(&["heimert", "apheliosturret", "zyrathornplant", "zyragraspingplant"]) {
        of("sentry")
    } else if has(&["caitlyntrap", "jinxmine", "shacobox", "teemomushroom", "nidaleespear", "gangplankbarrel", "maokaisproutling", "jhintrap", "zyraseed", "belvethspore", "reksaitunnel"]) {
        of("trap")
    } else if has(&["ghoul", "voidling", "spiderling", "packmate", "tentacle", "kindredwolf", "yorickbigghoul", "illaoiminion", "miliominion", "lissandrapassive", "kledmount", "fizzshark"]) {
        of("spirit")
    } else if has(&["jarvanivwall", "trundlewall", "taliyahwallchunk"]) {
        of("rock")
    } else if has(&["syndrasphere", "oriannaball", "threshlantern", "sennasoul", "viegosoul", "shenspirit"]) {
        of("orb")
    } else if has(&["jarvanivstandard", "iverntotem", "locketotem", "olafaxe"]) {
        of("banner")
    } else {
        None
    }
}

/// (part of the game's name, skin, dark, wings, shine)
const DRAGONS: [(&str, [shape::Colour; 4]); 7] = [
    ("air", [[196, 208, 218], [104, 122, 148], [146, 206, 224], [226, 252, 255]]),
    ("earth", [[146, 112, 78], [84, 62, 50], [188, 150, 96], [255, 206, 112]]),
    ("fire", [[176, 58, 44], [84, 34, 40], [240, 132, 58], [255, 224, 112]]),
    ("water", [[52, 132, 156], [30, 70, 104], [104, 206, 196], [190, 255, 236]]),
    ("hextech", [[74, 92, 148], [38, 46, 84], [120, 176, 255], [150, 236, 255]]),
    ("chemtech", [[98, 122, 68], [52, 62, 48], [170, 206, 78], [222, 255, 112]]),
    ("elder", [[86, 78, 104], [46, 40, 62], [214, 164, 92], [255, 226, 160]]),
];
const PLANTS: [(&str, shape::Colour); 3] = [("health", [226, 92, 104]), ("satchel", [246, 152, 62]), ("vision", [104, 196, 250])];

/// Makes the figure of that name, one that [`champion`], [`unit`] or [`building`] gave.
pub fn model(name: &str) -> Option<Model> {
    Some(figure(name.strip_prefix("own/")?)?.model(name))
}
fn figure(name: &str) -> Option<Figure> {
    let smaller = |f: Figure| Figure { scale: f.scale * 0.65, ..f };
    if let Some(kind) = name.strip_prefix("dragon_") {
        let d = DRAGONS.iter().find(|d| d.0 == kind)?;
        return Some(beasts::dragon(d.1, if kind == "elder" { 1.25 } else { 1.05 }));
    }
    if let Some(kind) = name.strip_prefix("plant_") {
        return Some(things::plant(PLANTS.iter().find(|p| p.0 == kind)?.1));
    }
    Some(match name {
        "sentinel" => people::giant([[92, 122, 166], [54, 64, 94], [130, 236, 255]], false, 1.2),
        "ember" => people::giant([[142, 72, 56], [78, 48, 44], [255, 164, 72]], true, 1.2),
        "toad" => beasts::toad(),
        "crab" => beasts::crab(),
        "worm" => beasts::worm(),
        "herald" => beasts::herald(),
        "grub" => beasts::grub(),
        "grub_small" => smaller(beasts::grub()),
        "krug" => beasts::krug(),
        "krug_small" => smaller(beasts::krug()),
        "wolf" => Figure { scale: 1.15, ..beasts::wolf() },
        "wolf_small" => smaller(Figure { scale: 1.15, ..beasts::wolf() }),
        "bird" => Figure { scale: 1.1, ..beasts::bird() },
        "bird_small" => smaller(beasts::bird()),
        _ => {
            let (kind, side) = name.rsplit_once('_')?;
            let red = match side {
                "red" => true,
                "blue" => false,
                _ => return None,
            };
            if let Some(c) = CLASSES.iter().find(|c| c.1 == kind) {
                return Some(people::champion(c.0, red));
            }
            match kind {
                "minion_melee" => people::minion(Minion::Melee, red),
                "minion_ranged" => people::minion(Minion::Caster, red),
                "minion_siege" => things::cannon(red, false),
                "minion_super" => people::minion(Minion::Super, red),
                "sentry" => things::cannon(red, true),
                "ward" => things::small(Small::Ward, red),
                "controlward" => things::small(Small::ControlWard, red),
                "farward" => things::small(Small::FarWard, red),
                "trap" => things::small(Small::Trap, red),
                "rock" => things::rock(red),
                "orb" => things::orb(red),
                "banner" => things::banner(red),
                "spirit" => beasts::spirit(red),
                "turret" => things::turret(red),
                "inhibitor" => things::inhibitor(red),
                "nexus" => things::nexus(red),
                _ => return None,
            }
        }
    })
}

/// Plain numbers for a champion or unit by the game's name of it, or for a figure: how long its movements are, how fast it goes and strikes.
pub fn timing(name: &str) -> Timing {
    let name = name.to_lowercase();
    let own = if name.starts_with("own/") { Some(name.clone()) } else { unit(&name, None).or_else(|| Some(champion(&name, false))) };
    let own = own.unwrap();
    let f = figure(own.strip_prefix("own/").unwrap_or("")).unwrap_or_else(|| people::champion(Fighter, false));
    let hash = |f: &Figure, pace: bool| {
        let mut v: Vec<(u32, f32)> = f.rig.moves.iter().filter_map(|m| Some((name_hash(m.name), if pace { m.pace? * f.scale } else { m.seconds }))).collect();
        v.sort_by_key(|x| x.0);
        v
    };
    let far = ["marksman", "mage", "support", "minion_ranged", "minion_siege", "turret", "sentry"].iter().any(|k| own.starts_with(&format!("own/{k}")));
    let missile = far.then_some(if own.contains("turret") || own.contains("siege") { 1200. } else { 1800. });
    // a blow goes off 0.3 seconds into its clip
    let strike = |clip: &str| Strike { spell: String::new(), clip: clip.into(), cast: 0.3, total: 1.5, missile };
    Timing {
        name,
        speed: 330.,
        attack_speed: 1. / 1.5,
        attack_ratio: 1. / 1.5,
        attacks: vec![strike("Attack1"), strike("Attack2")],
        crits: vec![strike("Crit")],
        spells: vec![],
        clips: hash(&f, false),
        paces: hash(&f, true),
        pulls: vec![],
        heights: vec![],
        starts: vec![],
        wide: 0.,
    }
}
/// The numbers of all of these, as [`Timings::of`] wants them.
pub fn timings(names: impl Iterator<Item = String>) -> Timings {
    let mut all: Vec<String> = names.map(|n| n.to_lowercase()).collect();
    all.sort();
    all.dedup();
    Timings { patch: String::new(), characters: all.iter().map(|n| timing(n)).collect(), ..Default::default() }
}

#[cfg(test)]
mod tests;
