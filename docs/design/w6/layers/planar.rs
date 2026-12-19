//! W6-11 LAYERS: where the `geom.planar` findings of the mini BEAVRS mesh are, with the option off and on.
//! Not part of the suite: `planar.sh` copies it to `crates/sm-mesher/tests/it/w611planar.rs` on a cloud machine.
//! Prints rows `PLANAR|...`: findings per owner volume (off, on), the owners that differ, and examples; and
//! (`PERFACE|...`) the per-face set difference: every lateral quad is keyed by (owner volume, model face, centroid
//! in x and y to 1e-3 cm), the column it lies in, with its z range (the layer), its deviation over the threshold
//! (`dev / sqrt(area) / 1e-6`, the ratio the validator compares with 1) and whether it was found.

use std::collections::{BTreeMap, BTreeSet};

use crate::beavrs_sweep::{SIZING, lines, mini, sweepable};
use crate::prism::{imported, script};
use sm_core::EntityId;
use sm_layer_api::MeshLayer;
use sm_mesh_api::{FaceIx, GeomTol, MeshEntity, MeshRead, validate_geometry};

/// A quad of the mesh: `(zlo, zhi, ratio, found)`; the key is the column it lies in.
type Quads = BTreeMap<(u64, u64, Vec<(i64, i64)>), Vec<(f64, f64, f64, bool, f64, f64)>>;

