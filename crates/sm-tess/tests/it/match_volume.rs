//! Display-grade volume match: analytic volumes, watertightness, skips, errors, determinism.

use crate::common;

use common::{all_faces, build, digest, p64, pool};
use sm_core::{EntityId, Point3};
use sm_tess::{TessError, TessOptions, Tessellation, match_volume, tessellate};
use sm_topo_api::fixtures::{brick, cylinder, sphere};

const PI: f64 = core::f64::consts::PI;

/// Divergence-theorem volume of all triangles about reference point `o`.
fn volume(t: &Tessellation, o: [f64; 3]) -> f64 {
    let mut s = 0.0;
    for tri in t.indices.as_chunks::<3>().0.iter() {
        let [a, b, c] = [0, 1, 2].map(|k| {
            let p = p64(t, tri[k]);
            [p[0] - o[0], p[1] - o[1], p[2] - o[2]]
        });
        let cr = [b[1] * c[2] - b[2] * c[1], b[2] * c[0] - b[0] * c[2], b[0] * c[1] - b[1] * c[0]];
        s += a[0] * cr[0] + a[1] * cr[1] + a[2] * cr[2];
    }
    s / 6.0
}

/// Every undirected triangle edge is used by exactly two triangles.
fn assert_closed(t: &Tessellation) {
    let mut m = std::collections::BTreeMap::new();
    for tri in t.indices.as_chunks::<3>().0.iter() {
        for k in 0..3 {
            let (a, b) = (tri[k], tri[(k + 1) % 3]);
            *m.entry((a.min(b), a.max(b))).or_insert(0u32) += 1;
        }
    }
    assert!(m.values().all(|&n| n == 2), "mesh is not closed");
}

fn opts(c: f64) -> TessOptions {
    TessOptions::with_chord(c)
}

#[test]
fn cylinder_volume_is_exact_and_watertight() {
    let (r, h) = (0.41, 3.66);
    let exact = PI * r * r * h;
    let (c, ids) = build(|t| cylinder(t, r, h));
    for chord in [0.0025, 0.0183] {
        let mut t = tessellate(&c, &all_faces(&c), &opts(chord)).unwrap();
        let before = volume(&t, [0.0; 3]);
        assert!(before < exact, "inscribed mesh is smaller");
        let rep = match_volume(&mut t, &c, &[ids.volume]).unwrap();
        assert_eq!(rep.matched.len(), 1);
        let m = &rep.matched[0];
        assert!((m.target / exact - 1.0).abs() < 1e-6, "target {} vs {exact}", m.target);
        assert!((m.before / before - 1.0).abs() < 1e-12);
        for o in [[0.0; 3], [5.0, -3.0, 2.0], [0.1, 0.2, 100.0]] {
            let v = volume(&t, o);
            assert!((v / exact - 1.0).abs() < 1e-6, "chord {chord} ref {o:?}: {v} vs {exact} (before {before})");
        }
        assert_closed(&t);
        assert!((m.after / exact - 1.0).abs() < 1e-6);
        eprintln!(
            "cylinder chord {chord}: before {:+.4}%, after {:+.2e}, scale {:.6}, tris {}",
            100.0 * (before / exact - 1.0),
            volume(&t, [0.0; 3]) / exact - 1.0,
            m.scale,
            t.triangle_count()
        );
    }
}

#[test]
fn sphere_volume_is_exact() {
    let (c, ids) = build(|t| sphere(t, 1.0));
    let mut t = tessellate(&c, &all_faces(&c), &opts(0.01)).unwrap();
    let before = volume(&t, [0.0; 3]);
    match_volume(&mut t, &c, &[ids.volume]).unwrap();
    let exact = 4.0 * PI / 3.0;
    assert!(before < exact);
    for o in [[0.0; 3], [2.0, 1.0, -1.0]] {
        assert!((volume(&t, o) / exact - 1.0).abs() < 1e-6, "{} vs {exact}", volume(&t, o));
    }
    assert_closed(&t);
}

#[test]
fn brick_is_skipped_and_untouched_and_errors_are_typed() {
    let (c, ids) = build(|t| brick(t, Point3::new(0.0, 0.0, 0.0), [1.0, 2.0, 3.0]));
    let mut t = tessellate(&c, &all_faces(&c), &opts(0.01)).unwrap();
    let before = t.clone();
    let rep = match_volume(&mut t, &c, &[ids.volume]).unwrap();
    assert!(rep.matched.is_empty() && rep.skipped.len() == 1);
    assert_eq!(t, before);
    assert_eq!(match_volume(&mut t, &c, &[]), Err(TessError::NoVolumes));
    let face: EntityId = ids.faces[0];
    assert_eq!(match_volume(&mut t, &c, &[face]), Err(TessError::NotAVolume(face)));
}

