//! W6-11 SHIFT, option 4 (heal the CAD) on ONE stack of the mini BEAVRS fixture. Not part of the
//! suite: `run.sh` copies it to `crates/sm-mesher/tests/it/w611heal.rs`.
//!
//! What it does, in one process, on the public fixture `ref_beavrs_mini3x3`:
//! 1. reads the two caps of one near volume (`HEAL_VOLUME`, default 401) from the model and prints their
//!    cuts (edges shared by the two faces of a cap) and the offset between the cut lines of the two caps;
//! 2. makes a second model in which that volume is cut by planes through the lines of one cap
//!    (`HEAL_FROM` = `lower` or `upper`) with `model.webcut_plane`, then `model.imprint` and `model.merge`
//!    on every body (the same three steps as `docs/design/w6/face-sets.md` section 10 asks for);
//! 3. meshes the column of volumes over the same pin cell (every volume whose box lies in the box of the
//!    volume in x and y) in the model as it is and in the healed model, with the pipeline of the BEAVRS
//!    runs (`mesh.auto prism`, `mesh.run`, `mesh.preserve_volume` on the cylinders);
//! 4. prints rows `HEAL|...`: planarity findings at 1e-6, the smallest angle of the horizontal triangles,
//!    cells, the openfoam profile on the pieces, volumes against the CAD, conformity, and how many other
//!    volumes of the model gained an edge on a cap.
//!
//! A refusal by the planner or by an op is a result and is printed with its message. Environment:
//! `HEAL_VOLUME`, `HEAL_FROM`, `HEAL_TOL` (replaces the `tol` of the thickness sizing, default as in the
//! BEAVRS runs), `HEAL_MESH` (`0` to skip the meshing and print the topology only), `HEAL_REG` (`1`: the booleans regularize, which is the default of the ops; without it `regularize: false` is passed), `HEAL_STRATEGY` (default `prism`).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use sm_core::{EntityId, EntityKind};
use sm_geom_api::{CurveDef, SurfaceDef};
use sm_layer_api::{MeshLayer, ModelLayer};
use sm_mesh_api::{CellIx, FaceIx, MeshEntityKind, MeshRead, cell_volume};
use sm_protocol::{Endpoint, Request};
use sm_server::Server;
use sm_topo_api::{Carrier, Dim, TopologyView, TopologyViewExt};

use crate::beavrs_sweep::{SIZING, lines, mini, nonconformal_faces};
use crate::planar_move::{PLANARITY, findings};
use crate::prism::imported;

type P3 = [f64; 3];

/// The script of the BEAVRS runs that lists the cylinder faces.
const CYL: &str = "for f in all faces {\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {\n    print \"cyl\", f\n  }\n}\n";

fn try_script(s: &mut Server, text: &str) -> Result<String, String> {
    match s.call(Request::ScriptRun { text: text.into(), path: None, includes: Default::default() }) {
        Ok(v) => Ok(v["output"].as_str().unwrap_or_default().to_owned()),
        Err(e) => Err(format!("{e} {}", e.data["rendered"].as_str().unwrap_or(""))),
    }
}

#[derive(Clone, Debug)]
struct VolBox {
    lo: P3,
    hi: P3,
    volume: f64,
}

fn volume_boxes(s: &mut Server) -> BTreeMap<EntityId, VolBox> {
    let out = try_script(
        s,
        "for v in all volumes {\n  let m = model.measure(entity: v)\n  print \"vb\", v, m.bbox.lo[0], m.bbox.lo[1], m.bbox.lo[2], m.bbox.hi[0], m.bbox.hi[1], m.bbox.hi[2], m.volume\n}\n",
    )
    .expect("measure");
    let mut r = BTreeMap::new();
    for l in lines(&out, "vb") {
        let w: Vec<&str> = l.split_whitespace().collect();
        let n: Vec<f64> = w[1..].iter().map(|x| x.parse().expect("number")).collect();
        r.insert(w[0].parse::<EntityId>().expect("id"), VolBox { lo: [n[0], n[1], n[2]], hi: [n[3], n[4], n[5]], volume: n[6] });
    }
    r
}

/// A cap of a volume: z, faces, the cuts (edges shared by two faces of the cap) as axis-aligned lines `(axis, value)`.
struct Cap {
    z: f64,
    faces: Vec<EntityId>,
    cuts: Vec<(usize, f64)>,
}

fn point_of(t: &dyn TopologyView, v: EntityId) -> Option<[f64; 3]> {
    match t.carrier(v) {
        Carrier::Point(p) => Some([p.x, p.y, p.z]),
        _ => None,
    }
}