fn one(level: bool, mv: bool) -> (BTreeMap<u64, Vec<String>>, Quads) {
    let (ok, _) = sweepable();
    let list = ok.join(", ");
    let mut s = imported(&mini());
    let layers = if level { "mesh.default_layers(mode: \"level\")\n" } else { "" };
    let post = if mv {
        "let cyl = all faces - all faces\nfor f in all faces {\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {\n    set cyl = cyl | f\n  }\n}\nmesh.preserve_volume(mesh: m.mesh[0], surfaces: cyl)\n"
    } else {
        ""
    };
    let v = script(
        &mut s,
        &format!("{layers}{SIZING}let sel = [{list}]\nlet au = mesh.auto(strategy: \"prism\", targets: sel)\nlet m = mesh.run(targets: sel)\n{post}print \"mesh\", m.mesh[0]\n"),
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let id: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().expect("mesh id");
    let state = s.workspace().state();
    let m: &dyn MeshRead = state.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
    let co = m.coords();
    let mut per: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    let mut found: BTreeMap<usize, f64> = BTreeMap::new();
    for v in validate_geometry(m, &GeomTol::new()) {
        let Some(MeshEntity::Face(f)) = v.entity else { continue };
        // The validator's own deviation (its detail is `deviation <dev> from the face plane`).
        found.insert(f.get(), v.detail.split_whitespace().nth(1).and_then(|t| t.parse().ok()).unwrap_or(f64::NAN));
        let (l, r) = m.face_cells(f);
        let owner = m.cell_class(l).entity.serial();
        let _ = r;
        let nodes = Some(m.face_vertices(f)).map(|vs| vs.iter().map(|x| format!("({:.6},{:.6},{:.6})", co.x[x.get()], co.y[x.get()], co.z[x.get()])).collect::<Vec<_>>().join(" ")).unwrap_or_default();
        per.entry(owner).or_default().push(format!("{} | {}", v.detail, nodes));
    }
    // Every quad that is found or within half of the threshold, by column.
    let mut quads: Quads = BTreeMap::new();
    for f in 0..m.count(sm_mesh_api::MeshEntityKind::Face) {
        let fi = FaceIx::new(f);
        let vs = m.face_vertices(fi);
        if vs.len() != 4 {
            continue;
        }
        let p: Vec<[f64; 3]> = vs.iter().map(|v| [co.x[v.get()], co.y[v.get()], co.z[v.get()]]).collect();
        // Newell normal; the apex is the mean of the nodes (the validator's apex differs by a constant of the order of the deviation).
        let mut n = [0.0f64; 3];
        for i in 0..4 {
            let (a, b) = (p[i], p[(i + 1) % 4]);
            n[0] += (a[1] - b[1]) * (a[2] + b[2]);
            n[1] += (a[2] - b[2]) * (a[0] + b[0]);
            n[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        let area2 = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if area2 <= 0.0 {
            continue;
        }
        let nh = [n[0] / area2, n[1] / area2, n[2] / area2];
        let c = [0, 1, 2].map(|k| p.iter().map(|q| q[k]).sum::<f64>() / 4.0);
        let dev = p.iter().map(|q| ((q[0] - c[0]) * nh[0] + (q[1] - c[1]) * nh[1] + (q[2] - c[2]) * nh[2]).abs()).fold(0.0, f64::max);
        let ratio = dev / (area2 / 2.0).sqrt() / 1e-6;
        let hit = found.contains_key(&f);
        if !hit && ratio < 0.5 {
            continue;
        }
        let (l, _) = m.face_cells(fi);
        // The column: the centroid of the quad in x and y to a thousandth of a cm (nodes of a curved
        // face move by tens of millionths of a cm between layers, so the nodes themselves are no key).
        let xy = vec![((c[0] * 1e3).round() as i64, (c[1] * 1e3).round() as i64)];
        let zlo = p.iter().map(|a| a[2]).fold(f64::INFINITY, f64::min);
        let zhi = p.iter().map(|a| a[2]).fold(f64::NEG_INFINITY, f64::max);
        quads.entry((m.cell_class(l).entity.serial(), m.classification(sm_mesh_api::MeshEntityKind::Face, f as u32).entity.serial(), xy)).or_default().push((zlo, zhi, ratio, hit, found.get(&f).copied().unwrap_or(f64::NAN), area2 / 2.0));
    }
    (per, quads)
}

#[test]
#[ignore]
fn w611_planar() {
    for mv in [false, true] {
        let ((off, qoff), (on, qon)) = (one(false, mv), one(true, mv));
        let tag = if mv { "after" } else { "before" };
        println!("PLANAR|{tag}|total|off {}|on {}", off.values().map(Vec::len).sum::<usize>(), on.values().map(Vec::len).sum::<usize>());
        let keys: BTreeSet<u64> = off.keys().chain(on.keys()).copied().collect();
        let mut more = 0usize;
        for k in keys {
            let (a, b) = (off.get(&k).map_or(0, Vec::len), on.get(&k).map_or(0, Vec::len));
            if a != b {
                println!("PLANAR|{tag}|owner Volume#{k}|off {a}|on {b}");
                more += 1;
            }
        }
        println!("PLANAR|{tag}|owners that differ|{more}");
        // The per-face set difference. A column is one key; a found quad of one side is compared with the other side.
        let fmt = |q: &[(f64, f64, f64, bool, f64, f64)]| q.iter().map(|(a, b, r, h, d, ar)| format!("[{a:.4},{b:.4}] h={:.4} ratio={r:.2} area={ar:.4e}{}", b - a, if *h { format!(" FOUND dev={d:.3e} (validator ratio {:.2})", d / ar.sqrt() / 1e-6) } else { String::new() })).collect::<Vec<_>>().join("; ");
        let (mut both, mut only_off, mut only_on, mut cols_new, mut cols_more) = (0, 0, 0, 0, 0);
        let mut hist = [0usize; 5];
        let cols: BTreeSet<_> = qoff.keys().chain(qon.keys()).cloned().collect();
        for key in cols {
            let (a, b) = (qoff.get(&key).cloned().unwrap_or_default(), qon.get(&key).cloned().unwrap_or_default());
            let (fa, fb): (Vec<_>, Vec<_>) = (a.iter().filter(|q| q.3).cloned().collect(), b.iter().filter(|q| q.3).cloned().collect());
            if fa.is_empty() && fb.is_empty() {
                continue;
            }
            // The z ranges found on both sides are the same quad only if the layers agree; count by range overlap of at least half.
            let same = |p: &(f64, f64, f64, bool, f64, f64), q: &(f64, f64, f64, bool, f64, f64)| (p.0 - q.0).abs() < 1e-6 && (p.1 - q.1).abs() < 1e-6;
            let n_both = fa.iter().filter(|p| fb.iter().any(|q| same(p, q))).count();
            both += n_both;
            only_off += fa.len() - n_both;
            only_on += fb.len() - n_both;
            if fb.len() != fa.len() {
                if fa.is_empty() { cols_new += 1 } else { cols_more += 1 }
                for q in &fb {
                    // The ratio of an off quad that overlaps this on quad in z, if any.
                    let r = q.2;
                    hist[if r < 1.5 { 0 } else if r < 3.0 { 1 } else if r < 10.0 { 2 } else if r < 100.0 { 3 } else { 4 }] += 1;
                }
                println!("PERFACE|{tag}|owner Volume#{} face#{} col {:?}|off {} quads: {}|on {} quads: {}", key.0, key.1, key.2, fa.len(), fmt(&a), fb.len(), fmt(&b));
            }
        }
        // Per column: how many found on each side, summed over the columns that differ.
        let (mut up, mut down, mut same_n) = (0usize, 0usize, 0usize);
        for key in qoff.keys().chain(qon.keys()).collect::<BTreeSet<_>>() {
            let n = |q: &Quads| q.get(key).map_or(0, |v| v.iter().filter(|x| x.3).count());
            let (a, b) = (n(&qoff), n(&qon));
            match a.cmp(&b) {
                std::cmp::Ordering::Less => up += b - a,
                std::cmp::Ordering::Greater => down += a - b,
                _ => same_n += a,
            }
        }
        println!("PERFACE|{tag}|columns: findings in columns with equal counts {same_n}|more on (sum) {up}|more off (sum) {down}");
        for (side, q) in [("off", &qoff), ("on", &qon)] {
            let mut by_h = [0usize; 4];
            let mut by_r = [0usize; 5];
            for v in q.values().flatten().filter(|x| x.3) {
                let h = v.1 - v.0;
                by_h[if h < 1.0 { 0 } else if h < 3.0 { 1 } else if h < 6.0 { 2 } else { 3 }] += 1;
                by_r[if v.2 < 1.5 { 0 } else if v.2 < 3.0 { 1 } else if v.2 < 10.0 { 2 } else if v.2 < 100.0 { 3 } else { 4 }] += 1;
            }
            println!("PERFACE|{tag}|{side} found by layer height <1 {}|<3 {}|<6 {}|>=6 {} cm; by ratio <1.5 {}|<3 {}|<10 {}|<100 {}|>=100 {}", by_h[0], by_h[1], by_h[2], by_h[3], by_r[0], by_r[1], by_r[2], by_r[3], by_r[4]);
        }
        println!("PERFACE|{tag}|found on both sides (same z range) {both}|only off {only_off}|only on {only_on}|columns with a different count: new {cols_new}, more {cols_more}");
        println!("PERFACE|{tag}|ratio of the found quads in columns that differ (on side): <1.5 {}|<3 {}|<10 {}|<100 {}|>=100 {}", hist[0], hist[1], hist[2], hist[3], hist[4]);
    }
}
