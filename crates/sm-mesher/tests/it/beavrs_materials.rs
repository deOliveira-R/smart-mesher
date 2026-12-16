//! W6-9 QUALITY item 2: the volume per material of the mini BEAVRS mesh (`ref_beavrs_mini3x3`)
//! against analytic values, before and after `mesh.preserve_volume`.
//!
//! Written so that it keeps holding when more volumes sweep: every statement is about "the
//! volumes the sweep accepts today" (found by planning each volume alone), and the rest of the
//! deck is accounted for by its exact CAD volume.
//!
//! What is compared, per material `m`, with `S` the swept volumes of `m`:
//!
//! * `C(S)`, the CAD volume of `S` (exact: the B-rep integral over planes and cylinders). The CAD
//!   volumes of all volumes, swept or not, sum to the analytic totals of the deck (fuel, Inconel
//!   718 and the box, the closed forms of `sm-csgbrep/tests/it/oracle.rs`). The join is
//!   tested: `M(S) + C(unswept)` equals each analytic total, within the bound below before the move
//!   and to rounding after it.
//! * `M_before(S)`, the mesh volume as `mesh.run` leaves it: the cylinders are replaced by
//!   inscribed chords.
//! * `M_after(S)`, the mesh volume after `mesh.preserve_volume` on the cylindrical faces.
//!
//! Faceting bound (derived, not fitted). All mesh vertices on a cylinder of radius `r` lie on its
//! circle, and a lateral quad over a chord is a vertical plane (its two vertical edges share
//! their `(x, y)`), so the quad cuts a circular segment of area `r^2 (t - sin t) / 2` off the
//! cylinder, `t = 2 asin(c / 2r)` for the chord `c`. `(t - sin t) / t` grows with `t`, so with
//! `t_max` the largest chord angle on the face and `eps = 1 - sin(t_max) / t_max`, the segments
//! of an arc of angle `phi` and height `h` lose at most `(r^2 / 2) eps phi h = (r / 2) eps A`,
//! where `A = r phi h` is the face area. A volume gains or loses this at each of its cylindrical
//! faces (inside: loses, outside: gains), so `|M_before - C|` of a material is at most
//! `B(m) = sum over the cylindrical faces f of S of (r_f / 2) eps_f A_f`. The 1e-9 bound after
//! the move is the rounding of the volume fit (ruling W4 of the exit milestone), not a bound of
//! the mesh.
//!
//! Closed forms of single volumes: a volume bounded by two horizontal planes and coaxial
//! cylinders (a pellet, a gap, a clad tube, a plug), or by a rectangular box of four vertical
//! planes with cylinders cut out of it (the water around a pin), has the volume of its cross
//! section times its height. Each such volume is checked against that form (CAD and, if swept,
//! the mesh after the move).

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use sm_core::{EntityId, EntityKind};
use sm_geom_api::SurfaceDef;
use sm_layer_api::{MeshLayer, ModelLayer};
use sm_mesh_api::{FaceIx, MeshRead};
use sm_protocol::{Endpoint, Request};
use sm_topo_api::{Carrier, TopologyView};

use crate::prism::{imported, script};

fn mini() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3")
}

/// The volumes the sweep accepts: `mesh.plan` of each volume alone with the sweep forced.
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

/// The in-plane thickness field and a 10 cm goal on every exactly vertical edge.
const SIZING: &str = "mesh.default_size(function: \"thickness\", params: {k: 0.25, tol: 0.00035, h_max: 0.65})\n\
    let vert = all edges - all edges\n\
    for e in all edges {\n  let me = model.measure(entity: e)\n  if (me.bbox.hi[2] - me.bbox.lo[2]) > 0.000001 and (me.bbox.hi[0] - me.bbox.lo[0]) < 0.000001 and (me.bbox.hi[1] - me.bbox.lo[1]) < 0.000001 {\n    set vert = vert | e\n  }\n}\n\
    mesh.size(targets: vert, size: 10.0)\n";

fn serial(id: &str) -> u64 {
    id.rsplit('#').next().and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("an id in {id}"))
}

fn lines<'a>(out: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> {
    out.lines().filter_map(move |l| l.strip_prefix(key)).map(str::trim)
}