#[test]
fn deterministic_across_runs_and_threads() {
    let (c, ids) = build(|t| cylinder(t, 0.41, 3.66));
    let run = || {
        let mut t = tessellate(&c, &all_faces(&c), &opts(0.0025)).unwrap();
        match_volume(&mut t, &c, &[ids.volume]).unwrap();
        digest(&t)
    };
    let a = pool(1, run);
    assert_eq!(a, pool(1, run));
    assert_eq!(a, pool(4, run));
    assert_eq!(a, run());
}

// ---------------------------------------------------------------------------- shared faces

use core::f64::consts::TAU;
use sm_core::Vector3;
use sm_geom_api::{Circle, CurveDef, Cylinder, Frame, Interval, Line, Line2, PCurve, Plane, SurfaceDef, Uv};
use sm_topo_api::fixtures::FixtureError;
use sm_topo_api::{
    CoedgeKey, CoedgeSpec, CurveCarrier, FaceUseSpec, Sense, ShellKind, ShellSpec, Side, SurfaceCarrier, TopologyEdit, TopologyView,
};

struct Stack {
    lower: EntityId,
    upper: EntityId,
}

/// Two coaxial cylinders of radius `r` stacked at `z = h1` that share the planar cap there. The
/// cap's normal is `+z`: it faces out of the lower volume and into the upper one.
fn stacked<E: TopologyEdit + ?Sized>(topo: &mut E, r: f64, h1: f64, h2: f64) -> Result<Stack, FixtureError> {
    let (x, z) = (Vector3::new(1.0, 0.0, 0.0), Vector3::new(0.0, 0.0, 1.0));
    let zs = [0.0, h1, h1 + h2];
    let vs: Vec<EntityId> = zs.iter().map(|&h| topo.make_vertex(Point3::new(r, 0.0, h))).collect::<Result<_, _>>()?;
    let full = Interval::new(0.0, TAU);
    let mut circles = Vec::new();
    for (k, &h) in zs.iter().enumerate() {
        let frame = Frame::from_zx(Point3::new(0.0, 0.0, h), z, x)?;
        let c = topo.shapes_mut()?.add_curve(CurveDef::Circle(Circle::new(frame, r)?))?;
        circles.push(topo.make_edge(vs[k], vs[k], Some(CurveCarrier { curve: c, range: full, sense: Sense::Forward }))?);
    }
    let mut seams = Vec::new();
    for (k, h) in [h1, h2].into_iter().enumerate() {
        let c = topo.shapes_mut()?.add_curve(CurveDef::Line(Line::new(Point3::new(r, 0.0, zs[k]), z)?))?;
        seams.push(topo.make_edge(
            vs[k],
            vs[k + 1],
            Some(CurveCarrier { curve: c, range: Interval::new(0.0, h), sense: Sense::Forward }),
        )?);
    }
    let plane = |topo: &mut E, h: f64, nz: f64| -> Result<EntityId, FixtureError> {
        let f = Frame::from_zx(Point3::new(0.0, 0.0, h), Vector3::new(0.0, 0.0, nz), x)?;
        Ok(topo.shapes_mut()?.add_surface(SurfaceDef::Plane(Plane { frame: f }))?)
    };
    let (sb, sm, st) = (plane(topo, 0.0, -1.0)?, plane(topo, h1, 1.0)?, plane(topo, h1 + h2, 1.0)?);
    let cap = |topo: &mut E, e, sense, s| -> Result<EntityId, FixtureError> {
        Ok(topo.make_face(&[&[CoedgeSpec { edge: e, sense }]], Some(SurfaceCarrier { surface: s, sense: Sense::Forward }))?)
    };
    let f_bot = cap(topo, circles[0], Sense::Reversed, sb)?;
    let f_mid = cap(topo, circles[1], Sense::Forward, sm)?;
    let f_top = cap(topo, circles[2], Sense::Forward, st)?;
    let mut lats = Vec::new();
    for k in 0..2 {
        let h = [h1, h2][k];
        let lo = CoedgeSpec { edge: circles[k], sense: Sense::Forward };
        let hi = CoedgeSpec { edge: circles[k + 1], sense: Sense::Reversed };
        let l = [lo, CoedgeSpec { edge: seams[k], sense: Sense::Forward }, hi, CoedgeSpec { edge: seams[k], sense: Sense::Reversed }];
        let s = topo.shapes_mut()?.add_surface(SurfaceDef::Cylinder(Cylinder::new(Frame::at(Point3::new(0.0, 0.0, 0.0)), r)?))?;
        let f = topo.make_face(&[&l], Some(SurfaceCarrier { surface: s, sense: Sense::Forward }))?;
        let line2 = |o: (f64, f64), d: (f64, f64), range| PCurve::Line2(Line2 { origin: Uv::new(o.0, o.1), dir: Uv::new(d.0, d.1), range });
        let key = |edge, side| CoedgeKey { face: f, edge, side };
        topo.set_pcurve(key(circles[k], Side::Left), Some(line2((0.0, zs[k]), (1.0, 0.0), full)))?;
        topo.set_pcurve(key(seams[k], Side::Left), Some(line2((TAU, zs[k]), (0.0, 1.0), Interval::new(0.0, h))))?;
        topo.set_pcurve(key(circles[k + 1], Side::Right), Some(line2((0.0, zs[k + 1]), (1.0, 0.0), full)))?;
        topo.set_pcurve(key(seams[k], Side::Right), Some(line2((0.0, zs[k]), (0.0, 1.0), Interval::new(0.0, h))))?;
        lats.push(f);
    }
    let use_ = |face, side| FaceUseSpec { face, side };
    let lo_uses = [use_(f_bot, Side::Left), use_(f_mid, Side::Left), use_(lats[0], Side::Left)];
    let up_uses = [use_(f_mid, Side::Right), use_(f_top, Side::Left), use_(lats[1], Side::Left)];
    let lower = topo.make_volume(&[ShellSpec { kind: ShellKind::Outer, uses: &lo_uses }])?;
    let upper = topo.make_volume(&[ShellSpec { kind: ShellKind::Outer, uses: &up_uses }])?;
    Ok(Stack { lower, upper })
}

