//! The cellular non-manifold complex contract for smart-mesh (frozen after W0c).
//!
//! Model: cells of five ranks ([`Dim`]) identified by stable `EntityId`s, **one** oriented
//! incidence relation with `Left`/`Right`/`Both` side tags ([`Incidence`], [`Side`]), geometry
//! attached as carriers resolved through `sm_geom_api::GeomStore`, an indexed lineage log, and a
//! global tolerance with sparse per-entity overrides. Loops, coedges, shells, face uses, face
//! sides and radial rings are *derived views* ([`TopologyViewExt`], [`TopologyView::radial_uses`]),
//! not stored objects.
//!
//! - Read: [`TopologyView`] (object-safe), including the geometric queries the model layer
//!   needs (`face_moments`, `volume_moments`, `face_edges`, `volume_faces`, `face_ordinal`,
//!   `coincident_faces`).
//! - Write: [`TopologyEdit`] (Euler-style operators inside `begin_op`/`end_op`).
//! - Reference implementation: [`CellComplex`]. Decomposition layer: [`Overlay`].
//! - Checks: [`validate()`], [`validate_geometry()`], [`euler_characteristic()`]. Test models:
//!   [`fixtures`].
//!
//! Instancing (prototypes, lattices, locations) is **not** here: it lives in `sm-model-api`.
//!
//! See `DESIGN.md` in this crate for the rationale.

pub mod complex;
pub mod derived;
pub mod edit;
pub mod error;
pub mod fixtures;
pub mod geometry;
pub mod join;
pub mod lineage;
pub mod overlay;
pub mod types;
pub mod validate;
pub mod view;

pub use complex::{CellComplex, canonical_rotate, normalize_row};
pub use derived::{Coedge, FaceClass, FaceSides, FaceUse, Loop, Shell, TopologyViewExt};
pub use edit::TopologyEdit;
pub use error::{QueryError, TopoError};
pub use geometry::{FaceCentral, FaceMoments, Moments, PointClass};
pub use join::{JoinEdgesPlan, JoinFacesPlan, RANGES_NOT_ADJACENT, plan_join_edges, plan_join_faces};
pub use lineage::LineageLog;
pub use overlay::{Collapsed, EdgeSampler, Overlay, OverlayData, PlaneCut, VirtualCut, VirtualOp, VirtualOverlay, VolumeCut};
pub use types::{
    BodyId, CapFace, Carrier, CellFlags, CoedgeKey, CoedgeKind, CoedgeSpec, Coincidence, CornerKey, CurveCarrier, CutOutcome, Dim, EdgeId,
    EntityState, FaceCut, FaceId, FacePair, FaceUseSpec, Incidence, InnerLoopAssign, Lineage, LineageEvent, LineageKind, LineageRecord,
    ModKind, OpId, OpSummary, Region, Sense, ShellAssign, ShellKind, ShellSpec, Side, SurfaceCarrier, VertexId, VolumeId, WrongKind,
};
pub use validate::{
    Rule, Severity, TopoIssue, check_cells, check_cells_with, check_row_entries, euler_characteristic, validate, validate_geometry,
};
pub use view::{EdgeUse, HashWord, RADIAL_ANGLE_STEP, TopologyView, canonical_words};