fn caps_of(s: &Server, vol: EntityId, print: Option<&str>) -> Vec<Cap> {
    let st = s.workspace().state();
    let ml = st.layer::<ModelLayer>().expect("model");
    let t = ml.topo();
    let mut by_z: BTreeMap<i64, (f64, Vec<EntityId>)> = BTreeMap::new();
    for &f in t.volume_faces(vol) {
        if let Carrier::Surface(sc) = t.carrier(f) {
            if let Some(SurfaceDef::Plane(p)) = t.shapes().surface_def(sc.surface) {
                if p.frame.z.z.abs() > 0.999999 {
                    by_z.entry((p.frame.origin.z * 1e6).round() as i64).or_insert((p.frame.origin.z, Vec::new())).1.push(f);
                }
            }
        }
    }
    let mut caps = Vec::new();
    for (z, faces) in by_z.into_values() {
        let mut count: BTreeMap<EntityId, usize> = BTreeMap::new();
        for &f in &faces {
            for &e in t.face_edges(f) {
                *count.entry(e).or_default() += 1;
            }
        }
        let mut cuts: BTreeMap<(usize, i64), f64> = BTreeMap::new();
        for (e, n) in &count {
            let kind = match t.carrier(*e) {
                Carrier::Curve(cc) => match t.shapes().curve_def(cc.curve) {
                    Some(CurveDef::Line(_)) => "line",
                    Some(CurveDef::Circle(_)) => "circle",
                    _ => "other",
                },
                _ => "?",
            };
            let ends = t.edge_ends(*e).and_then(|(a, b)| Some((point_of(t, a)?, point_of(t, b)?)));
            if let Some(tag) = print {
                println!(
                    "HEAL|{tag}|cap z {z}|{e}|{}|{kind}|{}",
                    if *n >= 2 { "CUT (two faces of the cap)" } else { "boundary of the cap" },
                    ends.map(|(p, q)| format!("({:.6},{:.6}) - ({:.6},{:.6})", p[0], p[1], q[0], q[1])).unwrap_or_default()
                );
            }
            if *n >= 2 && kind == "line" {
                if let Some((p, q)) = ends {
                    for axis in 0..2 {
                        if (p[axis] - q[axis]).abs() < 1e-9 {
                            cuts.insert((axis, (p[axis] * 1e9).round() as i64), p[axis]);
                        }
                    }
                }
            }
        }
        caps.push(Cap { z, faces, cuts: cuts.into_iter().map(|((a, _), v)| (a, v)).collect() });
    }
    caps
}

/// Per volume: faces, and the edges over its horizontal faces.
fn signature(s: &Server) -> BTreeMap<EntityId, (usize, usize)> {
    let st = s.workspace().state();
    let ml = st.layer::<ModelLayer>().expect("model");
    let t = ml.topo();
    let mut r = BTreeMap::new();
    for &v in t.cells(Dim::Volume) {
        let mut nf = 0;
        let mut ne = 0;
        for &f in t.volume_faces(v) {
            nf += 1;
            if let Carrier::Surface(sc) = t.carrier(f) {
                if let Some(SurfaceDef::Plane(p)) = t.shapes().surface_def(sc.surface) {
                    if p.frame.z.z.abs() > 0.999999 {
                        ne += t.face_edges(f).len();
                    }
                }
            }
        }
        r.insert(v, (nf, ne));
    }
    r
}

fn face_set(s: &Server, vols: &[EntityId]) -> BTreeSet<EntityId> {
    let st = s.workspace().state();
    let ml = st.layer::<ModelLayer>().expect("model");
    let t = ml.topo();
    vols.iter().flat_map(|&v| t.volume_faces(v).iter().copied()).collect()
}

fn names(v: &[EntityId]) -> String {
    v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ")
}

/// Cut `pieces` by the plane `axis = value`; the pieces that straddle it are replaced by what the cut makes.
fn cut(s: &mut Server, pieces: &mut BTreeMap<EntityId, VolBox>, axis: usize, value: f64) -> Result<(), String> {
    let hit: Vec<EntityId> = pieces.iter().filter(|(_, b)| b.lo[axis] < value - 1e-7 && b.hi[axis] > value + 1e-7).map(|(k, _)| *k).collect();
    if hit.is_empty() {
        println!("HEAL|cut|axis {axis} value {value:.6}|no piece straddles it");
        return Ok(());
    }
    let (o, n) = if axis == 0 { (format!("[{value:.12}, 0.0, 0.0]"), "[1.0, 0.0, 0.0]") } else { (format!("[0.0, {value:.12}, 0.0]"), "[0.0, 1.0, 0.0]") };
    let text = format!(
        "let c = model.webcut_plane(targets: [{}], plane: {{origin: {o}, normal: {n}}})\nfor v in c.volumes {{\n  let m = model.measure(entity: v)\n  print \"piece\", v, m.bbox.lo[0], m.bbox.lo[1], m.bbox.lo[2], m.bbox.hi[0], m.bbox.hi[1], m.bbox.hi[2], m.volume\n}}\n",
        names(&hit)
    );
    let out = try_script(s, &text)?;
    for h in &hit {
        pieces.remove(h);
    }
    let mut made = 0;
    for l in lines(&out, "piece") {
        let w: Vec<&str> = l.split_whitespace().collect();
        let n: Vec<f64> = w[1..].iter().map(|x| x.parse().expect("number")).collect();
        pieces.insert(w[0].parse().expect("id"), VolBox { lo: [n[0], n[1], n[2]], hi: [n[3], n[4], n[5]], volume: n[6] });
        made += 1;
    }
    println!("HEAL|cut|axis {axis} value {value:.6}|cut {} piece(s) into {made}", hit.len());
    Ok(())
}