/// `volume_by_owner` of `mesh.info`: volume serial to mesh volume.
fn by_owner(info: &Value) -> BTreeMap<u64, f64> {
    info["volume_by_owner"].as_object().expect("volume_by_owner").iter().map(|(k, v)| (serial(k), v.as_f64().expect("volume"))).collect()
}

fn info(s: &mut sm_server::Server, mesh: EntityId) -> Value {
    s.call(Request::Query { name: "mesh.info".into(), input: json!({"mesh": mesh.to_string()}), at: None }).expect("mesh.info")
}

/// A cylindrical face of the model: its radius, axis position and CAD area.
#[derive(Clone, Copy, Debug)]
struct Cyl {
    radius: f64,
    centre: [f64; 2],
    area: f64,
}

/// What the topology says about one volume.
#[derive(Default, Debug)]
struct Shape {
    /// z of each horizontal plane (distinct values).
    zs: Vec<f64>,
    /// x and y of the vertical axis-aligned planes.
    xs: Vec<f64>,
    ys: Vec<f64>,
    /// Faces that are neither (a tilted plane, a cone, ...): the closed form does not apply.
    other: usize,
    cyls: Vec<Cyl>,
}

/// The closed-form volume of a volume bounded by two horizontal planes and coaxial or box-and-hole
/// cylinders, or `None` when its shape is not one of those.
fn closed_form(sh: &Shape) -> Option<f64> {
    if sh.other > 0 || sh.zs.len() != 2 {
        return None;
    }
    let h = sh.zs[1] - sh.zs[0];
    let full = sh.cyls.iter().all(|c| ((c.area - 2.0 * PI * c.radius * h) / c.area).abs() < 1e-9);
    if !full || sh.cyls.is_empty() {
        return None;
    }
    let area = if sh.xs.len() == 2 && sh.ys.len() == 2 {
        // A box with the cylinders cut out of it: they must be disjoint and inside.
        let (w, d) = (sh.xs[1] - sh.xs[0], sh.ys[1] - sh.ys[0]);
        let inside = sh.cyls.iter().all(|c| {
            c.centre[0] - c.radius > sh.xs[0]
                && c.centre[0] + c.radius < sh.xs[1]
                && c.centre[1] - c.radius > sh.ys[0]
                && c.centre[1] + c.radius < sh.ys[1]
        });
        if !inside {
            return None;
        }
        w * d - sh.cyls.iter().map(|c| PI * c.radius * c.radius).sum::<f64>()
    } else if sh.xs.is_empty() && sh.ys.is_empty() {
        // Coaxial: the outermost cylinder bounds, the others are holes.
        let c0 = sh.cyls[0].centre;
        if sh.cyls.iter().any(|c| (c.centre[0] - c0[0]).abs() > 1e-9 || (c.centre[1] - c0[1]).abs() > 1e-9) {
            return None;
        }
        let rmax = sh.cyls.iter().map(|c| c.radius).fold(0.0, f64::max);
        PI * rmax * rmax - sh.cyls.iter().filter(|c| c.radius < rmax).map(|c| PI * c.radius * c.radius).sum::<f64>()
    } else {
        return None;
    };
    Some(area * h)
}

fn push_distinct(v: &mut Vec<f64>, x: f64) {
    if !v.iter().any(|y| (y - x).abs() < 1e-9) {
        v.push(x);
        v.sort_by(f64::total_cmp);
    }
}

fn shape_of(t: &dyn TopologyView, v: EntityId, areas: &BTreeMap<u64, f64>) -> Shape {
    let mut sh = Shape::default();
    for &f in t.volume_faces(v) {
        let Carrier::Surface(sc) = t.carrier(f) else {
            sh.other += 1;
            continue;
        };
        match t.shapes().surface_def(sc.surface) {
            Some(SurfaceDef::Plane(pl)) => {
                let (n, o) = (pl.frame.z, pl.frame.origin);
                if n.z.abs() > 1.0 - 1e-12 {
                    push_distinct(&mut sh.zs, o.z);
                } else if n.x.abs() > 1.0 - 1e-12 {
                    push_distinct(&mut sh.xs, o.x);
                } else if n.y.abs() > 1.0 - 1e-12 {
                    push_distinct(&mut sh.ys, o.y);
                } else {
                    sh.other += 1;
                }
            }
            Some(SurfaceDef::Cylinder(c)) if c.frame.z.z.abs() > 1.0 - 1e-12 => {
                let a = areas.get(&f.serial()).copied().unwrap_or(f64::NAN);
                if !sh.cyls.iter().any(|d| {
                    (d.radius - c.radius).abs() < 1e-12
                        && (d.centre[0] - c.frame.origin.x).abs() < 1e-9
                        && (d.centre[1] - c.frame.origin.y).abs() < 1e-9
                        && (d.area - a).abs() < 1e-12
                }) {
                    sh.cyls.push(Cyl { radius: c.radius, centre: [c.frame.origin.x, c.frame.origin.y], area: a });
                }
            }
            _ => sh.other += 1,
        }
    }
    sh
}

