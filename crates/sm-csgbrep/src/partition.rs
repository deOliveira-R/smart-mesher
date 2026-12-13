//! The space-partition builder (draft D2): start from one box, cut the pieces by the placed
//! surfaces, classify each piece by evaluating the cell regions on its sign vector (no point
//! sampling), then unite the pieces of one cell that share a face.
//!
//! Every cut is `sm_boolean::webcut` with `merge: true`, so the cut faces are shared and the
//! result is conformal by construction. A piece is cut by a surface only while some cell that can
//! still own it depends on that surface (three-valued evaluation), which keeps the fragment
//! count near the number of deck cells.

use sm_fmath::FMath;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::deck::{Origin, PCell, PSurf, Placed};
use crate::error::CsgbrepError;
use sm_boolean::{BoolOptions, BoolRule, BooleanError, CutTool, KeepSide, WebcutOptions, boolean, webcut};
use sm_core::{EntityId, Point3, Vector3};
use sm_csgio::ir::{BoundaryFlag, Expr, Sign};
use sm_geom_api::{Cylinder, Frame, SurfaceDef};
use sm_layer_api::TopoHost;
use sm_topo_api::{Carrier, Dim, TopologyViewExt, fixtures::brick};

/// What to do with a piece that two or more cells own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverlapPolicy {
    /// Fail naming the cells (default; the tracker import does the same).
    #[default]
    Error,
    /// Give the piece to the first cell in canonical order.
    FirstWins,
    /// As `FirstWins`, and report each overlap as a warning.
    Report,
}

/// Options of [`build`].
#[derive(Clone, Copy, Debug, Default)]
pub struct BuildOptions {
    /// Overlap policy.
    pub overlap: OverlapPolicy,
    /// Bounds `[lo, hi]` of the start box; `None` derives them from the cells.
    pub bounds: Option<([f64; 3], [f64; 3])>,
    /// Given extent `(lo, hi)` of single axes, used as is (no margin) where `bounds` is `None`;
    /// the other axes are derived from the cells.
    pub axes: [Option<(f64, f64)>; 3],
    /// Do not report pieces no cell owns as `import.gap` (a start box that is known to be larger
    /// than the region of the cells, as for one hexagonal lattice element).
    pub quiet_gaps: bool,
    /// Cut cylinders with the seam unturned (`options.align_seams`), so the tool's seam is the
    /// seam of the cylinder in the deck frame. Default `false` keeps `SEAM_TURN`.
    pub align_seams: bool,
}

/// A finding that is not an error.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// Stable code (`import.gap`, `import.overlap`).
    pub code: &'static str,
    /// Human text.
    pub message: String,
}

/// Counters of the build (work counters, never wall clock).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// `webcut` calls.
    pub cut_calls: usize,
    /// Calls that split a piece in two (the kernel cuts).
    pub cuts: usize,
    /// Pieces classified.
    pub pieces: usize,
    /// Unions of same-cell pieces.
    pub unions: usize,
    /// Kernel cuts made while building lattice prototypes (the rest are in the remainder).
    pub proto_cuts: usize,
    /// Prototype copies placed (`model.copy` calls with their slots).
    pub copies: usize,
    /// Imprint calls between a remainder volume and a lattice element.
    pub imprints: usize,
    /// Cells merged (vertices, edges and faces) after the copies.
    pub merged: usize,
}

impl Stats {
    /// Add the counters of a sub-build.
    pub fn absorb(&mut self, o: &Stats) {
        self.cut_calls += o.cut_calls;
        self.cuts += o.cuts;
        self.pieces += o.pieces;
        self.unions += o.unions;
    }
}

/// A box `[lo, hi]` of space that a build must leave empty (a lattice array that is filled by
/// copies of prototypes instead).
pub type Reserved = ([f64; 3], [f64; 3]);

/// One final volume of the build.
#[derive(Clone, Debug)]
pub struct Vol {
    /// The volume.
    pub volume: EntityId,
    /// Its body.
    pub body: EntityId,
    /// Index of the owning cell in [`Placed::cells`].
    pub cell: usize,
}

