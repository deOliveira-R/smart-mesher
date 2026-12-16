//! W6-9 QUALITY item 1: the measurement harness for the wedge quality of the mini BEAVRS mesh.
//! Not part of the test suite: copy it to `crates/sm-mesher/tests/it/qprobe.rs`, add `mod qprobe;`
//! to `tests/it/main.rs` and run `cargo test -p sm-mesher --release qprobe -- --nocapture`
//! (settings by the environment variables `QP_K`, `QP_TOL`, `QP_HMAX`, `QP_AXIAL`, `QP_MOVE`).
//! It prints rows `Q|table|key|fields...`; `reduce.py` next to it turns them into the report tables.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::prism::{imported, script};
use sm_core::{EntityId, EntityKind};
use sm_geom_api::SurfaceDef;
use sm_layer_api::{MeshLayer, ModelLayer};
use sm_mesh_api::{CellIx, FaceIx, MeshRead};
use sm_quality::{FvMetric, fv_compute, fv_geometry};
use sm_topo_api::{Carrier, Dim, TopologyView, TopologyViewExt};

fn mini() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3")
}

fn env(k: &str, d: f64) -> f64 {
    std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}

/// Volumes the sweep accepts (`mesh.plan` of each alone with `sweep` forced).
fn sweepable() -> (Vec<String>, usize) {
    let mut s = imported(&mini());
    let v = script(
        &mut s,
        "mesh.size(targets: all volumes, size: 5.0)\n\
         for v in all volumes {\n  let one = (all volumes - all volumes) | v\n  mesh.scheme(targets: one, scheme: \"sweep\")\n  let p = mesh.plan(targets: one)\n  print \"probe\", v, p.status\n  if p.status == \"infeasible\" {\n    print \"why\", v, p.failure.message\n  }\n}\n",
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let mut rows: BTreeMap<String, (String, String)> = BTreeMap::new();
    for l in out.lines() {
        let mut it = l.splitn(3, ' ');
        match (it.next(), it.next(), it.next()) {
            (Some("probe"), Some(v), Some(st)) => rows.entry(v.to_owned()).or_default().0 = st.to_owned(),
            (Some("why"), Some(v), Some(m)) => rows.entry(v.to_owned()).or_default().1 = m.to_owned(),
            _ => {}
        }
    }
    let n = rows.len();
    (rows.into_iter().filter(|(_, (_, m))| !m.contains("`sweep` is not applicable")).map(|(v, _)| v).collect(), n)
}

fn lines<'a>(out: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> {
    out.lines().filter_map(move |l| l.strip_prefix(key)).map(str::trim)
}

fn vid(s: &str) -> u64 {
    s.trim_start_matches("Volume#").parse().unwrap_or(0)
}

