//! W6-11 SHIFT: prototypes for the planarity of the gradual shift on the mini BEAVRS fixture. Not part
//! of the suite: `run.sh` copies it to `crates/sm-mesher/tests/it/w611shift.rs`. The mesh is made as
//! `mesh.run` makes it and moved as the BEAVRS runs move it (`mesh.preserve_volume` on the cylinders);
//! then every variant edits a copy of it (`MeshEdit::set_point`) and prints rows `SHIFT|...`.
//! Environment: `SHIFT_VARIANTS` (comma list; default all), `SHIFT_ITERS` (planarize iterations).

use std::collections::{BTreeMap, BTreeSet};

use rayon::prelude::*;
use serde_json::json;
use sm_core::{EntityId, EntityKind, Point3};
use sm_layer_api::{MeshLayer, ModelLayer};
use sm_mesh::MeshBuilder;
use sm_mesh_api::{
    CellIx, CellShape, FaceIx, FaceKind, GeomTol, MeshBuild, MeshEntityKind, MeshEntityRef, MeshRead, PointIx, SerialAlloc, Side, VertexIx, cell_volume, validate,
    validate_geometry,
};
use sm_quality::{Grade, Measure, Profile, RT_PLANARITY_TOL, cell_convexity, convexity_report, rules};
use sm_protocol::{Endpoint, Request};
use sm_quality::{FvColumn, FvEntity, FvMetric, fv_compute, fv_geometry};
use sm_scheme_api::geom;
use sm_topo_api::{Carrier, TopologyView, TopologyViewExt};

use crate::beavrs_sweep::{SIZING, lines, mini, nonconformal_faces};
use crate::planar_move::PLANARITY;
use crate::prism::{imported, script};

const NEAR: [u64; 18] = [170, 236, 401, 425, 676, 688, 933, 947, 975, 989, 1017, 1031, 1059, 1073, 1101, 1115, 1137, 1143];
const CYL: &str = "let cyl = all faces - all faces\nfor f in all faces {\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {\n    set cyl = cyl | f\n  }\n}\n";

type P3 = [f64; 3];

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(a: P3) -> f64 {
    dot(a, a).sqrt()
}

/// The measure of `validate_geometry`: max distance to the plane of the Newell normal about the vertex mean, over sqrt(area).
fn planarity(co: &[P3], l: &[u32]) -> f64 {
    let n = l.len();
    let mut ap = [0.0; 3];
    for &v in l {
        for k in 0..3 {
            ap[k] += co[v as usize][k];
        }
    }
    for a in &mut ap {
        *a /= n as f64;
    }
    let mut area = [0.0; 3];
    for i in 0..n {
        let c = cross(sub(co[l[i] as usize], ap), sub(co[l[(i + 1) % n] as usize], ap));
        for k in 0..3 {
            area[k] += 0.5 * c[k];
        }
    }
    let len = norm(area);
    if len == 0.0 {
        return 0.0;
    }
    let nh = [area[0] / len, area[1] / len, area[2] / len];
    let dev = l.iter().map(|&v| dot(sub(co[v as usize], ap), nh).abs()).fold(0.0, f64::max);
    dev / len.sqrt()
}

struct Topo {
    /// Faces with more than three vertices: (face index, vertices).
    quads: Vec<(u32, Vec<u32>)>,
    cells: Vec<(Vec<u32>, u64)>,
    face_cells: Vec<(u32, Option<u32>)>,
    vclass: Vec<(EntityKind, EntityId)>,
    fclass: Vec<EntityKind>,
}

fn read(m: &dyn MeshRead) -> (Vec<P3>, Topo) {
    let co = m.coords();
    let pts: Vec<P3> = (0..co.len()).map(|i| [co.x[i], co.y[i], co.z[i]]).collect();
    let nf = m.count(MeshEntityKind::Face);
    let nc = m.count(MeshEntityKind::Cell);
    let mut quads = Vec::new();
    let mut face_cells = Vec::with_capacity(nf);
    let mut fclass = Vec::with_capacity(nf);
    for f in 0..nf {
        let fi = FaceIx::new(f);
        let l = m.face_vertices(fi);
        if l.len() > 3 {
            quads.push((f as u32, l.iter().map(|v| v.get() as u32).collect()));
        }
        let (a, b) = m.face_cells(fi);
        face_cells.push((a.get() as u32, b.map(|c| c.get() as u32)));
        fclass.push(m.face_class(fi).entity.kind());
    }
    let cells: Vec<(Vec<u32>, u64)> = (0..nc)
        .map(|c| {
            let ci = CellIx::new(c);
            let corners = if matches!(m.cell_shape(ci), CellShape::Wedge | CellShape::Hex) {
                m.cell_corners(ci).map(|s| s.iter().map(|v| v.get() as u32).collect()).unwrap_or_default()
            } else {
                Vec::new()
            };
            (corners, m.cell_class(ci).entity.serial())
        })
        .collect();
    let vclass = (0..pts.len())
        .map(|v| {
            let e = m.vertex_class(VertexIx::new(v)).entity;
            (e.kind(), e)
        })
        .collect();
    (pts, Topo { quads, cells, face_cells, vclass, fclass })
}

/// Findings (count, worst) of the quads.
fn findings(co: &[P3], t: &Topo, only: Option<&(dyn Fn(u32) -> bool + Sync)>) -> (usize, f64) {
    let r: Vec<f64> = t
        .quads
        .par_iter()
        .filter(|(f, _)| only.is_none_or(|g| g(*f)))
        .map(|(_, l)| planarity(co, l))
        .filter(|x| *x > PLANARITY)
        .collect();
    (r.len(), r.iter().cloned().fold(0.0, f64::max))
}

fn hist(co: &[P3], t: &Topo) -> String {
    let mut h = [0usize; 5];
    for (_, l) in &t.quads {
        let x = planarity(co, l);
        if x > 1e-3 {
            h[4] += 1;
        } else if x > 1e-4 {
            h[3] += 1;
        } else if x > 1e-5 {
            h[2] += 1;
        } else if x > 1e-6 {
            h[1] += 1;
        } else if x > 1e-9 {
            h[0] += 1;
        }
    }
    format!("1e-9..1e-6={} 1e-6..1e-5={} 1e-5..1e-4={} 1e-4..1e-3={} 1e-3..={}", h[0], h[1], h[2], h[3], h[4])
}

struct Eval {
    /// Own-curve distance of every node classified on a model edge.
    edge_worst: f64,
    vol_rel_worst: (f64, u64),
    flipped: usize,
    nonorth_fail: usize,
    nonorth_fail_near: usize,
    det_fail: usize,
    det_fail_near: usize,
    wedge_min_corner_jac: f64,
}

