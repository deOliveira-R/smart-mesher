//! The two validity criteria of `mesh.validate` (ruling F24): `flat` and `sound`, on constructed
//! meshes with a known warped face.
#![allow(missing_docs)]

use std::collections::BTreeMap;

use crate::common::*;
use serde_json::json;
use sm_core::{EntityKind, Point3};
use sm_diag::{Severity, VALIDITY_SETTING, ValidateOptions, ValidateReport, ValidityCriterion, validate_mesh};
use sm_mesh_api::reference::{ReferenceBuilder, ReferenceMesh};
use sm_mesh_api::{CellShape, Classification, MeshBuild, MeshEntityRef, MeshRead, SerialAlloc, VertexIx};

fn flat() -> ValidateOptions {
    ValidateOptions { criterion: ValidityCriterion::Flat, ..Default::default() }
}
fn sound() -> ValidateOptions {
    ValidateOptions { criterion: ValidityCriterion::Sound, ..Default::default() }
}

struct Build {
    b: ReferenceBuilder,
    n: u64,
}

impl Build {
    fn new() -> Self {
        Self { b: ReferenceBuilder::new(), n: 0 }
    }
    fn vertices(&mut self, p: &[[f64; 3]]) -> Vec<VertexIx> {
        p.iter()
            .map(|q| {
                self.n += 1;
                let v = self.b.add_vertex(Point3::new(q[0], q[1], q[2])).unwrap();
                self.b.set_class(MeshEntityRef::Vertex(v), Classification::on(id(EntityKind::TopoVertex, self.n))).unwrap();
                v
            })
            .collect()
    }
    fn classify(&mut self, added: &sm_mesh_api::CellAdded, vol: u64) {
        self.b.set_class(MeshEntityRef::Cell(added.cell), Classification::on(id(EntityKind::TopoVolume, vol))).unwrap();
        for sf in &added.faces {
            // Faces shared by two cells are classified once, the second classification is the same face.
            let _ =
                self.b.set_class(MeshEntityRef::Face(sf.face()), Classification::on(id(EntityKind::TopoFace, 1 + sf.face().get() as u64)));
        }
    }
    fn finish(self) -> ReferenceMesh {
        self.b.finish(&mut SerialAlloc::new()).unwrap().mesh
    }
}

/// Unit wedge, vertex 4 moved along the plane of its other side quad so that exactly the side
/// quad `0 1 4 3` (in the plane y = 0) is warped.
fn warped_wedge_points(t: f64) -> [[f64; 3]; 6] {
    [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [1. + t, -t, 1.], [0., 1., 1.]]
}

fn wedge(p: &[[f64; 3]; 6]) -> ReferenceMesh {
    let mut b = Build::new();
    let vs = b.vertices(p);
    let added = b.b.add_cell_from_vertices(CellShape::Wedge, &vs).unwrap();
    b.classify(&added, 1);
    b.finish()
}

fn counts(r: &ValidateReport, code: &str) -> (usize, usize) {
    let n = |s| r.violations.iter().filter(|v| v.code == code && v.severity == s).count();
    (n(Severity::Error), n(Severity::Info))
}

#[test]
fn a_wedge_with_one_warped_side_quad_is_invalid_flat_and_valid_sound_with_one_information_finding() {
    let m = wedge(&warped_wedge_points(0.05));
    let f = validate_mesh(&m, &flat(), None);
    assert!(!f.valid, "{f:?}");
    assert_eq!(f.by_code.get("geom.planar"), Some(&1), "{:?}", f.by_code);
    assert_eq!(f.total, 1, "{:?}", f.by_code);
    assert_eq!(counts(&f, "geom.planar"), (1, 0));
    assert_eq!(f.information, 0);
    assert_eq!(f.criterion, ValidityCriterion::Flat);

    let s = validate_mesh(&m, &sound(), None);
    assert!(s.valid, "{s:?}");
    assert_eq!(s.criterion, ValidityCriterion::Sound);
    assert_eq!(s.by_code.get("geom.planar"), Some(&1), "{:?}", s.by_code);
    assert_eq!((s.total, s.information), (1, 1));
    assert_eq!(counts(&s, "geom.planar"), (0, 1));
    // Same finding, same detail and entity: only the severity differs.
    assert_eq!(s.violations[0].detail, f.violations[0].detail);
    assert_eq!(s.violations[0].entity, f.violations[0].entity);
    // The tolerance is the same: at a larger one the finding is gone under both.
    let loose = ValidateOptions { planarity: 1.0, ..sound() };
    assert_eq!(validate_mesh(&m, &loose, None).total, 0);
}

