//! W6-11 PLANAR, part 1: where the `geom.planar` findings of a swept deck come from. Not part of the
//! suite: `classify.sh` copies it to `crates/sm-mesher/tests/it/w611classify.rs` on the cloud machine.
//!
//! Meshes every volume, finds the faces above the planarity of `validate` (1e-6) before the
//! volume-preserving move, applies it as the BEAVRS runs do (every cylinder face of more than half a
//! unit of height), finds them again, and prints rows `W611|...`:
//! - `count`: findings before and after, how many are in both sets;
//! - `hist`: the size of the measure (dev / sqrt(area)) by decade, per set, per face kind;
//! - `kind`: findings per volume kind and face kind;
//! - `owner`: the worst owners with their kind, cells, slanted cells, material and counts;
//! - `volume`: volumes by kind (count, cells, slanted cells).
//!
//! Volume kinds come from the model: the two caps (planar faces perpendicular to z at the lowest and
//! the highest plane) are compared. `nested`: unequal face counts, same outer boundary; `chained`:
//! unequal face counts and a different number of boundary edges (a coarse edge made of fine ones);
//! `near`: equal face counts and vertices that are not at the same (x, y) on both caps; `none`:
//! none of these. A `+slit` suffix marks a cap whose face walks an edge twice. Face kinds:
//! `shifted` (a quad of which a column edge is slanted before the move: a quad between two columns of
//! a shifted cap), `moved` (vertical before the move, a node moved by it: the quads next to the circle
//! of a nested cap), `both`, `other`.
//!
//! Environment: `W611_DECK` (OpenMC deck directory; default the 3x3 fixture), `W611_SCRIPT` (file with
//! the script text up to and including `mesh.auto`; default the BEAVRS sizing and `prism`).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

use rayon::prelude::*;
use serde_json::json;
use sm_core::{EntityId, EntityKind, Point3};
use sm_layer_api::{MeshLayer, ModelLayer};
use sm_mesh_api::{CellIx, CellShape, FaceIx, MeshEntityKind};
use sm_protocol::{Endpoint, Request};
use sm_scheme_api::geom::edge_point;
use sm_scheme_api::face_slits;
use sm_topo_api::{Dim, TopologyView};

use crate::beavrs_sweep::{SIZING, lines, mini};
use crate::planar_move::{PLANARITY, findings};
use crate::prism::{imported, script};

const CYL: &str = "let cyl = all faces - all faces\nfor f in all faces {\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {\n    set cyl = cyl | f\n  }\n}\n";

fn stamp(what: &str, t0: Instant) {
    let rss = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|t| t.lines().find_map(|l| l.strip_prefix("VmRSS:").map(|v| v.trim().to_owned())))
        .unwrap_or_default();
    println!("W611|stage|{what}|{:.1}|rss {rss}", t0.elapsed().as_secs_f64());
}

