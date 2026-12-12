//! INT-KERNEL-REPRO: the unite failure of `ex_random_ray_three_region_cube_with_detectors`
//! (cell 8, "uniting the pieces of cell 8: the unite result volume is invalid").
//!
//! Cause, reduced to five bricks: the importer fuses the pieces of a cell one at a time, and an
//! intermediate union can touch itself along an edge (two parts meet along a line only), which
//! the topology cannot hold. The final solid is free of the pinch. The kernel now refuses such a
//! fuse with `Unsupported(PINCHED_RESULT)` (it was `ResultInvalid`), and a fold that retries the
//! other pieces on that error unites the whole cell.

use crate::common;

use common::*;
use sm_boolean::{BoolOptions, BoolRule, BooleanError, CutTool, PINCHED_RESULT, WebcutOptions, boolean, webcut};
use sm_core::{EntityId, Point3, Vector3};
use sm_topo_api::{CellComplex, TopologyView};

/// Octant `s` of the 2x2x2 cube `[0, 2]^3` (`true` = upper half on that axis).
fn octant(s: [bool; 3]) -> ([f64; 3], [f64; 3]) {
    let f = |b: bool| if b { 1.0 } else { 0.0 };
    ([f(s[0]), f(s[1]), f(s[2])], [1.0; 3])
}

/// The five octants of the detectors deck's cell 8 that make the pinch, in a connected order.
/// (+,-,-) and (-,-,+) meet along the line x = z = 1 only, once the octants between them are
/// missing; the fifth fuse closes that contact.
const STAIRCASE: [[bool; 3]; 5] =
    [[true, false, false], [true, true, false], [false, true, false], [false, true, true], [false, false, true]];

#[test]
fn a_staircase_of_five_bricks_is_refused_as_pinched_not_as_invalid() {
    let mut t = CellComplex::new();
    let bodies: Vec<EntityId> =
        STAIRCASE.iter().enumerate().map(|(i, &s)| brick(&mut t, 1 + i as u64, octant(s).0, octant(s).1).body).collect();
    let mut cur = bodies[0];
    for (i, &b) in bodies.iter().enumerate().skip(1) {
        let r = in_op(&mut t, 100 + i as u64, |t| boolean(t, BoolRule::Unite, &[cur], &[b], &BoolOptions::default()));
        if i < 4 {
            let out = r.unwrap_or_else(|e| panic!("step {i}: {e}"));
            assert!((volume_of(&t, out.volumes[0]) - (i + 1) as f64).abs() < 1e-12, "step {i}");
            cur = out.bodies[0];
        } else {
            // Step 4 would leave (+,-,-) and (-,-,+) touching along the edge x = z = 1.
            assert_eq!(r.unwrap_err(), BooleanError::Unsupported(PINCHED_RESULT));
            // The operation was aborted: the four-brick union is intact.
            assert_valid(&t);
            assert!((volume_of(&t, t.boundary(cur)[0].cell) - 4.0).abs() < 1e-12);
        }
    }
}

fn plane(axis: usize, at: f64) -> CutTool {
    let (mut o, mut n) = ([0.0; 3], [0.0; 3]);
    o[axis] = at;
    n[axis] = 1.0;
    CutTool::Plane { origin: Point3::new(o[0], o[1], o[2]), normal: Vector3::new(n[0], n[1], n[2]) }
}

/// Cell 8 of the deck: the 35-cube minus the lattice cube `[0,30]^3` and the two detectors.
fn in_cell8(c: [f64; 3]) -> bool {
    let cube = c.iter().all(|&x| x < 30.0);
    let d1 = c[0] < 5.0 && c[1] > 30.0 && c[2] < 5.0;
    let d2 = c.iter().all(|&x| x > 30.0);
    !cube && !d1 && !d2
}

