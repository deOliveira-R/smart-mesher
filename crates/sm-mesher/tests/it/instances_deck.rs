//! W6-7 MESH item 3 on the real mini 3x3 deck (`openmc-mini-3x3`, `SM_REFCORPUS_DIR`; skipped when
//! absent), both routes: with `SM_MESHER_INSTANCES=detect` the mesh equals the one without it.
//!
//! Equal means: the same cells (corner positions and the entity each is classified on, compared
//! with the numbering removed) and the same points, which differ by at most `1e-12` (a copy
//! translates the root's coordinates, a fresh generation computes them: they are not bit-equal).
//! The vertex and cell numbering differs, so `topology_hash` does too: commit numbers by patch
//! insertion order and the copies sit in later waves than the roots' siblings. The mode is read
//! from the environment when the config is made, so the "on" leg runs in a child process (this
//! test binary re-run on `child_dump`).
//!
//! The field tolerance is part of the claim. The default is zero (bit-equal sampled field): on the
//! mini wedge route that leaves no class (the thickness field of two congruent faces differs by
//! about 1e-15), and the hex route has 18 copies. With `1e-12` the wedge route has 21 copies and
//! the mini is equal, but a generated 5x5 lattice (docs/design/w6/instancing.md, measured in the
//! MESH report) has 15 of 22 members whose fresh mesh is not the translated root's: the triangle
//! mesher decides on that noise. That counterexample needs the BEAVRS deck, so it is a measured
//! row of the report, and this test pins the two mini rows.

use crate::prism::{FORCED, POST, SIZING, imported, mini_deck, script};

use std::collections::BTreeMap;

use sm_layer_api::MeshLayer;
use sm_mesh_api::{CellIx, MeshRead, VertexIx};

const CHILD_ENV: &str = "SM_INSTANCES_CHILD";

type Key = [i64; 3];

fn q(v: f64) -> i64 {
    (v * 1e8).round() as i64
}