/// Enclosed volume of `vol` alone, from its own face uses (independent of `matchvol`).
fn volume_of(t: &Tessellation, c: &dyn TopologyView, vol: EntityId, o: [f64; 3]) -> f64 {
    let mut s = 0.0;
    for inc in c.boundary(vol) {
        let sign = if inc.side == Side::Left { 1.0 } else { -1.0 };
        for tri in t.face_indices(inc.cell).unwrap().as_chunks::<3>().0.iter() {
            let [a, b, cc] = [0, 1, 2].map(|k| {
                let p = p64(t, tri[k]);
                [p[0] - o[0], p[1] - o[1], p[2] - o[2]]
            });
            let cr = [b[1] * cc[2] - b[2] * cc[1], b[2] * cc[0] - b[0] * cc[2], b[0] * cc[1] - b[1] * cc[0]];
            s += sign * (a[0] * cr[0] + a[1] * cr[1] + a[2] * cr[2]);
        }
    }
    s / 6.0
}

#[test]
fn volumes_sharing_a_cap_are_matched_with_the_right_orientation() {
    let (r, h1, h2) = (0.4, 1.0, 0.5);
    let (c, s) = build(|t| stacked(t, r, h1, h2));
    let faces = all_faces(&c);
    for (vol, h) in [(s.lower, h1), (s.upper, h2)] {
        let exact = PI * r * r * h;
        let mut t = tessellate(&c, &faces, &opts(0.01)).unwrap();
        let before = volume_of(&t, &c, vol, [0.0; 3]);
        assert!(before < exact);
        let rep = match_volume(&mut t, &c, &[vol]).unwrap();
        let m = &rep.matched[0];
        assert!((m.target / exact - 1.0).abs() < 1e-6, "target {} vs {exact}", m.target);
        assert!((m.before / before - 1.0).abs() < 1e-9, "before {} vs {before}", m.before);
        for o in [[0.0; 3], [3.0, -2.0, 7.0], [0.1, 0.2, -40.0]] {
            let v = volume_of(&t, &c, vol, o);
            assert!((v / exact - 1.0).abs() < 1e-6, "{vol:?} ref {o:?}: {v} vs {exact}");
        }
        assert!((m.after / exact - 1.0).abs() < 1e-6);
        // This volume's own shell is closed (the whole mesh is not: the cap is shared by three).
        let mut edges = std::collections::BTreeMap::new();
        for inc in c.boundary(vol) {
            for tri in t.face_indices(inc.cell).unwrap().as_chunks::<3>().0.iter() {
                for k in 0..3 {
                    let (a, b) = (tri[k], tri[(k + 1) % 3]);
                    *edges.entry((a.min(b), a.max(b))).or_insert(0u32) += 1;
                }
            }
        }
        assert!(edges.values().all(|&n| n == 2));
    }
}

