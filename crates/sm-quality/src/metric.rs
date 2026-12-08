//! The metric catalogue and the element-level dispatcher.

use sm_fmath::FMath;
use crate::vec::{Scale, V};
use smallvec::SmallVec;
use crate::{planar, solid};
use sm_mesh_api::CellShape;

/// A quality metric. Names follow the Verdict library; the formulas are in `DESIGN.md`.
///
/// Not every metric is defined for every shape: see [`Metric::applies`]. In a 2-D mesh
/// "volume" means area.
///
/// **Verdict status.** Metric/shape pairs that Verdict does not define are smart-mesh
/// extensions: pyramid `Condition`, `MaxAspectFrobenius`, `MeanAspectFrobenius`, `EdgeRatio`,
/// `RelativeSizeSquared`, `ShapeAndSize`, `MinAngle`, `MaxAngle`; wedge `RelativeSizeSquared`
/// and `ShapeAndSize`; tet `MaxAngle`/`MinAngle`; hex and wedge `MinAngle`/`MaxAngle`;
/// triangle `Jacobian` (`2A`, no Verdict counterpart), `Sphericity`, `Starness` and every
/// polygon/polyhedron metric. Quad `EdgeRatio` is a Verdict metric (acceptable range
/// `[1, 1.3]`), as is hex `EdgeRatio`, though Verdict's hex maximum covers edges 0-5 only (a
/// Verdict index bug the crate does not replicate). Tet `MinAngle` is the true minimum dihedral,
/// which differs from Verdict's. Known intentional deviations from Verdict are listed in
/// `DESIGN.md` ("Deviations from Verdict").
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Metric {
    /// Cell volume (area in 2-D) under the mesh geometry rule `smartmesh.fan_vertex_mean.v1`;
    /// agrees with `sm_mesh_api::cell_volume` to rounding.
    Volume,
    /// Minimum corner Jacobian (unnormalised determinant of the corner edge vectors).
    Jacobian,
    /// Minimum corner Jacobian normalised by edge lengths (sine of the corner angle for a quad).
    /// Pyramid: Verdict's minimum over the four sub-tetrahedra, floored at 0 and folded into
    /// `[0, 1]` (`x > 1` becomes `2 - x`). Collapsed quads (`p3 == p2`) use the triangle formula.
    ScaledJacobian,
    /// Verdict aspect ratio: tri/quad/polygon perimeter form; tet: Verdict's `tet_aspect_ratio`
    /// (not Verdict's aspect "beta", which is this crate's [`Metric::RadiusRatio`]).
    AspectRatio,
    /// Frobenius aspect (triangle and tetrahedron only; equals the condition number for a
    /// triangle). Not defined for quads, hexes, wedges or pyramids: use
    /// [`Metric::MaxAspectFrobenius`] there.
    AspectFrobenius,
    /// Maximum over corners of the Frobenius aspect. Hex: `||A|| ||adj A|| / (3 det A)` per corner
    /// (equal to [`Metric::Condition`]); wedge: tet-style aspect of the six corner tetrahedra
    /// over the ideal-wedge value, floored at 1 (equal to [`Metric::Condition`]); quad: `(|a|^2+|b|^2)/(2J)`.
    /// Pyramid: smart-mesh extension (weighted base-corner frames).
    MaxAspectFrobenius,
    /// Mean over corners of the Frobenius aspect (Verdict's "med"); same per-corner forms as
    /// [`Metric::MaxAspectFrobenius`].
    MeanAspectFrobenius,
    /// Tetrahedron aspect `gamma` (rms edge cubed over volume).
    AspectGamma,
    /// Circumradius over (dimension times) inradius (triangle, tetrahedron).
    RadiusRatio,
    /// Tetrahedron collapse ratio (smallest height over the longest edge of the opposite face).
    CollapseRatio,
    /// Longest edge over shortest edge.
    EdgeRatio,
    /// Ratio of the longer to the shorter principal axis (quad, hex).
    MaxEdgeRatio,
    /// Largest `|cos|` between principal axes (quad, hex).
    Skew,
    /// Largest cross-derivative over the shorter principal axis (quad, hex).
    Taper,
    /// Quad warpage `min cos^3` of opposite corner normals (1 = flat).
    Warpage,
    /// Shortest edge over longest diagonal, scaled so the ideal element is 1 (quad, hex).
    Stretch,
    /// Scaled Jacobian floored at zero (quad, hex).
    Shear,
    /// Oddy metric (quad, hex); 0 for a perfect cube/square.
    Oddy,
    /// Shortest over longest diagonal (hex).
    Diagonal,
    /// Pronto characteristic length of a hex, `sqrt(0.5 V^2 / sum_i |dV/dx_i|^2)` (`sqrt(3)/3`
    /// on the unit cube).
    Dimension,
    /// Condition number of the (weighted) corner Jacobian matrices, maximum over corners.
    Condition,
    /// Minimum Jacobian over the Gauss points and the nodes, over the mean Gauss Jacobian (quad,
    /// hex). Wedge: minimum corner determinant over twice the volume. Tri/tet: the sign of the
    /// constant Jacobian (Verdict returns a constant 1).
    Distortion,
    /// Knupp shape metric (minimum over corners).
    /// Wedge: Verdict's raw-edge form `3 (det 2/sqrt3)^(2/3) / sum |edge|^2`, minimum over corners
    /// (capped at 1). Pyramid: base quad shape x cosine of the apex offset angle x
    /// `min(d/L, L/d)` with `L = sqrt2/2` times the longest edge.
    Shape,
    /// `min(t, 1/t)^2` with `t = V/Vref`; `Vref` is the reference size of the mesh. For hexes `V`
    /// is the mean corner Jacobian determinant (Verdict), otherwise the cell size.
    RelativeSizeSquared,
    /// `RelativeSizeSquared * Shape`.
    ShapeAndSize,
    /// `RelativeSizeSquared * Shear`.
    ShearAndSize,
    /// Smallest interior angle in degrees (2-D) or smallest interior dihedral angle (3-D).
    MinAngle,
    /// Largest interior angle in degrees (2-D) or largest interior dihedral angle (3-D).
    MaxAngle,
    /// Wadell sphericity `pi^(1/3) (6V)^(2/3) / S` of a 3-D cell (1 for a sphere).
    Sphericity,
    /// Smallest cosine between an outward face normal and the direction from the vertex mean to
    /// the face mean; positive if and only if the cell is star-shaped about its vertex mean.
    Starness,
    /// Equiangle skew `max((a_max - a_e)/(180 - a_e), (a_e - a_min)/a_e)` (triangle, quad, tet,
    /// hex; 0 is ideal). Angles are interior angles (2-D) or dihedral angles (3-D); `a_e` is 60,
    /// 90, `acos(1/3)` and 90 degrees.
    EquiangleSkew,
    /// Tetrahedron mean ratio `12 (3V)^(2/3) / sum l^2` (1 is ideal; Knupp's shape measure).
    MeanRatio,
    /// Tetrahedron inradius `3V / sum A` (a length).
    Inradius,
    /// Tetrahedron squish index: largest `1 - cos` between a face area vector and the vector from
    /// the cell centre to the face centre (0 is ideal).
    SquishIndex,
    /// Hex smallest over largest corner Jacobian determinant (1 is ideal).
    NodalJacobianRatio,
    /// Wedge: worst quad face `d_max / (sqrt2 l_min)` (1 is ideal, larger is worse).
    MaxStretch,
}