fn evaluate(label: &str, host: &dyn MeshRead, base_vol: &BTreeMap<u64, f64>, topo: &dyn TopologyView, t: &Topo, base_co: &[P3]) -> Eval {
    let (co, _) = read(host);
    let (n, worst) = findings(&co, t, None);
    let near: BTreeSet<u64> = NEAR.into_iter().collect();
    let near_face = |f: u32| {
        let (a, b) = t.face_cells[f as usize];
        near.contains(&t.cells[a as usize].1) || b.is_some_and(|b| near.contains(&t.cells[b as usize].1))
    };
    let (nn, wn) = findings(&co, t, Some(&near_face));
    println!("SHIFT|{label}|planar findings at 1e-6|{n}|worst {worst:.3e}|in faces of near volumes {nn} worst {wn:.3e}|hist {}", hist(&co, t));
    // Volumes by owner.
    let nc = host.count(MeshEntityKind::Cell);
    let vols: Vec<f64> = (0..nc).into_par_iter().map(|c| cell_volume(host, CellIx::new(c))).collect();
    let flipped = vols.iter().filter(|v| **v <= 0.0).count();
    let mut sum: BTreeMap<u64, f64> = BTreeMap::new();
    for (c, v) in vols.iter().enumerate() {
        *sum.entry(t.cells[c].1).or_default() += v;
    }
    let mut vw = (0.0_f64, 0u64);
    for (k, v) in &sum {
        if let Some(b) = base_vol.get(k) {
            let r = ((v - b) / b).abs();
            if r > vw.0 {
                vw = (r, *k);
            }
        }
    }
    // Edge-classified nodes against their own curve.
    let mut ew = 0.0_f64;
    for (v, (k, e)) in t.vclass.iter().enumerate() {
        if *k != EntityKind::TopoEdge || co[v] == base_co[v] {
            continue;
        }
        if let Ok((curve, _)) = geom::edge_curve(topo, *e) {
            if let Ok(pr) = curve.project(Point3::new(co[v][0], co[v][1], co[v][2]), None) {
                ew = ew.max(pr.distance);
            }
        }
    }
    let moved = (0..co.len()).filter(|&v| co[v] != base_co[v]).count();
    let maxd = (0..co.len()).map(|v| norm(sub(co[v], base_co[v]))).fold(0.0, f64::max);
    let geom_fv = fv_geometry(host).expect("fv");
    let cols = fv_compute(host, &geom_fv, &[FvMetric::NonOrthogonality, FvMetric::CellDeterminant]).expect("fv metrics");
    let (no, det) = (&cols[0].values, &cols[1].values);
    let nof = no.iter().filter(|a| **a > 70.0).count();
    let nofn = (0..no.len()).filter(|&f| no[f] > 70.0 && near_face(f as u32)).count();
    let df = det.iter().filter(|d| **d < 1e-3).count();
    let dfn = (0..det.len()).filter(|&c| det[c] < 1e-3 && near.contains(&t.cells[c].1)).count();
    println!(
        "SHIFT|{label}|moved nodes {moved}|max displacement {maxd:.3e}|edge nodes off own curve (moved ones) {ew:.3e}|worst volume change vs base {:.3e} (Volume#{})|cells <= 0: {flipped}|nonorth>70 faces {nof} (near {nofn})|det<1e-3 cells {df} (near {dfn})",
        vw.0, vw.1
    );
    Eval { edge_worst: ew, vol_rel_worst: vw, flipped, nonorth_fail: nof, nonorth_fail_near: nofn, det_fail: df, det_fail_near: dfn, wedge_min_corner_jac: 0.0 }
}

/// Vertical edges of the wedge/hex cells of `owners`: node -> nodes above it.
fn up_edges(t: &Topo, owners: &BTreeSet<u64>) -> BTreeMap<u32, BTreeSet<u32>> {
    let mut up: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for (c, o) in &t.cells {
        if !owners.contains(o) {
            continue;
        }
        let off = match c.len() {
            6 => 3,
            8 => 4,
            _ => continue,
        };
        for i in 0..off {
            up.entry(c[i]).or_default().insert(c[i + off]);
        }
    }
    up
}

/// Column chains: bottom node to the node above, repeatedly. A chain stops where a node has no node above in the set.
fn chains(co: &[P3], up: &BTreeMap<u32, BTreeSet<u32>>) -> (Vec<Vec<u32>>, usize) {
    let above: BTreeSet<u32> = up.values().flatten().copied().collect();
    let mut out = Vec::new();
    let mut branched = 0;
    for &b in up.keys() {
        if above.contains(&b) {
            continue;
        }
        let mut ch = vec![b];
        let mut cur = b;
        while let Some(n) = up.get(&cur) {
            if n.len() > 1 {
                branched += 1;
            }
            let Some(&nx) = n.iter().next() else { break };
            if co[nx as usize][2] <= co[cur as usize][2] {
                break;
            }
            ch.push(nx);
            cur = nx;
        }
        out.push(ch);
    }
    (out, branched)
}