#[test]
fn coupled_volumes_share_one_scale_and_are_both_exact() {
    let (r, h1, h2) = (0.4, 1.0, 0.5);
    let (c, s) = build(|t| stacked(t, r, h1, h2));
    let faces = all_faces(&c);
    let mut t = tessellate(&c, &faces, &opts(0.01)).unwrap();
    // Each volume alone gives the same scale; the pair must give that scale too.
    let alone: Vec<f64> = [s.lower, s.upper]
        .iter()
        .map(|&v| {
            let mut t1 = tessellate(&c, &faces, &opts(0.01)).unwrap();
            match_volume(&mut t1, &c, &[v]).unwrap().matched[0].scale
        })
        .collect();
    assert!((alone[0] / alone[1] - 1.0).abs() < 1e-9, "{alone:?}");
    let rep = match_volume(&mut t, &c, &[s.lower, s.upper]).unwrap();
    assert_eq!(rep.matched.len(), 2);
    for (m, (vol, h)) in rep.matched.iter().zip([(s.lower, h1), (s.upper, h2)]) {
        let exact = PI * r * r * h;
        assert_eq!(m.volume, vol);
        assert!((m.target / exact - 1.0).abs() < 1e-6);
        assert!((m.scale / alone[0] - 1.0).abs() < 1e-7, "joint {} vs alone {}", m.scale, alone[0]);
        for o in [[0.0; 3], [3.0, -2.0, 7.0], [0.1, 0.2, -40.0]] {
            let v = volume_of(&t, &c, vol, o);
            assert!((v / exact - 1.0).abs() < 1e-6, "{vol:?} ref {o:?}: {v} vs {exact}");
        }
        let now = volume_of(&t, &c, vol, [0.0; 3]);
        assert!((m.after - now).abs() < 1e-9 * exact, "reported {} vs final {now}", m.after);
    }
}

