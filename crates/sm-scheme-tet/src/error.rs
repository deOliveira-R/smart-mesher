//! Typed failures of the tetrahedralizer. Every variant carries indices so an adapter can
//! locate the offending triangle or edge.

use sm_math::PredicateError;

/// Why a surface could not be tetrahedralized. Indices refer to the input arrays
/// ([`crate::SurfaceInput`]).
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum TetError {
    /// An edge is used by exactly one triangle (or by triangles all wound the same way).
    #[error("surface is not closed: edge {edge:?} is not shared by two oppositely wound triangles")]
    NotClosed {
        /// The undirected edge (point indices, ascending).
        edge: [u32; 2],
    },
    /// An edge is shared by more than two triangles.
    #[error("surface is non-manifold: edge {edge:?} is shared by more than two triangles")]
    NonManifold {
        /// The undirected edge (point indices, ascending).
        edge: [u32; 2],
    },
    /// Two input points have identical coordinates.
    #[error("points {a} and {b} have identical coordinates")]
    DuplicatePoint {
        /// First point index.
        a: u32,
        /// Second point index.
        b: u32,
    },
    /// The shell orientation contradicts the rule "normals point out of the region".
    #[error("inverted or inconsistent shell near triangle {tri}")]
    InvertedShell {
        /// A triangle at which the contradiction was found.
        tri: u32,
    },
    /// A triangle has repeated indices, non-finite coordinates or collinear corners.
    #[error("triangle {tri} is degenerate")]
    DegenerateTri {
        /// Triangle index.
        tri: u32,
    },
    /// A triangle refers to a point that does not exist.
    #[error("triangle {tri} refers to point {index}, which does not exist")]
    BadIndex {
        /// Triangle index.
        tri: u32,
        /// The out-of-range point index.
        index: u32,
    },
    /// A triangle (or one of its edges) could not be recovered without boundary Steiner points.
    #[error("boundary recovery failed for {} (edge {edge:?}): {reason}", tri.map_or_else(|| "an unknown triangle".to_string(), |t| format!("triangle {t}")))]
    RecoveryFailed {
        /// The triangle that could not be recovered; `None` when no triangle is known (never a
        /// placeholder index).
        tri: Option<u32>,
        /// The edge that could not be recovered, if the failure is edge-specific.
        edge: Option<[u32; 2]>,
        /// What went wrong.
        reason: String,
    },
    /// Two input triangles cross each other.
    #[error("triangles {tri_a} and {tri_b} intersect")]
    SelfIntersection {
        /// First triangle.
        tri_a: u32,
        /// Second triangle.
        tri_b: u32,
    },
    /// The interior Steiner point budget was exhausted.
    #[error("Steiner point budget of {limit} exhausted")]
    SteinerBudget {
        /// The configured limit.
        limit: usize,
    },
    /// An option has an invalid value.
    #[error("bad option: {0}")]
    BadOption(String),
    /// A coordinate is outside the exactness range of the predicates (a far auxiliary point of
    /// the pipeline, or the pure Delaunay entry point).
    #[error("coordinate outside the exact predicate range: {0}")]
    OutOfRange(PredicateError),
    /// An input coordinate is non-finite, larger than 2^100 in magnitude, or smaller than 2^-100
    /// in a model too small for it to be rounded to zero (see [`crate::tetrahedralize`]).
    #[error(
        "coordinate {axis} of point {point} is {value:e}: non-finite, above 2^100, or below 2^-100 in a model too small to round it to zero (the exact predicates need zero or [2^-100, 2^100])"
    )]
    CoordinateRange {
        /// The point index.
        point: u32,
        /// The axis (0 = x, 1 = y, 2 = z).
        axis: u8,
        /// The offending value.
        value: f64,
    },
    /// The caller's cancel hook fired ([`crate::TetOptions::cancel`]).
    #[error("cancelled")]
    Cancelled,
    /// An internal invariant broke (a bug or a pathological input).
    #[error("internal error: {0}")]
    Internal(String),
}

#[cfg(test)]
mod tests {
    use super::TetError;

    /// A recovery failure without a known triangle says so instead of naming one.
    #[test]
    fn recovery_failure_without_triangle_names_none() {
        let e = TetError::RecoveryFailed { tri: None, edge: None, reason: "x".into() };
        assert!(e.to_string().contains("unknown triangle"), "{e}");
        let e = TetError::RecoveryFailed { tri: Some(7), edge: None, reason: "x".into() };
        assert!(e.to_string().contains("triangle 7"), "{e}");
    }
}