fn min_angle(co: &[P3], l: &[sm_mesh_api::VertexIx]) -> f64 {
    let p: Vec<P3> = l.iter().map(|v| co[v.get()]).collect();
    let mut m = f64::INFINITY;
    for i in 0..3 {
        let (a, b, c) = (p[i], p[(i + 1) % 3], p[(i + 2) % 3]);
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let w = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let cr = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
        let sin = (cr[0] * cr[0] + cr[1] * cr[1] + cr[2] * cr[2]).sqrt();
        let cos = u[0] * w[0] + u[1] * w[1] + u[2] * w[2];
        m = m.min(sin.atan2(cos).to_degrees());
    }
    m
}

/// Mesh `stack` as the BEAVRS runs do and print what the mesh says; `focus` are the volumes the numbers are about.
fn mesh_stack(s: &mut Server, label: &str, stack: &[EntityId], focus: &BTreeSet<EntityId>, cad: &BTreeMap<EntityId, VolBox>, sizing: &str) {
    let t0 = std::time::Instant::now();
    let list = names(stack);
    let strategy = std::env::var("HEAL_STRATEGY").unwrap_or_else(|_| "prism".into());
    let text = format!(
        "{sizing}let sel = [{list}]\nlet au = mesh.auto(strategy: \"{strategy}\", targets: sel)\nlet pl = mesh.plan(targets: sel)\nprint \"plan\", pl.status\nif pl.status == \"infeasible\" {{\n  print \"why\", pl.failure.message\n}}\nlet m = mesh.run(targets: sel)\nprint \"mesh\", m.mesh[0]\nlet val = mesh.validate(mesh: m.mesh[0])\nprint \"valid\", val.valid, val.total\nprint \"valid_codes\", val.by_code\n{CYL}"
    );
    let out = match try_script(s, &text) {
        Ok(o) => o,
        Err(e) => {
            println!("HEAL|{label}|mesh REFUSED|{}", e.chars().take(1200).collect::<String>().replace('\n', " / "));
            // Name the face the planner talks about.
            if let Some(n) = e.split("Surface(Face#").nth(1).and_then(|r| r.split(')').next()).and_then(|r| r.parse::<u64>().ok()) {
                let t = format!("let fm = model.measure(entity: TopoFace#{n})\nprint \"fm\", fm.bbox.lo[0], fm.bbox.lo[1], fm.bbox.lo[2], fm.bbox.hi[0], fm.bbox.hi[1], fm.bbox.hi[2], fm.area\n");
                println!("HEAL|{label}|TopoFace#{n} (x y z lo, x y z hi, area)|{}", try_script(s, &t).map(|o| lines(&o, "fm").next().unwrap_or("").to_owned()).unwrap_or_else(|e| e));
                let owners: Vec<String> = {
                    let st = s.workspace().state();
                    let ml = st.layer::<ModelLayer>().expect("model");
                    let t = ml.topo();
                    let f = EntityId::new(EntityKind::TopoFace, n).expect("id");
                    t.coboundary(f).iter().map(|i| i.cell.to_string()).collect()
                };
                println!("HEAL|{label}|TopoFace#{n} is a face of {owners:?}");
            }
            return;
        }
    };
    for k in ["plan", "why", "valid", "valid_codes"] {
        for l in lines(&out, k) {
            println!("HEAL|{label}|{k}|{}", l.chars().take(600).collect::<String>());
        }
    }
    let Some(id) = lines(&out, "mesh").next().and_then(|x| x.parse::<EntityId>().ok()) else {
        println!("HEAL|{label}|no mesh was made|{}", out.chars().take(600).collect::<String>().replace('\n', " / "));
        return;
    };
    let faces = face_set(s, stack);
    let cyl: Vec<String> = lines(&out, "cyl").filter(|x| x.parse::<EntityId>().is_ok_and(|f| faces.contains(&f))).map(str::to_owned).collect();
    if let Err(e) = s.call(Request::Apply { op: "mesh.preserve_volume".into(), params: serde_json::json!({"mesh": id.to_string(), "surfaces": cyl}), version: None }) {
        println!("HEAL|{label}|preserve_volume failed|{e}");
    }
    let st = s.workspace().state();
    let entry = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh");
    let m: &dyn MeshRead = entry.mesh();
    let (nc, nf) = (m.count(MeshEntityKind::Cell), m.count(MeshEntityKind::Face));
    let co = m.coords();
    let pts: Vec<P3> = (0..co.len()).map(|i| [co.x[i], co.y[i], co.z[i]]).collect();
    let owner = |c: CellIx| m.cell_class(c).entity;
    let mut per: BTreeMap<EntityId, usize> = BTreeMap::new();
    let mut vol: BTreeMap<EntityId, f64> = BTreeMap::new();
    let mut shapes: BTreeMap<String, usize> = BTreeMap::new();
    for c in 0..nc {
        let ci = CellIx::new(c);
        *per.entry(owner(ci)).or_default() += 1;
        *vol.entry(owner(ci)).or_default() += cell_volume(m, ci);
        *shapes.entry(format!("{:?}", m.cell_shape(ci))).or_default() += 1;
    }
    let fo = findings(m, PLANARITY);
    let worst = fo.iter().map(|x| x.1).fold(0.0, f64::max);
    let in_focus = |f: u32| {
        let (a, b) = m.face_cells(FaceIx::new(f as usize));
        focus.contains(&owner(a)) || b.is_some_and(|b| focus.contains(&owner(b)))
    };
    let nfocus = fo.iter().filter(|(f, _)| in_focus(*f)).count();
    println!(
        "HEAL|{label}|meshed in {:.1} s|volumes {}|cells {nc}|faces {nf}|shapes {shapes:?}|planarity findings after the move {} (worst {worst:.3e}), of them on faces of the focus volumes {nfocus}",
        t0.elapsed().as_secs_f64(),
        per.len(),
        fo.len()
    );
    // Horizontal triangles: smallest angle, overall and on the focus volumes.
    let (mut all_min, mut foc_min) = (f64::INFINITY, f64::INFINITY);
    let (mut foc_tri, mut foc_lt5, mut foc_lt1, mut all_lt1) = (0usize, 0usize, 0usize, 0usize);
    for f in 0..nf {
        let fi = FaceIx::new(f);
        let l = m.face_vertices(fi);
        if l.len() != 3 || !(pts[l[0].get()][2] == pts[l[1].get()][2] && pts[l[1].get()][2] == pts[l[2].get()][2]) {
            continue;
        }
        let a = min_angle(&pts, l);
        all_min = all_min.min(a);
        all_lt1 += usize::from(a < 1.0);
        if in_focus(f as u32) {
            foc_tri += 1;
            foc_min = foc_min.min(a);
            foc_lt5 += usize::from(a < 5.0);
            foc_lt1 += usize::from(a < 1.0);
        }
    }
    println!("HEAL|{label}|horizontal triangles|smallest angle: stack {all_min:.3} deg, focus volumes {foc_min:.3} deg|focus triangles {foc_tri}, below 5 deg {foc_lt5}, below 1 deg {foc_lt1}|stack below 1 deg {all_lt1}");
    // The focus volumes: cells and volume against the CAD.
    let (mut worst_v, mut worst_id) = (0.0_f64, None);
    for (k, v) in &vol {
        if let Some(b) = cad.get(k) {
            let r = ((v - b.volume) / b.volume).abs();
            if r > worst_v {
                worst_v = r;
                worst_id = Some(*k);
            }
        }
    }
    let foc_cells: usize = focus.iter().map(|k| per.get(k).copied().unwrap_or(0)).sum();
    let foc_vol: f64 = focus.iter().map(|k| vol.get(k).copied().unwrap_or(0.0)).sum();
    let foc_cad: f64 = focus.iter().map(|k| cad.get(k).map_or(0.0, |b| b.volume)).sum();
    println!(
        "HEAL|{label}|focus volumes {}|cells {foc_cells}|mesh volume {foc_vol:.9}|CAD volume {foc_cad:.9}|relative {:.3e}|worst volume of the stack against its CAD volume {worst_v:.3e} ({})",
        focus.len(),
        (foc_vol - foc_cad).abs() / foc_cad.max(1e-300),
        worst_id.map(|x| x.to_string()).unwrap_or_default()
    );
    println!("HEAL|{label}|cells per volume|{}", per.iter().map(|(k, n)| format!("{k}:{n}")).collect::<Vec<_>>().join(" "));
    let nc_faces = nonconformal_faces(m);
    println!("HEAL|{label}|nonconformal_faces {}|{:?}", nc_faces.len(), nc_faces.iter().take(3).collect::<Vec<_>>());
    let cells: BTreeSet<u32> = (0..nc as u32).filter(|&c| focus.contains(&owner(CellIx::new(c as usize)))).collect();
    crate::w611shift::grade_profile(&format!("HEAL|{label}"), m, &cells);
}