/// A cylinder whose lateral face has its normal toward the axis, so the volume uses it from the
/// right (as when the face is shared with an outer annulus that uses it from the left).
fn right_lateral<E: TopologyEdit + ?Sized>(topo: &mut E, r: f64, h: f64) -> Result<EntityId, FixtureError> {
    let (x, z) = (Vector3::new(1.0, 0.0, 0.0), Vector3::new(0.0, 0.0, 1.0));
    let vs = [topo.make_vertex(Point3::new(r, 0.0, 0.0))?, topo.make_vertex(Point3::new(r, 0.0, h))?];
    let full = Interval::new(0.0, TAU);
    let mut circles = Vec::new();
    for (k, zz) in [0.0, h].into_iter().enumerate() {
        let frame = Frame::from_zx(Point3::new(0.0, 0.0, zz), z, x)?;
        let c = topo.shapes_mut()?.add_curve(CurveDef::Circle(Circle::new(frame, r)?))?;
        circles.push(topo.make_edge(vs[k], vs[k], Some(CurveCarrier { curve: c, range: full, sense: Sense::Forward }))?);
    }
    let sc = topo.shapes_mut()?.add_curve(CurveDef::Line(Line::new(Point3::new(r, 0.0, 0.0), z)?))?;
    let seam = topo.make_edge(vs[0], vs[1], Some(CurveCarrier { curve: sc, range: Interval::new(0.0, h), sense: Sense::Forward }))?;
    let plane = |topo: &mut E, zz: f64, nz: f64| -> Result<EntityId, FixtureError> {
        let f = Frame::from_zx(Point3::new(0.0, 0.0, zz), Vector3::new(0.0, 0.0, nz), x)?;
        Ok(topo.shapes_mut()?.add_surface(SurfaceDef::Plane(Plane { frame: f }))?)
    };
    let (sb, st) = (plane(topo, 0.0, -1.0)?, plane(topo, h, 1.0)?);
    let cap = |topo: &mut E, e, sense, s| -> Result<EntityId, FixtureError> {
        Ok(topo.make_face(&[&[CoedgeSpec { edge: e, sense }]], Some(SurfaceCarrier { surface: s, sense: Sense::Forward }))?)
    };
    let f_bot = cap(topo, circles[0], Sense::Reversed, sb)?;
    let f_top = cap(topo, circles[1], Sense::Forward, st)?;
    let l = [
        CoedgeSpec { edge: seam, sense: Sense::Forward },
        CoedgeSpec { edge: circles[1], sense: Sense::Forward },
        CoedgeSpec { edge: seam, sense: Sense::Reversed },
        CoedgeSpec { edge: circles[0], sense: Sense::Reversed },
    ];
    let s = topo.shapes_mut()?.add_surface(SurfaceDef::Cylinder(Cylinder::new(Frame::at(Point3::new(0.0, 0.0, 0.0)), r)?))?;
    let f = topo.make_face(&[&l], Some(SurfaceCarrier { surface: s, sense: Sense::Reversed }))?;
    let line2 = |o: (f64, f64), d: (f64, f64), range| PCurve::Line2(Line2 { origin: Uv::new(o.0, o.1), dir: Uv::new(d.0, d.1), range });
    let key = |edge, side| CoedgeKey { face: f, edge, side };
    topo.set_pcurve(key(circles[0], Side::Right), Some(line2((0.0, 0.0), (1.0, 0.0), full)))?;
    topo.set_pcurve(key(seam, Side::Right), Some(line2((0.0, 0.0), (0.0, 1.0), Interval::new(0.0, h))))?;
    topo.set_pcurve(key(circles[1], Side::Left), Some(line2((0.0, h), (1.0, 0.0), full)))?;
    topo.set_pcurve(key(seam, Side::Left), Some(line2((TAU, 0.0), (0.0, 1.0), Interval::new(0.0, h))))?;
    // The outer region (closed by two inward-facing discs) takes the left side first; a first
    // use from the right would be normalised to the left by the orientation rule.
    let (s0, s1) = (plane(topo, 0.0, 1.0)?, plane(topo, h, -1.0)?);
    let (d0, d1) = (cap(topo, circles[0], Sense::Forward, s0)?, cap(topo, circles[1], Sense::Reversed, s1)?);
    let outer =
        [FaceUseSpec { face: f, side: Side::Left }, FaceUseSpec { face: d0, side: Side::Left }, FaceUseSpec { face: d1, side: Side::Left }];
    topo.make_volume(&[ShellSpec { kind: ShellKind::Outer, uses: &outer }])?;
    let uses = [
        FaceUseSpec { face: f_bot, side: Side::Left },
        FaceUseSpec { face: f_top, side: Side::Left },
        FaceUseSpec { face: f, side: Side::Right },
    ];
    Ok(topo.make_volume(&[ShellSpec { kind: ShellKind::Outer, uses: &uses }])?)
}

#[test]
fn lateral_face_used_from_the_right_is_oriented_by_its_use() {
    let (r, h) = (0.4, 1.0);
    let exact = PI * r * r * h;
    let (c, vol) = build(|t| right_lateral(t, r, h));
    assert!(c.boundary(vol).iter().any(|i| i.side == Side::Right), "sides {:?}", c.boundary(vol));
    let mut t = tessellate(&c, &all_faces(&c), &opts(0.01)).unwrap();
    let before = volume_of(&t, &c, vol, [0.0; 3]);
    assert!(before > 0.0 && before < exact, "independent signed volume {before} vs {exact}");
    let rep = match_volume(&mut t, &c, &[vol]).unwrap();
    let m = &rep.matched[0];
    assert!((m.before / before - 1.0).abs() < 1e-9, "before {} vs {before}", m.before);
    assert!((m.target / exact - 1.0).abs() < 1e-6);
    for o in [[0.0; 3], [3.0, -2.0, 7.0], [0.1, 0.2, -40.0]] {
        let v = volume_of(&t, &c, vol, o);
        assert!((v / exact - 1.0).abs() < 1e-6, "ref {o:?}: {v} vs {exact}");
    }
    assert!((m.after / exact - 1.0).abs() < 1e-6);
}