/// One run of the mini deck: the swept volumes meshed, then the volume-preserving move.
struct Run {
    swept: Vec<u64>,
    material: BTreeMap<u64, String>,
    cad: BTreeMap<u64, f64>,
    before: BTreeMap<u64, f64>,
    after: BTreeMap<u64, f64>,
    shape: BTreeMap<u64, Shape>,
    /// Faceting bound `(r / 2) eps A` per volume, summed over its cylindrical faces.
    bound: BTreeMap<u64, f64>,
    /// Largest chord angle on any cylindrical face, radians.
    t_max: f64,
}

fn run() -> Run {
    let t0 = std::time::Instant::now();
    let (ok, n) = sweepable();
    println!("probe of {n} volumes: {:.1} s", t0.elapsed().as_secs_f64());
    let list = ok.join(", ");
    let mut s = imported(&mini());
    let v = script(
        &mut s,
        &format!(
            "{SIZING}let sel = [{list}]\nlet au = mesh.auto(strategy: \"prism\", targets: sel)\nlet m = mesh.run(targets: sel)\nprint \"mesh\", m.mesh[0]\n\
             for v in all volumes {{\n  let vm = model.measure(entity: v)\n  print \"cad\", v, vm.volume\n}}\n\
             for f in all faces {{\n  let fm = model.measure(entity: f)\n  print \"area\", f, fm.area\n}}\n"
        ),
    );
    println!("deck, mesh.auto, mesh.run: {:.1} s (since start)", t0.elapsed().as_secs_f64());
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let mesh: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().unwrap_or_else(|_| panic!("mesh id in {out}"));
    let pairs = |key: &str| -> BTreeMap<u64, f64> {
        lines(&out, key)
            .filter_map(|l| {
                let (id, x) = l.split_once(' ')?;
                Some((serial(id), x.trim().parse().ok()?))
            })
            .collect()
    };
    let (cad, areas) = (pairs("cad"), pairs("area"));
    assert_eq!(cad.len(), n, "a CAD volume per volume");
    let swept: Vec<u64> = ok.iter().map(|v| serial(v)).collect();

    let before = by_owner(&info(&mut s, mesh));
    // The chords of the cylindrical faces of the mesh as `mesh.run` leaves it.
    let (material, shape, bound, t_max, cyl_faces) = {
        let st = s.workspace().state();
        let ml = st.layer::<ModelLayer>().expect("model");
        let (model, topo) = (ml.model(), ml.topo());
        let mut material = BTreeMap::new();
        let mut shape = BTreeMap::new();
        let mut cyl_faces: BTreeMap<u64, f64> = BTreeMap::new();
        for &vi in cad.keys() {
            let id = EntityId::new(EntityKind::TopoVolume, vi).expect("volume id");
            material.insert(vi, model.volume_color(id).and_then(|c| model.color(c)).map(|c| c.name.clone()).unwrap_or_else(|| "?".into()));
            let sh = shape_of(topo, id, &areas);
            for &f in topo.volume_faces(id) {
                if let Carrier::Surface(sc) = topo.carrier(f)
                    && let Some(SurfaceDef::Cylinder(c)) = topo.shapes().surface_def(sc.surface)
                {
                    cyl_faces.insert(f.serial(), c.radius);
                }
            }
            shape.insert(vi, sh);
        }
        let mm: &dyn MeshRead = st.layer::<MeshLayer>().expect("meshes").get(mesh).expect("mesh").mesh();
        let co = mm.coords();
        let mut chord: BTreeMap<u64, f64> = BTreeMap::new();
        for f in 0..mm.face_count() {
            let fx = FaceIx::new(f);
            let on = mm.face_class(fx).entity;
            if on.kind() != EntityKind::TopoFace || !cyl_faces.contains_key(&on.serial()) {
                continue;
            }
            let vs = mm.face_vertices(fx);
            let mut c = 0.0f64;
            for a in vs {
                for b in vs {
                    c = c.max(((co.x[a.get()] - co.x[b.get()]).powi(2) + (co.y[a.get()] - co.y[b.get()]).powi(2)).sqrt());
                }
            }
            let e = chord.entry(on.serial()).or_default();
            *e = e.max(c);
        }
        let mut t_max = 0.0f64;
        let mut eps: BTreeMap<u64, f64> = BTreeMap::new();
        for (f, c) in &chord {
            let r = cyl_faces[f];
            let t = 2.0 * (c / (2.0 * r)).min(1.0).asin();
            t_max = t_max.max(t);
            eps.insert(*f, 1.0 - t.sin() / t);
        }
        let mut bound: BTreeMap<u64, f64> = BTreeMap::new();
        for &vi in &swept {
            let id = EntityId::new(EntityKind::TopoVolume, vi).expect("volume id");
            for &f in topo.volume_faces(id) {
                if let (Some(r), Some(e)) = (cyl_faces.get(&f.serial()), eps.get(&f.serial())) {
                    *bound.entry(vi).or_default() += 0.5 * r * e * areas[&f.serial()];
                }
            }
        }
        (material, shape, bound, t_max, cyl_faces)
    };
    println!("chords and bound: {:.1} s (since start)", t0.elapsed().as_secs_f64());
    let ids: Vec<String> = cyl_faces.keys().map(|f| EntityId::new(EntityKind::TopoFace, *f).expect("face id").to_string()).collect();
    s.call(Request::Apply { op: "mesh.preserve_volume".into(), params: json!({"mesh": mesh.to_string(), "surfaces": ids}), version: None })
        .unwrap_or_else(|e| panic!("preserve_volume: {e} {}", e.data));
    let after = by_owner(&info(&mut s, mesh));
    println!("preserve_volume and info: {:.1} s (since start)", t0.elapsed().as_secs_f64());
    Run { swept, material, cad, before, after, shape, bound, t_max }
}