/// The cap faces of `vols`, each meshed alone by trimesh with the sizing of the BEAVRS runs: triangles per
/// face and the smallest angle, so the in-plane cost of a cut can be read without a sweep.
fn mesh_caps(s: &mut Server, label: &str, vols: &[EntityId], sizing: &str) {
    let mut faces: Vec<EntityId> = Vec::new();
    for v in vols {
        for c in caps_of(s, *v, None) {
            faces.extend(c.faces);
        }
    }
    faces.sort();
    faces.dedup();
    let text = format!("{sizing}let sel = [{}]\nmesh.scheme(targets: sel, scheme: \"trimesh\")\nlet m = mesh.run(targets: sel)\nprint \"mesh\", m.mesh[0]\n", names(&faces));
    let out = match try_script(s, &text) {
        Ok(o) => o,
        Err(e) => {
            println!("HEAL|{label}|cap faces REFUSED|{}", e.chars().take(900).collect::<String>().replace('\n', " / "));
            return;
        }
    };
    let Some(id) = lines(&out, "mesh").next().and_then(|x| x.parse::<EntityId>().ok()) else {
        println!("HEAL|{label}|cap faces: no mesh|{}", out.chars().take(300).collect::<String>());
        return;
    };
    let st = s.workspace().state();
    let m: &dyn MeshRead = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
    let co = m.coords();
    let pts: Vec<P3> = (0..co.len()).map(|i| [co.x[i], co.y[i], co.z[i]]).collect();
    let mut per: BTreeMap<EntityId, (usize, f64, usize)> = BTreeMap::new();
    for c in 0..m.count(MeshEntityKind::Cell) {
        let ci = CellIx::new(c);
        let Some(cs) = m.cell_corners(ci) else { continue };
        if cs.len() != 3 {
            continue;
        }
        let a = min_angle(&pts, cs);
        let e = per.entry(m.cell_class(ci).entity).or_insert((0, f64::INFINITY, 0));
        e.0 += 1;
        e.1 = e.1.min(a);
        e.2 += usize::from(a < 5.0);
    }
    let total: usize = per.values().map(|x| x.0).sum();
    let amin = per.values().map(|x| x.1).fold(f64::INFINITY, f64::min);
    println!("HEAL|{label}|cap faces {}|triangles {total}|smallest angle {amin:.3} deg|below 5 deg {}", faces.len(), per.values().map(|x| x.2).sum::<usize>());
    for (f, (n, a, k)) in &per {
        println!("HEAL|{label}|face {f}|triangles {n}|smallest angle {a:.3}|below 5 deg {k}");
    }
    let _ = st;
    drop(per);
}

