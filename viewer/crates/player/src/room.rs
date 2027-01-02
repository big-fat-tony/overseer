//! What the bars and names over the heads of champions take of the picture, and what covers what.

/// What a champion's bar takes with its words: left, top, right, bottom.
pub type Room = [f64; 4];
/// Farther than this from what it lay on, something is clear of it.
const CLEAR: f64 = 16.;
pub fn meet(a: &Room, b: &Room) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}
/// Whether any of `others` covers more than the outermost pixel of it, or it sticks out of the page.
pub fn hidden<'a>(a: &Room, others: impl IntoIterator<Item = &'a Room>, page: [f64; 2]) -> bool {
    let a = [a[0] + 1., a[1] + 1., a[2] - 1., a[3] - 1.];
    a[0] < 0. || a[1] < 0. || a[2] > page[0] || a[3] > page[1] || others.into_iter().any(|b| meet(&a, b))
}
/// Whether `a` lies on any of `others`. If it did before (`was`) it does until they are clear of it, so that a bar at its edge does not change that in every picture.
pub fn lies_on(a: &Room, others: &[Room], was: bool) -> bool {
    let more = if was { CLEAR } else { 0. };
    let a = [a[0] - more, a[1] - more, a[2] + more, a[3] + more];
    others.iter().any(|b| meet(&a, b))
}
/// How many of them cover each other, two by two.
pub fn pairs(rooms: &[Room]) -> u32 {
    rooms.iter().enumerate().map(|(i, a)| rooms[..i].iter().filter(|b| meet(a, b)).count() as u32).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bars_that_cover_each_other_are_counted_two_by_two() {
        let at = |x: f64, y: f64| [x - 65., y - 17., x + 65., y + 19.];
        assert_eq!(pairs(&[at(100., 100.), at(110., 110.), at(120., 105.), at(400., 100.)]), 3);
        assert_eq!(pairs(&[[0., 0., 10., 10.], [10., 0., 20., 10.], [0., 10., 10., 20.]]), 0, "side by side");
    }
    #[test]
    fn news_lies_on_a_bar_until_it_is_clear() {
        let news = [1000., 40., 1270., 80.];
        let bar = |y: f64| [[900., y, 1030., y + 40.]];
        assert!(!lies_on(&news, &bar(85.), false), "below it");
        assert!(lies_on(&news, &bar(75.), false));
        assert!(lies_on(&news, &bar(85.), true), "at the edge it stays as it was");
        assert!(!lies_on(&news, &bar(100.), true));
        assert!(!lies_on(&news, &[], true), "nobody is there any more");
    }
}