/// Per material: the CAD volume of its swept volumes, the mesh volume before and after the move,
/// the faceting bound.
#[derive(Default, Debug)]
struct Mat {
    cad: f64,
    before: f64,
    after: f64,
    bound: f64,
    swept: usize,
}

#[test]
fn the_mini_beavrs_volume_per_material_against_the_analytic_values_before_and_after_the_move() {
    let r = run();
    // 1. The CAD volumes of the whole deck are the analytic totals (the closed forms of oracle.rs).
    let mut all: BTreeMap<&str, f64> = BTreeMap::new();
    for (v, c) in &r.cad {
        *all.entry(r.material[v].as_str()).or_default() += c;
    }
    let box_v = (3.0 * 1.25984_f64).powi(2) * 460.0;
    let total: f64 = all.values().sum();
    assert!((total - box_v).abs() < 1e-9 * box_v, "all volumes {total} against the box {box_v}");
    let fuel = 6.0 * PI * 0.39218_f64.powi(2) * 365.76;
    let got = all.get("Fuel 1.6%").copied().unwrap_or(0.0);
    assert!((got - fuel).abs() < 1e-6 * fuel, "Fuel 1.6%: {got} against {fuel}");
    let inconel = 9.0 * (1.25984_f64.powi(2) - 1.2203_f64.powi(2)) * ((40.52 - 37.1621) + (415.164 - 411.806))
        + 6.0 * PI * 0.06459_f64.powi(2) * (417.164 - 402.508);
    let got = all.get("Inconel 718").copied().unwrap_or(0.0);
    assert!((got - inconel).abs() < 1e-9 * inconel, "Inconel 718: {got} against {inconel}");

    // 2. Per material, over the volumes that sweep.
    let mut mats: BTreeMap<&str, Mat> = BTreeMap::new();
    for v in &r.swept {
        let m = mats.entry(r.material[v].as_str()).or_default();
        m.swept += 1;
        m.cad += r.cad[v];
        m.before += r.before[v];
        m.after += r.after[v];
        m.bound += r.bound.get(v).copied().unwrap_or(0.0);
    }
    assert_eq!(r.before.len(), r.swept.len(), "one mesh volume per swept volume");
    let mut rows = String::new();
    let mut tightest = 0.0f64;
    for (name, m) in &mats {
        let (dev_b, dev_a) = ((m.before - m.cad).abs(), (m.after - m.cad).abs());
        rows += &format!(
            "{name:14} swept {:3}  CAD {:12.6}  before {:+.3e}  after {:+.3e}  bound {:.3e}  (before / bound {:.2})\n",
            m.swept,
            m.cad,
            (m.before - m.cad) / m.cad,
            (m.after - m.cad) / m.cad,
            m.bound / m.cad,
            if m.bound > 0.0 { dev_b / m.bound } else { 0.0 }
        );
        // Before the move: inside the derived faceting bound (a plain-walled material has none).
        assert!(
            dev_b <= m.bound * (1.0 + 1e-9) + 1e-9 * m.cad,
            "{name}: before the move |{} - {}| = {dev_b:e} exceeds the faceting bound {:e}",
            m.before,
            m.cad,
            m.bound
        );
        // After the move: the CAD volume to rounding.
        assert!(dev_a <= 1e-9 * m.cad, "{name}: after the move {} against CAD {} (relative {:e})", m.after, m.cad, dev_a / m.cad);
        if m.bound > 0.0 {
            tightest = tightest.max(dev_b / m.bound);
        }
    }
    println!("t_max {:.4} rad; {} swept volumes\n{rows}", r.t_max, r.swept.len());
    // The bound is not vacuous: some material uses a good part of it, and the move removed it.
    assert!(tightest > 0.05, "the faceting bound is never approached ({tightest}): is the move a no-op, or the bound too loose?");
    let moved: f64 = mats.values().map(|m| (m.before - m.cad).abs()).sum();
    assert!(moved > 1e-6 * mats.values().map(|m| m.cad).sum::<f64>(), "the mesh before the move equals the CAD: no cylinder was faceted");

    // 2b. Mesh against the analytic numbers of oracle.rs: the swept volumes as meshed plus the exact CAD volume of the
    // volumes that do not sweep (yet) must give the analytic total of the material, within the faceting bound before
    // the move and to rounding after it.
    let join = |names: &[&str], analytic: f64, rel: f64, what: &str| {
        let (mut before, mut after, mut bound) = (0.0, 0.0, 0.0);
        for name in names {
            let unswept = all[name] - mats.get(name).map_or(0.0, |m| m.cad);
            before += mats.get(name).map_or(0.0, |m| m.before) + unswept;
            after += mats.get(name).map_or(0.0, |m| m.after) + unswept;
            bound += mats.get(name).map_or(0.0, |m| m.bound);
        }
        assert!(
            (before - analytic).abs() <= bound + rel * analytic,
            "{what}: before the move {before} against {analytic}, bound {bound:e}"
        );
        assert!(
            (after - analytic).abs() <= rel * analytic,
            "{what}: after the move {after} against {analytic} (relative {:e})",
            (after - analytic).abs() / analytic
        );
    };
    let names: Vec<&str> = all.keys().copied().collect();
    join(&names, box_v, 1e-9, "the box");
    join(&["Inconel 718"], inconel, 1e-9, "Inconel 718");
    join(&["Fuel 1.6%"], fuel, 1e-6, "Fuel 1.6%");

    // 3. The closed forms of single volumes: CAD against the form, and the mesh after the move.
    let (mut seen, mut meshed) = (0, 0);
    for (v, sh) in &r.shape {
        let Some(want) = closed_form(sh) else { continue };
        seen += 1;
        let c = r.cad[v];
        assert!((c - want).abs() < 1e-9 * want, "Volume#{v}: CAD {c} against the closed form {want}");
        if let Some(a) = r.after.get(v) {
            meshed += 1;
            assert!((a - want).abs() < 1e-9 * want, "Volume#{v}: mesh after the move {a} against the closed form {want}");
        }
    }
    println!("closed forms: {seen} volumes, {meshed} of them swept");
    assert!(seen >= 50 && meshed >= 20, "closed forms apply to {seen} volumes ({meshed} swept): the shape test is too narrow");
}
