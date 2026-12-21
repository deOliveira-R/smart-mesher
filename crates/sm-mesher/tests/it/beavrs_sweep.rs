//! BEAVRS-FIX: the committed 3x3 BEAVRS fixture (`sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3`,
//! 371 volumes) through the sweep scheme. Pieces of different axial extent imprint each other's
//! caps; the sweep follows equal sets of cap faces, vertices that have no vertical edge, closed
//! imprint edges and walls split into bands.
//!
//! A volume whose one cap is a finer partition of the other (a pin or guide-tube piece whose rings
//! start or stop at the plane, 35 volumes) is swept from the finer cap, and the coarse cap is
//! assembled by a set copy (face-sets design 1.4). A coarse edge that is a chain of fine edges (18
//! volumes) is assembled too: the joints are nodes of the assembled curve (design 1.2). What still
//! refuses (18 volumes) has two caps cut along near-coincident curves.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::prism::{imported, script};
use sm_core::{EntityId, EntityKind};
use sm_layer_api::MeshLayer;
use sm_mesh_api::{FaceIx, MeshEntityKind, MeshRead};

pub(crate) fn mini() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sm-csgbrep/tests/fixtures/ref_beavrs_mini3x3")
}

/// `mesh.plan` of every volume alone with the sweep scheme forced: status and first message.
fn probe() -> Vec<(String, String, String)> {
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
            (Some("probe"), Some(v), Some(st)) => {
                rows.entry(v.to_owned()).or_default().0 = st.to_owned();
            }
            (Some("why"), Some(v), Some(m)) => {
                rows.entry(v.to_owned()).or_default().1 = m.to_owned();
            }
            _ => {}
        }
    }
    rows.into_iter().map(|(v, (s, m))| (v, s, m)).collect()
}

/// The in-plane thickness field and a 10 cm size goal on every exactly vertical edge (the way a
/// physicist asks for an axial mesh; a fixed count on every vertical edge cannot hold where a
/// wall is split into bands on one side only).
pub(crate) const SIZING: &str = "mesh.default_size(function: \"thickness\", params: {k: 0.25, tol: 0.00035, h_max: 0.65})\n\
    let vert = all edges - all edges\n\
    for e in all edges {\n  let me = model.measure(entity: e)\n  if (me.bbox.hi[2] - me.bbox.lo[2]) > 0.000001 and (me.bbox.hi[0] - me.bbox.lo[0]) < 0.000001 and (me.bbox.hi[1] - me.bbox.lo[1]) < 0.000001 {\n    set vert = vert | e\n  }\n}\n\
    mesh.size(targets: vert, size: 10.0)\n";

/// Volumes in the fixture, and how many the sweep refuses today (none: see the module text).
const VOLUMES: usize = 371;
const REFUSED: usize = 0;
/// The box of the 3x3 fixture: `(3 * 1.25984)^2 * 460`.
const BOX: f64 = 3.0 * 1.25984 * 3.0 * 1.25984 * 460.0;

/// The volumes the sweep does not refuse, and the count of all volumes.
pub(crate) fn sweepable() -> (Vec<String>, usize) {
    let rows = probe();
    let n = rows.len();
    let ok = rows.into_iter().filter(|(_, _, m)| !m.contains("`sweep` is not applicable")).map(|(v, _, _)| v).collect();
    (ok, n)
}

#[test]
fn the_mini_beavrs_sweep_refuses_no_volume() {
    let (ok, n) = sweepable();
    assert_eq!(n, VOLUMES);
    assert_eq!(
        n - ok.len(),
        REFUSED,
        "volumes the sweep refuses (205 before BEAVRS-FIX, 71 before the nested caps, 36 before the chains, 18 before the morph)"
    );
}

/// What one meshed run says.
struct Run {
    out: String,
    state: String,
    /// Topology faces that are not conformal: boundary faces of two different volumes on one
    /// face, or both interior and boundary mesh faces on one face.
    nonconformal: Vec<String>,
}

/// A topology face shared by two meshed volumes carries only interior mesh faces; a face to a volume
/// that is not meshed only boundary faces of one volume.
pub(crate) fn nonconformal_faces(m: &dyn MeshRead) -> Vec<String> {
    let mut per: BTreeMap<EntityId, (usize, std::collections::BTreeSet<EntityId>)> = BTreeMap::new();
    for f in 0..m.count(MeshEntityKind::Face) {
        let fx = FaceIx::new(f);
        let on = m.face_class(fx).entity;
        if on.kind() != EntityKind::TopoFace {
            continue;
        }
        let row = per.entry(on).or_default();
        let (l, r) = m.face_cells(fx);
        if r.is_some() {
            row.0 += 1;
        } else {
            row.1.insert(m.cell_class(l).entity);
        }
    }
    per.into_iter()
        .filter(|(_, (interior, owners))| owners.len() > 1 || (*interior > 0 && !owners.is_empty()))
        .map(|(f, (i, o))| format!("{f}: {i} interior mesh faces, boundary faces of {o:?}"))
        .collect()
}

