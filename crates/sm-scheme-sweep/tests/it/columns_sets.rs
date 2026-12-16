//! W6-9 face sets, step 1: the `sets` and `inner` fields of `Columns` are absent from the
//! serialised form when empty (so a plan without a face-set constraint keeps its bytes) and
//! round-trip when set.

use sm_core::{EntityId, EntityKind};
use sm_scheme_api::ConstraintId;
use sm_scheme_sweep::discover_columns;
use sm_topo_api::TopologyView;

#[test]
fn empty_sets_and_inner_leave_the_serialised_columns_unchanged() {
    let (topo, ids, _model) = sm_scheme_api::stubs::brick_setup([1.0, 1.0, 1.0]);
    let t: &dyn TopologyView = &topo;
    let faces = t.volume_faces(ids.volume).to_vec();
    let one = [(ids.volume, faces.clone())];
    let (s, g) = (faces[0], faces.iter().copied().find(|g| discover_columns(t, &one, faces[0], *g).is_ok()).expect("pair"));
    let mut c = discover_columns(t, &one, s, g).expect("columns");
    assert!(c.sets.is_empty() && c.inner.is_empty());
    let v = serde_json::to_value(&c).unwrap();
    let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
    assert!(!keys.iter().any(|k| *k == "sets" || *k == "inner"), "{keys:?}");
    // Old documents (no such keys) still read, and equal the original.
    assert_eq!(serde_json::from_value::<sm_scheme_sweep::Columns>(v).unwrap(), c);

    let vx = EntityId::new(EntityKind::TopoVertex, 3).unwrap();
    c.sets = vec![ConstraintId(5)];
    c.inner = vec![[vx, g]];
    let v = serde_json::to_value(&c).unwrap();
    assert_eq!(v["sets"], serde_json::json!([5]));
    assert_eq!(serde_json::from_value::<sm_scheme_sweep::Columns>(v).unwrap(), c);
}
