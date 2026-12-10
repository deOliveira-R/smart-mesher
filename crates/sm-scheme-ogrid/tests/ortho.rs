//! W5 TR-ORTHO: the opt-in orthogonality-relaxed circle-in-square annulus (`ogrid_annulus_orth`,
//! scheme parameter `orth`). Kernel checks against analytic values, and the four-region pin deck
//! (scripted control and the imported OpenMC deck with `align_seams`) through the real server.

use serde_json::{Value, json};
use sm_protocol::{Endpoint, Request};
use sm_scheme_ogrid::{AnnulusQuadParams, PlanarMesh, inscribed_area, ogrid_annulus_orth, ogrid_annulus_quad};
use sm_server::{Server, standard_with};
use std::collections::BTreeMap;
use std::f64::consts::PI;

// ---------------------------------------------------------------- kernel

fn params(k: usize, skew: f64) -> AnnulusQuadParams {
    AnnulusQuadParams { m: [9; 4], k, ratio: 1.0, phase_deg: 45.0 + skew, radius: 0.46, side: 1.26 }
}

fn centroid(m: &PlanarMesh, q: &[u32; 4]) -> [f64; 2] {
    let (mut a, mut cx, mut cy) = (0.0, 0.0, 0.0);
    for i in 0..4 {
        let (p, r) = (m.nodes[q[i] as usize], m.nodes[q[(i + 1) % 4] as usize]);
        let w = p[0] * r[1] - r[0] * p[1];
        a += w;
        cx += (p[0] + r[0]) * w;
        cy += (p[1] + r[1]) * w;
    }
    [cx / (3.0 * a), cy / (3.0 * a)]
}

/// Largest and mean face non-orthogonality (degrees) of the annulus alone: interior faces from
/// the two cell centroids; a chord of the circle against a neighbour on the radial through its
/// midpoint (the ring cell of the pin); faces on the square are skipped (a lattice mirrors them).
fn nonorth(m: &PlanarMesh, n: usize) -> (f64, f64) {
    let mut faces: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (ci, q) in m.quads.iter().enumerate() {
        for i in 0..4 {
            let (a, b) = (q[i], q[(i + 1) % 4]);
            faces.entry((a.min(b), a.max(b))).or_default().push(ci);
        }
    }
    let (mut mx, mut sum, mut cnt) = (0.0f64, 0.0, 0usize);
    for ((a, b), cells) in faces {
        let (pa, pb) = (m.nodes[a as usize], m.nodes[b as usize]);
        let c0 = centroid(m, &m.quads[cells[0]]);
        let d = match cells.len() {
            2 => {
                let c1 = centroid(m, &m.quads[cells[1]]);
                [c1[0] - c0[0], c1[1] - c0[1]]
            }
            _ if (b as usize) < n => [0.5 * (pa[0] + pb[0]) - c0[0], 0.5 * (pa[1] + pb[1]) - c0[1]],
            _ => continue,
        };
        let e = [pb[0] - pa[0], pb[1] - pa[1]];
        let ang = (d[0] * e[0] + d[1] * e[1]).abs().atan2((d[0] * e[1] - d[1] * e[0]).abs()).to_degrees();
        mx = mx.max(ang);
        sum += ang;
        cnt += 1;
    }
    (mx, sum / cnt as f64)
}

#[test]
fn orth_keeps_boundary_counts_and_the_exact_area() {
    for skew in [0.0, 2.3, 5.0] {
        for k in [2, 3, 4] {
            let p = params(k, skew);
            let (plain, orth) = (ogrid_annulus_quad(&p).unwrap(), ogrid_annulus_orth(&p).unwrap());
            assert_eq!(orth.quads, plain.quads, "same cells");
            assert_eq!(orth.nodes[..72], plain.nodes[..72], "circle and square nodes are untouched");
            // Square minus the inscribed 36-gon, to rounding.
            let want = 1.26 * 1.26 - inscribed_area(36, 0.46);
            assert!((orth.area() - want).abs() <= 1e-12 * want, "area {} vs {want}", orth.area());
            assert!(orth.min_scaled_jacobian() >= 0.3 - 1e-12, "sj {}", orth.min_scaled_jacobian());
        }
    }
}

#[test]
fn orth_brings_the_annulus_below_30_degrees_where_plain_is_above() {
    for skew in [0.0, 2.3, 5.0] {
        for k in [3, 4] {
            let p = params(k, skew);
            let (pmax, pmean) = nonorth(&ogrid_annulus_quad(&p).unwrap(), 36);
            let (omax, omean) = nonorth(&ogrid_annulus_orth(&p).unwrap(), 36);
            eprintln!("skew {skew} k {k}: plain max {pmax:.2} mean {pmean:.2}; orth max {omax:.2} mean {omean:.2}");
            assert!(pmax > 33.0, "the baseline is the problem: {pmax}");
            assert!(omax <= 25.0, "orth max {omax}");
            assert!(omean < pmean, "mean {omean} vs {pmean}");
        }
    }
}

