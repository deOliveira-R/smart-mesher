//! Errors of the numerical helpers and of column discovery.

use sm_math::linalg::LinAlgError;

/// Failure of [`crate::fit_affine`], [`crate::place_layers`] or column discovery.
///
/// The scheme maps these to `SchemeError`/`GenerateFailure`; the helpers themselves return them
/// so that they stay usable (and testable) without a driver.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum SweepError {
    /// Fewer points than an affine fit with a well-defined in-plane map needs.
    #[error("affine fit needs at least {need} points, got {have}")]
    TooFewPoints {
        /// Points given.
        have: usize,
        /// Points needed.
        need: usize,
    },
    /// The two point sets differ in length.
    #[error("point sets differ in length ({src} source, {dst} destination)")]
    LengthMismatch {
        /// Source points.
        src: usize,
        /// Destination points.
        dst: usize,
    },
    /// The source points are collinear or coincident (rank of the moment matrix below 2).
    #[error("source points are degenerate (moment-matrix rank {rank}, need at least 2)")]
    Degenerate {
        /// Numerical rank found.
        rank: usize,
    },
    /// A coordinate was NaN or infinite.
    #[error("non-finite coordinate")]
    NonFinite,
    /// Inconsistent arguments to a helper (lengths, layer counts, parameter ranges).
    #[error("invalid input: {0}")]
    Input(String),
    /// Column discovery found no valid sweep between the faces.
    #[error("{0}")]
    NoColumns(String),
    /// Near matching refused a pair: the nearest target vertex is `delta` from the image of a source
    /// vertex, more than the near `limit`. The numbers are the ones `message` prints (to three
    /// digits); ranking the refusals reads them here, never from the text.
    #[error("{message}")]
    NearBeyondLimit {
        /// Distance of the nearest target vertex from the image of the source vertex.
        delta: f64,
        /// The near limit that distance exceeds (`delta > limit > 0`).
        limit: f64,
        /// The refusal, in words.
        message: String,
    },
    /// Near matching refused a pair because the match is not unique (two vertices within the limit).
    #[error("{0}")]
    NearAmbiguous(String),
    /// A linear-algebra routine failed.
    #[error("linear algebra: {0}")]
    LinAlg(#[from] LinAlgError),
}

impl SweepError {
    /// The refusal of a near pair beyond the limit, built so that the words and the numbers beside
    /// them come from the same two values: `delta` is the distance of `nearest` (a target vertex)
    /// from the image of source vertex `v`, `limit` is `kappa * l`, `l` the shortest model edge at
    /// the two vertices.
    pub(crate) fn near_beyond_limit(
        v: impl std::fmt::Display,
        nearest: impl std::fmt::Display,
        delta: f64,
        limit: f64,
        kappa: f64,
        l: f64,
    ) -> Self {
        SweepError::NearBeyondLimit {
            delta,
            limit,
            message: format!(
                "vertex {v} of the source: the nearest vertex {nearest} of the target is {delta:.3e} from its image, more than the near limit {limit:.3e} ({kappa} of {l:.3e}, the shortest model edge at the two vertices)"
            ),
        }
    }
}
