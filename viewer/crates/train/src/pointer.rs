//! What a click is on.
use crate::{At, far};

/// How far a place in the picture is from the line between somebody's foot and head there.
pub fn from_line(p: At, foot: At, head: At) -> f64 {
    let (d, q) = ([head[0] - foot[0], head[1] - foot[1]], [p[0] - foot[0], p[1] - foot[1]]);
    let s = ((q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1.)).clamp(0., 1.);
    far(p, [foot[0] + s * d[0], foot[1] + s * d[1]])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_click_counts_from_foot_to_head() {
        let of = |p| from_line(p, [100., 200.], [100., 120.]);
        assert_eq!([of([100., 160.]), of([110., 160.]), of([100., 100.]), of([100., 230.])], [0., 10., 20., 30.]);
        assert_eq!(from_line([3., 4.], [0., 0.], [0., 0.]), 5., "seen from right above");
    }
}
