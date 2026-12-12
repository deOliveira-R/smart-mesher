//! The shared text of the non-adjacent-ranges refusal of `join_edges`.

#[test]
fn ranges_not_adjacent_text_is_pinned() {
    assert_eq!(sm_topo_api::RANGES_NOT_ADJACENT, "curve ranges are not adjacent");
    assert!(sm_topo_api::TopoError::NotCoincident(sm_topo_api::RANGES_NOT_ADJACENT).to_string().contains("not adjacent"));
}