/// The 35-cube cut by the deck planes (as the importer does), the pieces of cell 8 in ascending
/// body order, and the next free operation id.
fn cell8_pieces() -> (CellComplex, Vec<EntityId>, u64) {
    let mut t = CellComplex::new();
    let b = brick(&mut t, 1, [0.0; 3], [35.0; 3]);
    let mut bodies = vec![b.body];
    let mut op = 2;
    for (axis, at) in [(0, 30.0), (1, 30.0), (2, 5.0), (2, 30.0), (0, 5.0)] {
        let mut next = vec![];
        for body in bodies {
            let r = in_op(&mut t, op, |t| webcut(t, &[body], &plane(axis, at), &WebcutOptions::default())).unwrap();
            op += 1;
            next.extend(r.negative.iter().chain(r.positive.iter()).copied());
        }
        bodies = next;
    }
    let mut keep: Vec<EntityId> = bodies
        .into_iter()
        .filter(|&b| {
            let c = t.volume_moments(t.boundary(b)[0].cell).unwrap().centroid().unwrap();
            in_cell8([c.x, c.y, c.z])
        })
        .collect();
    keep.sort_unstable();
    (t, keep, op)
}

/// Fuse the pieces into one body, one pair at a time. Without `retry` the pairs are taken in a
/// chain from the first piece and a pinched fuse is returned as the error. With `retry` any two
/// of the current parts may be fused, so a pair whose fuse is refused as pinched is skipped (the
/// aborted operation leaves both as they were) and another pair is tried.
fn fold(t: &mut CellComplex, mut op: u64, pieces: &[EntityId], retry: bool) -> Result<EntityId, BooleanError> {
    let mut parts: Vec<EntityId> = pieces.to_vec();
    while parts.len() > 1 {
        let mut fused = None;
        'pairs: for i in 0..parts.len() {
            for j in i + 1..parts.len() {
                if !retry && i > 0 {
                    break 'pairs;
                }
                op += 1;
                let (a, b) = (parts[i], parts[j]);
                match in_op(t, op, |t| boolean(t, BoolRule::Unite, &[a], &[b], &BoolOptions::default())) {
                    Ok(r) => {
                        fused = Some((i, j, r.bodies[0]));
                        break 'pairs;
                    }
                    Err(BooleanError::Invalid(m)) if m.starts_with("bodies do not touch") => {}
                    // Meeting along an edge only is refused before any edit: try another pair.
                    Err(BooleanError::TangentContact { detail, .. }) if detail.contains("only along an edge") => {}
                    Err(BooleanError::Unsupported(m)) if retry && m == PINCHED_RESULT => {}
                    Err(e) => return Err(e),
                }
            }
        }
        let (i, j, body) = fused.expect("some pair fuses");
        parts.remove(j);
        parts[i] = body;
    }
    Ok(parts[0])
}

#[test]
fn the_deck_cell_pieces_unite_when_a_pinching_fuse_is_retried_with_another_piece() {
    let (mut t, pieces, op) = cell8_pieces();
    assert_eq!(pieces.len(), 12);
    let total: f64 = pieces.iter().map(|&b| volume_of(&t, t.boundary(b)[0].cell)).sum();
    // Analytic: 35^3 - 30^3 - 2 * 5^3.
    assert!((total - 15625.0).abs() < 1e-9, "{total}");

    // The importer's one-way fold meets the pinch and now says what it is.
    let r = fold(&mut t, op, &pieces, false);
    assert_eq!(r, Err(BooleanError::Unsupported(PINCHED_RESULT)));
    assert_valid(&t);

    // Retrying the other pieces unites the cell into one body of the analytic volume.
    let (mut t, pieces, op) = cell8_pieces();
    let body = fold(&mut t, op, &pieces, true).expect("the retrying fold unites the cell");
    assert_valid(&t);
    let vol = volume_of(&t, t.boundary(body)[0].cell);
    assert!((vol - 15625.0).abs() < 1e-9 * 15625.0, "{vol}");
}