impl Metric {
    /// Every metric, in declaration order.
    pub const ALL: &'static [Metric] = &[
        Metric::Volume,
        Metric::Jacobian,
        Metric::ScaledJacobian,
        Metric::AspectRatio,
        Metric::AspectFrobenius,
        Metric::MaxAspectFrobenius,
        Metric::MeanAspectFrobenius,
        Metric::AspectGamma,
        Metric::RadiusRatio,
        Metric::CollapseRatio,
        Metric::EdgeRatio,
        Metric::MaxEdgeRatio,
        Metric::Skew,
        Metric::Taper,
        Metric::Warpage,
        Metric::Stretch,
        Metric::Shear,
        Metric::Oddy,
        Metric::Diagonal,
        Metric::Dimension,
        Metric::Condition,
        Metric::Distortion,
        Metric::Shape,
        Metric::RelativeSizeSquared,
        Metric::ShapeAndSize,
        Metric::ShearAndSize,
        Metric::MinAngle,
        Metric::MaxAngle,
        Metric::Sphericity,
        Metric::Starness,
        Metric::EquiangleSkew,
        Metric::MeanRatio,
        Metric::Inradius,
        Metric::SquishIndex,
        Metric::NodalJacobianRatio,
        Metric::MaxStretch,
    ];

    /// True if the metric is defined for `shape`.
    pub fn applies(self, shape: CellShape) -> bool {
        use CellShape as S;
        use Metric as M;
        let common = matches!(self, M::Volume | M::Jacobian | M::ScaledJacobian | M::EdgeRatio | M::MinAngle | M::MaxAngle);
        let sized = matches!(self, M::RelativeSizeSquared | M::ShapeAndSize | M::Shape | M::Condition);
        if self == M::EquiangleSkew && matches!(shape, S::Tri | S::Quad | S::Tet | S::Hex) {
            return true;
        }
        match shape {
            S::Tri => {
                common
                    || sized
                    || matches!(self, M::AspectRatio | M::AspectFrobenius | M::Distortion | M::RadiusRatio)
            }
            S::Quad => {
                common
                    || sized
                    || matches!(
                        self,
                        M::AspectRatio
                            | M::MaxAspectFrobenius
                            | M::MeanAspectFrobenius
                            | M::Distortion
                            | M::MaxEdgeRatio
                            | M::Skew
                            | M::Taper
                            | M::Warpage
                            | M::Stretch
                            | M::Shear
                            | M::ShearAndSize
                            | M::Oddy
                            | M::RadiusRatio
                    )
            }
            S::Polygon => common || matches!(self, M::AspectRatio),
            S::Tet => {
                common
                    || sized
                    || matches!(
                        self,
                        M::AspectRatio
                            | M::AspectFrobenius
                            | M::AspectGamma
                            | M::RadiusRatio
                            | M::CollapseRatio
                            | M::Distortion
                            | M::Sphericity
                            | M::Starness
                            | M::MeanRatio
                            | M::Inradius
                            | M::SquishIndex
                    )
            }
            S::Hex => {
                common
                    || sized
                    || matches!(
                        self,
                        M::MaxAspectFrobenius
                            | M::MeanAspectFrobenius
                            | M::Distortion
                            | M::MaxEdgeRatio
                            | M::Skew
                            | M::Taper
                            | M::Stretch
                            | M::Shear
                            | M::ShearAndSize
                            | M::Oddy
                            | M::Diagonal
                            | M::Dimension
                            | M::NodalJacobianRatio
                            | M::Sphericity
                            | M::Starness
                    )
            }
            S::Wedge => {
                common
                    || sized
                    || matches!(
                        self,
                        M::MaxAspectFrobenius | M::MeanAspectFrobenius | M::Distortion | M::Sphericity | M::Starness | M::MaxStretch
                    )
            }
            S::Pyramid => {
                common
                    || sized
                    || matches!(self, M::MaxAspectFrobenius | M::MeanAspectFrobenius | M::Sphericity | M::Starness)
            }
            S::Polyhedron => matches!(
                self,
                M::Volume | M::EdgeRatio | M::MinAngle | M::MaxAngle | M::Sphericity | M::Starness
            ),
            _ => false,
        }
    }

    /// Value of the metric on the ideal element of `shape` (unit square/cube, equilateral
    /// triangle, regular tetrahedron, regular wedge with unit edges, regular square pyramid),
    /// or `None` if the metric is not defined for the shape or has no scale-free ideal.
    ///
    /// `Volume` and `Jacobian` are dimensional and have no ideal (`None`); hex `Dimension` is
    /// `sqrt(3)/3` (the unit cube, `HexDimension.tex`), so it is the one dimensional metric
    /// that reports an ideal, valid for unit edge length only.
    pub fn ideal(self, shape: CellShape) -> Option<f64> {
        use CellShape as S;
        use Metric as M;
        if !self.applies(shape) {
            return None;
        }
        if shape == S::Polygon {
            return matches!(self, M::AspectRatio | M::EdgeRatio).then_some(1.0);
        }
        let v = match self {
            M::Volume | M::Jacobian => return None,
            M::Dimension => 3.0f64.sqrt() / 3.0, // HexDimension.tex: unit cube
            M::ScaledJacobian
            | M::AspectRatio
            | M::AspectFrobenius
            | M::MaxAspectFrobenius
            | M::MeanAspectFrobenius
            | M::AspectGamma
            | M::RadiusRatio
            | M::EdgeRatio
            | M::MaxEdgeRatio
            | M::Warpage
            | M::Stretch
            | M::Shear
            | M::Diagonal
            | M::Condition
            | M::Distortion
            | M::Shape
            | M::RelativeSizeSquared
            | M::ShapeAndSize
            | M::ShearAndSize => 1.0,
            M::CollapseRatio => (2.0f64 / 3.0).sqrt(),
            M::Skew | M::Taper | M::Oddy | M::EquiangleSkew | M::SquishIndex => 0.0,
            M::MeanRatio | M::NodalJacobianRatio | M::MaxStretch => 1.0,
            M::Inradius => return None,
            M::MinAngle | M::MaxAngle => match (shape, self) {
                (S::Tri, _) => 60.0,
                (S::Quad, _) => 90.0,
                (S::Tet, _) => (1.0f64 / 3.0).fm_acos().to_degrees(),
                (S::Wedge, M::MinAngle) => 60.0,
                (S::Hex | S::Wedge, _) => 90.0,
                _ => return None,
            },
            M::Sphericity | M::Starness => return None,
        };
        Some(v)
    }
}