/// Per volume, from the topology: cap faces at the bottom and top, and the strict-pair class
/// (S strict: one cap each, one vertical edge per bottom vertex, equal lengths; A one cap each, a
/// bottom vertex without a vertical edge or a different vertex count; B one cap each, columns of
/// different lengths; C equal counts above 1; D different counts).
fn pair_class(t: &dyn TopologyView, v: EntityId) -> (char, usize, usize) {
    let mut zs: Vec<(EntityId, f64)> = Vec::new();
    for &f in t.volume_faces(v) {
        let Carrier::Surface(sc) = t.carrier(f) else { continue };
        let Some(SurfaceDef::Plane(pl)) = t.shapes().surface_def(sc.surface) else { continue };
        if pl.frame.z.z.abs() > 1.0 - 1e-9 {
            zs.push((f, pl.frame.origin.z));
        }
    }
    let lo = zs.iter().map(|x| x.1).fold(f64::INFINITY, f64::min);
    let hi = zs.iter().map(|x| x.1).fold(f64::NEG_INFINITY, f64::max);
    let bot: Vec<EntityId> = zs.iter().filter(|x| (x.1 - lo).abs() < 1e-9).map(|x| x.0).collect();
    let top: Vec<EntityId> = zs.iter().filter(|x| (x.1 - hi).abs() < 1e-9).map(|x| x.0).collect();
    let (nb, nt) = (bot.len(), top.len());
    if nb != nt {
        return ('D', nb, nt);
    }
    // Vertices of the bottom and top caps by position.
    let pts = |fs: &[EntityId]| -> Vec<(EntityId, [f64; 3])> {
        let mut out = Vec::new();
        for &f in fs {
            for c in t.coedges(f) {
                if let Some((a, b)) = t.edge_ends(c.key.edge) {
                    for x in [a, b] {
                        if let Carrier::Point(q) = t.carrier(x) {
                            out.push((x, [q.x, q.y, q.z]));
                        }
                    }
                }
            }
        }
        out.sort_by_key(|p| p.0);
        out.dedup_by_key(|p| p.0);
        out
    };
    let (pb, pt) = (pts(&bot), pts(&top));
    if nb > 1 {
        return ('C', nb, nt);
    }
    // One cap each: follow every bottom vertex up through vertical edges.
    let near = |p: [f64; 3], q: [f64; 3]| (p[0] - q[0]).abs() < 1e-7 && (p[1] - q[1]).abs() < 1e-7;
    let mut lens = Vec::new();
    let mut missing = false;
    for (v0, p0) in &pb {
        let (mut cur, mut steps) = (*v0, 0usize);
        let mut z = p0[2];
        'walk: while z < hi - 1e-9 {
            for e in t.cells(Dim::Edge) {
                let Some((a, b)) = t.edge_ends(*e) else { continue };
                let (o, other) = if a == cur { (a, b) } else if b == cur { (b, a) } else { continue };
                let _ = o;
                if let (Carrier::Point(q), Carrier::Point(r)) = (t.carrier(cur), t.carrier(other)) {
                    if near([q.x, q.y, 0.0], [r.x, r.y, 0.0]) && r.z > q.z + 1e-9 {
                        cur = other;
                        z = r.z;
                        steps += 1;
                        continue 'walk;
                    }
                }
            }
            missing = true;
            break;
        }
        lens.push(steps);
    }
    if missing || pb.len() != pt.len() {
        ('A', nb, nt)
    } else if lens.windows(2).any(|w| w[0] != w[1]) {
        ('B', nb, nt)
    } else {
        ('S', nb, nt)
    }
}

#[derive(Default, Clone)]
struct Agg {
    cells: usize,
    nonorth_cells: usize,
    det_cells: usize,
    any_cells: usize,
    faces: usize,
    nonorth_faces: usize,
}

impl Agg {
    fn row(&self) -> String {
        format!("{}|{}|{}|{}|{}|{}", self.cells, self.nonorth_cells, self.det_cells, self.any_cells, self.faces, self.nonorth_faces)
    }
}

fn norm3(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn sf0(g: &sm_quality::FvGeometry, f: usize) -> [f64; 3] {
    g.face_area[f]
}

fn bump(m: &mut BTreeMap<String, Agg>, k: String, f: impl FnOnce(&mut Agg)) {
    f(m.entry(k).or_default());
}

fn bin(x: f64, edges: &[f64]) -> String {
    for w in edges.windows(2) {
        if x >= w[0] && x < w[1] {
            return format!("{:>8}..{:<8}", w[0], w[1]);
        }
    }
    format!("{:>8}..inf", edges[edges.len() - 1])
}

/// `cell_determinant` of the horizontal-layer prism over triangle `t` of height `h` (the engine's formula, `prism.py`).
fn det_flat(t: &[[f64; 2]; 3], h: f64) -> f64 {
    let mut tt = *t;
    let cr = (tt[1][0] - tt[0][0]) * (tt[2][1] - tt[0][1]) - (tt[1][1] - tt[0][1]) * (tt[2][0] - tt[0][0]);
    if cr < 0.0 {
        tt.swap(1, 2);
    }
    let area = 0.5 * cr.abs();
    let mut m = [[0.0f64; 3]; 3];
    let mut add = |sf: [f64; 3]| {
        let k = (sf[0] * sf[0] + sf[1] * sf[1] + sf[2] * sf[2]).sqrt();
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += sf[i] * sf[j] / k;
            }
        }
    };
    add([0.0, 0.0, area]);
    add([0.0, 0.0, -area]);
    for i in 0..3 {
        let (a, b) = (tt[i], tt[(i + 1) % 3]);
        add([(b[1] - a[1]) * h, -(b[0] - a[0]) * h, 0.0]);
    }
    let d = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    d / ((m[0][0] + m[1][1] + m[2][2]) / 3.0).powi(3)
}