#[test]
fn orth_is_deterministic_across_runs_and_threads() {
    let hashes = || -> Vec<u64> {
        [0.0, 2.3, 5.0].iter().flat_map(|&s| [3, 4].map(|k| ogrid_annulus_orth(&params(k, s)).unwrap().hash())).collect()
    };
    let base = hashes();
    assert_eq!(base, hashes());
    let hs: Vec<Vec<u64>> = (0..4).map(|_| std::thread::spawn(hashes)).map(|h| h.join().unwrap()).collect();
    assert!(hs.iter().all(|h| *h == base));
}

#[test]
fn orth_rejects_what_plain_rejects() {
    let bad = AnnulusQuadParams { m: [1, 1, 1, 9], k: 2, ratio: 1.0, phase_deg: 45.0, radius: 0.9, side: 2.0 };
    assert!(ogrid_annulus_quad(&bad).is_err());
    assert!(ogrid_annulus_orth(&bad).is_err());
}

// ---------------------------------------------------------------- the four-region pin deck

fn server() -> Server {
    Server::new(standard_with(Some("t".into()), Some("2026-01-01T00:00:00Z".into()))).expect("server")
}

fn script(s: &mut Server, text: &str) -> Result<String, String> {
    let v: Value = s
        .call(Request::ScriptRun { text: text.into(), path: None, includes: Default::default() })
        .map_err(|e| format!("{e}\n{}", e.data["rendered"].as_str().unwrap_or("")))?;
    Ok(v["output"].as_str().unwrap_or_default().to_owned())
}

fn num(text: &str, key: &str) -> Vec<f64> {
    text.lines()
        .filter_map(|l| l.strip_prefix(key))
        .filter_map(|r| r.strip_prefix(' '))
        .map(|r| r.trim().parse::<f64>().expect("number"))
        .collect()
}

/// `metric non_orthogonality <mean> <max> ...` of the output.
fn non_orth(text: &str) -> (f64, f64) {
    let l = text.lines().find(|l| l.starts_with("metric non_orthogonality ")).expect("metric");
    let v: Vec<f64> = l.split(' ').skip(2).take(2).map(|x| x.parse().unwrap()).collect();
    (v[0], v[1])
}

const CONTROL: &str = r#"
let br = model.create_brick(x: 1.26, y: 1.26, z: 4.0)
let c1 = model.create_cylinder(height: 4.0, radius: 0.4)
let c2 = model.create_cylinder(height: 4.0, radius: 0.42)
let c3 = model.create_cylinder(height: 4.0, radius: 0.46)
let t1 = model.create_cylinder(height: 4.0, radius: 0.46)
let t2 = model.create_cylinder(height: 4.0, radius: 0.42)
let t3 = model.create_cylinder(height: 4.0, radius: 0.4)
let wa = model.subtract(targets: br.body, tools: t1.body)
let cl = model.subtract(targets: c3.body, tools: t2.body)
let ga = model.subtract(targets: c2.body, tools: t3.body)
model.imprint(bodies: all bodies)
model.merge()
"#;

const MESH: &str = r#"
for e in all edges {
  let me = model.measure(entity: e)
  let dx = me.bbox.hi[0] - me.bbox.lo[0]
  let dy = me.bbox.hi[1] - me.bbox.lo[1]
  let dz = me.bbox.hi[2] - me.bbox.lo[2]
  if me.length > ((dx * dx + dy * dy + dz * dz) ** 0.5) * 1.000001 {
    mesh.intervals(targets: e, count: 36)
  }
}
mesh.size(targets: all volumes, size: 0.3)
{ORTH}
let au = mesh.auto(strategy: "hex_only")
let m = mesh.run(targets: all volumes)
let mi = mesh.info(mesh: m.mesh[0])
print "cells", mi.cells
let pi = mesh.poly_info(mesh: m.mesh[0])
print "convex", pi.convex_cells
print "ncells", pi.cells
print "convexity", pi.max_cell_convexity
print "nonplanarity", pi.max_nonplanarity
let cyl = all faces - all faces
for f in all faces {
  let bb = model.measure(entity: f).bbox
  let w = bb.hi[0] - bb.lo[0]
  if bb.hi[2] - bb.lo[2] > 3.0 and w > 0.79 and w < 0.93 {
    set cyl = cyl | f
  }
}
print "ncyl", count(cyl)
mesh.preserve_volume(mesh: m.mesh[0], surfaces: cyl)
let mj = mesh.info(mesh: m.mesh[0])
print "total", mj.volume
print "owners", mj.volume_by_owner
let q = mesh.quality(mesh: m.mesh[0], profile: "openfoam")
for mt in q.metrics {
  print "metric", mt.metric, mt.summary.mean, mt.summary.max, mt.n_fail, mt.n_warn
}
let pj = mesh.poly_info(mesh: m.mesh[0])
print "convex_after", pj.convex_cells
print "convexity_after", pj.max_cell_convexity
"#;