/// The healed model on a fresh server, without any print: brick tool, imprint, merge (same steps as in the test).
fn heal_quiet(v: EntityId, b: &VolBox, cap: &Cap) -> Result<Server, String> {
    let mut s = imported(&mini());
    let ext = |axis: usize| {
        let xs: Vec<f64> = cap.cuts.iter().filter(|c| c.0 == axis).map(|c| c.1).collect();
        (xs.iter().cloned().fold(f64::INFINITY, f64::min), xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max))
    };
    let ((xl, xh), (yl, yh)) = (ext(0), ext(1));
    let body = {
        let st = s.workspace().state();
        let ml = st.layer::<ModelLayer>().expect("model");
        ml.topo().coboundary(v).iter().map(|i| i.cell).find(|c| c.kind() == EntityKind::TopoBody).expect("body")
    };
    let (zc, zh) = ((b.lo[2] + b.hi[2]) / 2.0, b.hi[2] - b.lo[2] + 20.0);
    let reg = if std::env::var("HEAL_REG").map_or(true, |v| v == "0") { ", regularize: false" } else { "" };
    try_script(
        &mut s,
        &format!(
            "let br = model.create_brick(x: {:.12}, y: {:.12}, z: {zh:.6}, center: [{:.12}, {:.12}, {zc:.6}])\nlet inner = model.intersect(bodies: [{body}, br.body], keep: true{reg})\nlet ring = model.subtract(targets: [{body}], tools: [br.body]{reg})\nmodel.imprint(bodies: all bodies)\nmodel.merge()\nprint \"done\", 1\n",
            xh - xl,
            yh - yl,
            (xh + xl) / 2.0,
            (yh + yl) / 2.0
        ),
    )?;
    Ok(s)
}

