//! The interval problem of an `n x n` pin lattice meshed with an o-grid per cross-section face.
//!
//! Each pin cell is a square (four side edges, shared with the neighbours) around a circle edge
//! whose count is the sum of the four side counts and must be even. The goals are the ones the
//! thickness field produced on the generated `n x n` decks of `docs/design/w6/exit-assembly`:
//! sides about 8.3 and 8.6, the circle 76.6, and the guide tube at the centre (circle 92.0, its
//! sides 14.9). The problem has `3 n^2 + 2 n` classes in one coupled component, as the real
//! planner's problem does (261 at n = 9, 533 at n = 13, 901 at n = 17).
#![allow(dead_code, clippy::needless_range_loop)]

use sm_core::{EntityId, EntityKind};
use sm_scheme_api::{ConstraintId, IntervalConstraint, Origin, Record, Rel};

fn edge(n: u64) -> EntityId {
    EntityId::new(EntityKind::TopoEdge, n).expect("edge id")
}

/// Deterministic rounding-like noise of a few units of 1e-15 (the goals of the real decks differ
/// in the last digits between equal-looking classes).
fn noise(x: u64) -> f64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z ^= z >> 31;
    z = z.wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 29;
    ((z % 7) as f64 - 3.0) * 2e-15
}

/// The edges (ascending) and the constraint rows of the `n x n` lattice; `guide_tube` puts the
/// larger pin at the centre cell.
pub fn pin_lattice(n: usize, guide_tube: bool) -> (Vec<EntityId>, Vec<Record<IntervalConstraint>>) {
    let mut next = 0u64;
    let mut fresh = || {
        next += 1;
        edge(next)
    };
    // Horizontal sides h[i][j] under pin (i, j) (j = n is the top row), vertical v[i][j] left of
    // it. Ids are handed out pin by pin (sides first, then the circle), as the importer's face
    // order does: the search order of the solver follows the ids.
    let mut h: Vec<Vec<Option<EntityId>>> = vec![vec![None; n + 1]; n];
    let mut v: Vec<Vec<Option<EntityId>>> = vec![vec![None; n]; n + 1];
    let mut circle: Vec<Vec<Option<EntityId>>> = vec![vec![None; n]; n];
    for j in 0..n {
        for i in 0..n {
            if h[i][j].is_none() {
                h[i][j] = Some(fresh());
            }
            if v[i + 1][j].is_none() {
                v[i + 1][j] = Some(fresh());
            }
            if h[i][j + 1].is_none() {
                h[i][j + 1] = Some(fresh());
            }
            if v[i][j].is_none() {
                v[i][j] = Some(fresh());
            }
            circle[i][j] = Some(fresh());
        }
    }
    let (h, v, circle) = (|i: usize, j: usize| h[i][j].expect("side"), |i: usize, j: usize| v[i][j].expect("side"), circle);
    let centre = n / 2;
    let is_tube = |i: usize, j: usize| guide_tube && i == centre && j == centre;
    let mut items: Vec<IntervalConstraint> = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let sides = [h(i, j), v(i + 1, j), h(i, j + 1), v(i, j)];
            let c = circle[i][j].expect("circle");
            for (k, &s) in sides.iter().enumerate() {
                // The side's goal belongs to the edge: both faces that border it see the same value.
                let nb = [(i as i64, j as i64 - 1), (i as i64 + 1, j as i64), (i as i64, j as i64 + 1), (i as i64 - 1, j as i64)][k];
                let inside = nb.0 >= 0 && nb.1 >= 0 && nb.0 < n as i64 && nb.1 < n as i64;
                let near_tube = is_tube(i, j) || (inside && is_tube(nb.0 as usize, nb.1 as usize));
                // Goals of the real decks: 8.3168 nearly everywhere, 8.6002 on two sides of the pins
                // in the row and the column of the guide tube, 14.9005 on the tube's own sides.
                let g = if near_tube {
                    14.900_502_084_186_5
                } else if guide_tube && (i == centre || j == centre) && k >= 2 {
                    8.600_227_842_561_63
                } else {
                    8.316_834_365_764_64
                };
                let g = g * (1.0 + noise(s.serial() ^ 0x55) / 6.0);
                // One goal from each face of the cross-section that borders the side (a boundary
                // side has the lateral face of the lattice as its second one).
                items.push(IntervalConstraint::Goal { edge: s, goal: g });
                if !inside {
                    items.push(IntervalConstraint::Goal { edge: s, goal: g });
                }
            }
            // The circle class merges the arcs of three rings: goals 76.6, 81.85 and 78.14
            // (guide tube 92.0 and 88.87), twice each, with the rounding noise (about 1e-14
            // relative) of the real goals: exact near-ties for the search.
            let goals: &[f64] = if is_tube(i, j) {
                &[91.989_831_156_429_12, 88.871_546_027_261_35]
            } else {
                &[76.595_020_887_526_5, 81.851_694_352_407_12, 78.141_419_271_630_92]
            };
            for (r, &g) in goals.iter().enumerate() {
                for t in 0..2 {
                    items.push(IntervalConstraint::Goal { edge: c, goal: g * (1.0 + noise(c.serial() * 8 + (r * 2 + t) as u64)) });
                }
            }
            items.push(IntervalConstraint::sum_equal(&[c], &sides));
            items.push(IntervalConstraint::EvenSum { edges: vec![c] });
            for rhs in [4, 3, 3] {
                items.push(IntervalConstraint::Linear { terms: vec![(c, 1)], rel: Rel::Ge, rhs });
            }
        }
    }
    let edges: Vec<EntityId> = (1..=next).map(edge).collect();
    let recs = items.into_iter().enumerate().map(|(i, item)| Record { id: ConstraintId(i as u32), origin: Origin::Driver, item }).collect();
    (edges, recs)
}

/// Number of classes of the lattice problem (every edge is its own class).
pub fn pin_lattice_classes(n: usize) -> usize {
    3 * n * n + 2 * n
}