fn describe(topo: &dyn TopologyView, co: &[P3], t: &Topo, base_co: &[P3]) {
    let near: BTreeSet<u64> = NEAR.into_iter().collect();
    // Topology of three near volumes: faces and the non-horizontal edges.
    for &vs in &[401u64, 1031, 170] {
        let v = EntityId::new(EntityKind::TopoVolume, vs).expect("id");
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        let mut edges: BTreeMap<String, usize> = BTreeMap::new();
        for &f in topo.volume_faces(v) {
            let desc = match topo.carrier(f) {
                Carrier::Surface(sc) => match topo.shapes().surface_def(sc.surface) {
                    Some(sm_geom_api::SurfaceDef::Plane(p)) => format!("plane n=({:.4},{:.4},{:.4}) z0={:.4}", p.frame.z.x, p.frame.z.y, p.frame.z.z, p.frame.origin.z),
                    Some(d) => format!("{d:?}").chars().take(90).collect::<String>(),
                    None => "?".into(),
                },
                _ => "?".into(),
            };
            *kinds.entry(desc).or_default() += 1;
            for &e in topo.face_edges(f) {
                if let Some((a, b)) = topo.edge_ends(e) {
                    if let (Carrier::Point(p), Carrier::Point(q)) = (topo.carrier(a), topo.carrier(b)) {
                        if (p.z - q.z).abs() > 1e-9 {
                            let (lo, hi) = if p.z < q.z { (p, q) } else { (q, p) };
                            *edges.entry(format!("z {:.4}->{:.4} dxy ({:.3e},{:.3e})", lo.z, hi.z, hi.x - lo.x, hi.y - lo.y)).or_default() += 1;
                        }
                    }
                }
            }
        }
        println!("SHIFT|topology|Volume#{vs}|faces {kinds:?}");
        println!("SHIFT|topology|Volume#{vs}|non-horizontal edges (counted per face) {edges:?}");
    }
    // Layer profile of the shift in the mesh: per volume, xy length of the vertical edges by lower z.
    let mut summary = Vec::new();
    for &vs in &NEAR {
        let mut lv: BTreeMap<i64, (usize, f64, f64, f64)> = BTreeMap::new();
        for (c, o) in &t.cells {
            if *o != vs || c.len() != 6 {
                continue;
            }
            for i in 0..3 {
                let (a, b) = (co[c[i] as usize], co[c[i + 3] as usize]);
                let (lo, hi) = if a[2] < b[2] { (a, b) } else { (b, a) };
                let s = (a[0] - b[0]).hypot(a[1] - b[1]);
                let e = lv.entry((lo[2] * 1e6).round() as i64).or_insert((0, 0.0, 0.0, hi[2]));
                e.0 += 1;
                e.1 += s;
                e.2 = e.2.max(s);
                e.3 = hi[2];
            }
        }
        let shifting: Vec<_> = lv.iter().filter(|(_, v)| v.2 > 1e-9).collect();
        let tot: f64 = lv.values().map(|v| v.2).sum();
        summary.push((vs, lv.len(), shifting.len(), tot));
        if vs == 401 || vs == 1031 || vs == 170 {
            for (z, (n, s, mx, zh)) in &lv {
                println!("SHIFT|layers|Volume#{vs}|z_lo {:.6}|z_hi {:.6}|edges {n}|mean xy shift {:.3e}|max {mx:.3e}", *z as f64 * 1e-6, zh, s / *n as f64);
            }
        }
    }
    for (vs, nl, ns, tot) in summary {
        println!("SHIFT|layers|summary|Volume#{vs}|distinct layers (by z_lo) {nl}|layers with a shifted edge {ns}|sum over layers of the max xy shift per layer {tot:.3e}");
    }
    // A few columns: z and xy offset from the bottom, for Volume#401.
    let owners: BTreeSet<u64> = [401u64].into_iter().collect();
    let (ch, br) = chains(co, &up_edges(t, &owners));
    println!("SHIFT|columns|Volume#401|chains {}|branched nodes {br}", ch.len());
    let mut shown = 0;
    for c in ch.iter().filter(|c| c.len() > 3) {
        let b = co[c[0] as usize];
        let tot = (co[*c.last().unwrap() as usize][0] - b[0]).hypot(co[*c.last().unwrap() as usize][1] - b[1]);
        if tot < 1e-5 {
            continue;
        }
        let prof: Vec<String> = c.iter().map(|&n| format!("{:.3}:{:.3e}", co[n as usize][2], (co[n as usize][0] - b[0]).hypot(co[n as usize][1] - b[1]))).collect();
        println!("SHIFT|column|Volume#401|nodes {}|class {:?}|{}", c.len(), t.vclass[c[0] as usize].0, prof.join(" "));
        shown += 1;
        if shown >= 6 {
            break;
        }
    }
    let _ = (near, base_co);
}

/// Per finding: quad kind (class of the face, nodes free), and the measured over predicted measure from the twist of the two columns.
fn classify_findings(co: &[P3], t: &Topo) {
    let near: BTreeSet<u64> = NEAR.into_iter().collect();
    let mut by: BTreeMap<String, (usize, f64)> = BTreeMap::new();
    let mut ratios: Vec<f64> = Vec::new();
    for (f, l) in &t.quads {
        let x = planarity(co, l);
        if x <= PLANARITY {
            continue;
        }
        let free = l.iter().filter(|&&v| t.vclass[v as usize].0 == EntityKind::TopoVolume).count();
        let (a, _) = t.face_cells[*f as usize];
        let own = if near.contains(&t.cells[a as usize].1) { "near" } else { "other" };
        let key = format!("face class {:?}, free nodes {free}, owner {own}", t.fclass[*f as usize]);
        let e = by.entry(key).or_default();
        e.0 += 1;
        e.1 = e.1.max(x);
        // Predicted: columns are the two edges with the larger z extent.
        let p = |i: usize| co[l[i % 4] as usize];
        let dz = |i: usize| (p(i)[2] - p(i + 1)[2]).abs();
        let (c1, c2) = if dz(0) + dz(2) >= dz(1) + dz(3) { ((0, 1), (3, 2)) } else { ((1, 2), (0, 3)) };
        let lo_hi = |c: (usize, usize)| if p(c.0)[2] < p(c.1)[2] { (p(c.0), p(c.1)) } else { (p(c.1), p(c.0)) };
        let (a0, a1) = lo_hi(c1);
        let (b0, b1) = lo_hi(c2);
        let d0 = [b0[0] - a0[0], b0[1] - a0[1]];
        let d1 = [b1[0] - a1[0], b1[1] - a1[1]];
        let w = d0[0].hypot(d0[1]);
        let h = 0.5 * ((a1[2] - a0[2]) + (b1[2] - b0[2]));
        if w > 0.0 && h > 0.0 {
            let perp = (d0[0] * d1[1] - d0[1] * d1[0]).abs() / w;
            let pred = perp / (2.0 * (w * h).sqrt());
            if pred > 0.0 {
                ratios.push(x / pred);
            }
        }
    }
    for (k, (n, mx)) in &by {
        println!("SHIFT|findings|{k}|{n}|worst {mx:.3e}");
    }
    ratios.sort_by(f64::total_cmp);
    if !ratios.is_empty() {
        let q = |p: f64| ratios[((ratios.len() - 1) as f64 * p) as usize];
        println!("SHIFT|derivation|measure over perp/(2 sqrt(w h))|n {}|min {:.3}|median {:.3}|max {:.3}", ratios.len(), q(0.0), q(0.5), q(1.0));
    }
}

/// The outward loop of `sf` in `m`.
fn outward(m: &dyn MeshRead, sf: sm_mesh_api::SignedFace) -> Vec<VertexIx> {
    let l = m.face_vertices(sf.face());
    if sf.side() == Side::Left { l.to_vec() } else { l.iter().rev().copied().collect() }
}