/// The result of [`build`]. Everything alive at the end, ascending by body id.
#[derive(Debug, Default)]
pub struct Built {
    /// The final volumes.
    pub vols: Vec<Vol>,
    /// Findings.
    pub notes: Vec<Note>,
    /// Counters.
    pub stats: Stats,
    /// The start box `[lo, hi]` the model was cut from.
    pub start: ([f64; 3], [f64; 3]),
    /// Exterior faces on boundary-flagged surfaces: vacuum, reflective and white (ascending).
    /// Filled by [`build`] and by the op after the copies are merged; empty from
    /// [`build_subset`].
    pub boundary_faces: [Vec<EntityId>; 3],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tri {
    T,
    F,
    U,
}

fn not(t: Tri) -> Tri {
    match t {
        Tri::T => Tri::F,
        Tri::F => Tri::T,
        Tri::U => Tri::U,
    }
}

pub(crate) type Signs = BTreeMap<u32, bool>;

pub(crate) fn eval(e: &Expr, s: &Signs) -> Tri {
    match e {
        Expr::Half(id, sign) => match s.get(id) {
            Some(&pos) => {
                if pos == (*sign == Sign::Positive) {
                    Tri::T
                } else {
                    Tri::F
                }
            }
            None => Tri::U,
        },
        Expr::Not(x) => not(eval(x, s)),
        Expr::And(v) => {
            let mut all = true;
            for x in v {
                match eval(x, s) {
                    Tri::F => return Tri::F,
                    Tri::U => all = false,
                    Tri::T => {}
                }
            }
            if all { Tri::T } else { Tri::U }
        }
        Expr::Or(v) => {
            let mut none = true;
            for x in v {
                match eval(x, s) {
                    Tri::T => return Tri::T,
                    Tri::U => none = false,
                    Tri::F => {}
                }
            }
            if none { Tri::F } else { Tri::U }
        }
    }
}

pub(crate) fn surfaces_in(e: &Expr, out: &mut BTreeSet<u32>) {
    match e {
        Expr::Half(s, _) => {
            out.insert(*s);
        }
        Expr::Not(x) => surfaces_in(x, out),
        Expr::And(v) | Expr::Or(v) => v.iter().for_each(|x| surfaces_in(x, out)),
    }
}

/// Which sides of each surface the cells use: `(positive used, negative used)`.
fn sides_used(e: &Expr, flip: bool, out: &mut BTreeMap<u32, (bool, bool)>) {
    match e {
        Expr::Half(s, sign) => {
            let pos = (*sign == Sign::Positive) != flip;
            let u = out.entry(*s).or_default();
            if pos {
                u.0 = true;
            } else {
                u.1 = true;
            }
        }
        Expr::Not(x) => sides_used(x, !flip, out),
        Expr::And(v) | Expr::Or(v) => v.iter().for_each(|x| sides_used(x, flip, out)),
    }
}

struct Piece {
    body: EntityId,
    signs: Signs,
}

/// A kernel refusal of `what`. Only the kernel's user-remediable limits are `csg.unsupported`:
/// tangent contact, the pinched result, branching cut curves and an incomplete imprint. Every
/// other kernel error (an internal defect or gap, even when the kernel types it `Unsupported`)
/// is `csg.kernel`.
pub(crate) fn kernel(what: &str, e: BooleanError) -> CsgbrepError {
    if is_limit(&e) {
        CsgbrepError::Unsupported { line: None, what: format!("{what}: {e}") }
    } else {
        CsgbrepError::Kernel(format!("{what}: {e}"))
    }
}

/// Whether the kernel error is a user-remediable limit (typed by `sm-boolean`, never by text).
pub(crate) fn is_limit(e: &BooleanError) -> bool {
    matches!(
        e,
        BooleanError::PinchedResult
            | BooleanError::BranchingCuts
            | BooleanError::TangentContact { .. }
            | BooleanError::ImprintIncomplete { .. }
    )
}

fn topo_err(e: impl core::fmt::Display) -> CsgbrepError {
    CsgbrepError::Kernel(e.to_string())
}

pub(crate) fn volume_of_body(topo: &dyn TopoHost, body: EntityId) -> Option<EntityId> {
    topo.boundary(body).iter().map(|i| i.cell).find(|c| topo.dim_of(*c) == Some(Dim::Volume))
}

/// The start box `[lo, hi]`: the hull of the cell bounds, enlarged by 10% on every side that is
/// not an axis-aligned deck plane (a curved extreme would otherwise be tangent to a box face).
fn start_box(placed: &Placed, ids: &[usize], opts: &BuildOptions) -> Result<([f64; 3], [f64; 3]), CsgbrepError> {
    if let Some(b) = opts.bounds {
        return Ok(b);
    }
    let b = placed.bounds_of_cells(ids);
    let derived = |a: usize| opts.axes[a].is_none();
    let open: Vec<usize> = (0..3).filter(|&a| derived(a) && !(b.lo[a].is_finite() && b.hi[a].is_finite() && b.lo[a] < b.hi[a])).collect();
    if !open.is_empty() {
        let what: Vec<String> = open
            .iter()
            .map(|&a| {
                let cell = ids.iter().find(|&&i| {
                    let c = crate::deck::bounds_of(&placed.cells[i].expr, &placed.surfaces);
                    !(c.lo[a].is_finite() && c.hi[a].is_finite())
                });
                let at = cell.map_or(String::new(), |&i| format!(" in cell {}", placed.cells[i].origin.cell));
                format!("axis {} has no bounding surface{at}", ["x", "y", "z"][a])
            })
            .collect();
        let give: Vec<String> = open.iter().map(|&a| format!("`options.bounds_{}`", ["x", "y", "z"][a])).collect();
        return Err(CsgbrepError::Unbounded(format!("{}; give {} (or `options.bounds`)", what.join("; "), give.join(", "))));
    }
    // The margin follows the widest derived axis.
    let ext = (0..3).filter(|&a| derived(a)).map(|a| b.hi[a] - b.lo[a]).fold(0.0_f64, f64::max);
    let m = 0.1 * ext;
    let lo = [0, 1, 2].map(|a| match opts.axes[a] {
        Some((l, _)) => l,
        None if b.lo_plane[a] => b.lo[a],
        None => b.lo[a] - m,
    });
    let hi = [0, 1, 2].map(|a| match opts.axes[a] {
        Some((_, h)) => h,
        None if b.hi_plane[a] => b.hi[a],
        None => b.hi[a] + m,
    });
    Ok((lo, hi))
}

fn same_surface(a: &SurfaceDef, b: &SurfaceDef, tol: f64) -> bool {
    match (a, b) {
        (SurfaceDef::Plane(p), SurfaceDef::Plane(q)) => {
            let (n, m) = (p.frame.z, q.frame.z);
            n.dot(m).abs() >= 1.0 - 1e-12 && (p.frame.origin - q.frame.origin).dot(n).abs() <= tol
        }
        (SurfaceDef::Cylinder(p), SurfaceDef::Cylinder(q)) => {
            let (z, w) = (p.frame.z, q.frame.z);
            z.dot(w).abs() >= 1.0 - 1e-12 && (p.radius - q.radius).abs() <= tol && (q.frame.origin - p.frame.origin).cross(z).norm() <= tol
        }
        (SurfaceDef::Sphere(p), SurfaceDef::Sphere(q)) => {
            (p.radius - q.radius).abs() <= tol && (p.frame.origin - q.frame.origin).norm() <= tol
        }
        (SurfaceDef::Torus(p), SurfaceDef::Torus(q)) => {
            p.frame.z.dot(q.frame.z).abs() >= 1.0 - 1e-12
                && (p.major - q.major).abs() <= tol
                && (p.minor - q.minor).abs() <= tol
                && (p.frame.origin - q.frame.origin).norm() <= tol
        }
        (SurfaceDef::EllipticCylinder(p), SurfaceDef::EllipticCylinder(q)) => {
            p.frame.z.dot(q.frame.z).abs() >= 1.0 - 1e-12
                && p.frame.x.dot(q.frame.x).abs() >= 1.0 - 1e-12
                && (p.a - q.a).abs() <= tol
                && (p.b - q.b).abs() <= tol
                && (q.frame.origin - p.frame.origin).cross(p.frame.z).norm() <= tol
        }
        (SurfaceDef::Cone(p), SurfaceDef::Cone(q)) => {
            p.frame.z.dot(q.frame.z) >= 1.0 - 1e-12 && (p.half_angle - q.half_angle).abs() <= 1e-12 && (p.apex() - q.apex()).norm() <= tol
        }
        (SurfaceDef::EllipticCone(p), SurfaceDef::EllipticCone(q)) => {
            p.frame.z.dot(q.frame.z) >= 1.0 - 1e-12
                && p.frame.x.dot(q.frame.x).abs() >= 1.0 - 1e-12
                && (p.a - q.a).abs() <= 1e-12
                && (p.b - q.b).abs() <= 1e-12
                && (p.apex() - q.apex()).norm() <= tol
        }
        _ => false,
    }
}

/// Seam reference turn (radians) of a cylinder cut tool. It only places the seam of the tool
/// (the surface is unchanged). It first avoided a kernel failure on concentric cuts of a pin
/// (W4-REGIONS-CUT); measured in W5: with the turn at 0 `the_real_pwr_gap_imports` passes, so it is
/// no longer needed there. It stays
/// because removing it would move the canonical hash of every cylinder import. A cylinder cut
/// whose seam crosses a contractible loop depends on this frame (W5 INT-CYL-PATCH). Spheres,
/// tori, cones and elliptic cylinders are cut in their canonical frame, unturned.
const SEAM_TURN: f64 = 1.0;

/// The kernel tool for a placed surface: planes as they are, cylinders with the seam turned
/// (unless `align`, which keeps the seam where the body's own cylinders have it).
fn tool_def(def: &SurfaceDef, align: bool) -> Result<SurfaceDef, CsgbrepError> {
    match def {
        SurfaceDef::Cylinder(_) if align => Ok(def.clone()),
        SurfaceDef::Cylinder(c) => {
            let x = c.frame.x * SEAM_TURN.fm_cos() + c.frame.y * SEAM_TURN.fm_sin();
            let frame = Frame::from_zx(c.frame.origin, c.frame.z, x).map_err(topo_err)?;
            Ok(SurfaceDef::Cylinder(Cylinder::new(frame, c.radius).map_err(topo_err)?))
        }
        other => Ok(other.clone()),
    }
}

fn flag_slot(f: BoundaryFlag) -> Option<usize> {
    match f {
        BoundaryFlag::Vacuum => Some(0),
        BoundaryFlag::Reflective => Some(1),
        BoundaryFlag::White => Some(2),
        BoundaryFlag::None => None,
    }
}

/// True when the box of a body meets the interior of `r` by more than a sliver. The box holds the
/// vertices and 33 samples per curved edge, enlarged by the largest chord sagitta found, so a
/// curved straddle shallower than the sample spacing is still seen (it may over-report by up to
/// that sagitta; the cuts that follow settle it exactly). A body that only touches the box from
/// outside does not meet it.
fn meets_interior(topo: &dyn TopoHost, body: EntityId, r: Reserved) -> bool {
    let Some(vol) = volume_of_body(topo, body) else { return true };
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let mut sag = 0.0_f64;
    let mut grow = |p: Point3| {
        for (a, v) in [p.x, p.y, p.z].into_iter().enumerate() {
            lo[a] = lo[a].min(v);
            hi[a] = hi[a].max(v);
        }
    };
    for &f in topo.volume_faces(vol) {
        for &e in topo.face_edges(f) {
            let Some((s, t)) = topo.edge_ends(e) else { return true };
            for v in [s, t] {
                match topo.carrier(v) {
                    Carrier::Point(p) => grow(*p),
                    _ => return true,
                }
            }
            if let Carrier::Curve(cc) = topo.carrier(e)
                && let Some(c) = topo.shapes().curve(cc.curve)
            {
                // 32 chords; the arc bulges past a chord by at most its sagitta, which for a
                // circular arc is the distance of the arc midpoint from the chord midpoint.
                let at = |k: u32| c.eval(cc.range.lo + (cc.range.hi - cc.range.lo) * f64::from(k) / 64.0);
                let mut prev = at(0);
                grow(prev);
                for k in 1..=32 {
                    let (mid, next) = (at(2 * k - 1), at(2 * k));
                    grow(next);
                    sag = sag.max(
                        ((mid.x - 0.5 * (prev.x + next.x)).powi(2)
                            + (mid.y - 0.5 * (prev.y + next.y)).powi(2)
                            + (mid.z - 0.5 * (prev.z + next.z)).powi(2))
                        .sqrt(),
                    );
                    prev = next;
                }
            }
        }
    }
    let eps = 1e-9 * (0..3).map(|a| r.1[a] - r.0[a]).fold(0.0_f64, f64::max);
    (0..3).all(|a| lo[a] - sag < r.1[a] - eps && hi[a] + sag > r.0[a] + eps)
}

/// The bounds of the start box of one hexagonal element: the corners enlarged by 10% in the xy
/// plane, `z` from `z` (enlarged by 10% on a side that is not an axis-aligned deck plane).
pub fn hex_box(polygon: &[[f64; 2]; 6], z: (f64, f64, bool, bool)) -> ([f64; 3], [f64; 3]) {
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in polygon {
        for a in 0..2 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    let m = 0.1 * (hi[0] - lo[0]).max(hi[1] - lo[1]);
    let zm = 0.1 * (z.1 - z.0);
    ([lo[0] - m, lo[1] - m, if z.2 { z.0 } else { z.0 - zm }], [hi[0] + m, hi[1] + m, if z.3 { z.1 } else { z.1 + zm }])
}

/// A hexagonal prism of the corners `polygon` (counter-clockwise) between `z.0` and `z.1`: a brick
/// cut by the six wall planes of that one hexagon (no other plane is involved, so no triple
/// junction of a tiling is cut through).
///
/// # Errors
/// `Kernel` when a cut is refused.
pub fn hex_prism(topo: &mut dyn TopoHost, polygon: &[[f64; 2]; 6], z: (f64, f64)) -> Result<EntityId, CsgbrepError> {
    let (lo, hi) = hex_box(polygon, (z.0, z.1, true, true));
    let b = brick(topo, Point3::new(lo[0], lo[1], lo[2]), [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]).map_err(topo_err)?;
    let mut body = b.body;
    for i in 0..6 {
        let (a, c) = (polygon[i], polygon[(i + 1) % 6]);
        let (dx, dy) = (c[0] - a[0], c[1] - a[1]);
        let tool = CutTool::Plane { origin: Point3::new(a[0], a[1], 0.0), normal: Vector3::new(dy, -dx, 0.0) };
        let r = webcut(topo, &[body], &tool, &WebcutOptions { keep: KeepSide::Negative, ..WebcutOptions::default() })
            .map_err(|e| kernel("cutting a hexagonal prism", e))?;
        match r.negative.as_slice() {
            [one] => body = *one,
            other => return Err(CsgbrepError::Kernel(format!("cutting a hexagonal prism by wall {i} gave {} bodies", other.len()))),
        }
    }
    Ok(body)
}

/// Build the B-rep volumes of `placed` inside the open operation of `topo`.
///
/// # Errors
/// `Unbounded` when no finite box exists, `Overlap` under the default policy, `Kernel` when a cut
/// or union is refused (the message names the deck surface).
pub fn build(topo: &mut dyn TopoHost, placed: &Placed, opts: &BuildOptions) -> Result<Built, CsgbrepError> {
    let ids: Vec<usize> = (0..placed.cells.len()).collect();
    let mut b = build_subset(topo, placed, &ids, &[], opts)?;
    b.boundary_faces = boundary_faces(topo, placed, &b.vols);
    Ok(b)
}

/// As [`build`], for the cells `ids` only (indices of [`Placed::cells`], ascending). A piece no
/// cell owns inside a `reserved` box is dropped silently; a piece a cell owns there is an overlap
/// with the lattice that fills the box (an error, or dropped under a non-default policy).
/// `Vol::cell` is the index in [`Placed::cells`].
///
/// # Errors
/// As [`build`].
pub fn build_subset(
    topo: &mut dyn TopoHost,
    placed: &Placed,
    ids: &[usize],
    reserved: &[Reserved],
    opts: &BuildOptions,
) -> Result<Built, CsgbrepError> {
    let cells: Vec<&PCell> = ids.iter().map(|&i| &placed.cells[i]).collect();
    let (lo, hi) = start_box(placed, ids, opts)?;
    let size = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let b = brick(topo, Point3::new(lo[0], lo[1], lo[2]), size).map_err(topo_err)?;
    let mut out = Built { start: (lo, hi), ..Built::default() };

    // One-sided flagged surfaces: the unused side is outside the model.
    let mut used = BTreeMap::new();
    for c in &cells {
        sides_used(&c.expr, false, &mut used);
    }
    let outside: Vec<(u32, bool)> = used
        .iter()
        .filter(|(s, (p, n))| p != n && placed.surfaces[**s as usize].flag != BoundaryFlag::None)
        .map(|(s, (p, _))| (*s, !*p))
        .collect();

    // ---- cut ----
    let mut queue: VecDeque<Piece> = VecDeque::new();
    queue.push_back(Piece { body: b.body, signs: Signs::new() });
    let mut done: Vec<(Piece, Vec<usize>)> = Vec::new();
    while let Some(piece) = queue.pop_front() {
        let tri: Vec<Tri> = cells.iter().map(|c| eval(&c.expr, &piece.signs)).collect();
        let owners: Vec<usize> = (0..tri.len()).filter(|&i| tri[i] == Tri::T).collect();
        let unknown: Vec<usize> = (0..tri.len()).filter(|&i| tri[i] == Tri::U).collect();
        if unknown.is_empty() {
            done.push((piece, owners));
            continue;
        }
        let mut open = BTreeSet::new();
        for &i in &unknown {
            surfaces_in(&cells[i].expr, &mut open);
        }
        open.retain(|s| !piece.signs.contains_key(s));
        // The first surface whose side changes some candidate's value; else the first open one.
        let mut pick = None;
        for &s in &open {
            let (mut a, mut c) = (piece.signs.clone(), piece.signs.clone());
            a.insert(s, true);
            c.insert(s, false);
            if unknown.iter().any(|&i| eval(&cells[i].expr, &a) != eval(&cells[i].expr, &c)) {
                pick = Some(s);
                break;
            }
        }
        let Some(s) = pick.or_else(|| open.iter().next().copied()) else {
            return Err(CsgbrepError::Invalid("a cell stays undecided with every surface assigned".into()));
        };
        let surf: &PSurf = &placed.surfaces[s as usize];
        out.stats.cut_calls += 1;
        let tool = CutTool::Surface { surface: tool_def(&surf.def, opts.align_seams)?, window: None };
        let r = webcut(topo, &[piece.body], &tool, &WebcutOptions::default())
            .map_err(|e| kernel(&format!("cutting by deck surface {}", surf.deck_id), e))?;
        let split = !((r.negative.is_empty() && r.positive == [piece.body]) || (r.positive.is_empty() && r.negative == [piece.body]));
        if split {
            out.stats.cuts += 1;
        }
        for (bodies, pos) in [(&r.negative, false), (&r.positive, true)] {
            for &body in bodies {
                let mut signs = piece.signs.clone();
                signs.insert(s, pos);
                queue.push_back(Piece { body, signs });
            }
        }
    }
    // ---- cut the pieces by the reserved boxes, so array membership is exact ----
    // A remainder piece (owned or not) can straddle an array box with its centroid outside; cut
    // by the six box planes, each part is then wholly in or out: the overlap volume of an owned
    // part and the gap volume of an unowned one are the part's.
    if !reserved.is_empty() {
        for (piece, owners) in core::mem::take(&mut done) {
            if !reserved.iter().any(|r| meets_interior(&*topo, piece.body, *r)) {
                done.push((piece, owners));
                continue;
            }
            let mut parts = vec![piece.body];
            for (rl, rh) in reserved {
                for a in 0..3 {
                    for (at, dir) in [(rl[a], 1.0), (rh[a], -1.0)] {
                        let (mut origin, mut nrm) = ([0.0; 3], [0.0; 3]);
                        origin[a] = at;
                        nrm[a] = dir;
                        let tool = CutTool::Plane {
                            origin: Point3::new(origin[0], origin[1], origin[2]),
                            normal: Vector3::new(nrm[0], nrm[1], nrm[2]),
                        };
                        let mut next = Vec::new();
                        for body in parts {
                            out.stats.cut_calls += 1;
                            let r = webcut(topo, &[body], &tool, &WebcutOptions::default())
                                .map_err(|e| kernel("cutting a remainder piece by an array box", e))?;
                            let split =
                                !((r.negative.is_empty() && r.positive == [body]) || (r.positive.is_empty() && r.negative == [body]));
                            if split {
                                out.stats.cuts += 1;
                            }
                            next.extend(r.negative.iter().chain(r.positive.iter()).copied());
                        }
                        parts = next;
                    }
                }
            }
            for body in parts {
                done.push((Piece { body, signs: piece.signs.clone() }, owners.clone()));
            }
        }
    }
    out.stats.pieces = done.len();

    // ---- classify ----
    let mut keep: BTreeMap<usize, Vec<EntityId>> = BTreeMap::new(); // cell -> bodies
    for (piece, owners) in done {
        let vol = volume_of_body(topo, piece.body).ok_or_else(|| CsgbrepError::Invalid("a piece has no volume".into()))?;
        let moments = topo.volume_moments(vol).map_err(topo_err)?;
        let in_reserved = |c: Option<Point3>| {
            c.is_some_and(|c| reserved.iter().any(|(rl, rh)| (0..3).all(|a| [c.x, c.y, c.z][a] > rl[a] && [c.x, c.y, c.z][a] < rh[a])))
        };
        let in_array = in_reserved(moments.centroid());
        match owners.as_slice() {
            [c] if in_array => {
                // A cell of the remainder reaches into the array a lattice fills: an overlap.
                let name = cells[*c].origin.to_string();
                match opts.overlap {
                    OverlapPolicy::Error => {
                        return Err(CsgbrepError::Overlap { a: name, b: "the lattice array".into(), volume: moments.volume });
                    }
                    OverlapPolicy::Report => out.notes.push(Note {
                        code: "import.overlap",
                        message: format!(
                            "cell {name} overlaps the lattice array in a piece of volume {:e}; kept by the lattice",
                            moments.volume
                        ),
                    }),
                    OverlapPolicy::FirstWins => {}
                }
                topo.kill_cascade(piece.body).map_err(topo_err)?;
            }
            [c] => {
                check_piece(topo, placed, vol, cells[*c])?;
                keep.entry(*c).or_default().push(piece.body);
            }
            [] if in_array => {
                topo.kill_cascade(piece.body).map_err(topo_err)?;
            }
            [] => {
                let beyond = outside.iter().any(|(s, side)| piece.signs.get(s) == Some(side));
                let centre = moments.centroid();
                let in_box = centre.is_none_or(|c| (0..3).all(|a| [c.x, c.y, c.z][a] > lo[a] && [c.x, c.y, c.z][a] < hi[a]));
                if !beyond && in_box && !opts.quiet_gaps {
                    out.notes.push(Note {
                        code: "import.gap",
                        message: format!(
                            "no cell contains a piece of volume {:e} near {:?}; the space between cells is not part of the model",
                            moments.volume,
                            centre.map(|c| [c.x, c.y, c.z])
                        ),
                    });
                }
                topo.kill_cascade(piece.body).map_err(topo_err)?;
            }
            [a, rest @ ..] => {
                let (na, nb) = (cells[*a].origin.to_string(), cells[rest[0]].origin.to_string());
                match opts.overlap {
                    OverlapPolicy::Error => return Err(CsgbrepError::Overlap { a: na, b: nb, volume: moments.volume }),
                    OverlapPolicy::Report => out.notes.push(Note {
                        code: "import.overlap",
                        message: format!("cells {na} and {nb} overlap in a piece of volume {:e}; kept by the first", moments.volume),
                    }),
                    OverlapPolicy::FirstWins => {}
                }
                check_piece(topo, placed, vol, cells[*a])?;
                keep.entry(*a).or_default().push(piece.body);
            }
        }
    }

    // ---- unite the pieces of one cell that share a face ----
    let mut finals: Vec<(EntityId, usize)> = Vec::new();
    for (cell, mut bodies) in keep {
        bodies.sort_unstable();
        let vols: Vec<EntityId> = bodies
            .iter()
            .map(|&b| volume_of_body(topo, b).ok_or_else(|| CsgbrepError::Invalid("a piece has no volume".into())))
            .collect::<Result<_, _>>()?;
        let faces: Vec<BTreeSet<EntityId>> = vols.iter().map(|&v| topo.volume_faces(v).iter().copied().collect()).collect();
        let mut seen = vec![false; bodies.len()];
        for start in 0..bodies.len() {
            if seen[start] {
                continue;
            }
            seen[start] = true;
            // Breadth-first over shared faces, in ascending piece order.
            let mut order = vec![start];
            let mut head = 0;
            while head < order.len() {
                let cur = order[head];
                head += 1;
                for j in 0..bodies.len() {
                    if !seen[j] && !faces[cur].is_disjoint(&faces[j]) {
                        seen[j] = true;
                        order.push(j);
                    }
                }
            }
            let parts: Vec<EntityId> = order.iter().map(|&k| bodies[k]).collect();
            let cur = fuse_parts(topo, parts, &cells[cell].origin, &mut out.stats.unions)?;
            finals.push((cur, cell));
        }
    }
    finals.sort_unstable();
    for (body, cell) in finals {
        let volume = volume_of_body(topo, body).ok_or_else(|| CsgbrepError::Invalid("a result has no volume".into()))?;
        out.vols.push(Vol { volume, body, cell: ids[cell] });
    }
    Ok(out)
}

/// Faces and edges of a body's volume.
struct Sets {
    faces: BTreeSet<EntityId>,
    edges: BTreeSet<EntityId>,
}

fn sets_of(topo: &dyn TopoHost, body: EntityId) -> Result<Sets, CsgbrepError> {
    let v = volume_of_body(topo, body).ok_or_else(|| CsgbrepError::Invalid("a piece has no volume".into()))?;
    let faces: BTreeSet<EntityId> = topo.volume_faces(v).iter().copied().collect();
    let edges = faces.iter().flat_map(|&f| topo.face_edges(f).iter().copied()).collect();
    Ok(Sets { faces, edges })
}

/// Fusing `a` and `b` would pinch: they share an edge that lies on none of their shared faces,
/// so they meet along that line only. (The kernel refuses such a result after editing, and the
/// import has no operation to roll back, so the pair is skipped before the call.)
fn would_pinch(topo: &dyn TopoHost, a: &Sets, b: &Sets) -> bool {
    let on_shared: BTreeSet<EntityId> = a.faces.intersection(&b.faces).flat_map(|&f| topo.face_edges(f).iter().copied()).collect();
    a.edges.intersection(&b.edges).any(|e| !on_shared.contains(e))
}

/// Fuse the pieces of one cell (in breadth-first order over shared faces) into one body. The
/// first pair, in piece order, that shares a face and would not pinch is fused, so a chain from
/// the first piece is kept when nothing pinches. When every pair of the first piece would pinch,
/// other pairs go first: the final solid can be free of a pinch that an intermediate one has. When
/// no pair shares a face, pieces 0 and 1 are united, as the chain did.
fn fuse_parts(
    topo: &mut dyn TopoHost,
    mut parts: Vec<EntityId>,
    origin: &impl core::fmt::Display,
    unions: &mut usize,
) -> Result<EntityId, CsgbrepError> {
    let mut sets: Vec<Sets> = parts.iter().map(|&b| sets_of(&*topo, b)).collect::<Result<_, _>>()?;
    while parts.len() > 1 {
        let mut pick: Option<(usize, usize)> = None;
        let mut first_touching: Option<(usize, usize)> = None;
        'search: for i in 0..parts.len() {
            for j in i + 1..parts.len() {
                if sets[i].faces.is_disjoint(&sets[j].faces) {
                    continue;
                }
                first_touching.get_or_insert((i, j));
                if !would_pinch(&*topo, &sets[i], &sets[j]) {
                    pick = Some((i, j));
                    break 'search;
                }
            }
        }
        // No pair avoids the pinch: fuse the first touching pair and let the kernel say so. With no
        // shared face at all, unite (0, 1) as the old chain did (the kernel decides).
        let (i, j) = pick.or(first_touching).unwrap_or((0, 1));
        let r = boolean(topo, BoolRule::Unite, &[parts[i]], &[parts[j]], &BoolOptions::default())
            .map_err(|e| kernel(&format!("uniting the pieces of cell {origin}"), e))?;
        let [one] = r.bodies.as_slice() else {
            return Err(CsgbrepError::Kernel(format!("uniting the pieces of cell {origin} gave {} bodies", r.bodies.len())));
        };
        parts[i] = *one;
        sets[i] = sets_of(&*topo, *one)?;
        parts.remove(j);
        sets.remove(j);
        *unions += 1;
    }
    Ok(parts[0])
}

/// Refuse a piece with a vertex outside the region of the cell it was given to: a cut by a deck
/// surface did not split it (a kernel defect), and the import must not return that geometry.
fn check_piece(topo: &dyn TopoHost, placed: &Placed, vol: EntityId, cell: &PCell) -> Result<(), CsgbrepError> {
    match vertex_outside(topo, placed, vol, &cell.expr) {
        None => Ok(()),
        Some(q) => {
            let mut ids = BTreeSet::new();
            surfaces_in(&cell.expr, &mut ids);
            // Deck id 0 is a plane the lattice expansion synthesised (an array box face), not a deck surface.
            let deck: Vec<u32> =
                ids.iter().map(|&s| placed.surfaces[s as usize].deck_id).filter(|&d| d != 0).collect::<BTreeSet<_>>().into_iter().collect();
            Err(CsgbrepError::Kernel(format!(
                "a piece given to cell {} has a vertex at {q:?} outside its region: a cut by one of its deck surface ids {deck:?} left the piece unsplit (kernel defect, the geometry is refused instead of imported wrong)",
                cell.origin
            )))
        }
    }
}

/// Exterior faces of `vols` on boundary-flagged surfaces: vacuum, reflective and white
/// (ascending). A face is exterior when exactly one volume uses it, so call this after the
/// copies of a lattice are merged.
pub fn boundary_faces(topo: &dyn TopoHost, placed: &Placed, vols: &[Vol]) -> [Vec<EntityId>; 3] {
    let mut out: [Vec<EntityId>; 3] = Default::default();

    // ---- exterior faces on flagged surfaces ----
    let tol = 10.0 * topo.tolerance().linear;
    let flagged: Vec<(usize, &SurfaceDef)> = placed.surfaces.iter().filter_map(|s| flag_slot(s.flag).map(|k| (k, &s.def))).collect();
    let mut seen_faces = BTreeSet::new();
    for v in vols {
        for &f in topo.volume_faces(v.volume) {
            if !seen_faces.insert(f) {
                continue;
            }
            let n_vol = topo.coboundary(f).iter().filter(|i| topo.dim_of(i.cell) == Some(Dim::Volume)).count();
            if n_vol != 1 {
                continue;
            }
            let Carrier::Surface(sc) = topo.carrier(f) else { continue };
            let Some(def) = topo.shapes().surface_def(sc.surface) else { continue };
            if let Some((k, _)) = flagged.iter().find(|(_, d)| same_surface(def, d, tol)) {
                out[*k].push(f);
            }
        }
    }
    for l in &mut out {
        l.sort_unstable();
    }
    out
}

/// Deck origin of a volume, for messages.
pub fn origin_of<'a>(placed: &'a Placed, v: &Vol) -> &'a Origin {
    &placed.cells[v.cell].origin
}