#[test]
fn the_flat_report_keeps_its_old_json_shape() {
    let m = wedge(&warped_wedge_points(0.05));
    let v = serde_json::to_value(validate_mesh(&m, &flat(), None)).unwrap();
    assert!(v.get("criterion").is_none() && v.get("information").is_none(), "{v}");
    let v = serde_json::to_value(validate_mesh(&m, &sound(), None)).unwrap();
    assert_eq!((v["criterion"].as_str(), v["information"].as_u64(), v["valid"].as_bool()), (Some("sound"), Some(1), Some(true)));
    assert_eq!(v["violations"][0]["severity"], "info");
}

#[test]
fn information_sorts_after_errors_and_warnings() {
    // The order of the severities only: errors, then warnings, then information (a truncated
    // report keeps the errors). No mesh with both kinds is built here.
    assert!(Severity::Error < Severity::Warning && Severity::Warning < Severity::Info);
}

/// A closed convex polyhedron from vertex loops, each oriented outward by the centroid.
fn outward(p: &[[f64; 3]], loops: &[&[usize]], vs: &[VertexIx]) -> Vec<Vec<VertexIx>> {
    let n = p.len() as f64;
    let c = p.iter().fold([0.0; 3], |a, q| [a[0] + q[0] / n, a[1] + q[1] / n, a[2] + q[2] / n]);
    loops
        .iter()
        .map(|l| {
            // Newell normal of the loop
            let mut nrm = [0.0; 3];
            for i in 0..l.len() {
                let (a, b) = (p[l[i]], p[l[(i + 1) % l.len()]]);
                nrm[0] += (a[1] - b[1]) * (a[2] + b[2]);
                nrm[1] += (a[2] - b[2]) * (a[0] + b[0]);
                nrm[2] += (a[0] - b[0]) * (a[1] + b[1]);
            }
            let q = p[l[0]];
            let d = (q[0] - c[0]) * nrm[0] + (q[1] - c[1]) * nrm[1] + (q[2] - c[2]) * nrm[2];
            let mut v: Vec<VertexIx> = l.iter().map(|&i| vs[i]).collect();
            if d < 0.0 {
                v.reverse();
            }
            v
        })
        .collect()
}

fn poly_mesh(p: &[[f64; 3]], loops: &[&[usize]]) -> ReferenceMesh {
    let mut b = Build::new();
    let vs = b.vertices(p);
    let l = outward(p, loops, &vs);
    let refs: Vec<&[VertexIx]> = l.iter().map(|x| x.as_slice()).collect();
    let added = b.b.add_polyhedron(&refs).unwrap();
    b.classify(&added, 1);
    b.finish()
}

/// A pentagonal prism (a polyhedron, not a template shape) whose top vertex 5 is raised, so the
/// top pentagon and the two side quads at that vertex are warped.
fn warped_prism() -> ReferenceMesh {
    let pent = [[1.0, 0.0], [0.31, 0.95], [-0.81, 0.59], [-0.81, -0.59], [0.31, -0.95]];
    let mut p: Vec<[f64; 3]> = pent.iter().map(|q| [q[0], q[1], 0.0]).collect();
    p.extend(pent.iter().map(|q| [q[0], q[1], 1.0]));
    p[5][2] = 1.05;
    let loops: [&[usize]; 7] =
        [&[0, 1, 2, 3, 4], &[5, 6, 7, 8, 9], &[0, 1, 6, 5], &[1, 2, 7, 6], &[2, 3, 8, 7], &[3, 4, 9, 8], &[4, 0, 5, 9]];
    poly_mesh(&p, &loops)
}

