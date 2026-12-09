//! Display-grade volume match: rescale cylinder or sphere boundary vertices so the enclosed
//! volume of the `f32` mesh equals the analytic volume.

use std::collections::BTreeSet;

use sm_core::EntityId;
use sm_geom_api::{CurveDef, SurfaceDef};
use sm_topo_api::{Carrier, Dim, Side, TopologyView};

use crate::options::TessError;
use crate::tess::Tessellation;

type V3 = [f64; 3];

/// Result for one matched volume.
#[derive(Clone, Debug, PartialEq)]
pub struct VolumeMatch {
    /// The volume.
    pub volume: EntityId,
    /// Analytic volume of the true (curved) solid.
    pub target: f64,
    /// Enclosed volume of the mesh before scaling (divergence sum of the `f32` positions).
    pub before: f64,
    /// Enclosed volume of the mesh after scaling (read back from the `f32` positions).
    pub after: f64,
    /// Total radial scale applied about the axis (cylinder) or centre (sphere).
    pub scale: f64,
}

/// A volume that was left untouched.
#[derive(Clone, Debug, PartialEq)]
pub struct VolumeSkipped {
    /// The volume.
    pub volume: EntityId,
    /// Why (a `boundary_only` curved face, or no curved face).
    pub reason: String,
}

/// What [`match_volume`] did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MatchReport {
    /// Volumes that were rescaled (or were already exact), in input order.
    pub matched: Vec<VolumeMatch>,
    /// Volumes left untouched.
    pub skipped: Vec<VolumeSkipped>,
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}
fn p64(t: &Tessellation, i: u32) -> V3 {
    let p = t.position(i);
    [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]
}
fn v3(v: sm_core::Vector3) -> V3 {
    [v.x, v.y, v.z]
}
fn pt(p: sm_core::Point3) -> V3 {
    [p.x, p.y, p.z]
}

fn unsupported(entity: EntityId, reason: impl Into<String>) -> TessError {
    TessError::Unsupported { entity, reason: reason.into() }
}

fn face_tris(t: &Tessellation, face: EntityId, vol: EntityId) -> Result<&[u32], TessError> {
    t.face_indices(face).ok_or_else(|| unsupported(vol, format!("face {face:?} is not in the tessellation")))
}

/// Orientation of `face`'s triangles relative to `vol`: `+1` if they face out of it (the
/// volume is on the face's left), `-1` if they face into it, `0` for a baffle (both sides).
fn face_sign(view: &dyn TopologyView, vol: EntityId, face: EntityId) -> f64 {
    let (mut left, mut right) = (false, false);
    for inc in view.boundary(vol).iter().filter(|i| i.cell == face) {
        match inc.side {
            Side::Left => left = true,
            Side::Right => right = true,
            Side::Both => (left, right) = (true, true),
        }
    }
    f64::from(i8::from(left) - i8::from(right))
}

/// Divergence-theorem volume of the signed triangle lists `tris` (sign `-1` = triangles face
/// into the volume), reference point `o`.
fn enclosed(t: &Tessellation, tris: &[(&[u32], f64)], o: V3) -> f64 {
    let mut s = 0.0;
    for &(ix, sign) in tris {
        let mut f = 0.0;
        for tri in ix.as_chunks::<3>().0.iter() {
            let (a, b, c) = (sub(p64(t, tri[0]), o), sub(p64(t, tri[1]), o), sub(p64(t, tri[2]), o));
            f += dot(a, cross(b, c));
        }
        s += sign * f;
    }
    s / 6.0
}

enum Kind {
    Cyl { o: V3, z: V3, r: f64 },
    Sph { o: V3, r: f64 },
}