/// Per-evaluation context shared by the kernels.
#[derive(Clone, Copy, Debug)]
pub struct Context {
    /// Reference normal of a 2-D cell (`None`: the cell's own area normal, so a planar element is
    /// never inverted). Need not be normalised.
    pub normal: Option<V>,
    /// Reference size (area/volume) for the relative-size metrics; `NaN` makes them `NaN`.
    pub ref_size: f64,
}

impl Default for Context {
    fn default() -> Self {
        Self { normal: None, ref_size: f64::NAN }
    }
}

/// Evaluate `metric` on one element whose corner coordinates `p` are in the template order of
/// `shape` (the cell's vertex cycle for 2-D cells). Returns `None` if the metric is not defined
/// for the shape (see [`Metric::applies`]) or `p` has the wrong length.
///
/// Degenerate elements follow Verdict's conventions: metrics where large is bad return at most
/// [`crate::DBL_MAX`], metrics where small is bad return 0 (or a negative value for an inverted
/// element, where the metric admits one). Non-finite coordinates give `NaN`.
pub fn eval(metric: Metric, shape: CellShape, p: &[V], ctx: &Context) -> Option<f64> {
    if !metric.applies(shape) {
        return None;
    }
    if let Some(n) = shape.vertex_count()
        && p.len() != n
    {
        return None;
    }
    if p.len() < 3 {
        return None;
    }
    if p.iter().any(|q| q.iter().any(|x| !x.is_finite())) {
        return Some(f64::NAN);
    }
    // Scale-relative degeneracy: evaluate on coordinates normalised by a power of two, then
    // restore the units of the dimensional metrics.
    let sc = Scale::of(p);
    let d = if matches!(shape, CellShape::Tri | CellShape::Quad | CellShape::Polygon) { 2 } else { 3 };
    let run = |p: &[V], ctx: &Context| match shape {
        _ if crate::extra::owns(metric, shape) => crate::extra::eval(metric, shape, p, ctx),
        CellShape::Tri | CellShape::Quad | CellShape::Polygon => planar::eval(metric, shape, p, ctx),
        _ => solid::eval(metric, shape, p, ctx),
    };
    if sc.is_identity() {
        return run(p, ctx);
    }
    let q: SmallVec<[V; 16]> = sc.down(p);
    let c = Context { normal: ctx.normal, ref_size: sc.dn(ctx.ref_size, d) };
    let v = run(&q, &c)?;
    Some(match metric {
        Metric::Volume | Metric::Jacobian => sc.up(v, d),
        Metric::Dimension | Metric::Inradius => sc.up(v, 1),
        _ => v,
    })
}

/// `min(t, 1/t)^2` with `t = v / v_ref`; 0 for a non-positive size.
pub(crate) fn relative_size_squared(v: f64, v_ref: f64) -> f64 {
    if v_ref.is_nan() {
        return f64::NAN;
    }
    if v <= crate::vec::TINY || v_ref <= crate::vec::TINY {
        return 0.0;
    }
    let t = v / v_ref;
    let m = t.min(1.0 / t);
    m * m
}