/// Kind of a volume from its two caps; see the module text.
fn volume_kind(t: &dyn TopologyView, v: EntityId) -> String {
    // Planar faces perpendicular to z, with their height.
    let mut caps: Vec<(f64, EntityId)> = Vec::new();
    for inc in t.boundary(v) {
        let f = inc.cell;
        if f.kind() != EntityKind::TopoFace {
            continue;
        }
        if let Ok(Some((n, off))) = t.face_plane(f, 1e-9)
            && n.x.abs() < 1e-9
            && n.y.abs() < 1e-9
            && n.z.abs() > 0.5
        {
            caps.push((off / n.z, f));
        }
    }
    let Some(lo) = caps.iter().map(|c| c.0).min_by(f64::total_cmp) else { return "none".into() };
    let hi = caps.iter().map(|c| c.0).fold(f64::MIN, f64::max);
    if hi - lo < 1e-9 {
        return "none".into();
    }
    let group = |z: f64| -> Vec<EntityId> { caps.iter().filter(|c| (c.0 - z).abs() < 1e-9).map(|c| c.1).collect() };
    let (gb, gt) = (group(lo), group(hi));
    let outer = |g: &[EntityId]| -> Vec<EntityId> {
        let mut cnt: BTreeMap<EntityId, usize> = BTreeMap::new();
        for &f in g {
            for &e in t.face_edges(f) {
                *cnt.entry(e).or_default() += 1;
            }
        }
        cnt.into_iter().filter(|x| x.1 == 1).map(|x| x.0).collect()
    };
    let (ob, ot) = (outer(&gb), outer(&gt));
    let slit = gb.iter().chain(&gt).any(|&f| !face_slits(t, f).is_empty());
    let pts = |es: &[EntityId]| -> Vec<(i64, i64)> {
        let mut p: Vec<(i64, i64)> = es
            .iter()
            .flat_map(|&e| [0.0, 1.0].map(|s| edge_point(t, e, s).map(|q: Point3| ((q.x * 1e8).round() as i64, (q.y * 1e8).round() as i64)).unwrap_or((0, 0))))
            .collect();
        p.sort_unstable();
        p.dedup();
        p
    };
    let base = if gb.len() != gt.len() {
        if ob.len() != ot.len() { "chained" } else { "nested" }
    } else {
        let all = |g: &[EntityId]| -> Vec<EntityId> { g.iter().flat_map(|&f| t.face_edges(f).iter().copied()).collect() };
        if pts(&all(&gb)) == pts(&all(&gt)) { "none" } else { "near" }
    };
    if slit { format!("{base}+slit") } else { base.into() }
}

fn decade(x: f64) -> usize {
    if x < 1e-5 {
        0
    } else if x < 1e-4 {
        1
    } else if x < 1e-3 {
        2
    } else {
        3
    }
}

const BINS: [&str; 4] = ["1e-6..1e-5", "1e-5..1e-4", "1e-4..1e-3", "1e-3.."];