/// Scale the boundary of each volume in `volumes` so the mesh volume equals the analytic one.
///
/// Supported volumes: one circular cylinder radius about one axis with planar faces
/// perpendicular to it (caps); or a single whole spherical face. Boundary vertices are scaled
/// radially about the axis (volume `~ f^2`) or the centre (`~ f^3`) in `f64` and rounded to
/// `f32`; a few refinement passes remove the rounding residual. Scaled vertices are shared with
/// neighbouring faces, so the mesh stays watertight (a neighbouring volume that shares the
/// circle edges changes its volume too). Volumes with a curved face flagged `boundary_only` and
/// volumes without a curved face are skipped and reported. An empty `volumes` is
/// [`TessError::NoVolumes`].
///
/// Triangle orientation is taken from each volume's face uses, so a face shared by two volumes
/// counts with the right sign for both. Volumes are matched in input order and every reported
/// `after` is re-measured on the final mesh. If a later pass moves vertices shared with an
/// earlier matched volume so that its volume is no longer exact, the request is refused with
/// [`TessError::Unsupported`] and the mesh is restored (e.g. two stacked coaxial cylinders
/// that share a circle but need different scales). Volumes outside the request that share
/// scaled vertices are changed too, and are not reported.
pub fn match_volume(t: &mut Tessellation, view: &dyn TopologyView, volumes: &[EntityId]) -> Result<MatchReport, TessError> {
    if volumes.is_empty() {
        return Err(TessError::NoVolumes);
    }
    let saved = t.positions.clone();
    let r = match_all(t, view, volumes);
    if r.is_err() {
        t.positions = saved;
    }
    r
}

fn match_all(t: &mut Tessellation, view: &dyn TopologyView, volumes: &[EntityId]) -> Result<MatchReport, TessError> {
    let mut rep = MatchReport::default();
    let mut parts = Vec::new();
    for &vol in volumes {
        if !(view.is_alive(vol) && view.dim_of(vol) == Some(Dim::Volume)) {
            return Err(TessError::NotAVolume(vol));
        }
        match one(t, view, vol)? {
            Ok((m, p)) => {
                rep.matched.push(m);
                parts.push(p);
            }
            Err(s) => rep.skipped.push(s),
        }
    }
    // Re-measure on the final positions: later passes may have moved shared vertices.
    for (m, p) in rep.matched.iter_mut().zip(&parts) {
        let tris: Vec<(&[u32], f64)> = p.tris.iter().map(|(f, sg)| (t.face_indices(*f).unwrap_or(&[]), *sg)).collect();
        let now = enclosed(t, &tris, p.o);
        if (now - m.after).abs() > 1e-6 * m.target {
            return Err(unsupported(
                m.volume,
                format!(
                    "volume {:?} shares scaled vertices with another requested volume that needs a different scale (exact {} after its own pass, {now} after the others)",
                    m.volume, m.after
                ),
            ));
        }
        m.after = now;
    }
    Ok(rep)
}

/// What the final re-measure needs for one matched volume.
struct Part {
    tris: Vec<(EntityId, f64)>,
    o: V3,
}

type Matched = Result<(VolumeMatch, Part), VolumeSkipped>;

