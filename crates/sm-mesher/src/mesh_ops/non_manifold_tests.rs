//! W5C: the real error shape of a non-manifold shell reaches `failed()` as the typed code.
//!
//! The driver replans after the tet scheme's `Geometry` refusal, and the planner then records
//! `tetmesh` as `Rejected` (message embedding the original text), so these tests go through the
//! real `Driver` and the real `tetmesh` rather than hand-built errors.

use super::*;
use sm_core::{EntityId, EntityKind, Point3};
use sm_mesh_api::SerialAlloc;
use sm_mesh_api::reference::ReferenceBuilder;
use sm_scheme_api::geom::snap_to_face;
use sm_scheme_api::stubs::{Equal, brick_setup};
use sm_scheme_api::{
    Applicability, Caps, ElemShape, FailureKind, GenCtx, GenerateFailure, IntervalCtx, IntervalSink, NodeKey, Patch, PatchBuilder, Phase,
    PlanCtx, ReferenceCornerPicker, ReferenceIntervalSolver, Requirements, Scheme, SchemeDim, SchemeName, SchemeRegistry, Sequential,
    Target, VertexRule,
};
use sm_scheme_tet::{SurfaceInput, TetError, TetOptions, tetrahedralize};

/// Structured-grid triangle scheme that emits every triangle of `doubled_face` twice.
struct Doubler {
    doubled_face: EntityId,
}

impl Scheme for Doubler {
    fn name(&self) -> &str {
        "doubler"
    }
    fn dim(&self) -> sm_scheme_api::SchemeDim {
        SchemeDim::Surface
    }
    fn caps(&self, _p: &Params) -> Caps {
        Caps::TRI
    }
    fn applicability(&self, _cx: &PlanCtx<'_>, target: Target, _p: &Params) -> Applicability {
        match target {
            Target::Surface(_) => Applicability::yes(30, "four-sided grid split into triangles"),
            _ => Applicability::no("not a surface"),
        }
    }
    fn requirements(&self, _cx: &PlanCtx<'_>, target: Target, _p: &Params, out: &mut Requirements<'_>) -> sm_scheme_api::Result<()> {
        if let Target::Surface(f) = target {
            out.vertex_rule(f, VertexRule::Map);
        }
        Ok(())
    }
    fn interval_constraints(
        &self,
        cx: &IntervalCtx<'_>,
        target: Target,
        _p: &Params,
        out: &mut IntervalSink<'_>,
    ) -> sm_scheme_api::Result<()> {
        let Target::Surface(f) = target else { return Ok(()) };
        let layout = cx.layout(f).ok_or_else(|| SchemeError::Input(format!("{f} has no layout")))?;
        let edges = |k: usize| -> Vec<EntityId> { layout.sides[k].coedges.iter().map(|c| c.edge).collect() };
        out.equal(&edges(0), &edges(2));
        out.equal(&edges(1), &edges(3));
        Ok(())
    }
    fn generate(&self, cx: &GenCtx<'_>, target: Target, _p: &Params) -> Result<Patch, GenerateFailure> {
        let fatal = |r: String| GenerateFailure::fatal(target, "doubler", r);
        let Target::Surface(f) = target else { return Err(fatal("not a surface".into())) };
        let side = |k: usize| cx.side_nodes(f, k).ok_or_else(|| fatal(format!("side {k} unavailable")));
        let (s0, s1, s2, s3) = (side(0)?, side(1)?, side(2)?, side(3)?);
        let (ni, nj) = (s0.len(), s1.len());
        let mut keys = vec![NodeKey::new(f, u32::MAX); ni * nj];
        for i in 0..ni {
            keys[i] = s0[i];
            keys[(nj - 1) * ni + i] = s2[ni - 1 - i];
        }
        for j in 0..nj {
            keys[j * ni + ni - 1] = s1[j];
            keys[j * ni] = s3[nj - 1 - j];
        }
        let pt = |k: NodeKey| cx.point(k).ok_or_else(|| fatal(format!("node {k:?} missing")));
        let mut pb = PatchBuilder::new(target);
        let mut idx = vec![0u32; ni * nj];
        let (p00, p10, p01, p11) = (pt(keys[0])?, pt(keys[ni - 1])?, pt(keys[(nj - 1) * ni])?, pt(keys[nj * ni - 1])?);
        for j in 0..nj {
            for i in 0..ni {
                let at = j * ni + i;
                if i == 0 || j == 0 || i == ni - 1 || j == nj - 1 {
                    idx[at] = pb.refer(keys[at]);
                    continue;
                }
                let (u, v) = (i as f64 / (ni - 1) as f64, j as f64 / (nj - 1) as f64);
                let lerp = |a: Point3, b: Point3, t: f64| a + (b - a) * t;
                let p = lerp(lerp(p00, p10, u), lerp(p01, p11, u), v);
                let (p, param) = snap_to_face(cx.input.topo, f, p)
                    .map_err(|e| GenerateFailure::new(target, "doubler", FailureKind::Geometry, e.to_string()))?;
                let key = NodeKey::new(f, ((j - 1) * (ni - 2) + (i - 1)) as u32);
                idx[at] = pb.node(key, p, param);
            }
        }
        let copies = if f == self.doubled_face { 2 } else { 1 };
        for j in 0..nj - 1 {
            for i in 0..ni - 1 {
                let (a, b, c, d) = (idx[j * ni + i], idx[j * ni + i + 1], idx[(j + 1) * ni + i + 1], idx[(j + 1) * ni + i]);
                for _ in 0..copies {
                    pb.push(ElemShape::Tri, &[a, b, c]);
                    pb.push(ElemShape::Tri, &[a, c, d]);
                }
            }
        }
        Ok(pb.finish())
    }
}