#[test]
fn a_warped_polygon_of_a_polyhedral_cell_is_invalid_under_both() {
    let m = warped_prism();
    assert_eq!(m.cell_shape(sm_mesh_api::CellIx::new(0)), CellShape::Polyhedron);
    let f = validate_mesh(&m, &flat(), None);
    let s = validate_mesh(&m, &sound(), None);
    assert!(!f.valid && !s.valid, "{f:?}");
    assert_eq!(f.by_code.get("geom.planar"), Some(&1), "{:?}", f.by_code); // the top pentagon; the side quads stay in vertical planes
    // Nothing of a polyhedron is information: the two reports differ only in their criterion.
    assert_eq!(s.information, 0);
    assert_eq!(counts(&s, "geom.planar"), counts(&f, "geom.planar"));
    assert_eq!(s.by_code, f.by_code);
}

/// The warped wedge quad `0 1 4 3` (plane y = 0) shared with a seven-face polyhedron behind it.
fn wedge_and_polyhedron() -> ReferenceMesh {
    let t = 0.05;
    let mut b = Build::new();
    let w = warped_wedge_points(t);
    let vs = b.vertices(&w);
    let wedge = b.b.add_cell_from_vertices(CellShape::Wedge, &vs).unwrap();
    b.classify(&wedge, 1);
    // Behind the quad: vertices 0' 1' 4' 3' at y = -1 (4' follows 4 along x so the sides stay planar).
    let back = b.vertices(&[[0., -1., 0.], [1., -1., 0.], [1. + t, -1., 1.], [0., -1., 1.]]);
    // Local indices: 0 1 4 3 of the wedge, then 4 5 6 7 = 0' 1' 4' 3'.
    let all = [w[0], w[1], w[4], w[3], [0., -1., 0.], [1., -1., 0.], [1. + t, -1., 1.], [0., -1., 1.]];
    let ids = [vs[0], vs[1], vs[4], vs[3], back[0], back[1], back[2], back[3]];
    // The back quad is split into two triangles, so the cell is not a hex.
    let loops: [&[usize]; 7] = [&[0, 1, 2, 3], &[4, 5, 6], &[4, 6, 7], &[0, 1, 5, 4], &[3, 2, 6, 7], &[0, 3, 7, 4], &[1, 2, 6, 5]];
    let l = outward(&all, &loops, &ids);
    let refs: Vec<&[VertexIx]> = l.iter().map(|x| x.as_slice()).collect();
    let poly = b.b.add_polyhedron(&refs).unwrap();
    b.classify(&poly, 2);
    b.finish()
}

#[test]
fn a_warped_quad_shared_by_a_wedge_and_a_polyhedron_is_invalid_under_both() {
    let m = wedge_and_polyhedron();
    assert_eq!(m.cell_count(), 2);
    assert_eq!(
        (m.cell_shape(sm_mesh_api::CellIx::new(0)), m.cell_shape(sm_mesh_api::CellIx::new(1))),
        (CellShape::Wedge, CellShape::Polyhedron)
    );
    let f = validate_mesh(&m, &flat(), None);
    let s = validate_mesh(&m, &sound(), None);
    assert_eq!(f.by_code.get("geom.planar"), Some(&1), "{:?}", f.by_code);
    assert!(!f.valid && !s.valid, "{s:?}");
    assert_eq!((s.information, counts(&s, "geom.planar")), (0, (1, 0)));
    // The same wedge alone is valid under sound: it is the neighbour that makes the quad an error.
    assert!(validate_mesh(&wedge(&warped_wedge_points(0.05)), &sound(), None).valid);
}

