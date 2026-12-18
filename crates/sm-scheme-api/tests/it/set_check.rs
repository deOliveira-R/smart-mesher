//! W6-9 face sets, step 1: the plan-time check of a set copy against the topology (design 4.2).
//! The brick of `many_to_one`: a bottom of two faces (the sources) and a six-sided top (the target).

use crate::many_to_one::{Fixture, fixture, fixture_slit};
use sm_core::{EntityId, Transform, Vector3};
use sm_scheme_api::geom::vertex_point;
use sm_scheme_api::*;
use sm_topo_api::{CoedgeKind, TopologyView, TopologyViewExt};

const TOL: f64 = 1e-9;

pub(crate) fn lift() -> Transform {
    Transform::translation(Vector3::new(0.0, 0.0, 1.0))
}

fn edges_of(t: &dyn TopologyView, f: EntityId) -> Vec<EntityId> {
    t.coedges(f).filter(|c| c.kind == CoedgeKind::Edge).map(|c| c.key.edge).collect()
}

/// The set copy of the two bottom faces onto the top: each top edge is the chain of its image.
pub(crate) fn good(t: &dyn TopologyView, fx: &Fixture) -> SetCopy {
    let mut chains = Vec::new();
    let mut vmap = Vec::new();
    for te in edges_of(t, fx.target) {
        let (a, b) = t.edge_ends(te).unwrap();
        let mut found = None;
        for s in fx.sources {
            for se in edges_of(t, s) {
                let (c, d) = t.edge_ends(se).unwrap();
                let (pc, pd) = (lift().apply_point(vertex_point(t, c).unwrap()), lift().apply_point(vertex_point(t, d).unwrap()));
                let (pa, pb) = (vertex_point(t, a).unwrap(), vertex_point(t, b).unwrap());
                if (pc - pa).norm() < TOL && (pd - pb).norm() < TOL {
                    found = Some((se, true, c, a, d, b));
                } else if (pd - pa).norm() < TOL && (pc - pb).norm() < TOL {
                    found = Some((se, false, d, a, c, b));
                }
            }
        }
        // A target edge with no image (a slit) gets no chain.
        let Some((se, same, v0, w0, v1, w1)) = found else { continue };
        chains.push(EdgeChain::new(te, vec![(se, same)]));
        vmap.push((v0, w0));
        vmap.push((v1, w1));
    }
    vmap.sort_unstable();
    vmap.dedup();
    // The cut between the two sources is inner: the driver keys the nodes of inner entities only.
    let cut: Vec<EntityId> = edges_of(t, fx.sources[0]).into_iter().filter(|e| edges_of(t, fx.sources[1]).contains(e)).collect();
    assert_eq!(cut.len(), 1);
    SetCopy::new(fx.sources.to_vec(), fx.target, lift(), CopyReason::User).with_chains(chains).with_vertex_map(vmap).with_inner(cut)
}

fn err(t: &dyn TopologyView, s: &SetCopy) -> String {
    match check_set_copy(t, ConstraintId(7), s, TOL) {
        Err(SchemeError::CopyMismatch { constraint, reason }) => {
            assert_eq!(constraint, ConstraintId(7));
            reason
        }
        other => panic!("expected CopyMismatch, got {other:?}"),
    }
}

#[test]
fn a_true_partition_passes() {
    let (t, fx) = fixture();
    let s = good(&t, &fx);
    assert_eq!(s.chains.len(), 6);
    check_set_copy(&t, ConstraintId(7), &s, TOL).expect("the two halves are the top");
}

#[test]
fn sources_that_do_not_cover_the_target_are_refused() {
    let (t, fx) = fixture();
    let mut s = good(&t, &fx);
    // Add a unit-area side face of the brick: the sum is 3, the target 2.
    let extra = t.faces().iter().copied().find(|f| *f != fx.target && !fx.sources.contains(f)).unwrap();
    s.sources.push(extra);
    s.sources.sort_unstable();
    assert!(err(&t, &s).contains("cover"), "{}", err(&t, &s));
}

#[test]
fn a_source_edge_in_no_chain_is_refused() {
    let (t, fx) = fixture();
    let mut s = good(&t, &fx);
    s.chains.remove(0);
    assert!(err(&t, &s).contains("in no chain"), "{}", err(&t, &s));
}

#[test]
fn a_chain_edge_that_bounds_no_source_is_refused() {
    let (t, fx) = fixture();
    let mut s = good(&t, &fx);
    s.chains[0].sources = vec![(edges_of(&t, fx.target)[0], true)];
    assert!(err(&t, &s).contains("no boundary edge of a source"), "{}", err(&t, &s));
}