/// Fan of a loop about its lowest vertex index (two triangles for a quad). The pick depends only
/// on the vertex set, so the two cells that share a face cut it the same way.
fn fan_low(l: &[VertexIx]) -> Vec<Vec<VertexIx>> {
    let k = (0..l.len()).min_by_key(|&i| l[i].get()).unwrap_or(0);
    let r: Vec<VertexIx> = (0..l.len()).map(|i| l[(k + i) % l.len()]).collect();
    (1..r.len() - 1).map(|i| vec![r[0], r[i], r[i + 1]]).collect()
}

/// The whole mesh rebuilt through `MeshBuilder`, the faces of `bad` cut in two triangles (a cell
/// that has one becomes a polyhedron). Same vertex and cell order as `m`; faces are renumbered.
fn build_split(m: &dyn MeshRead, bad: &BTreeSet<u32>) -> (sm_mesh::Mesh, Vec<bool>) {
    let (nv, nc) = (m.count(MeshEntityKind::Vertex), m.count(MeshEntityKind::Cell));
    let mut b = MeshBuilder::new();
    b.reserve(nv, nc);
    for v in 0..nv {
        let vi = b.add_vertex(m.point(v)).expect("vertex");
        b.set_class(MeshEntityRef::Vertex(vi), m.vertex_class(VertexIx::new(v))).expect("vertex class");
    }
    let mut touched = vec![false; nc];
    for c in 0..nc {
        let ci = CellIx::new(c);
        let mut loops: Vec<Vec<VertexIx>> = Vec::new();
        let mut from: Vec<FaceIx> = Vec::new();
        for sf in m.cell_faces(ci) {
            let l = outward(m, *sf);
            if bad.contains(&(sf.face().get() as u32)) {
                touched[c] = true;
                for tri in fan_low(&l) {
                    loops.push(tri);
                    from.push(sf.face());
                }
            } else {
                loops.push(l);
                from.push(sf.face());
            }
        }
        let refs: Vec<&[VertexIx]> = loops.iter().map(|l| l.as_slice()).collect();
        let added = if touched[c] { b.add_polyhedron(&refs) } else { b.add_polyhedron_with_corners(&refs, m.cell_corners(ci)) }.expect("cell");
        for (i, sf) in added.faces.iter().enumerate() {
            if !added.reused[i] {
                b.set_class(MeshEntityRef::Face(sf.face()), m.face_class(from[i])).expect("face class");
                match m.face_kind(from[i]) {
                    k @ (FaceKind::NonConformal | FaceKind::PartitionCut) => b.set_face_kind(sf.face(), k).expect("face kind"),
                    _ => {}
                }
            }
        }
        b.set_class(MeshEntityRef::Cell(added.cell), m.cell_class(ci)).expect("cell class");
    }
    let mut alloc = SerialAlloc::new();
    let fin = b.finish(&mut alloc).expect("finish");
    (fin.mesh, touched)
}

fn code_counts(v: &[sm_mesh_api::Violation]) -> String {
    let mut by: BTreeMap<&'static str, usize> = BTreeMap::new();
    for x in v {
        *by.entry(x.code.as_str()).or_default() += 1;
    }
    if by.is_empty() { "none".into() } else { format!("{by:?}") }
}

/// Grades of the openfoam profile: per rule, (fail, warn) over all entities and over the entities of `cells`.
pub(crate) fn grade_profile(label: &str, m: &dyn MeshRead, cells: &BTreeSet<u32>) {
    let g = fv_geometry(m).expect("fv");
    let rs = rules(Profile::OpenFoam);
    let metrics: Vec<FvMetric> = rs.iter().filter_map(|r| if let Measure::Fv(x) = r.measure { Some(x) } else { None }).collect();
    let cols: Vec<FvColumn> = fv_compute(m, &g, &metrics).expect("fv metrics");
    let mut sel_faces: BTreeSet<u32> = BTreeSet::new();
    for &c in cells {
        for sf in m.cell_faces(CellIx::new(c as usize)) {
            sel_faces.insert(sf.face().get() as u32);
        }
    }
    for r in rs {
        let Measure::Fv(x) = r.measure else { continue };
        let col = cols.iter().find(|c| c.metric == x).expect("column");
        let (mut all, mut sel) = ([0usize; 3], [0usize; 3]);
        let mut worst: f64 = if matches!(r.sense, sm_quality::Sense::HigherIsWorse) { f64::NEG_INFINITY } else { f64::INFINITY };
        for (i, v) in col.values.iter().enumerate() {
            let boundary = col.entity == FvEntity::Face && m.face_right(FaceIx::new(i)).is_none();
            let gr = r.grade(*v, boundary);
            let k = match gr {
                Grade::Fail => 1,
                Grade::Warn => 2,
                _ => 0,
            };
            let inside = match col.entity {
                FvEntity::Face => sel_faces.contains(&(i as u32)),
                _ => cells.contains(&(i as u32)),
            };
            all[k] += 1;
            if inside {
                sel[k] += 1;
                if v.is_finite() {
                    worst = if matches!(r.sense, sm_quality::Sense::HigherIsWorse) { worst.max(*v) } else { worst.min(*v) };
                }
            }
        }
        println!("{label}|quality {x:?}|whole mesh fail {} warn {}|in the {} entities of the cells (fail {} warn {}) worst {worst:.4e}", all[1], all[2], sel[0] + sel[1] + sel[2], sel[1], sel[2]);
    }
}

