//! Determinism: the pure id and transform functions give the same bits on every run and thread
//! (the crate has no rayon and no state: it depends on `sm-fmath` only).

use sm_core::{EntityId, EntityKind, Point3, Transform, Vector3};

fn digest() -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    let mut put = |x: u64| {
        for b in x.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    for k in EntityKind::ALL {
        for s in [1_u64, 7, 1 << 40] {
            let id = EntityId::new(*k, s).expect("id");
            put(id.to_raw());
            let back: EntityId = id.to_string().parse().expect("round trip");
            put(back.to_raw());
        }
    }
    let rot = Transform::rotation(Point3::new(1.0, 2.0, 3.0), Vector3::new(0.3, -0.5, 0.8), 0.7).expect("rotation");
    let tr = Transform::translation(Vector3::new(0.1, 0.2, 0.3));
    let m = rot.compose(&tr);
    let inv = m.inverse().expect("invertible");
    for p in [Point3::new(0.0, 0.0, 0.0), Point3::new(1.5, -2.5, 3.5), Point3::new(1e-7, 1e7, -3.0)] {
        for q in [m.apply_point(p), inv.apply_point(m.apply_point(p))] {
            put(q.x.to_bits());
            put(q.y.to_bits());
            put(q.z.to_bits());
        }
    }
    put(m.det().to_bits());
    h
}

#[test]
fn ids_and_transforms_are_bit_identical_across_runs_and_threads() {
    let a = digest();
    assert_eq!(a, digest());
    let hs: Vec<u64> = (0..4).map(|_| std::thread::spawn(digest)).map(|t| t.join().expect("thread")).collect();
    assert!(hs.iter().all(|&h| h == a));
}