fn fnv(h: &mut u64, x: u64) {
    for b in x.to_le_bytes() {
        *h ^= u64::from(b);
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

/// A numbering-free summary of a mesh: counts, a hash of the sorted cells, the sorted points.
fn summary(m: &dyn MeshRead) -> (usize, u64, BTreeMap<Key, [f64; 3]>) {
    let c = m.coords();
    let key = |v: VertexIx| [q(c.x[v.get()]), q(c.y[v.get()]), q(c.z[v.get()])];
    let mut cells: Vec<(u64, Vec<Key>)> = (0..m.cell_count())
        .map(|i| {
            let ix = CellIx::new(i);
            let mut ks: Vec<Key> = m.cell_corners(ix).map(|vs| vs.iter().map(|v| key(*v)).collect()).unwrap_or_default();
            ks.sort_unstable();
            (m.cell_class(ix).entity.to_raw(), ks)
        })
        .collect();
    cells.sort();
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for (e, ks) in &cells {
        fnv(&mut h, *e);
        for k in ks {
            for x in k {
                fnv(&mut h, *x as u64);
            }
        }
    }
    let pts = (0..c.len()).map(|i| ([q(c.x[i]), q(c.y[i]), q(c.z[i])], [c.x[i], c.y[i], c.z[i]])).collect();
    (cells.len(), h, pts)
}

/// Mesh the mini on `route` in this process; `(cells, hash, points, copied volumes)`.
fn mesh_mini(route: &str) -> (usize, u64, BTreeMap<Key, [f64; 3]>, u64) {
    let d = mini_deck().expect("deck");
    let mut s = imported(&d);
    let r = if route == "wedge" { FORCED } else { "let au = mesh.auto(strategy: \"default\")\n" };
    script(&mut s, &format!("{SIZING}{r}{POST}"));
    let st = s.workspace().state();
    let layer = st.layer::<MeshLayer>().expect("mesh layer");
    let (_, e) = layer.meshes().next().expect("mesh");
    let (n, h, p) = summary(e.mesh());
    let copied = e.plan.as_deref().map_or(0, |pl| {
        pl.copies.iter().filter(|c| matches!(c.root, sm_scheme_api::Target::Volume(_))).map(|c| c.members.len() as u64).sum()
    });
    (n, h, p, copied)
}

/// The child leg: with `SM_INSTANCES_CHILD=route:file` set, mesh and write the summary; otherwise a no-op.
#[test]
fn child_dump() {
    let Ok(spec) = std::env::var(CHILD_ENV) else { return };
    let (route, file) = spec.split_once(':').expect("route:file");
    let (n, h, pts, copied) = mesh_mini(route);
    let mut out = format!("{n} {h} {copied}\n");
    for (k, p) in &pts {
        out.push_str(&format!("{} {} {} {:e} {:e} {:e}\n", k[0], k[1], k[2], p[0], p[1], p[2]));
    }
    std::fs::write(file, out).expect("write");
}

fn child(route: &str, tol: &str) -> (usize, u64, BTreeMap<Key, [f64; 3]>, u64) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    // Unique per call: tests run in parallel and share the process id.
    static CALL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = CALL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let file = dir.join(format!("instances-{route}-{}-{n}.txt", std::process::id()));
    let st = std::process::Command::new(std::env::current_exe().expect("exe"))
        .args(["--exact", "instances_deck::child_dump", "--test-threads=1"])
        .env("SM_MESHER_INSTANCES", "detect")
        .env("SM_MESHER_INSTANCE_FIELD_TOL", tol)
        .env(CHILD_ENV, format!("{route}:{}", file.display()))
        .output()
        .expect("spawn");
    assert!(st.status.success(), "{}", String::from_utf8_lossy(&st.stdout));
    let text = std::fs::read_to_string(&file).expect("child output");
    let _ = std::fs::remove_file(&file);
    let mut lines = text.lines();
    let head: Vec<u64> = lines.next().expect("head").split(' ').map(|x| x.parse().expect("num")).collect();
    let pts = lines
        .map(|l| {
            let f: Vec<&str> = l.split(' ').collect();
            let k = [f[0].parse().expect("k"), f[1].parse().expect("k"), f[2].parse().expect("k")];
            (k, [f[3].parse().expect("x"), f[4].parse().expect("y"), f[5].parse().expect("z")])
        })
        .collect();
    (head[0] as usize, head[1], pts, head[2])
}

fn check(route: &str, tol: &str, copied: u64) {
    if mini_deck().is_none() {
        println!("SKIP mini 3x3: openmc-mini-3x3 not found (set SM_REFCORPUS_DIR)");
        return;
    }
    if std::env::var_os("SM_MESHER_INSTANCES").is_some() || std::env::var_os(CHILD_ENV).is_some() {
        println!("SKIP: the mode is set in the environment");
        return;
    }
    let (n0, h0, p0, c0) = mesh_mini(route);
    assert_eq!(c0, 0, "off: no volume is copied");
    let (n1, h1, p1, c1) = child(route, tol);
    assert_eq!(c1, copied, "{route} at tolerance {tol}: volumes copied");
    assert_eq!(n0, n1, "{route}: cells");
    assert_eq!(h0, h1, "{route}: the cells (positions and classification) equal a fresh generation");
    assert_eq!(p0.keys().collect::<Vec<_>>(), p1.keys().collect::<Vec<_>>(), "{route}: points");
    let d = p0.iter().map(|(k, a)| (0..3).map(|i| (a[i] - p1[k][i]).abs()).fold(0.0, f64::max)).fold(0.0, f64::max);
    println!("{route}: {n0} cells, {c1} volumes copied, max coordinate difference {d:e}");
    assert!(d <= 1e-12, "{route}: coordinates differ by {d:e}");
}

#[test]
fn the_mini_wedge_route_with_volume_copies_equals_a_fresh_generation() {
    check("wedge", "1e-12", 21);
}

#[test]
fn the_mini_wedge_route_at_the_default_tolerance_copies_nothing_and_equals_a_fresh_generation() {
    check("wedge", "0", 0);
}

#[test]
fn the_mini_hex_route_with_volume_copies_equals_a_fresh_generation() {
    check("hex", "0", 18);
}
