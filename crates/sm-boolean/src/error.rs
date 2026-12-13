//! The typed errors of the library functions.

use sm_core::{EntityId, Point3};
use sm_geom_api::GeomError;
use sm_op_api::OpError;
use sm_topo_api::{QueryError, TopoError};

/// Message of the `Unsupported` error for a result that touches itself along an edge.
///
/// Two parts of the result meet along a line only (a pinched solid, such as two bricks that share
/// an edge inside the united body), and the topology holds no such edge. A unite of several parts
/// can avoid it by fusing them in another order, because the final solid may be free of the
/// pinch that an intermediate one has.
pub const PINCHED_RESULT: &str = "the result touches itself along an edge (two parts of the solid meet along a line only, a non-manifold edge): fuse the parts in another order, or keep them as separate volumes";

/// Message of the [`BooleanError::BranchingCuts`] error.
pub const BRANCHING_CUTS: &str = "the cut curves branch: they do not form simple closed loops";

/// Why a boolean, imprint, merge or webcut failed.
///
/// Every variant names the entities involved and, where one exists, the way out (raise `tol`,
/// perturb the tool, intersect fewer bodies). A library function that returns `Err` may have
/// left the (open) operation half-edited: the caller aborts the operation, which is what
/// `sm_layer_api::topo_txn` does for the ops.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum BooleanError {
    /// The result has no volume (for example the intersection of disjoint bodies).
    #[error("the result is empty: the operands share no volume; check that the bodies overlap, or use a different rule")]
    EmptyResult,
    /// The inputs are valid but outside what this kernel handles.
    #[error("unsupported: {0}")]
    Unsupported(&'static str),
    /// The result touches itself along an edge ([`PINCHED_RESULT`]): a user-remediable limit
    /// (fuse in another order, or keep separate volumes). Reported as `Unsupported`; the text is
    /// that of the former `Unsupported(PINCHED_RESULT)`.
    #[error("unsupported: {}", PINCHED_RESULT)]
    PinchedResult,
    /// The cut curves of a webcut branch ([`BRANCHING_CUTS`]): a user-remediable limit (move the
    /// tool). Reported as `Unsupported`.
    #[error("unsupported: {}", BRANCHING_CUTS)]
    BranchingCuts,
    /// A unite found operands that do not touch (they neither overlap nor share a face); the
    /// text names them. Reported as `Invalid`. The unite fold uses this variant to defer such an
    /// operand until a later one connects it.
    #[error("{0}")]
    NoTouch(String),
    /// The imprint's own outcome check failed: the faces it was asked to make coincident are not
    /// (a fragment was left without its partner, or the fragments of a split face do not add up
    /// to its area, or a volume changed). The operation must be rolled back. Reported as
    /// `Unsupported` with the code `bool.imprint_incomplete`.
    #[error("the imprint is incomplete at {entity}: {detail}; imprint them pairwise or unite the holed body with its filler first")]
    ImprintIncomplete {
        /// The face (or volume) where the check failed.
        entity: EntityId,
        /// What was found.
        detail: &'static str,
    },
    /// A state the kernel should never reach (an internal invariant failed: a cell without
    /// geometry, a missing store entry, a result that contradicts its own construction). A defect
    /// of the kernel, not of the input. Reported as `Failed` with the code `bool.internal`.
    #[error("internal error: {0}; this is a defect in the kernel, please report it with the model")]
    Internal(&'static str),
    /// An input volume is not a manifold solid (baffle `Both` uses, fins, free faces).
    #[error(
        "{0} is not a manifold solid (baffle, fin or free face): boolean operations need closed shells; delete or detach the sheet first"
    )]
    NonManifoldInput(EntityId),
    /// The operands touch along a line or at points only (tangent contact), which the arrangement
    /// cannot split robustly.
    #[error(
        "tangent contact at {entity}: {detail}; perturb the tool by more than the model tolerance (move or resize it so the contact becomes a proper overlap or a clean gap)"
    )]
    TangentContact {
        /// The face (or, for point contact between whole operands, the volume) where it was found.
        entity: EntityId,
        /// What was found.
        detail: &'static str,
    },
    /// Two surfaces could not be intersected.
    #[error("intersecting the surfaces of faces {a} and {b} failed: {source}; perturb the tool or intersect fewer bodies")]
    Ssi {
        /// First face.
        a: EntityId,
        /// Second face.
        b: EntityId,
        /// The geometry error.
        source: GeomError,
    },
    /// Closing a geometric gap needs a tolerance above the model maximum.
    #[error("{entity} needs a tolerance of {needed:e}, above the model maximum {max:e}; perturb the tool or use a coarser model tolerance")]
    Tolerance {
        /// The cell that cannot be closed.
        entity: EntityId,
        /// The tolerance that would be needed.
        needed: f64,
        /// `ModelTolerance::linear_max`.
        max: f64,
    },
    /// A classification ray hit an edge or vertex in all eight directions.
    #[error("cannot classify face {face} at ({:.6e}, {:.6e}, {:.6e}): every probe ray is ambiguous; perturb the tool slightly", .point.x, .point.y, .point.z)]
    Ambiguous {
        /// The face being classified.
        face: EntityId,
        /// The probe point on it.
        point: Point3,
    },
    /// The assembled volume failed its final check.
    #[error(
        "the {rule} result volume {volume} is invalid (open shell, non-positive volume or failed validation); the operation was rolled back: perturb the tool or intersect fewer bodies; operands that are nearly tangent (clearance below about 1e-2 model units on a curved surface) are a known cause, so open the clearance or close it to a clean overlap"
    )]
    ResultInvalid {
        /// The offending volume.
        volume: EntityId,
        /// The operation that produced it.
        rule: &'static str,
    },
    /// The edit would change a host cell that the model's virtual topology (a partition or a
    /// composite) is built on while keeping its id; the overlay would silently describe a
    /// different cell.
    #[error("{edit} would change {entity}, which carries virtual topology (a partition or composite): model.remove_virtual it first")]
    VirtualTopology {
        /// The host cell the overlay refers to.
        entity: EntityId,
        /// The edit that was refused.
        edit: &'static str,
    },
    /// The inputs are not acceptable (reported as `Invalid` by the ops).
    #[error("{0}")]
    Invalid(String),
    /// A topology edit was refused.
    #[error("topology edit refused: {0}")]
    Topo(#[from] TopoError),
    /// A topology query failed.
    #[error("topology query failed: {0}")]
    Query(#[from] QueryError),
    /// A geometry evaluation failed.
    #[error("geometry: {0}")]
    Geom(#[from] GeomError),
}

impl From<BooleanError> for OpError {
    fn from(e: BooleanError) -> Self {
        match e {
            BooleanError::Invalid(m) => OpError::Invalid(m),
            BooleanError::Unsupported(m) => OpError::Unsupported(m.to_owned()),
            BooleanError::PinchedResult => OpError::Unsupported(PINCHED_RESULT.to_owned()),
            BooleanError::BranchingCuts => OpError::Unsupported(BRANCHING_CUTS.to_owned()),
            BooleanError::NoTouch(m) => OpError::Invalid(m),
            e @ BooleanError::ImprintIncomplete { .. } => OpError::unsupported_code("bool.imprint_incomplete", e.to_string()),
            e @ BooleanError::Internal(_) => OpError::failed_code("bool.internal", e.to_string()),
            e @ (BooleanError::TangentContact { .. } | BooleanError::VirtualTopology { .. }) => OpError::Unsupported(e.to_string()),
            other => OpError::Failed(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sm_op_api::RefusalKind;

    #[test]
    fn typed_variants_keep_the_text_and_kind_of_the_forms_they_replace() {
        let pinched: OpError = BooleanError::PinchedResult.into();
        assert_eq!(pinched, OpError::Unsupported(PINCHED_RESULT.to_owned()));
        assert_eq!(BooleanError::PinchedResult.to_string(), format!("unsupported: {PINCHED_RESULT}"));
        let branching: OpError = BooleanError::BranchingCuts.into();
        assert_eq!(branching, OpError::Unsupported(BRANCHING_CUTS.to_owned()));
        assert_eq!(BooleanError::BranchingCuts.to_string(), format!("unsupported: {BRANCHING_CUTS}"));
        let no_touch: OpError = BooleanError::NoTouch("bodies do not touch: x".into()).into();
        assert_eq!(no_touch, OpError::Invalid("bodies do not touch: x".into()));
    }

    #[test]
    fn internal_is_a_coded_failure_not_an_unsupported() {
        let e = BooleanError::Internal("a cut edge has no ends");
        assert_eq!(
            e.to_string(),
            "internal error: a cut edge has no ends; this is a defect in the kernel, please report it with the model"
        );
        let op: OpError = e.into();
        let r = op.refusal().expect("coded");
        assert_eq!((r.code.as_ref(), r.kind), ("bool.internal", RefusalKind::Failed));
        // An unsupported input stays an Unsupported without a code.
        let u: OpError = BooleanError::Unsupported("webcut with imprint is not available yet").into();
        assert!(matches!(u, OpError::Unsupported(_)));
    }
}