fn one(t: &mut Tessellation, view: &dyn TopologyView, vol: EntityId) -> Result<Matched, TessError> {
    let faces = view.volume_faces(vol).to_vec();
    let mut kind: Option<Kind> = None;
    let mut cyl_faces = Vec::new();
    let mut planes = Vec::new();
    let mut n_sph = 0;
    for &f in &faces {
        let Carrier::Surface(sc) = view.carrier(f) else { return Err(unsupported(vol, format!("face {f:?} has no surface"))) };
        let def = view.shapes().surface_def(sc.surface).ok_or_else(|| unsupported(vol, format!("face {f:?} has no surface")))?;
        let range =
            t.faces.iter().find(|r| r.face == f).ok_or_else(|| unsupported(vol, format!("face {f:?} is not in the tessellation")))?;
        if !matches!(def, SurfaceDef::Plane(_)) && range.boundary_only {
            return Ok(Err(VolumeSkipped { volume: vol, reason: format!("face {f:?} is boundary_only") }));
        }
        match def {
            SurfaceDef::Plane(p) => planes.push((f, v3(p.frame.z))),
            SurfaceDef::Cylinder(c) => {
                let (o, z, r) = (pt(c.frame.origin), v3(c.frame.z), c.radius);
                match &kind {
                    None => kind = Some(Kind::Cyl { o, z, r }),
                    Some(Kind::Cyl { o: o0, z: z0, r: r0 }) => {
                        let same = (r - r0).abs() <= 1e-12 * r0 && norm(cross(z, *z0)) < 1e-9 && norm(cross(sub(o, *o0), *z0)) < 1e-9 * r0;
                        if !same {
                            return Err(unsupported(vol, "cylinder faces differ in radius or axis"));
                        }
                    }
                    Some(Kind::Sph { .. }) => return Err(unsupported(vol, "mixes cylinder and sphere faces")),
                }
                cyl_faces.push(f);
            }
            SurfaceDef::Sphere(s) => {
                if kind.is_some() {
                    return Err(unsupported(vol, "sphere face mixed with other curved faces"));
                }
                kind = Some(Kind::Sph { o: pt(s.frame.origin), r: s.radius });
                n_sph += 1;
            }
            _ => return Err(unsupported(vol, format!("face {f:?} is neither plane, cylinder nor sphere"))),
        }
    }
    let Some(kind) = kind else {
        return Ok(Err(VolumeSkipped { volume: vol, reason: "no curved face".into() }));
    };
    let all_v: Vec<Vec<u32>> = faces.iter().map(|&f| face_tris(t, f, vol).map(<[u32]>::to_vec)).collect::<Result<_, _>>()?;
    let signs: Vec<(EntityId, f64)> = faces.iter().map(|&f| (f, face_sign(view, vol, f))).collect();
    let all: Vec<(&[u32], f64)> = all_v.iter().zip(&signs).map(|(v, &(_, sg))| (v.as_slice(), sg)).collect();
    let verts: BTreeSet<u32> = all_v.iter().flat_map(|s| s.iter().copied()).collect();
    let (target, o, dim) = match kind {
        Kind::Sph { o, r } => {
            if n_sph != 1 || faces.len() != 1 {
                return Err(unsupported(vol, "a sphere volume must be one whole spherical face"));
            }
            (4.0 / 3.0 * core::f64::consts::PI * r * r * r, o, 3)
        }
        Kind::Cyl { o, z, r } => {
            for &(f, n) in &planes {
                if norm(cross(n, z)) > 1e-9 {
                    return Err(unsupported(vol, format!("planar face {f:?} is not perpendicular to the cylinder axis")));
                }
            }
            let cyl_verts: BTreeSet<u32> = cyl_faces.iter().flat_map(|&f| t.face_indices(f).unwrap_or(&[]).iter().copied()).collect();
            if !verts.is_subset(&cyl_verts) {
                return Err(unsupported(vol, "a planar face has vertices off the cylinder (a hole or an inner boundary)"));
            }
            let mut deficit = 0.0;
            for &f in &cyl_faces {
                deficit += face_deficit(t, view, vol, f, o, z, r, face_sign(view, vol, f))?;
            }
            (enclosed(t, &all, o) + deficit, o, 2)
        }
    };
    let before = enclosed(t, &all, o);
    if !(before > 0.0 && target > 0.0) {
        return Err(unsupported(vol, "mesh orientation is not outward (non-positive enclosed volume)"));
    }
    if matches!(kind, Kind::Sph { .. }) && !(before > 0.5 * target && before <= target * (1.0 + 1e-6)) {
        return Err(unsupported(vol, "the sphere face is not a whole inscribed sphere"));
    }
    let axis = if let Kind::Cyl { z, .. } = kind { Some(z) } else { None };
    let mut scale = 1.0;
    let mut cur = before;
    for _ in 0..4 {
        if ((cur - target) / target).abs() < 1e-9 {
            break;
        }
        let f = (target / cur).powf(1.0 / f64::from(dim));
        for &i in &verts {
            let d = sub(p64(t, i), o);
            let q = match axis {
                Some(z) => {
                    let a = dot(d, z);
                    let rad = sub(d, [z[0] * a, z[1] * a, z[2] * a]);
                    [o[0] + z[0] * a + f * rad[0], o[1] + z[1] * a + f * rad[1], o[2] + z[2] * a + f * rad[2]]
                }
                None => [o[0] + f * d[0], o[1] + f * d[1], o[2] + f * d[2]],
            };
            let k = 3 * i as usize;
            t.positions[k] = q[0] as f32;
            t.positions[k + 1] = q[1] as f32;
            t.positions[k + 2] = q[2] as f32;
        }
        scale *= f;
        cur = enclosed(t, &all, o);
    }
    Ok(Ok((VolumeMatch { volume: vol, target, before, after: cur, scale }, Part { tris: signs, o })))
}

