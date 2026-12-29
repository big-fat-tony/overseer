//! The skins to choose from, as cards with their chromas: what the app or Data Dragon knows about those that the pack has.

/// One skin, or a chroma of one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skin {
    pub num: u32,
    pub name: String,
    /// The number of the skin it is another colour of.
    pub chroma_of: Option<u32>,
    /// "#rrggbb"
    pub colours: Vec<String>,
    /// The address of a chroma's picture.
    pub image: Option<String>,
    /// "Epic"; None: a usual one.
    pub tier: Option<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub skin: Skin,
    pub chromas: Vec<Skin>,
}

/// The rarest first, each with its colour as the skins page of the app has it.
const TIERS: [(&str, &str); 6] = [("Exalted", "#e6cc80"), ("Transcendent", "#e6cc80"), ("Ultimate", "#00ccff"), ("Mythic", "#e6cc80"), ("Legendary", "#ff8000"), ("Epic", "#a335ee")];
impl Skin {
    fn rank(&self) -> usize {
        TIERS.iter().position(|t| Some(t.0) == self.tier.as_deref()).unwrap_or(TIERS.len())
    }
    /// None: the usual look of a champion.
    pub fn quality(&self) -> Option<&'static str> {
        (self.num > 0).then(|| TIERS.get(self.rank()).map_or("#1eff00", |t| t.1))
    }
    /// "Cosmic Queen Ashe (Obsidian)" of "Cosmic Queen Ashe": "Obsidian".
    pub fn short(&self, of: &Skin) -> &str {
        let rest = self.name.strip_prefix(of.name.as_str()).unwrap_or(&self.name).trim();
        let rest = rest.strip_prefix('(').and_then(|r| r.strip_suffix(')')).unwrap_or(rest).trim();
        if rest.is_empty() { &self.name } else { rest }
    }
}

/// The usual look first, then the rarest. `there`: the numbers the pack has; nothing else can be worn.
pub fn cards(known: &[Skin], there: &[u32]) -> Vec<Card> {
    let one = |n: &u32| {
        let k = known.iter().find(|s| s.num == *n).cloned().unwrap_or_else(|| Skin { num: *n, name: format!("Skin {n}"), ..Default::default() });
        // (a chroma whose skin is not there stands by itself)
        let chroma_of = k.chroma_of.filter(|of| there.contains(of) && of != n);
        Skin { chroma_of, name: if *n == 0 { "Default".into() } else { k.name }, ..k }
    };
    let all: Vec<Skin> = there.iter().map(one).collect();
    let mut v: Vec<Card> = all.iter().filter(|s| s.chroma_of.is_none()).map(|s| Card { skin: s.clone(), chromas: all.iter().filter(|c| c.chroma_of == Some(s.num)).cloned().collect() }).collect();
    v.sort_by_key(|c| (c.skin.num > 0, c.skin.rank(), c.skin.num));
    v
}
/// The card a skin or chroma is on.
pub fn card_of(cards: &[Card], num: u32) -> Option<&Card> {
    cards.iter().find(|c| c.skin.num == num || c.chromas.iter().any(|x| x.num == num))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn skin(num: u32, name: &str, chroma_of: Option<u32>, tier: Option<&str>) -> Skin {
        Skin { num, name: name.into(), chroma_of, tier: tier.map(Into::into), ..Default::default() }
    }
    fn known() -> Vec<Skin> {
        vec![skin(0, "Ashe", None, None), skin(1, "Plain", None, None), skin(2, "Rare", None, Some("Legendary")), skin(3, "Rare (Red)", Some(2), None), skin(4, "Less", None, Some("Epic")), skin(5, "Not there", None, Some("Ultimate"))]
    }
    #[test]
    fn the_usual_one_then_the_rarest() {
        let v = cards(&known(), &[0, 1, 2, 3, 4, 9]);
        let names: Vec<_> = v.iter().map(|c| c.skin.name.as_str()).collect();
        assert_eq!(names, ["Default", "Rare", "Less", "Plain", "Skin 9"]);
        assert_eq!(v.iter().map(|c| c.skin.quality()).collect::<Vec<_>>(), [None, Some("#ff8000"), Some("#a335ee"), Some("#1eff00"), Some("#1eff00")]);
    }
    #[test]
    fn chromas_are_on_their_skin() {
        let v = cards(&known(), &[0, 2, 3]);
        assert_eq!((v.len(), v[1].chromas.len(), v[1].chromas[0].short(&v[1].skin)), (2, 1, "Red"));
        assert_eq!(card_of(&v, 3).unwrap().skin.num, 2);
        assert_eq!(card_of(&v, 8), None);
        assert_eq!(cards(&known(), &[0, 3]).len(), 2, "without its skin it stands alone");
    }
    #[test]
    fn a_name_that_is_nothing_more_stays_whole() {
        let of = skin(2, "Rare", None, None);
        assert_eq!((skin(3, "Rare", None, None).short(&of), skin(3, "Other", None, None).short(&of)), ("Rare", "Other"));
    }
}