fn mesh_sweepable(list: &str) -> Run {
    let mut s = imported(&mini());
    let v = script(
        &mut s,
        &format!(
            "{SIZING}let sel = [{list}]\nlet au = mesh.auto(strategy: \"prism\", targets: sel)\nlet m = mesh.run(targets: sel)\n\
             let val = mesh.validate(mesh: m.mesh[0])\nprint \"valid\", val.valid, val.total\nprint \"valid_codes\", val.by_code\nlet val0 = mesh.validate(mesh: m.mesh[0], planarity: 0.001)\nprint \"early_loose\", val0.valid, val0.total\nlet vs0 = mesh.validate(mesh: m.mesh[0], criterion: \"sound\")\nprint \"sound0\", vs0.valid, vs0.total, vs0.information\nprint \"sound0_codes\", vs0.by_code\nlet vf0 = mesh.validate(mesh: m.mesh[0], criterion: \"flat\")\nprint \"flat0\", vf0.valid, vf0.total\nprint \"flat0_codes\", vf0.by_code\nlet qt0 = mesh.quality(mesh: m.mesh[0], profile: \"transport\")\nfor mt in qt0.metrics {{\n  print \"tpre\", mt.metric, mt.n_warn, mt.n_fail, mt.summary.min\n}}\n\
             let q0 = mesh.quality(mesh: m.mesh[0], profile: \"openfoam\")\nfor mt in q0.metrics {{\n  print \"pre\", mt.metric, mt.n_fail, mt.summary.max\n}}\n\
             let cyl = all faces - all faces\nfor f in all faces {{\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {{\n    set cyl = cyl | f\n  }}\n}}\n\
             mesh.preserve_volume(mesh: m.mesh[0], surfaces: cyl)\n\
             let mi = mesh.info(mesh: m.mesh[0])\nprint \"mesh\", m.mesh[0]\nprint \"cells\", mi.cells\nprint \"shapes\", mi.cell_shapes\nprint \"hashes\", mi.topology_hash, mi.geometry_hash\nprint \"by_owner\", mi.volume_by_owner\n\
             let val2 = mesh.validate(mesh: m.mesh[0])\nprint \"final_valid\", val2.valid, val2.total\nprint \"bycode\", val2.by_code\nlet val3 = mesh.validate(mesh: m.mesh[0], planarity: 0.001)\nprint \"loose\", val3.valid, val3.total\nlet vs = mesh.validate(mesh: m.mesh[0], criterion: \"sound\")\nprint \"sound1\", vs.valid, vs.total, vs.information\nprint \"sound1_codes\", vs.by_code\nlet vf = mesh.validate(mesh: m.mesh[0], criterion: \"flat\")\nprint \"flat1\", vf.valid, vf.total\nprint \"flat1_codes\", vf.by_code\nlet qt = mesh.quality(mesh: m.mesh[0], profile: \"transport\")\nfor mt in qt.metrics {{\n  print \"tpost\", mt.metric, mt.n_warn, mt.n_fail, mt.summary.min\n}}\n\
             let q = mesh.quality(mesh: m.mesh[0], profile: \"openfoam\")\nfor mt in q.metrics {{\n  print \"metric\", mt.metric, mt.n_fail, mt.summary.max\n}}\n\
             for v in all volumes {{\n  let vm = model.measure(entity: v)\n  print \"cad\", v, vm.volume\n}}\n"
        ),
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let id: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().unwrap_or_else(|_| panic!("mesh id in {out}"));
    let state = s.workspace().state();
    let nonconformal = nonconformal_faces(state.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh());
    Run { out, state: format!("{:?}", state.hash()), nonconformal }
}

pub(crate) fn lines<'a>(out: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> {
    out.lines().filter_map(move |l| l.strip_prefix(key)).map(str::trim)
}

pub(crate) fn owner_volumes(s: &str) -> BTreeMap<u64, f64> {
    let mut out = BTreeMap::new();
    for part in s.split("TopoVolume#").skip(1) {
        if let Some((id, rest)) = part.split_once(": ") {
            let v = rest.split([',', '}']).next().unwrap_or("").trim();
            if let (Ok(id), Ok(v)) = (id.parse(), v.parse()) {
                out.insert(id, v);
            }
        }
    }
    out
}