#[test]
#[ignore]
fn w611_heal() {
    let vol: u64 = std::env::var("HEAL_VOLUME").ok().and_then(|v| v.parse().ok()).unwrap_or(401);
    let from_lower = std::env::var("HEAL_FROM").map(|v| v != "upper").unwrap_or(true);
    let sizing = match std::env::var("HEAL_TOL") {
        Ok(t) => SIZING.replace("0.00035", &t),
        Err(_) => SIZING.to_owned(),
    };
    let do_mesh = std::env::var("HEAL_MESH").map(|v| v != "0").unwrap_or(true);
    let v = EntityId::new(EntityKind::TopoVolume, vol).expect("id");

    let mut s0 = imported(&mini());
    let boxes0 = volume_boxes(&mut s0);
    let b = boxes0.get(&v).expect("volume").clone();
    println!("HEAL|volume {v}|box {:?} - {:?}|volume {:.9}|volumes in the model {}", b.lo, b.hi, b.volume, boxes0.len());
    let mut caps = caps_of(&s0, v, Some("original"));
    caps.sort_by(|a, c| a.z.total_cmp(&c.z));
    println!("HEAL|caps|{}", caps.iter().map(|c| format!("z {} faces {} cut lines {:?}", c.z, c.faces.len(), c.cuts)).collect::<Vec<_>>().join(" ; "));
    let (lo, up) = (caps.first().expect("lower cap"), caps.last().expect("upper cap"));
    for &(axis, x) in &lo.cuts {
        let near = up.cuts.iter().filter(|(a, _)| *a == axis).map(|(_, y)| y - x).min_by(|p, q| p.abs().total_cmp(&q.abs()));
        println!("HEAL|cut line of the lower cap|axis {axis} value {x:.9}|nearest line of the upper cap is at {:+.3e}", near.unwrap_or(f64::NAN));
    }

    // The column of volumes over the pin cell.
    let column = |bx: &BTreeMap<EntityId, VolBox>| -> Vec<EntityId> {
        bx.iter()
            .filter(|(_, c)| c.lo[0] >= b.lo[0] - 1e-6 && c.hi[0] <= b.hi[0] + 1e-6 && c.lo[1] >= b.lo[1] - 1e-6 && c.hi[1] <= b.hi[1] + 1e-6)
            .map(|(k, _)| *k)
            .collect()
    };
    let col0 = column(&boxes0);
    println!("HEAL|column over the pin cell|{} volumes, z {:.3} to {:.3}", col0.len(), col0.iter().map(|k| boxes0[k].lo[2]).fold(f64::INFINITY, f64::min), col0.iter().map(|k| boxes0[k].hi[2]).fold(f64::NEG_INFINITY, f64::max));

    // The healed model. First the plane tools (one cut per line of the cap): reported, on a scratch model.
    let cap = if from_lower { lo } else { up };
    {
        let mut s2 = imported(&mini());
        let mut pieces: BTreeMap<EntityId, VolBox> = BTreeMap::from([(v, b.clone())]);
        for &(axis, x) in &cap.cuts {
            match cut(&mut s2, &mut pieces, axis, x) {
                Ok(()) => {}
                Err(e) => {
                    println!("HEAL|plane tool|axis {axis} value {x:.6}|REFUSED|{}", e.chars().take(500).collect::<String>().replace('\n', " / "));
                    break;
                }
            }
        }
    }
    // Then the body tool: a brick on the rectangle of the cap's cuts; the volume is cut into what is inside
    // (intersect, inputs kept) and what is outside (subtract).
    let mut s1 = imported(&mini());
    let sig0 = signature(&s1);
    let xs: Vec<f64> = cap.cuts.iter().filter(|c| c.0 == 0).map(|c| c.1).collect();
    let ys: Vec<f64> = cap.cuts.iter().filter(|c| c.0 == 1).map(|c| c.1).collect();
    let (xl, xh) = (xs.iter().cloned().fold(f64::INFINITY, f64::min), xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
    let (yl, yh) = (ys.iter().cloned().fold(f64::INFINITY, f64::min), ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
    let body = {
        let st = s1.workspace().state();
        let ml = st.layer::<ModelLayer>().expect("model");
        let t = ml.topo();
        let body = t.coboundary(v).iter().map(|i| i.cell).find(|c| c.kind() == EntityKind::TopoBody).expect("body");
        let nvol = t.boundary(body).len();
        println!("HEAL|body of {v} is {body}|its boundary has {nvol} entries");
        body
    };
    let (zc, zh) = ((b.lo[2] + b.hi[2]) / 2.0, b.hi[2] - b.lo[2] + 20.0);
    println!("HEAL|brick tool|x {xl:.6}..{xh:.6} y {yl:.6}..{yh:.6}|z centre {zc} height {zh}");
    let t1 = std::time::Instant::now();
    let text = format!(
        "let br = model.create_brick(x: {:.12}, y: {:.12}, z: {zh:.6}, center: [{:.12}, {:.12}, {zc:.6}])\nlet inner = model.intersect(bodies: [{body}, br.body], keep: true{reg})\nlet ring = model.subtract(targets: [{body}], tools: [br.body]{reg})\nprint \"done\", 1\n",
        xh - xl,
        yh - yl,
        (xh + xl) / 2.0,
        (yh + yl) / 2.0,
        reg = if std::env::var("HEAL_REG").map_or(true, |v| v == "0") { ", regularize: false" } else { "" }
    );
    let mut cut_ok = true;
    if let Err(e) = try_script(&mut s1, &text) {
        println!("HEAL|brick tool|REFUSED|{}", e.chars().take(900).collect::<String>().replace('\n', " / "));
        cut_ok = false;
    }
    println!("HEAL|brick tool|cut in {:.1} s", t1.elapsed().as_secs_f64());
    let mid = volume_boxes(&mut s1);
    let pieces: BTreeMap<EntityId, VolBox> = mid.iter().filter(|(k, _)| !boxes0.contains_key(k) || **k == v).map(|(k, x)| (*k, x.clone())).collect();
    for (k, p) in &pieces {
        println!("HEAL|piece {k}|box {:?} - {:?}|volume {:.9}", p.lo, p.hi, p.volume);
    }
    let psum: f64 = pieces.values().map(|p| p.volume).sum();
    println!("HEAL|pieces {}|volume of the pieces {psum:.12} against the volume {:.12} (relative {:.3e})", pieces.len(), b.volume, (psum - b.volume).abs() / b.volume);
    let t1 = std::time::Instant::now();
    let watch = |s: &Server, when: &str| {
        let sg = signature(s);
        let pick: Vec<String> = [538u64, 477, 547].iter().filter_map(|n| EntityId::new(EntityKind::TopoVolume, *n)).map(|k| format!("{k}: {:?}", sg.get(&k))).collect();
        let pc: Vec<String> = pieces.keys().map(|k| format!("{k}: {:?}", sg.get(k))).collect();
        println!("HEAL|signature (faces, cap edges) {when}|{}|pieces {}", pick.join(" "), pc.join(" "));
    };
    watch(&s1, "after the cut");
    let steps = std::env::var("HEAL_STEPS").unwrap_or_else(|_| "imprint,merge".into());
    for step in steps.split(',') {
        let text = match step {
            "imprint" => "model.imprint(bodies: all bodies)\nprint \"ok\", 1\n",
            "imprint_pieces" => "model.imprint(bodies: [TopoBody#401])\nprint \"ok\", 1\n",
            "merge" => "model.merge()\nprint \"ok\", 1\n",
            _ => continue,
        };
        match try_script(&mut s1, text) {
            Ok(_) => println!("HEAL|{step} ok in {:.1} s", t1.elapsed().as_secs_f64()),
            Err(e) => {
                println!("HEAL|{step} REFUSED|{}", e.chars().take(800).collect::<String>().replace('\n', " / "));
                cut_ok = false;
            }
        }
        watch(&s1, &format!("after {step}"));
    }
    let boxes1 = volume_boxes(&mut s1);
    let sig1 = signature(&s1);
    let piece_ids: BTreeSet<EntityId> = pieces.keys().copied().collect();
    let changed: Vec<EntityId> = sig1.iter().filter(|(k, v1)| !piece_ids.contains(k) && sig0.get(k).is_some_and(|v0| v0 != *v1)).map(|(k, _)| *k).collect();
    let col1 = column(&boxes1);
    println!(
        "HEAL|propagation|volumes in the model {} -> {}|pieces of the cut volume {}|other volumes whose caps or faces changed (same id, different faces or cap edges): {}|of them in the column {}|z (mm) of those: {:?}",
        sig0.len(),
        sig1.len(),
        piece_ids.len(),
        changed.len(),
        changed.iter().filter(|k| col1.contains(k)).count(),
        changed.iter().map(|k| (boxes1[k].lo[2] * 1000.0).round() as i64).collect::<BTreeSet<_>>().into_iter().take(40).collect::<Vec<_>>()
    );
    for k in changed.iter().take(6) {
        let _ = caps_of(&s0, *k, Some(&format!("before {k}")));
        let _ = caps_of(&s1, *k, Some(&format!("after {k}")));
    }
    for k in changed.iter().take(12) {
        println!("HEAL|propagation|{k}|faces {:?} -> {:?}|z {:.3}..{:.3}", sig0[k], sig1[k], boxes1[k].lo[2], boxes1[k].hi[2]);
    }
    let caps1: Vec<String> = piece_ids.iter().map(|p| format!("{p}: {:?}", caps_of(&s1, *p, None).iter().map(|c| (c.z, c.faces.len())).collect::<Vec<_>>())).collect();
    println!("HEAL|caps of the pieces (z, faces)|{}", caps1.join(" ; "));
    for p in &piece_ids {
        let _ = caps_of(&s1, *p, Some(&format!("piece {p}")));
    }
    let mut refused: BTreeSet<EntityId> = BTreeSet::new();
    for p in &piece_ids {
        let text = format!(
            "mesh.size(targets: all volumes, size: 5.0)\nlet one = (all volumes - all volumes) | {p}\nmesh.scheme(targets: one, scheme: \"sweep\")\nlet pl = mesh.plan(targets: one)\nprint \"probe\", pl.status\nif pl.status == \"infeasible\" {{\n  print \"why\", pl.failure.message\n}}\n"
        );
        let mut sp = heal_quiet(v, &b, cap).expect("healed");
        match try_script(&mut sp, &text) {
            Ok(o) => {
                let st = lines(&o, "probe").next().unwrap_or("");
                let why = lines(&o, "why").next().unwrap_or("");
                println!("HEAL|sweep probe {p}|{st}|{}", why.chars().take(700).collect::<String>());
                // Only a refusal of the volume itself counts (a cap scheme asked for with size 5 is not a sweep refusal).
                if st == "infeasible" && why.contains("is not applicable") {
                    refused.insert(*p);
                }
            }
            Err(e) => println!("HEAL|sweep probe {p}|error|{}", e.chars().take(700).collect::<String>().replace('\n', " / ")),
        }
    }
    if !do_mesh {
        return;
    }
    let near_up: Vec<EntityId> = changed.iter().copied().collect();
    let mut vb: Vec<EntityId> = vec![v];
    vb.extend(near_up.iter().copied());
    mesh_caps(&mut imported(&mini()), "uncut cap faces of the volume and its changed neighbours", &vb, &sizing);
    let mut vh: Vec<EntityId> = piece_ids.iter().copied().collect();
    vh.extend(near_up.iter().copied());
    mesh_caps(&mut heal_quiet(v, &b, cap).expect("healed"), "healed cap faces of the pieces and the changed neighbours", &vh, &sizing);
    mesh_stack(&mut imported(&mini()), "uncut", &col0, &BTreeSet::from([v]), &boxes0, &sizing);
    if cut_ok {
        let stack1: Vec<EntityId> = col1.iter().copied().filter(|k| !refused.contains(k)).collect();
        let mut focus: BTreeSet<EntityId> = piece_ids.iter().copied().filter(|k| !refused.contains(k)).collect();
        focus.extend(changed.iter().copied());
        println!("HEAL|healed stack: {} volumes meshed, left out because the sweep refuses them: {:?}|focus {}", stack1.len(), refused, focus.len());
        mesh_stack(&mut heal_quiet(v, &b, cap).expect("healed"), "healed stack without the refused pieces", &stack1, &focus, &boxes1, &sizing);
        for p in piece_ids.iter().filter(|p| !refused.contains(p)) {
            mesh_stack(&mut heal_quiet(v, &b, cap).expect("healed"), &format!("healed piece {p} alone"), &[*p], &BTreeSet::from([*p]), &boxes1, &sizing);
        }
        mesh_stack(&mut imported(&mini()), "uncut volume alone", &[v], &BTreeSet::from([v]), &boxes0, &sizing);
        // The neighbour that carries the band on its bottom cap, alone, healed and uncut.
        for k in changed.iter().take(2) {
            mesh_stack(&mut heal_quiet(v, &b, cap).expect("healed"), &format!("healed {k} alone"), &[*k], &BTreeSet::from([*k]), &boxes1, &sizing);
            mesh_stack(&mut imported(&mini()), &format!("uncut {k} alone"), &[*k], &BTreeSet::from([*k]), &boxes0, &sizing);
        }
        // The stack without the ring and without the neighbours that changed.
        let stack2: Vec<EntityId> = stack1.iter().copied().filter(|k| !changed.contains(k)).collect();
        mesh_stack(&mut heal_quiet(v, &b, cap).expect("healed"), "healed stack without the refused pieces and the changed neighbours", &stack2, &BTreeSet::from([*piece_ids.iter().next().expect("piece")]), &boxes1, &sizing);
    }
    let _: Option<Value> = None;
}