fn split_mesh_variant(base: &dyn MeshRead, t: &Topo, bad: &BTreeSet<u32>) {
    let (nv, nf0, nc) = (base.count(MeshEntityKind::Vertex), base.count(MeshEntityKind::Face), base.count(MeshEntityKind::Cell));
    let t0 = std::time::Instant::now();
    let (sm, touched) = build_split(base, bad);
    let new = &sm as &dyn MeshRead;
    let cells: BTreeSet<u32> = (0..nc as u32).filter(|&c| touched[c as usize]).collect();
    println!(
        "SHIFT|split_mesh|built in {:.1} s|vertices {nv} -> {}|faces {nf0} -> {}|cells {nc} -> {}|cells with a split face {}|shapes of those after: {:?}",
        t0.elapsed().as_secs_f64(),
        new.count(MeshEntityKind::Vertex),
        new.count(MeshEntityKind::Face),
        new.count(MeshEntityKind::Cell),
        cells.len(),
        cells.iter().map(|&c| format!("{:?}", new.cell_shape(CellIx::new(c as usize)))).fold(BTreeMap::<String, usize>::new(), |mut a, s| {
            *a.entry(s).or_default() += 1;
            a
        })
    );
    let mut nfaces: BTreeMap<usize, usize> = BTreeMap::new();
    let mut nsplit: BTreeMap<usize, usize> = BTreeMap::new();
    for &c in &cells {
        *nfaces.entry(new.cell_faces(CellIx::new(c as usize)).len()).or_default() += 1;
        let k = base.cell_faces(CellIx::new(c as usize)).iter().filter(|sf| bad.contains(&(sf.face().get() as u32))).count();
        *nsplit.entry(k).or_default() += 1;
    }
    println!("SHIFT|split_mesh|faces per polyhedron {nfaces:?}|split quads per cell {nsplit:?}");
    // The validator, base and split.
    for (name, m) in [("base", base), ("split", new)] {
        let v = validate(m);
        let g = validate_geometry(m, &GeomTol::new());
        println!("SHIFT|split_mesh|{name}|validate {}|validate_geometry {}", code_counts(&v), code_counts(&g));
        for x in v.iter().chain(g.iter()).take(3) {
            println!("SHIFT|split_mesh|{name}|example {}: {}", x.code.as_str(), x.detail.chars().take(200).collect::<String>());
        }
    }
    let nc_faces = nonconformal_faces(new);
    println!("SHIFT|split_mesh|nonconformal_faces: {}|{:?}", nc_faces.len(), nc_faces.iter().take(3).collect::<Vec<_>>());
    // Volumes cell by cell and by owner.
    let vb: Vec<f64> = (0..nc).into_par_iter().map(|c| cell_volume(base, CellIx::new(c))).collect();
    let vn: Vec<f64> = (0..nc).into_par_iter().map(|c| cell_volume(new, CellIx::new(c))).collect();
    let rel: Vec<f64> = (0..nc).map(|c| ((vn[c] - vb[c]) / vb[c]).abs()).collect();
    let (mut worst, mut wc, mut sumrel, mut sumd) = (0.0_f64, 0usize, 0.0, 0.0);
    for &c in &cells {
        let r = rel[c as usize];
        sumrel += r;
        sumd += vn[c as usize] - vb[c as usize];
        if r > worst {
            worst = r;
            wc = c as usize;
        }
    }
    let untouched_max = (0..nc).filter(|&c| !touched[c]).map(|c| rel[c]).fold(0.0, f64::max);
    println!(
        "SHIFT|split_mesh|cell volume change |dV|/V: split cells max {worst:.3e} (cell {wc}) mean {:.3e}|signed sum over them {sumd:.3e}|untouched cells max {untouched_max:.3e}|min volume base {:.3e} split {:.3e}",
        sumrel / cells.len().max(1) as f64,
        vb.iter().cloned().fold(f64::INFINITY, f64::min),
        vn.iter().cloned().fold(f64::INFINITY, f64::min)
    );
    let (mut sb, mut sn): (BTreeMap<u64, f64>, BTreeMap<u64, f64>) = (BTreeMap::new(), BTreeMap::new());
    for c in 0..nc {
        *sb.entry(t.cells[c].1).or_default() += vb[c];
        *sn.entry(new.cell_class(CellIx::new(c)).entity.serial()).or_default() += vn[c];
    }
    let (mut ow, mut ok) = (0.0_f64, 0u64);
    for (k, b) in &sb {
        let r = ((sn[k] - b) / b).abs();
        if r > ow {
            ow = r;
            ok = *k;
        }
    }
    let ct = |s: &BTreeMap<u64, f64>| s.values().sum::<f64>();
    println!("SHIFT|split_mesh|per volume sum, relative change: worst {ow:.3e} (Volume#{ok})|total base {:.12e} split {:.12e}", ct(&sb), ct(&sn));
    // Quality, openfoam profile, base and split, on the same cells.
    grade_profile("SHIFT|split_mesh|base", base, &cells);
    grade_profile("SHIFT|split_mesh|split", new, &cells);
    // Convexity (the sm-rt notion): the polyhedra against the wedges.
    for (name, m) in [("base", base), ("split", new)] {
        let rep = convexity_report(m, RT_PLANARITY_TOL);
        let (mut convex, mut mx) = (0usize, 0.0_f64);
        for &c in &cells {
            let x = cell_convexity(m, CellIx::new(c as usize), RT_PLANARITY_TOL);
            convex += usize::from(x.convex);
            if x.convexity.is_finite() {
                mx = mx.max(x.convexity);
            }
        }
        println!("SHIFT|split_mesh|convexity {name}|whole mesh: cells {} convex {} eligible {} max {:.3e}|the {} split cells: convex {convex} max convexity {mx:.3e}", rep.cells, rep.convex, rep.eligible, rep.max_convexity, cells.len());
    }
}

