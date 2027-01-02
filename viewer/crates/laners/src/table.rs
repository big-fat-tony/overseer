//! The numbers of several groups side by side.
use crate::numbers::Numbers;

fn short(x: f64) -> String {
    match x.abs() {
        a if a >= 20. => format!("{x:.0}"),
        a if a >= 2. => format!("{x:.1}"),
        _ => format!("{x:.2}"),
    }
}
/// A line for each number: the middle (or the rate of all), and in brackets where the middle half lies; then how many laners or values it is of.
pub fn table(groups: &[(String, Numbers)]) -> String {
    let mut names: Vec<&str> = vec![];
    for (_, g) in groups {
        names.extend(g.all.iter().map(|x| x.0.as_str()).filter(|n| !names.contains(n)).collect::<Vec<_>>());
    }
    let mut s = format!("| | {} |\n|---|{}\n", groups.iter().map(|g| g.0.as_str()).collect::<Vec<_>>().join(" | "), "---|".repeat(groups.len()));
    for n in names {
        let cells = groups.iter().map(|g| match g.1.get(n).and_then(|x| x.told()) {
            Some([low, mid, high, of]) => format!("{} ({} to {}; {of})", short(mid), short(low), short(high)),
            None => "-".into(),
        });
        s += &format!("| {n} | {} |\n", cells.collect::<Vec<_>>().join(" | "));
    }
    s
}

/// How everything whose name begins so is spread, from the lowest twentieth to the highest.
pub fn spread(groups: &[(String, Numbers)], begins: &str) -> String {
    let mut s = String::new();
    for (g, n) in groups {
        for (name, x) in n.all.iter().filter(|x| x.0.starts_with(begins)) {
            let v: Option<Vec<String>> = [0.05, 0.1, 0.25, 0.5, 0.75, 0.9, 0.95].iter().map(|q| x.below(*q).map(short)).collect();
            s += &v.map_or(String::new(), |v| format!("{g}: {name}: {}\n", v.join("  ")));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn groups_stand_side_by_side() {
        let (mut a, mut b) = (Numbers::default(), Numbers::default());
        a.values("x", [1., 30., 400.]);
        b.rate("y", 1., 4.);
        let t = table(&[("A".into(), a), ("B".into(), b)]);
        let lines: Vec<&str> = t.lines().collect();
        assert_eq!(lines[0], "| | A | B |");
        assert_eq!(lines[2..], ["| x | 30 (30 to 400; 3) | - |", "| y | - | 0.25 (0.25 to 0.25; 1) |"]);
    }
}