/// Signed distance-like value of the surface `def` at `p` (negative on the deck's negative side:
/// inside a cylinder, sphere, torus tube, cone nappe or elliptic cylinder, below a plane normal);
/// exact for planes, cylinders, spheres and tori, first order for the elliptic and cone
/// kinds. `None` for a kind that has no such value here.
fn surface_value(def: &SurfaceDef, p: [f64; 3]) -> Option<f64> {
    let pt = Point3::new(p[0], p[1], p[2]);
    Some(match def {
        SurfaceDef::Plane(pl) => {
            let (o, n) = (pl.frame.origin, pl.frame.z);
            (p[0] - o.x) * n.x + (p[1] - o.y) * n.y + (p[2] - o.z) * n.z
        }
        SurfaceDef::Cylinder(c) => {
            let (o, z) = (c.frame.origin, c.frame.z);
            let d = [p[0] - o.x, p[1] - o.y, p[2] - o.z];
            let t = d[0] * z.x + d[1] * z.y + d[2] * z.z;
            let r = [d[0] - t * z.x, d[1] - t * z.y, d[2] - t * z.z];
            (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt() - c.radius
        }
        SurfaceDef::Sphere(sp) => {
            let d = [p[0] - sp.frame.origin.x, p[1] - sp.frame.origin.y, p[2] - sp.frame.origin.z];
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() - sp.radius
        }
        SurfaceDef::Torus(t) => {
            // Distance to the ring circle (radius R in the plane normal to the axis) less the tube radius.
            let l = t.frame.to_local(pt);
            (l.x.fm_hypot(l.y) - t.major).fm_hypot(l.z) - t.minor
        }
        SurfaceDef::EllipticCylinder(c) => {
            // q = 1 on the surface; the value is (q - 1) over the gradient norm of q.
            let l = c.frame.to_local(pt);
            let (u, v) = (l.x / c.a, l.y / c.b);
            let q = u.fm_hypot(v);
            if q < 1e-12 {
                -c.a.min(c.b)
            } else {
                let g = (u / c.a).fm_hypot(v / c.b) / q;
                (q - 1.0) / g
            }
        }
        // One nappe, read from the apex: `q = k` on the surface with `k` the section scale at the
        // axial distance `h`. Below the apex (the other nappe) `k < 0`, so the value is positive.
        SurfaceDef::Cone(c) => {
            let d = pt - c.apex();
            let (x, y, h) = (d.dot(c.frame.x), d.dot(c.frame.y), d.dot(c.frame.z));
            let t = c.half_angle.fm_tan();
            (x.fm_hypot(y) - h * t) / (1.0 + t * t).sqrt()
        }
        SurfaceDef::EllipticCone(c) => {
            let d = pt - c.apex();
            let (x, y, h) = (d.dot(c.frame.x), d.dot(c.frame.y), d.dot(c.frame.z));
            let t = c.half_angle.fm_tan();
            let (u, v) = (x / c.a, y / c.b);
            let q = u.fm_hypot(v);
            let gq = if q < 1e-12 { 0.0 } else { (u / c.a).fm_hypot(v / c.b) / q };
            (q - h * t / c.a) / gq.fm_hypot(t / c.a)
        }
        _ => return None,
    })
}

/// Signs of the surfaces of `e` at `p`; a surface within `tol` of `p` is left out (undecided).
fn signs_at(placed: &Placed, e: &Expr, p: [f64; 3], tol: f64) -> Signs {
    let mut ids = BTreeSet::new();
    surfaces_in(e, &mut ids);
    let mut signs = Signs::new();
    for s in ids {
        let Some(v) = surface_value(&placed.surfaces[s as usize].def, p) else { continue };
        if v.abs() > tol {
            signs.insert(s, v > 0.0);
        }
    }
    signs
}

/// True when the point `p` is in the region `e` (every surface it uses must be a plane, a cylinder
/// or a sphere; on a surface counts as the negative side).
pub(crate) fn contains(placed: &Placed, e: &Expr, p: [f64; 3]) -> bool {
    eval(e, &signs_at(placed, e, p, -1.0)) == Tri::T
}

/// The first vertex of the volume `vol` that lies strictly outside the region `e` of the cell that
/// owns it (a vertex within `1e-6` of a surface of `e` is not judged). A piece the cuts classified
/// into a cell lies in the closure of its region, so a vertex outside means a cut left the piece
/// unsplit.
fn vertex_outside(topo: &dyn TopoHost, placed: &Placed, vol: EntityId, e: &Expr) -> Option<[f64; 3]> {
    let mut seen = BTreeSet::new();
    for &f in topo.volume_faces(vol) {
        for &edge in topo.face_edges(f) {
            let Some((a, b)) = topo.edge_ends(edge) else { continue };
            for v in [a, b] {
                if !seen.insert(v) {
                    continue;
                }
                if let Carrier::Point(p) = topo.carrier(v) {
                    let q = [p.x, p.y, p.z];
                    if eval(e, &signs_at(placed, e, q, 1e-6)) == Tri::F {
                        return Some(q);
                    }
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_typed_kernel_limits_are_unsupported() {
        let id = sm_core::EntityId::new(sm_core::EntityKind::TopoFace, 1).unwrap();
        for e in [
            BooleanError::PinchedResult,
            BooleanError::BranchingCuts,
            BooleanError::TangentContact { entity: id, detail: "x" },
            BooleanError::ImprintIncomplete { entity: id, detail: "x" },
        ] {
            assert!(matches!(kernel("w", e), CsgbrepError::Unsupported { .. }));
        }
        // Text no longer decides: an untyped `Unsupported` that merely reads like a limit is a kernel gap.
        let u = |m: &'static str| kernel("w", BooleanError::Unsupported(m));
        for m in
            [sm_boolean::PINCHED_RESULT, "the cut curves branch at a vertex", "cannot find a point inside a fragment", "curve not in store"]
        {
            assert!(matches!(u(m), CsgbrepError::Kernel(_)), "{m}");
        }
        assert!(matches!(kernel("w", BooleanError::Internal("a cut edge has no curve")), CsgbrepError::Kernel(_)));
        assert!(matches!(kernel("w", BooleanError::EmptyResult), CsgbrepError::Kernel(_)));
    }
    use sm_topo_api::{OpId, TopologyEdit, TopologyView};

    /// A unit-radius cylinder piece (z axis) and an array box on its -x side that reaches `depth`
    /// into the circle. The 33 samples of the edge reach x = -0.999989, 1.1e-5 short of the true
    /// extreme -1, so a straddle of 5e-6 is invisible to the samples alone.
    fn meets(depth: f64) -> bool {
        let mut t = sm_topo::TopoStore::new();
        t.begin_op(OpId(1)).unwrap();
        let b = brick(&mut t, Point3::new(-2.0, -2.0, -2.0), [4.0, 4.0, 4.0]).unwrap();
        let def = SurfaceDef::Cylinder(Cylinder::new(Frame::at(Point3::new(0.0, 0.0, 0.0)), 1.0).unwrap());
        let tool = CutTool::Surface { surface: tool_def(&def, false).unwrap(), window: None };
        let r = webcut(&mut t, &[b.body], &tool, &WebcutOptions::default()).unwrap();
        let inside = r.negative[0];
        let reserved: Reserved = ([-3.0, -0.5, -0.5], [-1.0 + depth, 0.5, 0.5]);
        meets_interior(&t, inside, reserved)
    }

    #[test]
    fn a_curved_straddle_shallower_than_the_sample_sagitta_is_seen() {
        assert!(meets(5e-6), "below the sample spacing, within the sagitta margin");
        assert!(meets(2e-3));
        // A box clear of the circle by more than the margin (about 3e-3 here) is not met.
        assert!(!meets(-1e-2));
    }

    /// `would_pinch` on the faces and edges of one brick: a shared edge off the shared faces
    /// pinches; edges that lie on the shared face do not.
    #[test]
    fn would_pinch_tells_a_line_contact_from_a_shared_face() {
        let mut t = sm_topo::TopoStore::new();
        t.begin_op(OpId(1)).unwrap();
        let b = brick(&mut t, Point3::new(0.0, 0.0, 0.0), [1.0, 1.0, 1.0]).unwrap();
        let vol = t.boundary(b.body).iter().map(|i| i.cell).find(|c| t.dim_of(*c) == Some(Dim::Volume)).unwrap();
        let faces: Vec<EntityId> = t.volume_faces(vol).to_vec();
        let f1 = faces[0];
        let on_f1: BTreeSet<EntityId> = t.face_edges(f1).iter().copied().collect();
        let off = faces.iter().flat_map(|&f| t.face_edges(f).iter().copied()).find(|e| !on_f1.contains(e)).expect("an edge off f1");
        let sets = |extra: Option<EntityId>| {
            let mut edges = on_f1.clone();
            edges.extend(extra);
            Sets { faces: BTreeSet::from([f1]), edges }
        };
        // Negative: the pair shares f1 and every shared edge lies on it.
        assert!(!would_pinch(&t, &sets(None), &sets(None)));
        // Positive: both also hold an edge off the shared face, so they meet along that line too.
        assert!(would_pinch(&t, &sets(Some(off)), &sets(Some(off))));
        // Only one side holds it: not a shared edge.
        assert!(!would_pinch(&t, &sets(Some(off)), &sets(None)));
    }

    /// Two bricks that share no face id (separate bodies): `fuse_parts` unites (0, 1) as the old
    /// chain did instead of returning a `csg.kernel` error. The kernel merges the touching pair.
    #[test]
    fn fuse_parts_falls_back_to_the_first_pair_when_no_face_is_shared() {
        let mut t = sm_topo::TopoStore::new();
        t.begin_op(OpId(1)).unwrap();
        let a = brick(&mut t, Point3::new(0.0, 0.0, 0.0), [1.0, 1.0, 1.0]).unwrap();
        let b = brick(&mut t, Point3::new(1.0, 0.0, 0.0), [1.0, 1.0, 1.0]).unwrap();
        let mut unions = 0;
        let origin = Origin { cell: 1, path: Vec::new() };
        let one =
            fuse_parts(&mut t, vec![a.body, b.body], &origin, &mut unions).expect("no csg.kernel for a pair without a shared face id");
        assert_eq!(unions, 1);
        let vol = volume_of_body(&t, one).expect("a volume");
        assert_eq!(t.volume_faces(vol).len(), 6, "one box of 2 x 1 x 1");
    }

    /// A placed surface for the guard test.
    fn psurf(s: sm_csgio::ir::Surf, deck_id: u32) -> PSurf {
        PSurf { def: s.def, flag: BoundaryFlag::None, deck_id }
    }

    /// The piece guard: a whole brick handed to a cell whose region is the inside of a z-cylinder
    /// has corners outside it, so `check_piece` refuses with the deck surface ids of the cell
    /// sorted and deduplicated, without the synthesised id 0; a piece inside passes.
    #[test]
    fn the_piece_guard_refuses_a_piece_outside_its_region_and_lists_deck_ids() {
        use sm_csgio::ir::Surf;
        let mut t = sm_topo::TopoStore::new();
        t.begin_op(OpId(1)).unwrap();
        let b = brick(&mut t, Point3::new(-2.0, -2.0, -2.0), [4.0, 4.0, 4.0]).unwrap();
        let vol = t.boundary(b.body).iter().map(|i| i.cell).find(|c| t.dim_of(*c) == Some(Dim::Volume)).unwrap();
        // Placed ids 0..=4 carry deck ids 9, 7, 0 (synthesised), 7 (a duplicate), 3.
        let placed = Placed {
            surfaces: vec![
                psurf(Surf::axis_plane(2, 10.0), 9),
                psurf(Surf::cylinder(2, [0.0, 0.0, 0.0], 1.0).unwrap(), 7),
                psurf(Surf::axis_plane(2, 11.0), 0),
                psurf(Surf::axis_plane(2, 12.0), 7),
                psurf(Surf::axis_plane(2, 13.0), 3),
            ],
            cells: Vec::new(),
            lattices: Vec::new(),
            hex_elements: Vec::new(),
        };
        let cell = |expr: Expr| PCell { expr, name: "c".into(), origin: Origin { cell: 42, path: Vec::new() }, core: None };
        let region = Expr::And((0..5).map(Expr::neg).collect());
        let err = check_piece(&t, &placed, vol, &cell(region)).expect_err("corners at r = 2.8 are outside the unit cylinder");
        let CsgbrepError::Kernel(msg) = err else { panic!("not a kernel error: {err:?}") };
        assert!(msg.contains("left the piece unsplit"), "{msg}");
        assert!(msg.contains("cell 42"), "{msg}");
        assert!(msg.contains("[3, 7, 9]"), "deck ids sorted, deduplicated, without 0: {msg}");
        // A region that contains the brick accepts it.
        let wide = Expr::And(vec![Expr::neg(0), Expr::neg(2), Expr::neg(3), Expr::neg(4)]);
        assert!(check_piece(&t, &placed, vol, &cell(wide)).is_ok());
    }

    /// A placed set of the curved kinds, one surface each, ids in the order of the list below.
    fn curved_placed() -> Placed {
        use sm_geom_api::{EllipticCone, EllipticCylinder, Torus};
        let o = Point3::new(0.0, 0.0, 0.0);
        let defs = vec![
            SurfaceDef::Torus(Torus::new(Frame::at(o), 2.0, 0.5).unwrap()),
            // Nappe widening toward +z from the apex at the origin, half-angle 30 degrees.
            SurfaceDef::Cone(sm_geom_api::Cone::new(Frame::at(o), 0.0, 30f64.to_radians()).unwrap()),
            SurfaceDef::EllipticCylinder(EllipticCylinder::new(Frame::at(o), 2.0, 1.0).unwrap()),
            SurfaceDef::EllipticCone(EllipticCone::new(Frame::at(o), 1.0, 1.0, 30f64.to_radians()).unwrap()),
        ];
        let surfaces = defs.into_iter().map(|def| PSurf { def, flag: BoundaryFlag::None, deck_id: 0 }).collect();
        Placed { surfaces, cells: Vec::new(), lattices: Vec::new(), hex_elements: Vec::new() }
    }

    fn value(placed: &Placed, s: usize, p: [f64; 3]) -> f64 {
        surface_value(&placed.surfaces[s].def, p).expect("a value")
    }

    #[test]
    fn the_curved_surface_values_are_the_analytic_distances() {
        let placed = curved_placed();
        let near = |a: f64, b: f64| (a - b).abs() < 1e-12;
        // Torus R = 2, r = 0.5: tube centre -r, 0.1 outside the outer equator +0.1, on the axis 2 - 0.5.
        assert!(near(value(&placed, 0, [2.0, 0.0, 0.0]), -0.5));
        assert!(near(value(&placed, 0, [2.6, 0.0, 0.0]), 0.1));
        assert!(near(value(&placed, 0, [0.0, 2.0, 0.7]), 0.2));
        assert!(near(value(&placed, 0, [0.0, 0.0, 0.0]), 1.5));
        // Cone nappe, half-angle 30 degrees: the point (2, 0, sqrt 3) is 2 cos 30 - ... = 0.866 outside
        // (its distance to the generator with direction (sin 30, cos 30)); the generator point is on it.
        let (s30, c30) = (0.5, 3f64.sqrt() / 2.0);
        assert!(near(value(&placed, 1, [s30 * 3.0, 0.0, c30 * 3.0]), 0.0));
        assert!(near(value(&placed, 1, [2.0, 0.0, 3f64.sqrt()]), c30));
        assert!(value(&placed, 1, [0.0, 0.0, 1.0]) < 0.0, "on the axis, inside the nappe");
        assert!(value(&placed, 1, [0.0, 0.0, -1.0]) > 0.0, "the other nappe is outside this one");
        // Elliptic cylinder (2, 1): the point (3, 0) is 1 from the surface along x; on the axis -b.
        assert!(near(value(&placed, 2, [3.0, 0.0, 5.0]), 1.0));
        assert!(near(value(&placed, 2, [2.0, 0.0, 0.0]), 0.0));
        assert!(near(value(&placed, 2, [0.0, 0.0, 0.0]), -1.0));
        assert!(value(&placed, 2, [0.0, 0.9, 0.0]) < 0.0 && value(&placed, 2, [0.0, 1.1, 0.0]) > 0.0);
        // An elliptic cone with a = b is the circular cone, with its apex at -a / sin h on the axis.
        let apex = -1.0 / 0.5 * c30;
        let p = [1.7, 0.4, 2.0];
        let (dz, rho) = (p[2] - apex, 1.7f64.hypot(0.4));
        let want = (rho - dz * (30f64.to_radians()).tan()) * c30;
        assert!(near(value(&placed, 3, p), want), "{} vs {want}", value(&placed, 3, p));
    }

    #[test]
    fn contains_decides_torus_cone_and_elliptic_cylinder_regions() {
        let placed = curved_placed();
        for (s, inside, outside) in [
            (0, [2.0, 0.0, 0.2], [0.0, 0.0, 0.0]),
            (1, [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]),
            (2, [1.9, 0.0, 4.0], [0.0, 1.2, 0.0]),
            (3, [0.0, 0.0, 1.0], [3.0, 0.0, 0.0]),
        ] {
            let e = Expr::neg(s);
            assert!(contains(&placed, &e, inside), "surface {s}: {inside:?} is inside");
            assert!(!contains(&placed, &e, outside), "surface {s}: {outside:?} is outside");
            assert!(contains(&placed, &Expr::pos(s), outside) && !contains(&placed, &Expr::pos(s), inside), "surface {s}: positive side");
            // Within the tolerance of the surface a sign is left undecided.
            let signs = signs_at(&placed, &e, inside, 1e3);
            assert!(signs.is_empty(), "surface {s}: undecided inside 1e3");
        }
    }
}