#[test]
#[ignore]
fn w611_shift() {
    let variants: Vec<String> = std::env::var("SHIFT_VARIANTS").unwrap_or_else(|_| "base,spread,vertical_bottom,lm_xyz,lm_xy,split".into()).split(',').map(str::to_owned).collect();
    let iters: usize = std::env::var("SHIFT_ITERS").ok().and_then(|v| v.parse().ok()).unwrap_or(400);
    let mut s = imported(&mini());
    let v = script(&mut s, &format!("{SIZING}let au = mesh.auto(strategy: \"prism\")\nlet pl = mesh.plan(targets: all volumes)\nlet m = mesh.run(targets: all volumes)\nprint \"mesh\", m.mesh[0]\n{CYL}for f in cyl {{\n  print \"cyl\", f\n}}\n"));
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let id: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().expect("mesh id");
    let cyl: Vec<String> = lines(&out, "cyl").map(str::to_owned).collect();
    s.call(Request::Apply { op: "mesh.preserve_volume".into(), params: json!({"mesh": id.to_string(), "surfaces": cyl}), version: None }).expect("preserve");
    let st = s.workspace().state();
    let entry = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh");
    let ml = st.layer::<ModelLayer>().expect("model");
    let topo = ml.topo();
    let base_host = entry.mesh.clone();
    let (base_co, t) = read(base_host.as_read());
    let mut base_vol: BTreeMap<u64, f64> = BTreeMap::new();
    for c in 0..t.cells.len() {
        *base_vol.entry(t.cells[c].1).or_default() += cell_volume(base_host.as_read(), CellIx::new(c));
    }
    let near: BTreeSet<u64> = NEAR.into_iter().collect();
    let near_cells = t.cells.iter().filter(|c| near.contains(&c.1)).count();
    println!("SHIFT|mesh|cells {}|near volume cells {near_cells}|quads {}", t.cells.len(), t.quads.len());
    let run = |name: &str| variants.iter().any(|v| v == name);

    let apply = |label: &str, new: &BTreeMap<u32, P3>| -> Eval {
        let mut host = base_host.clone_host();
        for (v, p) in new {
            host.set_point(PointIx::new(*v as usize), Point3::new(p[0], p[1], p[2])).expect("set_point");
        }
        evaluate(label, host.as_read(), &base_vol, topo, &t, &base_co)
    };

    if run("base") {
        describe(topo, &base_co, &t, &base_co);
        classify_findings(&base_co, &t);
        {
            let upn = up_edges(&t, &near);
            let (chn, _) = chains(&base_co, &upn);
            let owner_of_node: BTreeMap<u32, u64> = t.cells.iter().flat_map(|(c, o)| c.iter().map(move |n| (*n, *o))).collect();
            let mut per: BTreeMap<u64, (usize, usize, usize, f64)> = BTreeMap::new();
            for c in &chn {
                let e = per.entry(owner_of_node[&c[0]]).or_default();
                e.0 = e.0.max(c.len() - 1);
            }
            for (_, o) in &t.cells {
                if near.contains(o) {
                    per.entry(*o).or_default().1 += 1;
                }
            }
            for (f, l) in &t.quads {
                let x = planarity(&base_co, l);
                let o = t.cells[t.face_cells[*f as usize].0 as usize].1;
                if x > PLANARITY && near.contains(&o) {
                    let e = per.entry(o).or_default();
                    e.2 += 1;
                    e.3 = e.3.max(x);
                }
            }
            for (v, (layers, cells, n, w)) in &per {
                println!("SHIFT|pervolume|Volume#{v}|layers (longest column) {layers}|cells {cells}|findings {n}|worst {w:.3e}");
            }
        }
        evaluate("base", base_host.as_read(), &base_vol, topo, &t, &base_co);
    }

    let up = up_edges(&t, &near);
    let (ch, branched) = chains(&base_co, &up);
    println!("SHIFT|chains|near volumes|{}|branched {branched}|longest {}", ch.len(), ch.iter().map(Vec::len).max().unwrap_or(0));

    // 1. Spread the shift linearly in z over the whole chain between the end nodes.
    for (label, free_only) in [("spread", false), ("spread_free", true)] {
        if !run(label) {
            continue;
        }
        let mut new: BTreeMap<u32, P3> = BTreeMap::new();
        for c in &ch {
            let (a, b) = (base_co[c[0] as usize], base_co[*c.last().unwrap() as usize]);
            if b[2] <= a[2] {
                continue;
            }
            for &n in &c[1..c.len() - 1] {
                if free_only && t.vclass[n as usize].0 != EntityKind::TopoVolume {
                    continue;
                }
                let p = base_co[n as usize];
                let u = (p[2] - a[2]) / (b[2] - a[2]);
                new.insert(n, [a[0] + u * (b[0] - a[0]), a[1] + u * (b[1] - a[1]), p[2]]);
            }
        }
        apply(label, &new);
    }


    // 1b. The spread, refined: every layer of the near volumes cut into r equal sub-layers (the nodes of a chain
    // stay on the straight line between its ends, in z), the measure of every vertical quad of the near
    // volumes recomputed. A computation on the quads, not a new mesh; it is what the sweep would make with r
    // times the layers (h and the shift per layer both fall by r).
    if run("spread_refine") {
        let mut chain_of: BTreeMap<u32, (usize, usize)> = BTreeMap::new();
        for (ci, c) in ch.iter().enumerate() {
            for (k, &n) in c.iter().enumerate() {
                chain_of.insert(n, (ci, k));
            }
        }
        let pos = |ci: usize, z: f64| -> P3 {
            let c = &ch[ci];
            let (a, b) = (base_co[c[0] as usize], base_co[*c.last().unwrap() as usize]);
            let u = if b[2] > a[2] { (z - a[2]) / (b[2] - a[2]) } else { 0.0 };
            [a[0] + u * (b[0] - a[0]), a[1] + u * (b[1] - a[1]), z]
        };
        for r in [1usize, 2, 4, 8, 16, 64, 256, 1024] {
            let (mut worst, mut nbad, mut nq) = (0.0_f64, 0usize, 0usize);
            for (_, l) in &t.quads {
                if l.len() != 4 {
                    continue;
                }
                let Some(cs): Option<Vec<(usize, usize)>> = l.iter().map(|n| chain_of.get(n).copied()).collect() else { continue };
                // Two columns: the four nodes on two chains, consecutive in each.
                let (ca, cb) = (cs[0].0, cs.iter().map(|c| c.0).find(|c| *c != cs[0].0).unwrap_or(cs[0].0));
                if ca == cb || cs.iter().any(|c| c.0 != ca && c.0 != cb) {
                    continue;
                }
                let on = |c: usize| -> Vec<u32> { l.iter().zip(&cs).filter(|(_, k)| k.0 == c).map(|(n, _)| *n).collect() };
                let (na, nb) = (on(ca), on(cb));
                if na.len() != 2 || nb.len() != 2 {
                    continue;
                }
                let z = |n: u32| base_co[n as usize][2];
                let (zlo, zhi) = (z(na[0]).min(z(na[1])), z(na[0]).max(z(na[1])));
                if (z(nb[0]).min(z(nb[1])) - zlo).abs() > 1e-9 || (z(nb[0]).max(z(nb[1])) - zhi).abs() > 1e-9 || zhi - zlo < 1e-9 {
                    continue;
                }
                nq += 1;
                for j in 0..r {
                    let (z0, z1) = (zlo + (zhi - zlo) * j as f64 / r as f64, zlo + (zhi - zlo) * (j + 1) as f64 / r as f64);
                    let q = [pos(ca, z0), pos(cb, z0), pos(cb, z1), pos(ca, z1)];
                    let idx = [0u32, 1, 2, 3];
                    let x = planarity(&q, &idx);
                    worst = worst.max(x);
                    nbad += usize::from(x > PLANARITY);
                }
            }
            println!("SHIFT|spread_refine|sublayers per layer {r}|vertical quads {nq}|sub-quads above 1e-6 {nbad}|worst {worst:.3e}");
        }
    }

    // 3. Both caps agree: the columns of the near volumes become vertical (at the bottom curve, or half way).
    for (label, frac) in [("vertical_bottom", 0.0), ("vertical_mid", 0.5)] {
        if !run(label) {
            continue;
        }
        let mut new: BTreeMap<u32, P3> = BTreeMap::new();
        for c in &ch {
            let (a, b) = (base_co[c[0] as usize], base_co[*c.last().unwrap() as usize]);
            let (x, y) = (a[0] + frac * (b[0] - a[0]), a[1] + frac * (b[1] - a[1]));
            for &n in c.iter() {
                let p = base_co[n as usize];
                new.insert(n, [x, y, p[2]]);
            }
        }
        apply(label, &new);
    }

    // 5. Planarize: the nodes classified in a volume move to make the quads of the near volumes planar.
    if run("planarize") {
        let qs: Vec<&(u32, Vec<u32>)> = t
            .quads
            .iter()
            .filter(|(f, _)| {
                let (a, b) = t.face_cells[*f as usize];
                near.contains(&t.cells[a as usize].1) || b.is_some_and(|b| near.contains(&t.cells[b as usize].1))
            })
            .collect();
        let free = |v: u32| t.vclass[v as usize].0 == EntityKind::TopoVolume;
        let fixed_only = qs.iter().filter(|(_, l)| planarity(&base_co, l) > PLANARITY && !l.iter().any(|&v| free(v))).count();
        let some_free = qs.iter().filter(|(_, l)| planarity(&base_co, l) > PLANARITY && l.iter().any(|&v| free(v))).count();
        println!("SHIFT|planarize|findings in quads of near volumes with no free node {fixed_only}|with a free node {some_free}");
        let mut co = base_co.clone();
        for it in 0..=iters {
            let mut delta: BTreeMap<u32, ([f64; 3], f64)> = BTreeMap::new();
            let mut worst = 0.0_f64;
            let mut n_bad = 0;
            for (_, l) in &qs {
                let x = planarity(&co, l);
                worst = worst.max(x);
                if x <= 1e-12 {
                    continue;
                }
                n_bad += usize::from(x > PLANARITY);
                let n = l.len();
                let mut ap = [0.0; 3];
                for &v in l {
                    for k in 0..3 {
                        ap[k] += co[v as usize][k] / n as f64;
                    }
                }
                let mut area = [0.0; 3];
                for i in 0..n {
                    let c = cross(sub(co[l[i] as usize], ap), sub(co[l[(i + 1) % n] as usize], ap));
                    for k in 0..3 {
                        area[k] += 0.5 * c[k];
                    }
                }
                let len = norm(area);
                let nh = [area[0] / len, area[1] / len, area[2] / len];
                for &v in l.iter() {
                    if !free(v) {
                        continue;
                    }
                    let d = dot(sub(co[v as usize], ap), nh);
                    let e = delta.entry(v).or_default();
                    for k in 0..3 {
                        e.0[k] -= d * nh[k];
                    }
                    e.1 += 1.0;
                }
            }
            if it % 50 == 0 || it == iters {
                println!("SHIFT|planarize|iteration {it}|worst measure {worst:.3e}|quads above 1e-6 {n_bad}");
            }
            if it == iters {
                break;
            }
            for (v, (d, n)) in delta {
                for k in 0..3 {
                    co[v as usize][k] += d[k] / n;
                }
            }
        }
        let new: BTreeMap<u32, P3> = (0..co.len() as u32).filter(|&v| co[v as usize] != base_co[v as usize]).map(|v| (v, co[v as usize])).collect();
        apply("planarize", &new);
    }


    // 5b. Gauss-Newton / damped least squares on the coplanarity of every quad of the near volumes, over the
    // nodes classified in a volume (3 coordinates, or xy only for `lm_xy`).
    for (label, dofs) in [("lm_xyz", 3usize), ("lm_xy", 2usize)] {
        if !run(label) {
            continue;
        }
        let outer: usize = std::env::var("SHIFT_LM_ITERS").ok().and_then(|v| v.parse().ok()).unwrap_or(30);
        let qs: Vec<&Vec<u32>> = t
            .quads
            .iter()
            .filter(|(f, l)| {
                let (a, b) = t.face_cells[*f as usize];
                l.len() == 4 && (near.contains(&t.cells[a as usize].1) || b.is_some_and(|b| near.contains(&t.cells[b as usize].1)))
            })
            .map(|(_, l)| l)
            .collect();
        let free = |v: u32| t.vclass[v as usize].0 == EntityKind::TopoVolume;
        let mut idx: BTreeMap<u32, usize> = BTreeMap::new();
        for l in &qs {
            for &v in l.iter() {
                if free(v) {
                    let n = idx.len();
                    idx.entry(v).or_insert(n);
                }
            }
        }
        let nodes: Vec<u32> = {
            let mut v: Vec<(usize, u32)> = idx.iter().map(|(k, i)| (*i, *k)).collect();
            v.sort();
            v.into_iter().map(|x| x.1).collect()
        };
        println!("SHIFT|{label}|quads {}|free nodes {}|unknowns {}", qs.len(), nodes.len(), nodes.len() * dofs);
        let mut co = base_co.clone();
        for it in 0..=outer {
            // Rows: residual and sparse gradient per quad.
            struct Row {
                r: f64,
                g: [(usize, P3); 4],
                has: [bool; 4],
            }
            let rows: Vec<Row> = qs
                .iter()
                .map(|l| {
                    let p: Vec<P3> = l.iter().map(|&v| co[v as usize]).collect();
                    let (a, b, c) = (sub(p[1], p[0]), sub(p[2], p[0]), sub(p[3], p[0]));
                    let g = dot(a, cross(b, c));
                    let cn = norm(cross(a, b)).max(1e-300);
                    let area = 0.5 * norm(cross(sub(p[2], p[0]), sub(p[3], p[1])));
                    let sc = 0.5 / (cn * area.sqrt().max(1e-150));
                    let d1 = cross(b, c);
                    let d2 = cross(c, a);
                    let d3 = cross(a, b);
                    let d0 = [-(d1[0] + d2[0] + d3[0]), -(d1[1] + d2[1] + d3[1]), -(d1[2] + d2[2] + d3[2])];
                    let gr = [d0, d1, d2, d3];
                    let mut row = Row { r: sc * g, g: [(0, [0.0; 3]); 4], has: [false; 4] };
                    for k in 0..4 {
                        if let Some(&i) = idx.get(&l[k]) {
                            row.g[k] = (i, [sc * gr[k][0], sc * gr[k][1], if dofs == 3 { sc * gr[k][2] } else { 0.0 }]);
                            row.has[k] = true;
                        }
                    }
                    row
                })
                .collect();
            let worst = qs.iter().map(|l| planarity(&co, l)).fold(0.0, f64::max);
            let nb = qs.iter().filter(|l| planarity(&co, l) > PLANARITY).count();
            if it % 5 == 0 || it == outer {
                println!("SHIFT|{label}|iteration {it}|worst measure {worst:.3e}|quads above 1e-6 {nb}");
            }
            if it == outer || nb == 0 {
                break;
            }
            let n = nodes.len();
            let mut rhs = vec![[0.0f64; 3]; n];
            let mut diag = vec![0.0f64; n];
            for row in &rows {
                for k in 0..4 {
                    if row.has[k] {
                        let (i, g) = row.g[k];
                        for c in 0..3 {
                            rhs[i][c] -= g[c] * row.r;
                        }
                        diag[i] += dot(g, g);
                    }
                }
            }
            let lam = 1e-3 * diag.iter().sum::<f64>() / n as f64;
            let apply_a = |v: &Vec<[f64; 3]>| -> Vec<[f64; 3]> {
                let mut out: Vec<[f64; 3]> = v.iter().map(|x| [lam * x[0], lam * x[1], lam * x[2]]).collect();
                for row in &rows {
                    let mut jv = 0.0;
                    for k in 0..4 {
                        if row.has[k] {
                            let (i, g) = row.g[k];
                            jv += dot(g, v[i]);
                        }
                    }
                    for k in 0..4 {
                        if row.has[k] {
                            let (i, g) = row.g[k];
                            for c in 0..3 {
                                out[i][c] += g[c] * jv;
                            }
                        }
                    }
                }
                out
            };
            let mut x = vec![[0.0f64; 3]; n];
            let mut r = rhs.clone();
            let mut pdir = r.clone();
            let dotv = |a: &Vec<[f64; 3]>, b: &Vec<[f64; 3]>| a.iter().zip(b).map(|(p, q)| dot(*p, *q)).sum::<f64>();
            let mut rr = dotv(&r, &r);
            for _ in 0..300 {
                if rr < 1e-40 {
                    break;
                }
                let ap = apply_a(&pdir);
                let alpha = rr / dotv(&pdir, &ap).max(1e-300);
                for i in 0..n {
                    for c in 0..3 {
                        x[i][c] += alpha * pdir[i][c];
                        r[i][c] -= alpha * ap[i][c];
                    }
                }
                let rr2 = dotv(&r, &r);
                let beta = rr2 / rr;
                rr = rr2;
                for i in 0..n {
                    for c in 0..3 {
                        pdir[i][c] = r[i][c] + beta * pdir[i][c];
                    }
                }
            }
            for (i, &v) in nodes.iter().enumerate() {
                for c in 0..3 {
                    co[v as usize][c] += x[i][c];
                }
            }
        }
        let new: BTreeMap<u32, P3> = (0..co.len() as u32).filter(|&v| co[v as usize] != base_co[v as usize]).map(|v| (v, co[v as usize])).collect();
        apply(label, &new);
    }

    // 2a. The split built: a mesh with the non-planar quads cut in two triangles, validated.
    if run("split_mesh") {
        let bad: BTreeSet<u32> = t.quads.iter().filter(|(_, l)| planarity(&base_co, l) > PLANARITY).map(|(f, _)| *f).collect();
        split_mesh_variant(base_host.as_read(), &t, &bad);
    }

    // 2. Split the quads that are not planar into two triangles: no geometry moves; count what changes.
    if run("split") {
        let bad: BTreeSet<u32> = t.quads.iter().filter(|(_, l)| planarity(&base_co, l) > PLANARITY).map(|(f, _)| *f).collect();
        let mut hit: BTreeSet<u32> = BTreeSet::new();
        for f in &bad {
            let (a, b) = t.face_cells[*f as usize];
            hit.insert(a);
            if let Some(b) = b {
                hit.insert(b);
            }
        }
        let outside = hit.iter().filter(|&&c| !near.contains(&t.cells[c as usize].1)).count();
        let mut own: BTreeMap<u64, usize> = BTreeMap::new();
        for &c in &hit {
            *own.entry(t.cells[c as usize].1).or_default() += 1;
        }
        println!(
            "SHIFT|split|faces to split {}|triangles made {}|cells with a split face {} (wedges that become polyhedra)|of them outside the 18 near volumes {outside}|owners {}",
            bad.len(),
            2 * bad.len(),
            hit.len(),
            own.len()
        );
        // The same cells as 3 tets each, diagonals by the lowest global vertex index (Dompierre et al.).
        let mut qmin = f64::INFINITY;
        let (mut nneg, mut ntet, mut qsum) = (0usize, 0usize, 0.0);
        for &c in &hit {
            let w = &t.cells[c as usize].0;
            if w.len() != 6 {
                continue;
            }
            let (mut b, mut tp) = ([w[0], w[1], w[2]], [w[3], w[4], w[5]]);
            let vmin = *w.iter().min().unwrap();
            if tp.contains(&vmin) {
                std::mem::swap(&mut b, &mut tp);
            }
            let k = b.iter().position(|&x| x == vmin).unwrap();
            let (b, tp) = ([b[k], b[(k + 1) % 3], b[(k + 2) % 3]], [tp[k], tp[(k + 1) % 3], tp[(k + 2) % 3]]);
            let q12_diag_15 = {
                let m = [b[1], b[2], tp[2], tp[1]].into_iter().min().unwrap();
                m == b[1] || m == tp[2]
            };
            let tets: [[u32; 4]; 3] = if q12_diag_15 {
                [[b[0], b[1], b[2], tp[2]], [b[0], b[1], tp[2], tp[1]], [b[0], tp[1], tp[2], tp[0]]]
            } else {
                [[b[0], b[1], b[2], tp[1]], [b[0], b[2], tp[1], tp[2]], [b[0], tp[1], tp[2], tp[0]]]
            };
            for tt in tets {
                let p: Vec<P3> = tt.iter().map(|&v| base_co[v as usize]).collect();
                let v6 = dot(cross(sub(p[1], p[0]), sub(p[2], p[0])), sub(p[3], p[0])).abs();
                let signed = dot(cross(sub(p[1], p[0]), sub(p[2], p[0])), sub(p[3], p[0]));
                if signed == 0.0 {
                    nneg += 1;
                }
                let mut e2 = 0.0;
                for i in 0..4 {
                    for j in i + 1..4 {
                        let d = sub(p[i], p[j]);
                        e2 += dot(d, d);
                    }
                }
                // Joe-Liu: 12 (3V)^(2/3) / sum e^2, with V = v6 / 6.
                let q = 12.0 * (v6 / 2.0).powf(2.0 / 3.0) / e2;
                qmin = qmin.min(q);
                qsum += q;
                ntet += 1;
            }
        }
        println!("SHIFT|split|as tets: {ntet} tets from {} cells|degenerate {nneg}|Joe-Liu quality min {qmin:.3e} mean {:.3e} (1 regular)", hit.len(), qsum / ntet.max(1) as f64);
    }
    let _ = Eval::default_unused;
}

impl Eval {
    fn default_unused() {}
}