#[test]
fn a_chain_that_does_not_run_from_start_to_end_is_refused() {
    let (t, fx) = fixture();
    let mut s = good(&t, &fx);
    s.chains[2].sources[0].1 ^= true;
    assert!(err(&t, &s).contains("does not start"), "{}", err(&t, &s));
    // A moved transform puts the chain's ends off the target edge's.
    let mut s = good(&t, &fx);
    s.transform = Transform::translation(Vector3::new(0.0, 0.0, 2.0));
    assert!(err(&t, &s).contains("does not start"), "{}", err(&t, &s));
}

#[test]
fn a_broken_chain_is_refused() {
    let (t, fx) = fixture();
    let mut s = good(&t, &fx);
    // Two disjoint source edges as one chain: the first starts right, the second does not follow.
    let (a, b) = (s.chains[0].sources[0], s.chains[1].sources[0]);
    s.chains[0].sources = vec![a, b];
    s.chains.remove(1);
    let e = err(&t, &s);
    assert!(e.contains("broken") || e.contains("does not"), "{e}");
}

#[test]
fn an_inner_boundary_edge_with_no_chain_is_refused() {
    let (t, fx) = fixture();
    let mut s = good(&t, &fx);
    // Drop a chain and declare its (boundary) source edge inner: no target edge would be built from it.
    let c = s.chains.remove(0);
    let mut inner = s.inner.clone();
    inner.push(c.sources[0].0);
    s = s.with_inner(inner);
    let e = err(&t, &s);
    assert!(e.contains("boundary edge of the sources"), "{e}");
}

#[test]
fn chain_targets_that_are_not_the_target_edges_are_refused() {
    let (t, fx) = fixture();
    let mut s = good(&t, &fx);
    // Retarget one chain at an edge of a side face: a target edge has no chain.
    let te = edges_of(&t, fx.target);
    let other = t.faces().iter().copied().filter(|f| *f != fx.target).flat_map(|f| edges_of(&t, f)).find(|e| !te.contains(e)).unwrap();
    s.chains[0].target = other;
    let s = s.clone().with_chains(s.chains);
    let e = err(&t, &s);
    assert!(e.contains("has no chain") || e.contains("no edge of the target") || e.contains("does not"), "{e}");
}

#[test]
fn a_slit_the_sources_do_not_have_is_caught_by_the_chain_targets_alone() {
    // The top face has a slit edge, walked both ways: it adds no area and no source edge needs it,
    // so the area, the source edges and the chains all pass; only rule 4 sees the target edge.
    let (t, fx) = fixture_slit();
    assert_eq!(edges_of(&t, fx.target).len(), 8, "six boundary edges and the slit twice");
    let s = good(&t, &fx);
    assert_eq!(s.chains.len(), 6);
    let e = err(&t, &s);
    assert!(e.contains("has no chain"), "{e}");
}

#[test]
fn every_entry_of_inner_is_checked() {
    let (t, fx) = fixture();
    let base = good(&t, &fx);
    let with = |extra: EntityId| {
        let mut inner = base.inner.clone();
        inner.push(extra);
        base.clone().with_inner(inner)
    };
    // An edge that is no source edge (a target edge).
    let e = err(&t, &with(edges_of(&t, fx.target)[0]));
    assert!(e.contains("no edge of a source"), "{e}");
    // A vertex on the outer boundary of the union (a chain edge end, mapped to a target vertex).
    let v = base.vertex_map[0].0;
    let e = err(&t, &with(v));
    assert!(e.contains("outer boundary"), "{e}");
    // A vertex of no source edge (a vertex of the target).
    let (w, _) = t.edge_ends(edges_of(&t, fx.target)[0]).unwrap();
    let e = err(&t, &with(w));
    assert!(e.contains("no end of a source edge"), "{e}");
}

#[test]
fn a_cut_between_two_sources_must_be_inner_and_every_vertex_keyed() {
    let (t, fx) = fixture();
    let mut s = good(&t, &fx);
    // The cut left out of inner: the driver would find its nodes unkeyed.
    s.inner.clear();
    assert!(err(&t, &s).contains("in no chain and not inner"));
    // A source vertex with no vertex-map pair, no inner entry and no joint.
    let mut s = good(&t, &fx);
    let gone = s.vertex_map.remove(0).0;
    let e = err(&t, &s);
    assert!(e.contains("no vertex map pair") && e.contains(&gone.to_string()), "{e}");
}
