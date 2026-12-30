//! Words and numbers for people, and where a tooltip goes.
use ovr_format::Ms;

/// Data Dragon's text as plain lines. Numbers that only a running game fills in stand there as 0: "(0s, max 0 charges)" goes, and so does a line that
/// says nothing without them.
pub fn plain(s: &str) -> Vec<String> {
    lines(s, true)
}
/// The same of a text whose numbers are all there: a 0 in it is meant.
pub fn whole(s: &str) -> Vec<String> {
    lines(s, false)
}
fn lines(s: &str, holes: bool) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.last_mut().unwrap().push_str(&rest[..i]);
        // (a "<" that begins nothing)
        let Some(e) = rest[i..].find('>') else {
            rest = &rest[i..];
            break;
        };
        let tag = rest[i + 1..i + e].trim_end_matches('/').trim();
        if ["br", "li", "p", "/p", "active", "passive", "/stats"].contains(&tag) {
            out.push(String::new());
        }
        rest = &rest[i + e + 1..];
    }
    out.last_mut().unwrap().push_str(rest);
    let blank = |s: &str| holes && s.split(|c: char| !(c.is_alphanumeric() || c == '.' || c == '%')).any(|w| ["0", "0s", "0%"].contains(&w));
    let whole = |mut l: String| {
        for (a, b) in [("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&amp;", "&")] {
            l = l.replace(a, b);
        }
        let mut from = 0;
        while let Some((a, b)) = l[from..].find('(').and_then(|a| Some((from + a, from + a + l[from + a..].find(')')?))) {
            if blank(&l[a..b]) {
                l.replace_range(a..=b, "");
            } else {
                from = b;
            }
        }
        l.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    out.into_iter().map(whole).filter(|l| !l.is_empty() && !blank(l) && !l.contains("{{")).collect()
}

/// Does it do damage of this kind? (The same marks also stand around attack damage or mana that somebody gets, and around damage that somebody takes less of.)
fn deals(words: &str, mark: &str) -> bool {
    let (begin, end) = (format!("<{mark}>"), format!("</{mark}>"));
    let mut before = "";
    words.split(&begin).any(|w| {
        let less = before.trim_end().rsplit(' ').next().is_some_and(|w| w.to_lowercase().starts_with("reduc"));
        let first = before.is_empty() && std::ptr::eq(w.as_ptr(), words.as_ptr());
        before = w;
        let said = w.split(&end).next().unwrap_or("").split('<').enumerate().map(|(k, w)| if k == 0 { w } else { w.split_once('>').map_or("", |w| w.1) }).collect::<String>().to_lowercase();
        let said = said.trim().trim_end_matches('.');
        !first && !less && !["attack damage", "mana"].iter().any(|k| said.ends_with(k))
    })
}

/// What the numbers in an ability's words are before, by the kinds of damage it does. None: only true damage, or none at all, as with a shield, a heal or more attack damage.
pub fn less_by(words: &str) -> Option<&'static str> {
    match (deals(words, "physicalDamage"), deals(words, "magicDamage")) {
        (true, true) => Some("Before armor, magic resist and what runes add"),
        (true, false) => Some("Before armor and what runes add"),
        (false, true) => Some("Before magic resist and what runes add"),
        (false, false) => None,
    }
}

/// Right below the pointer; where there is no room, on its other side, and never over the edge.
pub fn place(p: [f64; 2], size: [f64; 2], room: [f64; 2]) -> [f64; 2] {
    let one = |k: usize, gap: f64| {
        let after = p[k] + gap;
        let v = if after + size[k] + EDGE > room[k] { p[k] - 10. - size[k] } else { after };
        v.min(room[k] - size[k] - EDGE).max(EDGE)
    };
    [one(0, 14.), one(1, 18.)]
}
const EDGE: f64 = 6.;