/// Signed `(true - polygonal)` volume of one cylinder face: each chord of a circle edge leaves a
/// sagitta segment `r^2 (d - sin d) / 2` (`d` = angle the chord subtends), extruded over the face
/// height. Positive when the solid is outside the face, negative for a bore. `sign` is the
/// face's orientation relative to the volume (see `face_sign`).
#[allow(clippy::too_many_arguments)]
fn face_deficit(
    t: &Tessellation,
    view: &dyn TopologyView,
    vol: EntityId,
    face: EntityId,
    o: V3,
    z: V3,
    r: f64,
    sign: f64,
) -> Result<f64, TessError> {
    let radial = |p: V3| {
        let d = sub(p, o);
        let a = dot(d, z);
        (a, sub(d, [z[0] * a, z[1] * a, z[2] * a]))
    };
    // (axial level, sum of (d - sin d)) per circle edge.
    let mut levels: Vec<(f64, f64)> = Vec::new();
    for &e in view.face_edges(face) {
        let Carrier::Curve(cc) = view.carrier(e) else { continue };
        let Some(CurveDef::Circle(_)) = view.shapes().curve_def(cc.curve) else { continue };
        let Some(poly) = t.edge_polyline(e) else { continue };
        let (mut s, mut level) = (0.0, f64::NAN);
        for w in poly.windows(2) {
            let ((a0, ra), (a1, rb)) = (radial(p64(t, w[0])), radial(p64(t, w[1])));
            level = 0.5 * (a0 + a1);
            let d = dot(cross(ra, rb), z).abs().atan2(dot(ra, rb));
            s += d - d.sin();
        }
        levels.push((level, s));
    }
    levels.sort_by(|a, b| a.0.total_cmp(&b.0));
    let tol = 1e-9 * (1.0 + r);
    // (sum of levels, sum of s, count) per axial level.
    let mut groups: Vec<(f64, f64, usize)> = Vec::new();
    for (l, s) in levels {
        match groups.last_mut() {
            Some(g) if (g.0 / g.2 as f64 - l).abs() <= tol => {
                g.0 += l;
                g.1 += s;
                g.2 += 1;
            }
            _ => groups.push((l, s, 1)),
        }
    }
    if groups.len() != 2 {
        return Err(unsupported(vol, format!("cylinder face {face:?} needs circle edges at exactly two axial levels")));
    }
    let h = groups[1].0 / groups[1].2 as f64 - groups[0].0 / groups[0].2 as f64;
    let sag = 0.5 * r * r * h * 0.5 * (groups[0].1 + groups[1].1);
    // Outward test: area-weighted normal against the radial direction.
    let mut out = 0.0;
    for tri in face_tris(t, face, vol)?.as_chunks::<3>().0.iter() {
        let (a, b, c) = (p64(t, tri[0]), p64(t, tri[1]), p64(t, tri[2]));
        let n = cross(sub(b, a), sub(c, a));
        let g = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0, (a[2] + b[2] + c[2]) / 3.0];
        out += dot(n, radial(g).1);
    }
    Ok(if out * sign >= 0.0 { sag } else { -sag })
}