/// The geom.planar information count of the mini fixture: the quads of the near volumes that the
/// gradual shift slants (ruling F24 item 5). A change may lower it with a named cause; it must not
/// raise it without one.
const PLANAR_INFORMATION: usize = 37_801;

/// The verdicts on the mini fixture (ruling F24 items 4 and 5; this restates the red gate of F19),
/// before and after `mesh.preserve_volume`. BEAVRS is judged by the criterion `sound`: under it the
/// mesh is valid with no error finding of any code, and the 37,801 `geom.planar` findings (the quads
/// of the wedges that the gradual shift twists by design) are counted as information. Under `flat`
/// the mesh is not valid and `geom.planar` is the only code, with the same count. The Transport
/// profile grades no face Warn and none Fail on flatness (limits of the profile itself, `Q14`).
#[test]
fn the_mini_beavrs_mesh_is_sound_with_its_planarity_findings_as_information() {
    let (ok, _) = sweepable();
    let r = mesh_sweepable(&ok.join(", "));
    let one = |k: &str| lines(&r.out, k).next().unwrap_or("").to_owned();
    let planar = format!("{{geom.planar: {PLANAR_INFORMATION}}}");
    for (when, sound, sound_codes, flat, flat_codes, grade) in [
        ("before the move", "sound0", "sound0_codes", "flat0", "flat0_codes", "tpre"),
        ("after the move", "sound1", "sound1_codes", "flat1", "flat1_codes", "tpost"),
    ] {
        println!("{when}: sound {} {} flat {} {}", one(sound), one(sound_codes), one(flat), one(flat_codes));
        // (a) and (b): valid, no error of any code, the planarity findings counted as information.
        assert_eq!(
            one(sound),
            format!("true {PLANAR_INFORMATION} {PLANAR_INFORMATION}"),
            "{when}: valid under sound (valid, total, information)"
        );
        assert_eq!(one(sound_codes), planar, "{when}: under sound the only code is geom.planar");
        // (c): the flat verdict stays visible.
        assert_eq!(one(flat), format!("false {PLANAR_INFORMATION}"), "{when}: not valid under flat");
        assert_eq!(one(flat_codes), planar, "{when}: under flat geom.planar is the only code");
        // (d): the Transport profile grades no face on flatness (n_warn, n_fail of the report).
        let row = lines(&r.out, grade)
            .find(|l| l.starts_with("face_flatness "))
            .unwrap_or_else(|| panic!("{when}: no face_flatness row in {:?}", lines(&r.out, grade).collect::<Vec<_>>()));
        let mut f = row.split_whitespace().skip(1);
        let warn: usize = f.next().and_then(|x| x.parse().ok()).unwrap_or_else(|| panic!("{when}: {row}"));
        let fail: usize = f.next().and_then(|x| x.parse().ok()).unwrap_or_else(|| panic!("{when}: {row}"));
        let worst = f.next().unwrap_or("");
        println!("{when}: face flatness under the transport profile: warn {warn}, fail {fail}, smallest {worst}");
        assert_eq!((warn, fail), (0, 0), "{when}: faces graded on flatness by the transport profile (smallest {worst})");
    }
}