#[test]
fn a_doubled_face_through_the_real_driver_gets_the_geometry_code() {
    let (topo, ids, _) = brick_setup([1.0; 3]);
    let doubled = ids.faces[2];
    let mut reg = SchemeRegistry::new();
    reg.register(Box::new(Equal)).expect("equal");
    reg.register(Box::new(Doubler { doubled_face: doubled })).expect("doubler");
    sm_scheme_tet::register(&mut reg).expect("tetmesh");
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let driver = Driver::new(&reg, &solver, &picker);
    let model = sm_model_api::Model::new();
    let sel = [ids.volume];
    let input = MeshInput::new(&topo, &model, &WholeFaces, &sel);
    let e = driver
        .mesh(&input, &MeshIntent::default(), &Sequential, ReferenceBuilder::new(), &mut SerialAlloc::new())
        .err()
        .expect("a doubled face is refused");
    let err = failed(e);
    assert_eq!(err.code(), "failed");
    let r = err.refusal().expect("typed refusal");
    assert_eq!(r.code, "mesh.non_manifold_surface");
    let m = err.to_string();
    assert!(m.starts_with("mesh.non_manifold_surface: "), "{m}");
    assert!(m.contains(&doubled.to_string()), "names {doubled}: {m}");
}

fn load_fixture() -> SurfaceInput {
    let txt = include_str!("../../../sm-scheme-tet/tests/data/small_hole_nonmanifold.surf");
    let mut it = txt.lines().filter(|l| !l.starts_with('#'));
    let h: Vec<usize> = it.next().expect("header").split(' ').map(|x| x.parse().expect("n")).collect();
    let mut row = || -> Vec<String> { it.next().expect("row").split(' ').map(str::to_string).collect() };
    let points = (0..h[0])
        .map(|_| {
            let v = row();
            [0, 1, 2].map(|k| v[k].parse::<f64>().expect("f64"))
        })
        .collect();
    let tris = (0..h[1])
        .map(|_| {
            let v = row();
            [0, 1, 2].map(|k| v[k].parse::<u32>().expect("u32"))
        })
        .collect();
    SurfaceInput { points, tris }
}

#[test]
fn the_committed_fixture_error_gets_the_code_in_every_recorded_shape() {
    let tet = tetrahedralize(&load_fixture(), &TetOptions::default()).expect_err("fixture shell is non-manifold");
    assert!(matches!(tet, TetError::NonManifold { .. }));
    let face = EntityId::new(EntityKind::TopoFace, 3).expect("id");
    let text = format!("{tet} on {face}; suggested action: remesh");
    let t = Target::Volume(EntityId::new(EntityKind::TopoVolume, 1).expect("id"));
    let direct = GenerateFailure::new(t, "tetmesh", FailureKind::Geometry, text.clone()).with_code("mesh.non_manifold_surface");
    let wrapped = format!("rejected after a Geometry failure in Generate: tetmesh failed on {t:?} (Geometry): {text}");
    let rejected =
        Attempt::new(t, SchemeName::new("tetmesh"), Phase::Generate, FailureKind::Rejected, wrapped).with_code("mesh.non_manifold_surface");
    let errs = [
        SchemeError::Generate(direct),
        SchemeError::NoApplicableScheme { target: t, tried: vec![rejected.clone()], imposed_by: vec![] },
        SchemeError::ReplanLimit { attempts: vec![rejected] },
    ];
    for e in errs {
        let err = failed(e);
        assert_eq!(err.code(), "failed");
        assert_eq!(err.refusal().expect("typed refusal").code, "mesh.non_manifold_surface");
        let m = err.to_string();
        assert!(m.starts_with("mesh.non_manifold_surface: "), "{m}");
        assert!(m.contains(&face.to_string()) && m.contains("surface is non-manifold"), "{m}");
    }
}

#[test]
fn a_rejected_attempt_of_another_scheme_or_text_keeps_its_message() {
    let t = Target::Volume(EntityId::new(EntityKind::TopoVolume, 1).expect("id"));
    let other_text = Attempt::new(t, SchemeName::new("tetmesh"), Phase::Generate, FailureKind::Rejected, "rejected: boom");
    let other_scheme = Attempt::new(t, SchemeName::new("hexmesh"), Phase::Generate, FailureKind::Rejected, "surface is non-manifold");
    for a in [other_text, other_scheme] {
        let e = SchemeError::NoApplicableScheme { target: t, tried: vec![a], imposed_by: vec![] };
        let OpError::Failed(m) = failed(e) else { panic!("expected Failed") };
        assert!(!m.contains("mesh.non_manifold_surface"), "{m}");
    }
}
