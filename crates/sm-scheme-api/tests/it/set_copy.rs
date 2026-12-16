//! W6-9 face sets, step 1: the `SetCopy` record, its shape check and its byte neutrality.

use serde_json::json;
use sm_core::{EntityId, EntityKind, Transform};
use sm_scheme_api::*;

fn id(k: EntityKind, n: u64) -> EntityId {
    EntityId::new(k, n).expect("id")
}
fn face(n: u64) -> EntityId {
    id(EntityKind::TopoFace, n)
}
fn edge(n: u64) -> EntityId {
    id(EntityKind::TopoEdge, n)
}

fn good() -> SetCopy {
    SetCopy::new(vec![face(9), face(3)], face(1), Transform::IDENTITY, CopyReason::User)
        .with_vertex_map(vec![
            (id(EntityKind::TopoVertex, 5), id(EntityKind::TopoVertex, 2)),
            (id(EntityKind::TopoVertex, 4), id(EntityKind::TopoVertex, 1)),
        ])
        .with_chains(vec![
            EdgeChain::new(edge(8), vec![(edge(20), true), (edge(21), false)]),
            EdgeChain::new(edge(7), vec![(edge(22), true)]),
        ])
        .with_inner(vec![edge(31), id(EntityKind::TopoVertex, 30)])
}

#[test]
fn builders_sort_and_a_good_set_passes() {
    let s = good();
    assert_eq!(s.sources, vec![face(3), face(9)]);
    assert_eq!(s.chains[0].target, edge(7));
    assert!(s.vertex_map.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(s.check_shape(), Ok(()));
}

#[test]
fn bad_shapes_name_the_rule() {
    let bad = |f: &dyn Fn(&mut SetCopy)| {
        let mut s = good();
        f(&mut s);
        s.check_shape().expect_err("must fail")
    };
    assert!(bad(&|s| s.sources.truncate(1)).contains("at least two"));
    assert!(bad(&|s| s.sources = vec![face(9), face(3)]).contains("ascending"));
    assert!(bad(&|s| s.sources[0] = edge(3)).contains("faces"));
    assert!(bad(&|s| s.target = face(3)).contains("one of the sources"));
    assert!(bad(&|s| s.chains[0].sources.clear()).contains("empty"));
    assert!(bad(&|s| s.chains[0].sources = vec![(edge(20), true)]).contains("two chains"));
    assert!(bad(&|s| s.chains.swap(0, 1)).contains("chains"));
    assert!(bad(&|s| s.inner = vec![edge(20)]).contains("also in a chain"));
    assert!(bad(&|s| s.inner = vec![face(40)]).contains("not an edge or vertex"));
}

#[test]
fn serde_round_trip_and_golden_keys() {
    let s = good();
    let v = serde_json::to_value(&s).unwrap();
    assert_eq!(
        v.as_object().unwrap().keys().collect::<Vec<_>>(),
        ["chains", "inner", "reason", "sources", "target", "transform", "vertex_map"]
    );
    assert_eq!(v["chains"][1]["sources"].as_array().unwrap().len(), 2);
    assert_eq!(serde_json::from_value::<SetCopy>(v).unwrap(), s);
    let sel = serde_json::to_value(Selection::Assembled { set: ConstraintId(4) }).unwrap();
    assert_eq!(sel, json!({"Assembled": {"set": 4}}));
}

#[test]
fn a_problem_without_set_copies_keeps_its_bytes() {
    let p = MeshingProblem::default();
    let v = serde_json::to_value(&p).unwrap();
    assert!(v.get("set_copies").is_none(), "{v}");
    let back: MeshingProblem = serde_json::from_value(v).unwrap();
    assert!(back.set_copies.is_empty());
    // An old document without the field still reads.
    let old = json!({"targets": [], "vertices": [], "impositions": [], "claims": [], "roles": [], "copies": [], "vertex_rules": [], "vertex_types": [], "intervals": [], "constraints": []});
    assert!(serde_json::from_value::<MeshingProblem>(old).unwrap().set_copies.is_empty());
}