#[test]
fn independent_volumes_in_one_request_report_final_volumes() {
    let (c, (a, b)) = build(|t| Ok((sm_topo_api::fixtures::cylinder(t, 0.4, 1.0)?, sm_topo_api::fixtures::cylinder(t, 0.25, 2.0)?)));
    let mut t = tessellate(&c, &all_faces(&c), &opts(0.01)).unwrap();
    let rep = match_volume(&mut t, &c, &[a.volume, b.volume]).unwrap();
    assert_eq!(rep.matched.len(), 2);
    for (m, exact) in rep.matched.iter().zip([PI * 0.16, PI * 0.0625 * 2.0]) {
        let now = volume_of(&t, &c, m.volume, [0.0; 3]);
        assert!((now / exact - 1.0).abs() < 1e-6, "{now} vs {exact}");
        assert!((m.after - now).abs() < 1e-9 * exact, "reported {} vs final {now}", m.after);
    }
}

/// Cylinder + brick in one request: the brick is skipped, the cylinder still matched.
#[test]
fn unsupported_volume_does_not_block_the_supported_ones() {
    let (c, (cy, br)) = build(|t| Ok((cylinder(t, 0.4, 1.0)?, brick(t, Point3::new(5.0, 0.0, 0.0), [1.0, 2.0, 3.0])?)));
    let mut t = tessellate(&c, &all_faces(&c), &opts(0.01)).unwrap();
    let rep = match_volume(&mut t, &c, &[br.volume, cy.volume]).unwrap();
    assert_eq!(rep.matched.len(), 1);
    assert_eq!(rep.matched[0].volume, cy.volume);
    assert!((volume_of(&t, &c, cy.volume, [0.0; 3]) / (PI * 0.16) - 1.0).abs() < 1e-6);
    assert_eq!(rep.skipped.len(), 1);
    assert_eq!(rep.skipped[0].volume, br.volume);
    assert!(rep.skipped[0].reason.contains("no curved face"), "{}", rep.skipped[0].reason);
}

fn volume_positions(t: &Tessellation, c: &dyn TopologyView, vol: EntityId) -> Vec<f32> {
    let mut v = Vec::new();
    for &f in c.volume_faces(vol) {
        for &i in t.face_indices(f).unwrap() {
            v.extend_from_slice(&t.position(i));
        }
    }
    v
}

/// A curved face flagged `boundary_only` skips its volume and leaves every vertex alone.
#[test]
fn boundary_only_curved_face_is_skipped_and_untouched() {
    let (c, (a, b)) = build(|t| Ok((cylinder(t, 0.4, 1.0)?, cylinder(t, 0.25, 2.0)?)));
    let mut t = tessellate(&c, &all_faces(&c), &opts(0.01)).unwrap();
    let curved = |f: EntityId| {
        matches!(c.carrier(f), sm_topo_api::Carrier::Surface(s)
            if !matches!(c.shapes().surface_def(s.surface), Some(SurfaceDef::Plane(_))))
    };
    for r in t.faces.iter_mut().filter(|r| c.volume_faces(a.volume).contains(&r.face) && curved(r.face)) {
        r.boundary_only = true;
    }
    let before = volume_positions(&t, &c, a.volume);
    let rep = match_volume(&mut t, &c, &[a.volume, b.volume]).unwrap();
    assert_eq!(rep.skipped.len(), 1);
    assert_eq!(rep.skipped[0].volume, a.volume);
    assert!(rep.skipped[0].reason.contains("boundary_only"), "{}", rep.skipped[0].reason);
    assert_eq!(rep.matched.len(), 1);
    assert_eq!(rep.matched[0].volume, b.volume);
    assert_eq!(before, volume_positions(&t, &c, a.volume), "skipped volume moved");
}

/// A volume whose faces are missing from the mesh is skipped with its reason, not refused.
#[test]
fn volume_missing_from_the_mesh_is_skipped() {
    let (c, (a, b)) = build(|t| Ok((cylinder(t, 0.4, 1.0)?, cylinder(t, 0.25, 2.0)?)));
    let faces: Vec<EntityId> = c.volume_faces(a.volume).to_vec();
    let mut t = tessellate(&c, &faces, &opts(0.01)).unwrap();
    let rep = match_volume(&mut t, &c, &[b.volume, a.volume]).unwrap();
    assert_eq!(rep.matched.len(), 1);
    assert_eq!(rep.matched[0].volume, a.volume);
    assert_eq!(rep.skipped.len(), 1);
    assert_eq!(rep.skipped[0].volume, b.volume);
    assert!(rep.skipped[0].reason.contains("not in the tessellation"), "{}", rep.skipped[0].reason);
}