fn run(tag: &str) {
    let k = env("QP_K", 0.25);
    let tol = env("QP_TOL", 0.00035);
    let hmax = env("QP_HMAX", 0.65);
    let axial = env("QP_AXIAL", 10.0);
    let mv = env("QP_MOVE", 1.0) > 0.5;
    let (ok, n) = sweepable();
    let list = ok.join(", ");
    println!("Q|setting|{tag}|k={k} tol={tol} hmax={hmax} axial={axial} move={mv}|volumes {n} sweepable {}", ok.len());
    let mut s = imported(&mini());
    let sizing = format!(
        "mesh.default_size(function: \"thickness\", params: {{k: {k}, tol: {tol}, h_max: {hmax}}})\n\
         let vert = all edges - all edges\n\
         for e in all edges {{\n  let me = model.measure(entity: e)\n  if (me.bbox.hi[2] - me.bbox.lo[2]) > 0.000001 and (me.bbox.hi[0] - me.bbox.lo[0]) < 0.000001 and (me.bbox.hi[1] - me.bbox.lo[1]) < 0.000001 {{\n    set vert = vert | e\n  }}\n}}\n\
         mesh.size(targets: vert, size: {axial})\n"
    );
    let move_txt = if mv {
        "let cyl = all faces - all faces\nfor f in all faces {\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {\n    set cyl = cyl | f\n  }\n}\nmesh.preserve_volume(mesh: m.mesh[0], surfaces: cyl)\n"
    } else {
        ""
    };
    let v = script(
        &mut s,
        &format!(
            "{sizing}let sel = [{list}]\nlet au = mesh.auto(strategy: \"prism\", targets: sel)\nlet m = mesh.run(targets: sel)\nprint \"mesh\", m.mesh[0]\n{move_txt}\
             for v in all volumes {{\n  let vm = model.measure(entity: v)\n  print \"bb\", v, vm.volume, vm.bbox.lo[0], vm.bbox.hi[0], vm.bbox.lo[2], vm.bbox.hi[2]\n}}\n"
        ),
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let id: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().expect("mesh id");
    // Volume rows: id -> (material, dx, zlo, zhi, cad volume).
    let mut vols: BTreeMap<u64, (String, f64, f64, f64, f64)> = BTreeMap::new();
    let state = s.workspace().state();
    let ml = state.layer::<ModelLayer>().expect("model");
    for l in lines(&out, "bb") {
        let w: Vec<&str> = l.split_whitespace().collect();
        let (vi, cad, x0, x1, z0, z1) = (vid(w[0]), w[1].parse::<f64>().unwrap(), w[2].parse::<f64>().unwrap(), w[3].parse::<f64>().unwrap(), w[4].parse::<f64>().unwrap(), w[5].parse::<f64>().unwrap());
        let eid = EntityId::new(EntityKind::TopoVolume, vi).expect("id");
        let mat = ml.model().volume_color(eid).and_then(|c| ml.model().color(c)).map(|c| c.name.clone()).unwrap_or_else(|| "?".into());
        vols.insert(vi, (mat, x1 - x0, z0, z1, cad));
    }
    // Group counts over all volumes (the four groups of the W6-8 report).
    let mut groups: BTreeMap<char, usize> = BTreeMap::new();
    let mut vclass: BTreeMap<u64, char> = BTreeMap::new();
    for (&vi, _) in &vols {
        let (c, _, _) = pair_class(ml.topo(), EntityId::new(EntityKind::TopoVolume, vi).expect("id"));
        *groups.entry(c).or_default() += 1;
        vclass.insert(vi, c);
    }
    println!("Q|groups|all volumes|{groups:?}");
    let meshed: Vec<u64> = ok.iter().map(|s| vid(s)).collect();
    let mut mg: BTreeMap<char, usize> = BTreeMap::new();
    for vi in &meshed {
        *mg.entry(vclass[vi]).or_default() += 1;
    }
    println!("Q|groups|swept volumes|{mg:?}");

    let ms = state.layer::<MeshLayer>().expect("meshes");
    let m: &dyn MeshRead = ms.get(id).expect("mesh").mesh();
    let geom = fv_geometry(m).expect("fv");
    let cols = fv_compute(m, &geom, &[FvMetric::NonOrthogonality, FvMetric::CellDeterminant, FvMetric::CellAspectRatio]).expect("fv metrics");
    let (no, det) = (&cols[0].values, &cols[1].values);
    let co = m.coords();
    let pt = |v: sm_mesh_api::VertexIx| [co.x[v.get()], co.y[v.get()], co.z[v.get()]];
    let nc = m.cell_count();
    // Per cell: in-plane triangle angles, height, bottom z.
    struct Cell {
        vol: u64,
        h: f64,
        /// All bottom corners at one z and all top corners at one z (a horizontal layer).
        flat: bool,
        /// (max - min) of the bottom or top corner z over the cell height.
        slant: f64,
        amin: f64,
        amax: f64,
        area: f64,
        ratio: f64,
        tri: [[f64; 2]; 3],
    }
    let nanc = |vol| Cell { vol, h: f64::NAN, flat: false, slant: f64::NAN, amin: f64::NAN, amax: f64::NAN, area: f64::NAN, ratio: f64::NAN, tri: [[0.0; 2]; 3] };
    let mut cells: Vec<Cell> = Vec::with_capacity(nc);
    for c in 0..nc {
        let cx = CellIx::new(c);
        let vol = m.cell_class(cx).entity.serial();
        let corners = m.cell_corners(cx).map(|s| s.to_vec()).unwrap_or_default();
        let p: Vec<[f64; 3]> = corners.iter().map(|&v| pt(v)).collect();
        if p.len() != 6 {
            cells.push(nanc(vol));
            continue;
        }
        // Pair the corners by (x, y): three columns of (z bottom, z top).
        let mut cols: Vec<([f64; 2], f64, f64)> = Vec::new();
        for q in &p {
            if let Some(c) = cols.iter_mut().find(|c| (c.0[0] - q[0]).abs() < 1e-9 && (c.0[1] - q[1]).abs() < 1e-9) {
                c.1 = c.1.min(q[2]);
                c.2 = c.2.max(q[2]);
            } else {
                cols.push(([q[0], q[1]], q[2], q[2]));
            }
        }
        if cols.len() != 3 {
            cells.push(nanc(vol));
            continue;
        }
        let zb: Vec<f64> = cols.iter().map(|c| c.1).collect();
        let zt: Vec<f64> = cols.iter().map(|c| c.2).collect();
        let spread = |v: &[f64]| v.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - v.iter().cloned().fold(f64::INFINITY, f64::min);
        let h = (0..3).map(|i| zt[i] - zb[i]).sum::<f64>() / 3.0;
        let flat = spread(&zb) < 1e-9 && spread(&zt) < 1e-9;
        let t = [cols[0].0, cols[1].0, cols[2].0];
        let e = |a: [f64; 2], b: [f64; 2]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
        let (l0, l1, l2) = (e(t[1], t[2]), e(t[0], t[2]), e(t[0], t[1]));
        let ang = |a: f64, b: f64, c: f64| (((b * b + c * c - a * a) / (2.0 * b * c)).clamp(-1.0, 1.0)).acos().to_degrees();
        let (a0, a1, a2) = (ang(l0, l1, l2), ang(l1, l0, l2), ang(l2, l0, l1));
        let area = 0.5 * ((t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[2][0] - t[0][0]) * (t[1][1] - t[0][1])).abs();
        let lmax = l0.max(l1).max(l2);
        let alt = 2.0 * area / lmax;
        cells.push(Cell { vol, h, flat, slant: spread(&zb).max(spread(&zt)) / h, amin: a0.min(a1).min(a2), amax: a0.max(a1).max(a2), area, ratio: lmax / alt, tri: t });
    }
    // Columns of every class-B volume: how many distinct lists of vertex z the vertical lines of the piece have.
    for (&bv, v) in vols.iter().filter(|(v, _)| vclass.get(v) == Some(&'B') && meshed.contains(v)) {
        let mut col: BTreeMap<(i64, i64), Vec<f64>> = BTreeMap::new();
        for c in 0..nc {
            if cells[c].vol != bv {
                continue;
            }
            for &vtx in m.cell_corners(CellIx::new(c)).unwrap_or(&[]) {
                let q = pt(vtx);
                let e = col.entry(((q[0] * 1e6).round() as i64, (q[1] * 1e6).round() as i64)).or_default();
                if !e.iter().any(|z| (z - q[2]).abs() < 1e-9) {
                    e.push(q[2]);
                }
            }
        }
        let mut lists: BTreeMap<Vec<i64>, usize> = BTreeMap::new();
        for z in col.values_mut() {
            z.sort_by(f64::total_cmp);
            *lists.entry(z.iter().map(|x| (x * 1e6).round() as i64).collect()).or_default() += 1;
        }
        let counts: Vec<String> = lists.iter().map(|(l, n)| format!("{} columns with {} vertices", n, l.len())).collect();
        let mut it = lists.iter();
        let diff = match (it.next(), it.next()) {
            (Some((a, _)), Some((b, _))) => a.iter().zip(b.iter()).enumerate().filter(|(_, (x, y))| x != y).take(3).map(|(i, (x, y))| format!("#{i}: {:.3} vs {:.3}", *x as f64 * 1e-6, *y as f64 * 1e-6)).collect::<Vec<_>>(),
            _ => vec![],
        };
        println!("Q|columns|Volume#{bv}|{} z {:.2}..{:.2}|{} distinct lists: {counts:?}|first differences {diff:?}", v.0, v.2, v.3, lists.len());
    }
    // Samples for the analytic cross-check: flat cells that fail the determinant, and flat cells that pass.
    let (mut nfail, mut npass) = (0, 0);
    for c in 0..nc {
        let cl = &cells[c];
        if !cl.flat {
            continue;
        }
        let fail = det[c] < 1e-3;
        if (fail && nfail < 3) || (!fail && npass < 3 && c % 50_000 == 7) {
            if fail { nfail += 1 } else { npass += 1 }
            println!("Q|sample|{}|det {:.6e}|h {:.9}|tri {:?}", if fail { "fail" } else { "pass" }, det[c], cl.h, cl.tri);
        }
    }
    // Faces.
    let nf = m.face_count();
    let mut cell_no = vec![false; nc];
    let mut cell_no2 = vec![false; nc];
    let mut flat2d: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    let mut face_kinds: BTreeMap<String, Agg> = BTreeMap::new();
    let mut by_cell_kind: Vec<String> = vec![String::new(); nc];
    let mut worst = 0.0f64;
    for f in 0..nf {
        let fx = FaceIx::new(f);
        let (l, r) = m.face_cells(fx);
        let Some(r) = r else { continue };
        let a = no[f];
        let fail = a > 70.0;
        // The angle the face would have if the layers were horizontal: d and Sf projected on the plane.
        let (sxy, dxy) = ([sf0(&geom, f)[0], sf0(&geom, f)[1]], { let cen = |c: usize| [(cells[c].tri[0][0] + cells[c].tri[1][0] + cells[c].tri[2][0]) / 3.0, (cells[c].tri[0][1] + cells[c].tri[1][1] + cells[c].tri[2][1]) / 3.0]; let (p, q) = (cen(l.get()), cen(r.get())); [q[0] - p[0], q[1] - p[1]] });
        let (ns, nd) = ((sxy[0] * sxy[0] + sxy[1] * sxy[1]).sqrt(), (dxy[0] * dxy[0] + dxy[1] * dxy[1]).sqrt());
        let a2 = if ns > 1e-300 && nd > 1e-300 { ((sxy[0] * dxy[0] + sxy[1] * dxy[1]).abs() / (ns * nd)).clamp(0.0, 1.0).acos().to_degrees() } else { 0.0 };
        if ns > 0.1 * norm3(sf0(&geom, f)) {
            let e = flat2d.entry(if cells[l.get()].flat && cells[r.get()].flat { "both horizontal" } else { "a cell slanted" }).or_default();
            e.0 += 1;
            e.1 += (a2 > 70.0) as usize;
            if a2 > 70.0 {
                cell_no2[l.get()] = true;
                cell_no2[r.get()] = true;
            }
        }
        let sf = geom.face_area[f];
        let sn = (sf[0] * sf[0] + sf[1] * sf[1] + sf[2] * sf[2]).sqrt();
        let zface = sf[2].abs() > 0.99 * sn;
        let d = [
            geom.cell_centre[r.get()][0] - geom.cell_centre[l.get()][0],
            geom.cell_centre[r.get()][1] - geom.cell_centre[l.get()][1],
            geom.cell_centre[r.get()][2] - geom.cell_centre[l.get()][2],
        ];
        let dn = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let dz_frac = d[2].abs() / dn.max(1e-300);
        let (cl, cr) = (&cells[l.get()], &cells[r.get()]);
        let iface = m.face_class(fx).entity.kind() == EntityKind::TopoFace;
        let kind = if zface {
            "between layers (z face)".to_owned()
        } else if cl.flat && cr.flat {
            format!("lateral, both cells horizontal layers{}", if iface { ", on a CAD face" } else { ", inside a volume" })
        } else {
            format!("lateral, a cell has slanted layers{}", if iface { ", on a CAD face" } else { ", inside a volume" })
        };
        let _ = dz_frac;
        bump(&mut face_kinds, kind.clone(), |g| {
            g.faces += 1;
            if fail {
                g.nonorth_faces += 1;
            }
        });
        if fail {
            worst = worst.max(a);
            cell_no[l.get()] = true;
            cell_no[r.get()] = true;
            if by_cell_kind[l.get()].is_empty() {
                by_cell_kind[l.get()] = kind.clone();
            }
            if by_cell_kind[r.get()].is_empty() {
                by_cell_kind[r.get()] = kind;
            }
        }
    }
    for (k, (n, f)) in &flat2d {
        println!("Q|projected on the plane|{k}|lateral faces {n}|angle > 70 {f}");
    }
    // What the cells would measure with horizontal layers of their own mean height.
    let mut fl: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
    for c in 0..nc {
        let e = fl.entry(format!("class {} {}", vclass.get(&cells[c].vol).copied().unwrap_or('?'), if cells[c].flat { "flat" } else { "slanted" })).or_default();
        e.0 += 1;
        e.1 += (det_flat(&cells[c].tri, cells[c].h) < 1e-3) as usize;
        e.2 += cell_no2[c] as usize;
    }
    let mut v2: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for c in 0..nc {
        let (mat, dx, ..) = vols.get(&cells[c].vol).cloned().unwrap_or(("?".into(), 0.0, 0.0, 0.0, 0.0));
        let e = v2.entry(format!("{mat} | dx {dx:.3} | class {}", vclass.get(&cells[c].vol).copied().unwrap_or('?'))).or_default();
        e.0 += 1;
        e.1 += cell_no2[c] as usize;
    }
    for (k, (n, f)) in &v2 {
        if *f > 0 {
            println!("Q|projected angle > 70 by ring|{k}|cells {n}|with a failing face {f}");
        }
    }
    for (k, (n, d, nn)) in &fl {
        println!("Q|if layers were horizontal|{k}|cells {n}|determinant fails {d}|cells with a projected angle > 70: {nn}");
    }
    println!("Q|summary|{tag}|cells {nc} faces {nf} nonorth_cells {} det_cells {} worst {worst:.3}", cell_no.iter().filter(|x| **x).count(), det.iter().filter(|d| **d < 1e-3).count());
    // Groups of cells.
    let mut by_mat: BTreeMap<String, Agg> = BTreeMap::new();
    let mut by_ring: BTreeMap<String, Agg> = BTreeMap::new();
    let mut by_cls: BTreeMap<String, Agg> = BTreeMap::new();
    let mut by_ratio: BTreeMap<String, Agg> = BTreeMap::new();
    let mut by_h: BTreeMap<String, Agg> = BTreeMap::new();
    let mut by_amax: BTreeMap<String, Agg> = BTreeMap::new();
    let mut by_amin: BTreeMap<String, Agg> = BTreeMap::new();
    let mut by_kind: BTreeMap<String, Agg> = BTreeMap::new();
    let mut by_pair: BTreeMap<String, Agg> = BTreeMap::new();
    let mut by_flat: BTreeMap<String, Agg> = BTreeMap::new();
    let mut by_vol: BTreeMap<u64, Agg> = BTreeMap::new();
    let mut by_cf: BTreeMap<String, Agg> = BTreeMap::new();
    for c in 0..nc {
        let cl = &cells[c];
        let (mat, dx, _, _, _) = vols.get(&cl.vol).cloned().unwrap_or(("?".into(), 0.0, 0.0, 0.0, 0.0));
        let nof = cell_no[c];
        let df = det[c] < 1e-3;
        let apply = |g: &mut Agg| {
            g.cells += 1;
            g.nonorth_cells += nof as usize;
            g.det_cells += df as usize;
            g.any_cells += (nof || df) as usize;
        };
        bump(&mut by_mat, mat.clone(), apply);
        bump(&mut by_ring, format!("{mat} | dx {dx:.3}"), apply);
        bump(&mut by_cls, "all".into(), apply);
        bump(&mut by_ratio, bin(cl.ratio, &[1.0, 1.5, 2.0, 3.0, 5.0, 10.0, 30.0]), apply);
        bump(&mut by_h, bin(cl.h, &[0.0, 1.0, 2.5, 5.0, 7.5, 10.0]), apply);
        bump(&mut by_amax, bin(cl.amax, &[0.0, 60.0, 75.0, 90.0, 105.0, 120.0, 150.0]), apply);
        bump(&mut by_amin, bin(cl.amin, &[0.0, 10.0, 20.0, 30.0, 45.0, 60.0]), apply);
        bump(&mut by_kind, if nof { by_cell_kind[c].clone() } else { "(passes non-orthogonality)".into() }, apply);
        let cls = vclass.get(&cl.vol).copied().unwrap_or('?');
        bump(&mut by_pair, format!("{cls}"), apply);
        bump(&mut by_flat, if cl.flat { "horizontal layers".into() } else { format!("slanted {}", bin(cl.slant, &[0.0, 0.01, 0.05, 0.2, 0.5, 1.0])) }, apply);
        bump(&mut by_cf, format!("class {cls} | {}", if cl.flat { "flat" } else { "slanted" }), apply);
        apply(by_vol.entry(cl.vol).or_default());
    }
    for (name, t) in [
        ("material", &by_mat),
        ("ring", &by_ring),
        ("all", &by_cls),
        ("in-plane aspect (longest edge / shortest altitude)", &by_ratio),
        ("layer height cm", &by_h),
        ("largest in-plane angle", &by_amax),
        ("smallest in-plane angle", &by_amin),
        ("cell, first failing face kind", &by_kind),
        ("pair-search class of the volume", &by_pair),
        ("cell layers", &by_flat),
        ("class and layers", &by_cf),
    ] {
        for (k, g) in t {
            println!("Q|{name}|{k}|{}", g.row());
        }
    }
    for (vi, g) in &by_vol {
        let (mat, dx, z0, z1, cad) = vols.get(vi).cloned().unwrap_or(("?".into(), 0.0, 0.0, 0.0, 0.0));
        println!("Q|volume|Volume#{vi}|{mat}|dx {dx:.3}|z {z0:.2}..{z1:.2}|cad {cad:.4}|class {}|{}", vclass.get(vi).copied().unwrap_or('?'), g.row());
    }
    for (k, g) in &face_kinds {
        println!("Q|face kind|{k}|{}|{}", g.faces, g.nonorth_faces);
    }
    // Determinant and non-orthogonality against the cell aspect h / sqrt(A), horizontal and slanted cells apart.
    let mut hb: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
    for c in 0..nc {
        let a = cells[c].h / cells[c].area.sqrt();
        let k = format!("{} {}", if cells[c].flat { "horizontal" } else { "slanted   " }, bin(a, &[0.0, 64.0, 125.0, 250.0, 500.0, 870.0, 1500.0, 3000.0]));
        let e = hb.entry(k).or_default();
        e.0 += 1;
        e.1 += (det[c] < 1e-3) as usize;
        e.2 += cell_no[c] as usize;
    }
    for (k, (n, f, g)) in &hb {
        println!("Q|aspect h/sqrt(A)|{k}|{n}|{g}|{f}");
    }
    // Volume per material (mesh against CAD).
    let mut mv: BTreeMap<String, f64> = BTreeMap::new();
    for c in 0..nc {
        let (mat, ..) = vols.get(&cells[c].vol).cloned().unwrap_or(("?".into(), 0.0, 0.0, 0.0, 0.0));
        *mv.entry(mat).or_default() += geom.cell_volume[c];
    }
    println!("Q|done|{tag}|{}", mv.len());
}

#[test]
fn qprobe() {
    run(&std::env::var("QP_TAG").unwrap_or_else(|_| "base".into()));
}
