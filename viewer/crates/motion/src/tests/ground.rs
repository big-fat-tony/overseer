//! What each shape on the ground reaches: a champion just inside and one just outside. No replay is needed for that.
use crate::spells::{wide, Ground};

/// Does the area touch a champion who stands at (east, north)?
fn hits(g: &Ground, east: f64, north: f64) -> bool {
    g.outside([east, north]) <= wide(0)
}
const BODY: f64 = 65.;

#[test]
fn a_line() {
    let g = Ground::Lane { from: [0., 0.], to: [0., 1000.], half: 60. };
    assert!(hits(&g, 60. + BODY - 1., 500.) && !hits(&g, 60. + BODY + 1., 500.), "to its side");
    assert!(hits(&g, 0., 1000. + BODY - 1.) && !hits(&g, 0., 1000. + BODY + 1.), "beyond its end");
    assert!(hits(&g, 0., 1. - BODY) && !hits(&g, 0., -1. - BODY), "behind it");
}
#[test]
fn a_circle() {
    let g = Ground::Round { at: [100., 200.], radius: 300. };
    assert!(hits(&g, 100., 500. + BODY - 1.) && !hits(&g, 100., 500. + BODY + 1.));
}
#[test]
fn a_cone() {
    // north, 30 degrees to each side
    let g = Ground::Slice { at: [0., 0.], radius: 600., turn: 0., angle: 30f32.to_radians() };
    assert!(hits(&g, 0., 600. + BODY - 1.) && !hits(&g, 0., 600. + BODY + 1.), "as far as it reaches");
    // 400 along its right edge, then square to that edge
    let beside = |by: f64| (400. * 0.5 + by * 0.75f64.sqrt(), 400. * 0.75f64.sqrt() - by * 0.5);
    let (inside, outside) = (beside(BODY - 1.), beside(BODY + 1.));
    assert!(hits(&g, inside.0, inside.1) && !hits(&g, outside.0, outside.1), "beside its edge");
    assert!(!hits(&g, 0., -BODY - 1.), "behind him");
}
#[test]
fn a_trail_that_turns() {
    let g = Ground::Strip { way: vec![([0., 0.], 100.), ([0., 500.], 100.), ([500., 500.], 100.)] };
    assert!(hits(&g, -100. - BODY + 1., 250.) && !hits(&g, -100. - BODY - 1., 250.), "beside its first piece");
    assert!(hits(&g, 400., 600. + BODY - 1.) && !hits(&g, 400., 600. + BODY + 1.), "beside its second");
    assert!(!hits(&g, 300., 200.), "not across the corner");
}
