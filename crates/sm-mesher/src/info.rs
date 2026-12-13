//! The `mesh.info` query.

use std::collections::BTreeMap;

use rayon::prelude::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sm_core::EntityId;
use sm_layer_api::MeshLayer;
use sm_math::sum::NeumaierSum;
use sm_mesh_api::{CellIx, CellShape, MeshEntityKind, MeshRead, cell_volume, geometry_hash_quantized, topology_hash};
use sm_op_api::{OpError, QueryCtx, State, TypedQuery};

/// `mesh.info`: counts, hashes and total measure of one mesh.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MeshInfoQuery {
    /// The mesh.
    #[schemars(extend("x-entity-kind" = ["Mesh"]))]
    pub mesh: EntityId,
}

/// The reply of [`MeshInfoQuery`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MeshInfo {
    /// The mesh.
    pub mesh: EntityId,
    /// The model entities it was generated for.
    pub selection: Vec<EntityId>,
    /// The selection changed or was deleted after meshing.
    pub stale: bool,
    /// Number of vertices.
    pub vertices: usize,
    /// Number of mesh edges (0 unless the edge table exists).
    pub edges: usize,
    /// Number of faces.
    pub faces: usize,
    /// Number of cells.
    pub cells: usize,
    /// Cells by shape (`"Hex"`, `"Tet"`, ...).
    pub cell_shapes: BTreeMap<String, usize>,
    /// Exact integer hash of the connectivity, 16 lower-case hex digits.
    pub topology_hash: String,
    /// Quantized geometry hash (the entry's quanta), 16 hex digits.
    pub geometry_hash: String,
    /// Total volume of the active cells (area for a surface mesh), compensated sum in a fixed order.
    pub volume: f64,
    /// Volume (area for a surface mesh) of the active cells by the model entity they are classified on,
    /// ascending by id; active cells only, each a compensated sum in cell order, so it does not
    /// depend on thread count.
    pub volume_by_owner: BTreeMap<EntityId, f64>,
    /// Candidates the final plan evaluated and passed over (`plan.attempts`).
    pub attempts: usize,
    /// Failures that caused a re-plan (`plan.rejections`).
    pub rejections: usize,
}

/// Active cells' volumes summed per classifying entity, and their total.
///
/// Volumes are computed in parallel, then summed sequentially in cell order with a Neumaier
/// compensated sum per owner; the total adds the owner sums in ascending owner order. This is
/// the order `sm-diag`'s `volume_report` uses, so both report the same figure, bit for bit, for
/// any thread count. Inactive cells (refined parents) are skipped.
fn volumes(m: &dyn MeshRead) -> (f64, BTreeMap<EntityId, f64>) {
    let n = m.count(MeshEntityKind::Cell);
    let vols: Vec<f64> = (0..n)
        .into_par_iter()
        .with_min_len(CHUNK)
        .map(|i| {
            let ix = CellIx(i as u32);
            if m.cell_active(ix) { cell_volume(m, ix) } else { 0.0 }
        })
        .collect();
    let mut acc: BTreeMap<EntityId, NeumaierSum> = BTreeMap::new();
    for (i, &v) in vols.iter().enumerate() {
        let ix = CellIx(i as u32);
        if m.cell_active(ix) {
            acc.entry(m.cell_class(ix).entity).or_default().add(v);
        }
    }
    let by_owner: BTreeMap<EntityId, f64> = acc.into_iter().map(|(k, s)| (k, s.value())).collect();
    let total = by_owner.values().copied().collect::<NeumaierSum>().value();
    (total, by_owner)
}

/// Parallel chunk length of the volume pass (the result does not depend on it).
const CHUNK: usize = 4096;

impl TypedQuery for MeshInfoQuery {
    const NAME: &'static str = "mesh.info";
    type Output = MeshInfo;

