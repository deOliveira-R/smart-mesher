//! Tet to polyhedral conversion: the barycentric dual of a conformal tetrahedron mesh, driven by
//! the model classification (see `DESIGN.md`). A mixed mesh (tets plus hexes, wedges, pyramids)
//! keeps its non-tet cells as polyhedra and cuts each transition triangle into dual sub-faces.
//!
//! | Item | What |
//! |---|---|
//! | [`dualize`] | the library entry point over any [`MeshBuild`](sm_mesh_api::MeshBuild) |
//! | [`PolyOptions`], [`FaceMode`], [`DualPoints`], [`DualReport`], [`PolyError`] | options, report, errors |
//! | [`EdgeResolver`], [`VertexClassResolver`], [`TopologyResolver`] | feature-curve identity of boundary edges |
//! | [`GENERATOR_TAGS`] | cell tags holding the generator point of a circumcentric dual |
//! | [`poly_stats`], [`PolyStats`] | statistics of a polyhedral mesh |
//! | [`dual_eligibility`], [`encroached_wall_triangles`], [`reflex_wall_edges`], [`convexity_by_wall_class`] | tet-mesh measures for circumcentric duals |
//! | [`MeshAgglomerate`], [`AggMode`], [`PinGroup`] | op `mesh.agglomerate`: coarse mesh plus `LevelMap` |
//! | [`sweep_order`], [`sweep_tagged_mesh`], [`level_symmetric`], [`SweepOrder`] | sweep levels and cycles per direction; op `mesh.sweep_order` writes them as cell tags |
//! | [`PolyPlugin`] | registers ops `mesh.to_poly`, `mesh.agglomerate`, `mesh.sweep_order` and query `mesh.poly_info` (no layers) |
//!
//! Install [`PolyPlugin`] after `sm_layer_api::CoreLayers`.

mod agg;
mod agglom;
mod cellclass;
mod circum;
mod coarsen;
mod concave;
mod dual;
mod error;
mod geom;
mod measure;
mod mixed;
mod ops;
mod options;
mod polydata;
mod prep;
mod resolver;
mod starface;
mod stats;
mod sweep;
mod sweep_op;
mod wall;

pub use agg::{AggCriterion, AggMode, MeshAgglomerate, PinGroup};
#[cfg(feature = "test-hooks")]
pub use agglom::with_unchecked_merges;
pub use cellclass::{ClassCounts, DualCellClass, classify_dual_cells};
pub use dual::dualize;
#[doc(hidden)]
pub use dual::dualize_with_rounds;
#[cfg(feature = "test-hooks")]
#[doc(hidden)]
pub use dual::{with_gate_off_circumcentric, with_ungated_circumcentric};
pub use error::PolyError;
pub use measure::{DualEligibility, MeasureOptions, dual_eligibility, dual_eligibility_with};
pub use ops::{PolyInfo, ToPoly, poly_error_to_op};
pub use options::{Agglomerate, DualPoints, DualReport, FaceMode, PolyOptions};
pub use resolver::{EdgeResolver, TopologyResolver, VertexClassResolver};
pub use stats::{GENERATOR_TAGS, PolyStats, Spread, WEDGE_TAG, face_nonplanarity, poly_stats};
pub use sweep::{
    DirectionSweep, GRAZE_TOL_DEFAULT, QuadPoint, SWEEP_TAG_PREFIX, SweepError, dependencies, level_symmetric, sweep_order,
    sweep_tagged_mesh, unit_directions,
};
pub use sweep_op::{QuadKind, Quadrature, SweepDirectionTable, SweepOrder};

pub use wall::{
    ConvexityGroup, REFLEX_DEG_DEFAULT, ReflexEdge, WallClassConvexity, convexity_by_wall_class, encroached_wall_triangles,
    reflex_wall_edges,
};

use sm_op_api::{Plugin, Registry, RegistryError};

/// The `poly` plugin: ops `mesh.to_poly`, `mesh.agglomerate`, `mesh.sweep_order` and query `mesh.poly_info`. It registers no layers
/// (`CoreLayers` does).
#[derive(Clone, Copy, Debug, Default)]
pub struct PolyPlugin;

impl Plugin for PolyPlugin {
    fn id(&self) -> &str {
        "poly"
    }

    fn register(&self, registry: &mut Registry) -> Result<(), RegistryError> {
        registry.register::<ToPoly>()?;
        registry.register::<MeshAgglomerate>()?;
        registry.register::<SweepOrder>()?;
        registry.register_query::<PolyInfo>()?;
        Ok(())
    }
}
