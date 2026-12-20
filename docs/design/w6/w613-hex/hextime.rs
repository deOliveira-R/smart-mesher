//! W6-13 HEX timing harness (copied into crates/sm-mesh-api/tests/it/ in the cloud only; run on the base and on
//! the HEX commit, interleaved by run.sh). Prints `RESULT <label> <seconds> <findings by code>` per round.
use sm_core::Point3;
use sm_mesh_api::reference::hex_block;
use sm_mesh_api::*;
use std::time::Instant;

#[test]
#[ignore]
fn hextime() {
    let n = 80;
    let h = 1.0 / n as f64;
    for (label, amp) in [("flat", 0.0), ("warped0.30", 0.30), ("warped0.45", 0.45)] {
        let mut m = hex_block([n, n, n], [1.0; 3], &mut SerialAlloc::new()).unwrap();
        let mut s = 0x9e3779b97f4a7c15u64;
        let mut rnd = || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((s >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0
        };
        let np = m.coords().len();
        for i in 0..np {
            let p = m.coords().get(i);
            let on_boundary = [p.x, p.y, p.z].iter().any(|&c| c <= 0.0 || c >= 1.0);
            if amp > 0.0 && !on_boundary {
                let q = Point3::new(p.x + amp * h * rnd(), p.y + amp * h * rnd(), p.z + amp * h * rnd());
                MeshEdit::set_point(&mut m, PointIx(i as u32), q).unwrap();
            }
        }
        for round in 0..6 {
            let t = Instant::now();
            let v = validate_geometry(&m, &GeomTol::default());
            let dt = t.elapsed().as_secs_f64();
            let mut by: std::collections::BTreeMap<&str, usize> = Default::default();
            for x in &v {
                *by.entry(x.code.as_str()).or_default() += 1;
            }
            println!("RESULT {label} round {round} cells {} {dt:.4} s {by:?}", m.count(MeshEntityKind::Cell));
        }
    }
}