#[test]
fn a_warped_quad_of_a_cell_shape_the_jacobian_test_does_not_cover_is_invalid_under_both() {
    // A pyramid whose quad base is warped: the apex makes the mapped element singular, so its
    // Jacobian sign is not a criterion and the planarity rule stays.
    let mut b = Build::new();
    let vs = b.vertices(&[[0., 0., 0.], [1., 0., 0.], [1., 1., 0.1], [0., 1., 0.], [0.5, 0.5, 1.]]);
    let added = b.b.add_cell_from_vertices(CellShape::Pyramid, &vs).unwrap();
    b.classify(&added, 1);
    let m = b.finish();
    assert!(!sm_mesh_api::jacobian_test_covers(m.cell_shape(sm_mesh_api::CellIx::new(0))));
    let f = validate_mesh(&m, &flat(), None);
    let s = validate_mesh(&m, &sound(), None);
    assert_eq!(f.by_code.get("geom.planar"), Some(&1), "{f:?}");
    assert!(!f.valid && !s.valid, "{s:?}");
    assert_eq!((s.information, counts(&s, "geom.planar")), (0, (1, 0)));
}

#[test]
fn a_folded_wedge_is_invalid_under_both() {
    // The top triangle is the base point-reflected and stretched (sm-mesh-api tests/it/jacobian.rs):
    // every node determinant is positive and the mapped element folds inside.
    let p = [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [-1., 0., 1.], [0., -3., 1.]];
    let m = wedge(&p);
    for o in [flat(), sound()] {
        let r = validate_mesh(&m, &o, None);
        assert!(!r.valid, "{:?}: {r:?}", o.criterion);
        assert_eq!(counts(&r, "geom.jacobian"), (1, 0), "{:?}", o.criterion);
    }
}

fn hex(p: &[[f64; 3]; 8]) -> ReferenceMesh {
    let mut b = Build::new();
    let vs = b.vertices(p);
    let added = b.b.add_cell_from_vertices(CellShape::Hex, &vs).unwrap();
    b.classify(&added, 1);
    b.finish()
}

#[test]
fn a_hex_with_a_warped_quad_is_invalid_flat_and_valid_sound_once_the_hex_jacobian_test_covers_it() {
    // Combine of W6-13: HEX made `jacobian_test_covers(Hex)` true, so CRIT's `sound` reads hex
    // quads like wedge quads. Unit hex, corner (1,1,1) lifted to z = 1.3: only the top quad warps
    // (the two side quads at that corner stay in x = 1 and y = 1).
    let mut p = [[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.], [0., 0., 1.], [1., 0., 1.], [1., 1., 1.], [0., 1., 1.]];
    p[6][2] = 1.3;
    let m = hex(&p);
    assert_eq!(m.cell_shape(sm_mesh_api::CellIx::new(0)), CellShape::Hex);
    assert!(sm_mesh_api::jacobian_test_covers(CellShape::Hex));
    let f = validate_mesh(&m, &flat(), None);
    assert!(!f.valid, "{f:?}");
    assert_eq!((f.total, counts(&f, "geom.planar")), (1, (1, 0)), "{:?}", f.by_code);
    let s = validate_mesh(&m, &sound(), None);
    assert!(s.valid, "{s:?}");
    assert_eq!((s.total, s.information, counts(&s, "geom.planar")), (1, 1, (0, 1)), "{:?}", s.by_code);

    // Top square mapped by diag(-1, -3) and lifted by 2 (sm-mesh-api tests/it/jacobian_hex.rs):
    // every node determinant is positive and J < 0 inside, so it is an error under both.
    let mut q = p;
    for i in 0..4 {
        q[4 + i] = [0.5 - (q[i][0] - 0.5), 0.5 - 3.0 * (q[i][1] - 0.5), 2.0];
    }
    let m = hex(&q);
    for o in [flat(), sound()] {
        let r = validate_mesh(&m, &o, None);
        assert!(!r.valid, "{:?}: {r:?}", o.criterion);
        assert_eq!(counts(&r, "geom.jacobian"), (1, 0), "{:?}", o.criterion);
    }
}