    fn run(&self, state: &State, _cx: &QueryCtx<'_>) -> Result<MeshInfo, OpError> {
        let layer = state.layer::<MeshLayer>().ok_or_else(|| OpError::MissingLayer("meshes".into()))?;
        let e = layer.get(self.mesh).ok_or(OpError::UnknownEntity(self.mesh))?;
        let m = e.mesh();
        // Count per shape without allocating per cell; stringify once at the end.
        let mut by_shape: BTreeMap<CellShape, usize> = BTreeMap::new();
        for i in 0..m.count(MeshEntityKind::Cell) {
            *by_shape.entry(m.cell_shape(CellIx(i as u32))).or_default() += 1;
        }
        let shapes: BTreeMap<String, usize> = by_shape.into_iter().map(|(k, v)| (format!("{k:?}"), v)).collect();
        let (volume, volume_by_owner) = volumes(m);
        Ok(MeshInfo {
            mesh: self.mesh,
            selection: e.selection.clone(),
            stale: e.stale,
            vertices: m.count(MeshEntityKind::Vertex),
            edges: m.count(MeshEntityKind::Edge),
            faces: m.count(MeshEntityKind::Face),
            cells: m.count(MeshEntityKind::Cell),
            cell_shapes: shapes,
            topology_hash: format!("{:016x}", topology_hash(m)),
            geometry_hash: format!("{:016x}", geometry_hash_quantized(m, &e.quanta)),
            volume,
            volume_by_owner,
            attempts: e.plan.as_ref().map_or(0, |p| p.attempts.len()),
            rejections: e.plan.as_ref().map_or(0, |p| p.rejections.len()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sm_core::{EntityKind, Point3};
    use sm_mesh_api::reference::{ReferenceBuilder, ReferenceMesh, hex_block};
    use sm_mesh_api::{Classification, MeshBuild, MeshEntityRef, SerialAlloc};

    fn on(kind: EntityKind, serial: u64) -> Classification {
        Classification::on(EntityId::new(kind, serial).expect("id"))
    }

    /// A row of three unit hexes along x. Cell 0 (the retained parent of cell 1) is inactive when
    /// `inactive`; cells 0 and 1 lie on `TopoVolume#1`, cell 2 on `TopoVolume#2`.
    fn row(inactive: bool) -> ReferenceMesh {
        let mut b = ReferenceBuilder::new();
        let mut vs = Vec::new();
        for k in 0..2 {
            for j in 0..2 {
                for i in 0..4 {
                    let v = b.add_vertex(Point3::new(f64::from(i), f64::from(j), f64::from(k))).expect("vertex");
                    b.set_class(MeshEntityRef::Vertex(v), on(EntityKind::TopoVertex, 1 + vs.len() as u64)).expect("class");
                    vs.push(v);
                }
            }
        }
        let ix = |i: usize, j: usize, k: usize| vs[(k * 2 + j) * 4 + i];
        let mut cells = Vec::new();
        for i in 0..3 {
            let c =
                [ix(i, 0, 0), ix(i + 1, 0, 0), ix(i + 1, 1, 0), ix(i, 1, 0), ix(i, 0, 1), ix(i + 1, 0, 1), ix(i + 1, 1, 1), ix(i, 1, 1)];
            let added = b.add_cell_from_vertices(CellShape::Hex, &c).expect("cell");
            b.set_class(MeshEntityRef::Cell(added.cell), on(EntityKind::TopoVolume, if i == 2 { 2 } else { 1 })).expect("class");
            for (n, sf) in added.faces.iter().enumerate() {
                if !added.reused[n] {
                    b.set_class(MeshEntityRef::Face(sf.face()), on(EntityKind::TopoFace, 1 + n as u64)).expect("class");
                }
            }
            cells.push(added.cell);
        }
        if inactive {
            b.set_cell_parent(cells[1], cells[0]).expect("parent");
            b.set_cell_active(cells[0], false).expect("inactive");
        }
        b.finish(&mut SerialAlloc::new()).expect("finish").mesh
    }

    /// Fires: the retained inactive parent is not counted. Neighbouring case: the same row with
    /// every cell active reports all three.
    #[test]
    fn volumes_skip_inactive_cells_and_count_active_ones() {
        let (total, by) = volumes(&row(true));
        assert_eq!(total, 2.0);
        assert_eq!(by.values().copied().collect::<Vec<_>>(), vec![1.0, 1.0]);
        let (total, by) = volumes(&row(false));
        assert_eq!(total, 3.0);
        assert_eq!(by.values().copied().collect::<Vec<_>>(), vec![2.0, 1.0]);
    }

    /// An analytic box: ten cubes of side 0.1 per axis sum to one to round-off, and the single
    /// owner's figure is the total.
    #[test]
    fn box_volume_matches_the_analytic_value() {
        let m = hex_block([10, 10, 10], [0.1; 3], &mut SerialAlloc::new()).expect("block");
        let (total, by) = volumes(&m);
        assert!((total - 1.0).abs() < 1e-14, "{total}");
        assert_eq!(by.len(), 1);
        assert_eq!(by.values().copied().next(), Some(total));
    }
}
