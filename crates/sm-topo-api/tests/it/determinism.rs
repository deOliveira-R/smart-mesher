//! Determinism: the reference complex built twice, and from concurrent threads, has the same
//! canonical hash (the crate has no parallel code path: no rayon in `src` or in its dependencies).

use sm_core::Point3;
use sm_topo_api::fixtures::{brick, cylinder, sphere, with_op};
use sm_topo_api::{CellComplex, OpId, TopologyView};

fn build() -> u64 {
    let mut t = CellComplex::new();
    with_op(&mut t, OpId(1), |t| {
        brick(t, Point3::new(0.0, 0.0, 0.0), [1.0, 2.0, 3.0])?;
        brick(t, Point3::new(5.0, 0.0, 0.0), [1.0; 3])?;
        cylinder(t, 1.0, 2.0)?;
        sphere(t, 0.5)?;
        Ok(())
    })
    .expect("fixtures");
    t.canonical_hash()
}

#[test]
fn the_canonical_hash_is_identical_across_runs_and_concurrent_builds() {
    let a = build();
    assert_eq!(a, build());
    let hs: Vec<u64> = (0..4).map(|_| std::thread::spawn(build)).map(|t| t.join().expect("thread")).collect();
    assert!(hs.iter().all(|&h| h == a), "{hs:?} vs {a}");
}