#[test]
fn a_clean_mesh_is_the_same_under_both() {
    let m = wedge(&[[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [1., 0., 1.], [0., 1., 1.]]);
    let (f, s) = (validate_mesh(&m, &flat(), None), validate_mesh(&m, &sound(), None));
    assert!(f.valid && s.valid && f.total == 0 && s.total == 0 && s.information == 0);
}

fn run(rig: &Rig, input: serde_json::Value, settings: Option<&str>) -> Result<serde_json::Value, String> {
    let map: BTreeMap<String, String> = settings.map(|s| (VALIDITY_SETTING.to_owned(), s.to_owned())).into_iter().collect();
    rig.query_with_settings("mesh.validate", input, &map)
}

/// A rig with one wedge-mesh state: the warped wedge inserted by an op.
fn rig_with_warped_wedge() -> Rig {
    let mut r = Rig::new();
    r.apply(CreateBrick { size: [1.0, 1.0, 1.0] }).unwrap();
    r.apply(InsertWedge { t: 0.05 }).unwrap();
    r
}

#[test]
fn the_query_takes_the_project_setting_and_the_parameter_overrides_it() {
    let rig = rig_with_warped_wedge();
    let planar = |v: &serde_json::Value| {
        (v["valid"].as_bool().unwrap(), v["criterion"].as_str().map(str::to_owned), v["by_code"]["geom.planar"].as_u64())
    };
    // No setting, no parameter: flat, the report does not carry the field.
    let v = run(&rig, json!({}), None).unwrap();
    assert_eq!(planar(&v), (false, None, Some(1)), "{v}");
    // The project setting.
    let v = run(&rig, json!({}), Some("sound")).unwrap();
    assert_eq!(planar(&v), (true, Some("sound".into()), Some(1)), "{v}");
    let v = run(&rig, json!({}), Some("flat")).unwrap();
    assert_eq!(planar(&v), (false, None, Some(1)), "{v}");
    // The parameter wins over the setting, both ways.
    let v = run(&rig, json!({"criterion": "flat"}), Some("sound")).unwrap();
    assert_eq!(planar(&v), (false, None, Some(1)), "{v}");
    let v = run(&rig, json!({"criterion": "sound"}), Some("flat")).unwrap();
    assert_eq!(planar(&v), (true, Some("sound".into()), Some(1)), "{v}");
    let v = run(&rig, json!({"criterion": "sound"}), None).unwrap();
    assert_eq!(planar(&v), (true, Some("sound".into()), Some(1)), "{v}");
}

#[test]
fn anything_else_than_flat_or_sound_is_a_typed_error() {
    let rig = rig_with_warped_wedge();
    for bad in ["strict", "Sound", "", "FLAT"] {
        let e = run(&rig, json!({"criterion": bad}), None).unwrap_err();
        assert!(e.contains("flat") && e.contains("sound"), "{bad}: {e}");
    }
    assert!(run(&rig, json!({"criterion": 3}), None).is_err());
    // A setting the project holds that is not a criterion is refused too, not silently flat.
    let e = run(&rig, json!({}), Some("strict")).unwrap_err();
    assert!(e.contains("validity") && e.contains("sound"), "{e}");
    // ...unless the call names its own.
    assert!(run(&rig, json!({"criterion": "flat"}), Some("strict")).is_ok());
}

#[test]
fn the_report_is_bit_identical_across_runs_and_threads() {
    for m in [wedge(&warped_wedge_points(0.05)), wedge_and_polyhedron(), warped_prism()] {
        for o in [flat(), sound()] {
            let one = |t: usize| {
                rayon::ThreadPoolBuilder::new()
                    .num_threads(t)
                    .build()
                    .unwrap()
                    .install(|| serde_json::to_vec(&validate_mesh(&m, &o, None)).unwrap())
            };
            let a = one(1);
            assert_eq!(a, one(1), "run twice");
            assert_eq!(a, one(4), "1 thread vs 4");
        }
    }
}