#[test]
#[ignore]
fn w611_classify() {
    let t0 = Instant::now();
    let deck = std::env::var("W611_DECK").map(PathBuf::from).unwrap_or_else(|_| mini());
    let body = match std::env::var("W611_SCRIPT") {
        Ok(p) => std::fs::read_to_string(p).expect("script"),
        Err(_) => format!("{SIZING}let au = mesh.auto(strategy: \"prism\")\n"),
    };
    let mut s = imported(&deck);
    stamp("import", t0);
    let v = script(&mut s, &format!("{body}let pl = mesh.plan(targets: all volumes)\nlet m = mesh.run(targets: all volumes)\nprint \"mesh\", m.mesh[0]\n{CYL}for f in cyl {{\n  print \"cyl\", f\n}}\n"));
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let id: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().unwrap_or_else(|_| panic!("mesh id"));
    let cyl: Vec<String> = lines(&out, "cyl").map(str::to_owned).collect();
    stamp("mesh.run", t0);

    // Before the move: findings, coordinates, slanted columns per cell.
    let (before, pre, slanted_cell): (Vec<(u32, f64)>, Vec<[f64; 3]>, Vec<bool>) = {
        let st = s.workspace().state();
        let m = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
        let co = m.coords();
        let pre: Vec<[f64; 3]> = (0..co.len()).map(|i| [co.x[i], co.y[i], co.z[i]]).collect();
        let nc = m.count(MeshEntityKind::Cell);
        let slanted: Vec<bool> = (0..nc)
            .into_par_iter()
            .map(|c| {
                let ci = CellIx::new(c);
                let off = match m.cell_shape(ci) {
                    CellShape::Wedge => 3,
                    CellShape::Hex => 4,
                    _ => return false,
                };
                let Some(cr) = m.cell_corners(ci) else { return false };
                (0..off).any(|i| {
                    let (a, b) = (pre[cr[i].get()], pre[cr[i + off].get()]);
                    (a[0] - b[0]).hypot(a[1] - b[1]) > 1e-9
                })
            })
            .collect();
        (findings(m, PLANARITY), pre, slanted)
    };
    stamp("findings before", t0);
    s.call(Request::Apply { op: "mesh.preserve_volume".into(), params: json!({"mesh": id.to_string(), "surfaces": cyl}), version: None })
        .unwrap_or_else(|e| panic!("preserve: {e} {}", e.data));
    stamp("preserve_volume", t0);

    let st = s.workspace().state();
    let m = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
    let after = findings(m, PLANARITY);
    stamp("findings after", t0);
    let ml = st.layer::<ModelLayer>().expect("model");
    let topo = ml.topo();
    let model = ml.model();
    let co = m.coords();
    let moved = |v: usize| co.x[v] != pre[v][0] || co.y[v] != pre[v][1] || co.z[v] != pre[v][2];

    // Volume kinds.
    let mut kind: BTreeMap<EntityId, String> = BTreeMap::new();
    let mut material: BTreeMap<EntityId, String> = BTreeMap::new();
    for &v in topo.cells(Dim::Volume) {
        if v.kind() == EntityKind::TopoVolume {
            kind.insert(v, volume_kind(topo, v));
            material.insert(v, model.volume_color(v).and_then(|k| model.color(k)).map(|k| k.name.clone()).unwrap_or_else(|| "?".into()));
        }
    }
    stamp("kinds", t0);

    // Per-face data of one finding: owner, face kind.
    let owner_of = |f: u32| -> EntityId { m.cell_class(m.face_left(FaceIx::new(f as usize))).entity };
    let face_kind = |f: u32| -> &'static str {
        let l = m.face_vertices(FaceIx::new(f as usize));
        let n = l.len();
        let dxy = |i: usize| {
            let (a, b) = (pre[l[i].get()], pre[l[(i + 1) % n].get()]);
            ((a[0] - b[0]).hypot(a[1] - b[1]), (a[2] - b[2]).abs())
        };
        // The column pair of a quad: the opposite edges with the larger vertical extent.
        let slanted = if n == 4 {
            let (e0, e1, e2, e3) = (dxy(0), dxy(1), dxy(2), dxy(3));
            let (c1, c2) = if e0.1 + e2.1 >= e1.1 + e3.1 { (e0, e2) } else { (e1, e3) };
            c1.0 > 1e-9 || c2.0 > 1e-9
        } else {
            true
        };
        let mv = l.iter().any(|v| moved(v.get()));
        match (slanted, mv) {
            (true, false) => "shifted",
            (false, true) => "moved",
            (true, true) => "both",
            _ => "other",
        }
    };
    let in_set = |set: &[(u32, f64)], f: u32| set.binary_search_by_key(&f, |x| x.0).is_ok();
    let both = after.iter().filter(|x| in_set(&before, x.0)).count();
    println!("W611|count|before|{}|after|{}|in_both|{}|only_before|{}|only_after|{}", before.len(), after.len(), both, before.len() - both, after.len() - both);

    // Aggregates.
    #[derive(Default, Clone)]
    struct Own {
        b: usize,
        a: usize,
        both: usize,
        fk: BTreeMap<&'static str, [usize; 2]>,
    }
    let mut own: BTreeMap<EntityId, Own> = BTreeMap::new();
    let mut hist: BTreeMap<(&str, &str, &str), [usize; 4]> = BTreeMap::new();
    let mut kinds: BTreeMap<(String, &'static str, &'static str), usize> = BTreeMap::new();
    for (set_name, set, other) in [("before", &before, &after), ("after", &after, &before)] {
        for &(f, dev) in set {
            let (o, fk) = (owner_of(f), face_kind(f));
            let e = own.entry(o).or_default();
            let is_both = in_set(other, f);
            if set_name == "before" {
                e.b += 1;
                e.both += usize::from(is_both);
            } else {
                e.a += 1;
            }
            e.fk.entry(fk).or_default()[usize::from(set_name == "after")] += 1;
            let k = kind.get(&o).map_or("?", String::as_str);
            hist.entry((set_name, fk, if is_both { "both" } else { "one" })).or_default()[decade(dev)] += 1;
            *kinds.entry((k.to_owned(), set_name_static(set_name), fk)).or_default() += 1;
        }
    }
    for ((set, fk, b), h) in &hist {
        println!("W611|hist|{set}|{fk}|{b}|{}", BINS.iter().zip(h).map(|(n, c)| format!("{n}={c}")).collect::<Vec<_>>().join(" "));
    }
    for ((k, set, fk), n) in &kinds {
        println!("W611|kind|{k}|{set}|{fk}|{n}");
    }

    // Volumes by kind: count, cells, slanted cells.
    let nc = m.count(MeshEntityKind::Cell);
    let mut cells: BTreeMap<EntityId, (usize, usize)> = BTreeMap::new();
    for c in 0..nc {
        let e = cells.entry(m.cell_class(CellIx::new(c)).entity).or_default();
        e.0 += 1;
        e.1 += usize::from(slanted_cell[c]);
    }
    let mut vk: BTreeMap<&str, (usize, usize, usize, usize, usize)> = BTreeMap::new();
    for (v, k) in &kind {
        let (n, sl) = cells.get(v).copied().unwrap_or_default();
        let o = own.get(v).cloned().unwrap_or_default();
        let e = vk.entry(k.as_str()).or_default();
        e.0 += 1;
        e.1 += n;
        e.2 += sl;
        e.3 += o.b;
        e.4 += o.a;
    }
    for (k, (nv, n, sl, b, a)) in &vk {
        println!("W611|volume|{k}|volumes {nv}|cells {n}|slanted_cells {sl}|findings_before {b}|findings_after {a}");
    }
    let with_findings = |sel: fn(&Own) -> usize| own.values().filter(|o| sel(o) > 0).count();
    println!("W611|owners|with_before|{}|with_after|{}", with_findings(|o| o.b), with_findings(|o| o.a));

    // The worst owners (after the move), then the worst before it.
    for (tag, key) in [("after", 0), ("before", 1)] {
        let mut v: Vec<(&EntityId, &Own)> = own.iter().collect();
        v.sort_by_key(|(id, o)| (std::cmp::Reverse(if key == 0 { o.a } else { o.b }), **id));
        for (id, o) in v.iter().take(40) {
            let (n, sl) = cells.get(id).copied().unwrap_or_default();
            println!(
                "W611|owner|{tag}|{id}|{}|{}|before {}|after {}|both {}|cells {n}|slanted {sl}|{:?}",
                kind.get(id).map_or("?", String::as_str),
                material.get(id).map_or("?", String::as_str),
                o.b,
                o.a,
                o.both,
                o.fk
            );
        }
    }

    // Every volume against its CAD volume, and the cells that are not positive, after the move.
    let cad_out = script(&mut s, "for v in all volumes {\n  let vm = model.measure(entity: v)\n  print \"cad\", v, vm.volume\n}\n")["output"].as_str().unwrap_or_default().to_owned();
    let info = s.call(Request::Query { name: "mesh.info".into(), input: json!({"mesh": id.to_string()}), at: None }).expect("mesh.info");
    let mesh_v: BTreeMap<u64, f64> = info["volume_by_owner"]
        .as_object()
        .map(|o| o.iter().filter(|(k, _)| k.contains("Volume")).filter_map(|(k, v)| Some((k.rsplit('#').next()?.parse().ok()?, v.as_f64()?))).collect())
        .unwrap_or_default();
    let mut worst = (0.0_f64, 0u64);
    let mut n = 0;
    for l in lines(&cad_out, "cad") {
        let Some((vid, c)) = l.strip_prefix("Volume#").and_then(|r| r.split_once(' ')) else { continue };
        let (Ok(vid), Ok(c)) = (vid.parse::<u64>(), c.parse::<f64>()) else { continue };
        if let Some(mv) = mesh_v.get(&vid) {
            n += 1;
            let r = ((mv - c) / c).abs();
            if r > worst.0 {
                worst = (r, vid);
            }
        }
    }
    println!("W611|cad|volumes {n}|worst_relative {:.3e}|volume {}", worst.0, worst.1);
    let st = s.workspace().state();
    let m = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
    let flipped = (0..m.count(MeshEntityKind::Cell)).into_par_iter().filter(|&c| sm_mesh_api::cell_volume(m, CellIx::new(c)) <= 0.0).count();
    println!("W611|flipped|{flipped}");
    println!("W611|geometry_hash|{}", info["geometry_hash"]);
    stamp("done", t0);
}

fn set_name_static(s: &str) -> &'static str {
    if s == "before" { "before" } else { "after" }
}