/// The scheme assignment of the moderator end faces: planar, area `1.26^2 - pi 0.46^2`, at z = -2 (the top face is a copy of it).
const ORTH_ON: &str = r#"for f in all faces {
  let ms = model.measure(entity: f)
  if ms.area > 0.9 and ms.area < 0.95 and ms.centroid[2] < 0.0 {
    mesh.scheme(targets: f, scheme: "ogrid", params: {orth: true})
  }
}"#;

fn fixture(name: &str) -> String {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../sm-csgio/tests/fixtures/openmc/pin").join(name);
    p.to_str().expect("utf8 path").to_owned()
}

fn import(s: &mut Server) {
    // The deck with `align_seams` (W5 TR-PINHEX): one seam vertex per circle.
    let (g, m) = (std::fs::read(fixture("geometry.xml")).unwrap(), std::fs::read(fixture("materials.xml")).unwrap());
    let b64 = |b: &[u8]| {
        const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut o = String::new();
        for c in b.chunks(3) {
            let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
            for i in 0..4 {
                if i <= c.len() {
                    o.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
                } else {
                    o.push('=');
                }
            }
        }
        o
    };
    s.call(Request::Apply {
        op: "model.import_openmc".into(),
        params: json!({"geometry": {"inline": b64(&g)}, "materials": {"inline": b64(&m)}, "options": {"align_seams": true}}),
        version: None,
    })
    .unwrap_or_else(|e| panic!("import: {e} {}", e.data));
}

/// Run a deck (`control` or the import) with or without `orth`; the output text.
fn run_deck(import_deck: bool, orth: bool) -> String {
    let mut s = server();
    if import_deck {
        import(&mut s);
    } else {
        script(&mut s, CONTROL).unwrap_or_else(|e| panic!("{e}"));
    }
    script(&mut s, &MESH.replace("{ORTH}", if orth { ORTH_ON } else { "" })).unwrap_or_else(|e| panic!("{e}"))
}

fn closed_forms() -> Vec<f64> {
    let h = 4.0;
    let ring = |a: f64, b: f64| PI * (b * b - a * a) * h;
    let mut want = vec![ring(0.0, 0.4), ring(0.4, 0.42), ring(0.42, 0.46), 1.26 * 1.26 * h - ring(0.0, 0.46)];
    want.sort_by(f64::total_cmp);
    want
}

fn check_deck(import_deck: bool) {
    let name = if import_deck { "import" } else { "control" };
    let (plain, orth) = (run_deck(import_deck, false), run_deck(import_deck, true));
    let (pm, px) = non_orth(&plain);
    let (om, ox) = non_orth(&orth);
    eprintln!(
        "{name}: cells {} -> {}; non-orth mean {pm:.3} max {px:.2} -> mean {om:.3} max {ox:.2}; convexity {:e} / {:e}",
        num(&plain, "cells")[0],
        num(&orth, "cells")[0],
        num(&orth, "convexity")[0],
        num(&orth, "convexity_after")[0]
    );
    assert!(px > 30.0, "baseline {px}");
    assert!(ox <= 30.0, "{name}: max non-orthogonality {ox}");
    assert_eq!(num(&orth, "cells"), num(&plain, "cells"), "same cell count");
    assert_eq!(num(&orth, "convex")[0], num(&orth, "ncells")[0], "every cell convex");
    assert_eq!(num(&orth, "convex_after")[0], num(&orth, "ncells")[0]);
    assert!(num(&orth, "convexity")[0] < 1e-12 && num(&orth, "convexity_after")[0] < 1e-12);
    assert!(num(&orth, "nonplanarity")[0] < 1e-12);
    // VOLFIT: every fitted region volume is its closed form to 1e-12.
    let owners = orth.lines().find_map(|l| l.strip_prefix("owners ")).expect("owners");
    let parse = |e: &str| e.split(": ").nth(1).unwrap().trim_matches([',', '}', ' ']).parse::<f64>().unwrap();
    let mut got: Vec<f64> = owners.split("TopoVolume#").skip(1).map(parse).collect();
    got.sort_by(f64::total_cmp);
    assert_eq!(got.len(), 4);
    for (g, w) in got.iter().zip(&closed_forms()) {
        assert!(((g - w) / w).abs() < 1e-12, "{name}: {g} vs {w}");
    }
    let total = num(&orth, "total")[0];
    assert!((total - 1.26 * 1.26 * 4.0).abs() < 1e-12 * total);
}

#[test]
fn control_pin_deck_reaches_30_degrees_with_orth() {
    check_deck(false);
}

#[test]
fn imported_openmc_pin_deck_reaches_30_degrees_with_orth() {
    check_deck(true);
}