pub fn seconds(ms: Ms) -> String {
    if ms < 10_000 {
        format!("{:.1} s", ms as f64 / 1000.)
    } else {
        format!("{} s", ms.div_ceil(1000))
    }
}
/// "1.25", "8": as short as it can be.
pub fn short(x: f64) -> String {
    format!("{x:.2}").trim_end_matches('0').trim_end_matches('.').into()
}
pub fn thousands(n: i32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) && c.is_ascii_digit() && out != "-" {
            out.push(',');
        }
        out.push(c);
    }
    out
}
/// "45", "2:07": what is left of a wait
pub fn clock_left(ms: f64) -> String {
    let s = (ms / 1000.).ceil().max(0.) as u32;
    if s < 60 { s.to_string() } else { format!("{}:{:02}", s / 60, s % 60) }
}
/// "Play (Space)": the words, and the key.
pub fn with_key(s: &str) -> (&str, &str) {
    s.strip_suffix(')').and_then(|x| x.rsplit_once(" (")).unwrap_or((s, ""))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plain_lines() {
        let s = "<mainText><stats><attention>60</attention> Health<br><attention>5</attention> Gold Per 10 Seconds</stats><br><br><passive>Support Quest</passive><br>Earn <k>0</k> gold from this item. <br><br><passive>Shared Riches</passive> (0s, max 0 charges)<br>While near an ally, gain gold.<active>Active</active> (3 charges)<br>Grants vision for 90-120&nbsp;seconds.</mainText>";
        assert_eq!(plain(s), ["60 Health", "5 Gold Per 10 Seconds", "Support Quest", "Shared Riches", "While near an ally, gain gold.", "Active (3 charges)", "Grants vision for 90-120 seconds."]);
        assert_eq!(plain("a < b"), ["a < b"]);
        assert!(plain("").is_empty() && plain("Deals {{ damage }}.").is_empty());
    }
    #[test]
    fn stays_on_the_screen() {
        let room = [5120., 1440.];
        assert_eq!(place([100., 100.], [300., 200.], room), [114., 118.]);
        // in the corner: left of and above the pointer
        assert_eq!(place([5100., 1430.], [300., 200.], room), [4790., 1220.]);
        assert_eq!(place([5., 700.], [300., 1500.], room), [19., 6.], "higher than the window: its head is seen");
        for x in 0..200 {
            let p = place([x as f64 * 3., x as f64 * 2.], [340., 180.], [640., 400.]);
            assert!(p[0] >= 6. && p[1] >= 6. && p[0] + 340. <= 634. && p[1] + 180. <= 394.);
        }
    }
    #[test]
    fn only_what_takes_from_this_kind_of_damage() {
        let of = |k: &[&str]| less_by(&k.iter().map(|k| format!("<{k}>7</{k}>")).collect::<String>());
        assert_eq!(of(&["physicalDamage"]), Some("Before armor and what runes add"));
        assert_eq!(of(&["magicDamage", "trueDamage"]), Some("Before magic resist and what runes add"));
        assert_eq!(of(&["magicDamage", "physicalDamage"]), Some("Before armor, magic resist and what runes add"));
        assert_eq!((of(&["trueDamage"]), of(&["healing"])), (None, None));
    }
    #[test]
    fn what_is_no_damage_is_before_nothing() {
        for w in ["gets <physicalDamage>30 Attack Damage</physicalDamage>", "gives <magicDamage>40 (<b>30</b> + 10% AP) Mana</magicDamage>", "reducing <magicDamage>magic damage</magicDamage> taken", "<shield>80 Shield</shield>", "<healing>50 Health</healing>"] {
            assert_eq!(less_by(w), None, "{w}");
        }
        assert_eq!(less_by("gets <physicalDamage>30 Attack Damage</physicalDamage> and does <magicDamage>40</magicDamage>"), Some("Before magic resist and what runes add"));
    }
    #[test]
    fn numbers() {
        assert_eq!([5, 999, 1000, 1_234_567, -500].map(thousands), ["5", "999", "1,000", "1,234,567", "-500"]);
        assert_eq!([short(8.), short(1.25), seconds(1240), seconds(12_100)], ["8", "1.25", "1.2 s", "13 s"]);
    }
    #[test]
    fn waits() {
        assert_eq!([100., 59_001., 127_000.].map(clock_left), ["1", "1:00", "2:07"]);
    }
    #[test]
    fn a_key_goes_to_the_side() {
        assert_eq!((with_key("Play (Space)"), with_key("Speed 2x")), (("Play", "Space"), ("Speed 2x", "")));
    }
}