/// The sweepable volumes mesh as wedges, with no failed quality metric but the two named below, every
/// volume against its CAD volume, and the meshed volumes plus the refused ones fill the analytic box.
/// Validity under `sound` is asserted by `the_mini_beavrs_mesh_is_sound_with_its_planarity_findings_as_information`
/// (ruling F24). This test bounds the planarity findings that the default criterion (`flat`) still
/// reports, so that they cannot grow unseen: `geom.planar` is the one code that fires, no face is off
/// by 1e-3, and the move adds none.
#[test]
fn the_sweepable_mini_beavrs_volumes_mesh_as_wedges_with_their_cad_volumes() {
    let (ok, n) = sweepable();
    let r = mesh_sweepable(&ok.join(", "));
    let one = |k: &str| lines(&r.out, k).next().unwrap_or("").to_owned();
    // Bound of the defect before the move: only the planarity of the quads between two columns that
    // the near volumes slant (the gradual shift of 3.4e-4 cm over a layer; `morph_caps.rs` shows that
    // every such quad belongs to one of the 18 near volumes).
    let codes0 = one("valid_codes");
    assert_eq!(one("early_loose"), "true 0", "defect bound before the move: no face off by 1e-3");
    assert!(
        one("valid") == "true 0" || codes0.trim_matches(['{', '}']).split(',').all(|c| c.trim().starts_with("geom.planar")),
        "before the move: {codes0}"
    );
    // Bound of the defect after the volume-preserving move: none is added. Until W6-11 the quads next to
    // the circle that a nested cap cuts into a coarser cap were warped, because the move shifted the
    // nodes of a cylinder face and its circles and left the interior alone; since then the columns that
    // hang under a moved node move with it (`volfit.rs`, `planar_move.rs`), and the findings after the
    // move are the findings before it. Same total, same codes.
    let codes = one("bycode");
    assert!(
        one("final_valid") == "true 0" || codes.trim_matches(['{', '}']).split(',').all(|c| c.trim().starts_with("geom.planar")),
        "after the move: {codes}"
    );
    assert_eq!(one("final_valid"), one("valid"), "the move adds no planarity finding");
    assert_eq!(codes, codes0, "the move adds no planarity finding");
    assert_eq!(one("loose"), "true 0", "defect bound after the move: no face off by 1e-3");
    let shapes = one("shapes");
    assert!(shapes.starts_with("{Wedge: ") && !shapes.contains(','), "wedges only: {shapes}");
    // The geometric metrics are clean. Non-orthogonality and the cell determinant fail. The
    // measured cause (beavrs-quality.md sections 0, 3 and 11) is slanted layers in swept volumes whose
    // columns carry the same layer count at different heights. With all 371 volumes swept (W6-10
    // combine, probe.rs): all 308,329 failing faces (faces, not cells) touch a slanted cell; 103,422
    // cells fail the determinant. The thin rings are a smaller second cause (19,523 faces would
    // still fail with horizontal layers). They are reported, not asserted.
    let fails: Vec<String> = lines(&r.out, "metric")
        .filter(|m| !m.starts_with("non_orthogonality") && !m.starts_with("cell_determinant"))
        .filter(|m| m.split_whitespace().nth(1) != Some("0"))
        .map(str::to_owned)
        .collect();
    println!("quality before the move {:?}", lines(&r.out, "pre").collect::<Vec<_>>());
    println!("quality after the move {:?}", lines(&r.out, "metric").collect::<Vec<_>>());
    assert!(r.nonconformal.is_empty(), "not conformal: {:?}", r.nonconformal);
    assert!(fails.is_empty(), "failed quality metrics: {fails:?}");
    let mesh = owner_volumes(&one("by_owner"));
    let cad: BTreeMap<u64, f64> = lines(&r.out, "cad")
        .filter_map(|l| {
            let (id, v) = l.strip_prefix("Volume#")?.split_once(' ')?;
            Some((id.parse().ok()?, v.parse().ok()?))
        })
        .collect();
    assert_eq!(cad.len(), n);
    assert_eq!(mesh.len(), ok.len(), "one mesh volume per sweepable volume");
    let mut worst = 0.0_f64;
    for (id, m) in &mesh {
        let c = cad.get(id).unwrap_or_else(|| panic!("Volume#{id} has no CAD volume"));
        worst = worst.max((m - c).abs() / c);
    }
    println!("{} wedges in {} volumes, worst volume against CAD {worst:.3e}", one("cells"), mesh.len());
    // Flat-walled and curved volumes alike: the moved cylinders keep the CAD volume (ruling W4 of the
    // exit milestone), so the only error left is rounding.
    assert!(worst < 1e-9, "a volume differs from its CAD volume by {worst:.3e} relative");
    // Analytic: the volumes tile the box, whatever the mesh.
    let total_mesh: f64 = mesh.values().sum();
    let refused: f64 = cad.iter().filter(|(id, _)| !mesh.contains_key(id)).map(|(_, c)| c).sum();
    assert!(((total_mesh + refused) - BOX).abs() < 1e-9 * BOX, "{total_mesh} + {refused} against the box {BOX}");
}

/// The same mesh on a second run and on 1 and 4 threads (state, topology and geometry hash).
#[test]
fn the_mini_beavrs_sweep_is_deterministic_across_runs_and_threads() {
    let (ok, _) = sweepable();
    let list = ok.join(", ");
    let go = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("pool");
        pool.install(|| {
            let r = mesh_sweepable(&list);
            (lines(&r.out, "hashes").next().unwrap_or("").to_owned(), r.state)
        })
    };
    let (one, four, again) = (go(1), go(4), go(1));
    assert!(!one.0.is_empty());
    assert_eq!(one, four, "1 thread against 4");
    assert_eq!(one, again, "run twice");
}
