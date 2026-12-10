//! Op `mesh.sweep_order`: sweep-order cell tags on a copy of a mesh.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sm_core::{EntityId, EntityKind};
use sm_layer_api::{MeshEntry, MeshLayer, insert_mesh};
use sm_mesh::MeshBuilder;
use sm_mesh_api::{MeshDim, MeshRead, SerialAlloc};
use sm_op_api::{ApplyCtx, Cardinality, OpError, OutputRole, TypedOp};
use std::fmt::Write as _;

use crate::sweep::{GRAZE_TOL_DEFAULT, SweepError, level_symmetric, sweep_tagged_mesh, unit_directions};

/// The quadrature family of [`Quadrature`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QuadKind {
    /// The level-symmetric (LQn) set with the standard tables.
    LevelSymmetric,
}

/// A standard angular quadrature that supplies the directions.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Quadrature {
    /// The family.
    pub kind: QuadKind,
    /// The order: 2, 4, 6 or 8 (`order * (order + 2)` directions).
    pub order: u32,
}

/// The directions behind the `sweep.*.<k>` tags of one `mesh.sweep_order` call: `directions[k]` is
/// the unit vector of direction `k`. This is what `SmshWriter::sweep_directions` (format 1.2,
/// `sweep_directions` header field) takes.
#[derive(Debug, Clone, PartialEq)]
pub struct SweepDirectionTable {
    /// Unit vector of direction `k`, bit-equal to `DirectionSweep::direction` of the op's result.
    pub directions: Vec<[f64; 3]>,
    /// The quadrature name (`level_symmetric_<order>`) when the directions came from one.
    pub quadrature: Option<String>,
}

/// `mesh.sweep_order`: per-direction sweep levels and cycle data as cell tags on a copy of a mesh.
///
/// For each direction `w` (normalised), cell A is upwind of B when the unit normal of their
/// shared interior face, pointing from A to B, has `w . n > graze_tol`; a face with
/// `|w . n| <= graze_tol` is grazing and adds no dependency. Three integer cell tags are
/// written per direction `k`: `sweep.level.<k>` (longest-path level of the cell's strongly
/// connected component, 0 = nothing upwind), `sweep.scc.<k>` (size of the component, 1 = acyclic)
/// and `sweep.sccid.<k>` (smallest cell index of the component, so a consumer can break each
/// cycle without recomputing components). Cycles are reported (warning `sweep.cycles`) and
/// never broken.
///
/// **`k` is the position in `directions`**, or in the table order of the quadrature (octants
/// `(+,+,+)`, `(-,+,+)`, `(+,-,+)`, `(-,-,+)`, `(+,+,-)`, `(-,+,-)`, `(+,-,-)`, `(-,-,-)`; see
/// `level_symmetric`). A `.smsh` export of the result (`session.export`, MCP, CLI) writes the
/// directions into the header field `sweep_directions` (format 1.2; direction `k` of the header is
/// tag index `k`), taken from [`SweepOrder::direction_table`], the same table `apply` sweeps; the
/// op's info note `sweep.directions` lists every direction and its statistics.
///
/// Exactly one of `directions` and `quadrature` is given. The result is a NEW mesh entry (a copy
/// with the tags added; geometry cache not carried; `sweep.*` tags of the source are replaced),
/// the source stays and is recorded as its predecessor (`source -> [source, new]`). A non-3D
/// mesh, a high-order mesh, a mesh with non-conformal faces or inactive (refined-parent) cells,
/// and bad parameters fail with `OpError::Invalid`; the state is
/// unchanged.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SweepOrder {
    /// The mesh to tag (any 3D mesh with planar-enough faces; polyhedral or hex).
    #[schemars(extend("x-entity-kind" = ["Mesh"]))]
    pub mesh: EntityId,
    /// Explicit directions (nonzero, any length; normalised). Not with `quadrature`. The tag
    /// index `k` of `sweep.*.<k>` is the position in this list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directions: Option<Vec<[f64; 3]>>,
    /// A standard quadrature instead of `directions`. The tag index `k` is the position in its
    /// table order (octants `(+,+,+)`, `(-,+,+)`, `(+,-,+)`, `(-,-,+)`, `(+,+,-)`, `(-,+,-)`,
    /// `(+,-,-)`, `(-,-,-)`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quadrature: Option<Quadrature>,
    /// Grazing tolerance on `w . n` (default 1e-12; in `[0, 1)`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graze_tol: Option<f64>,
}

impl SweepOrder {
    /// The unit directions the op sweeps, in tag order `k`, plus the quadrature name when one was
    /// given. Pure in the parameters (no mesh needed). `apply` takes its directions from the same
    /// code; the session export calls this for the op that produced the mesh and writes the result
    /// with `SmshWriter::sweep_directions`.
    ///
    /// # Errors
    /// [`OpError::Invalid`] for both or neither of `directions` and `quadrature`, a bad quadrature
    /// order, or a zero or non-finite direction.
    pub fn direction_table(&self) -> Result<SweepDirectionTable, OpError> {
        Ok(self.plan()?.table)
    }

    /// The one place the parameters become directions: `apply` and [`Self::direction_table`] both
    /// read it, so the exported table cannot drift from the swept directions.
    fn plan(&self) -> Result<Plan, OpError> {
        let (raw, weights, quadrature): (Vec<[f64; 3]>, Option<Vec<f64>>, Option<String>) = match (&self.directions, &self.quadrature) {
            (Some(_), Some(_)) => return Err(OpError::Invalid("give either `directions` or `quadrature`, not both".into())),
            (None, None) => return Err(OpError::Invalid("give `directions` or `quadrature`".into())),
            (Some(d), None) => (d.clone(), None, None),
            (None, Some(q)) => {
                let pts = match q.kind {
                    QuadKind::LevelSymmetric => level_symmetric(q.order).map_err(invalid)?,
                };
                (
                    pts.iter().map(|p| p.direction).collect(),
                    Some(pts.iter().map(|p| p.weight).collect()),
                    Some(format!("level_symmetric_{}", q.order)),
                )
            }
        };
        let directions = unit_directions(&raw).map_err(invalid)?;
        Ok(Plan { raw, weights, table: SweepDirectionTable { directions, quadrature } })
    }
}

/// The resolved parameters of one call: the directions as given (the sweep normalises them
/// itself, once), the quadrature weights, and the exported table.
struct Plan {
    raw: Vec<[f64; 3]>,
    weights: Option<Vec<f64>>,
    table: SweepDirectionTable,
}

const OUTPUTS: &[OutputRole] = &[OutputRole::new("mesh", &[EntityKind::Mesh], Cardinality::One, "the mesh copy with the sweep tags")];

fn invalid(e: SweepError) -> OpError {
    match e {
        SweepError::Mesh(m) => OpError::Failed(m.to_string()),
        other => OpError::Invalid(other.to_string()),
    }
}

impl TypedOp for SweepOrder {
    const NAME: &'static str = "mesh.sweep_order";
    const OUTPUTS: &'static [OutputRole] = OUTPUTS;

    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        let source = ctx.resolve_kind(self.mesh, EntityKind::Mesh)?;
        let Plan { raw: dirs, weights, .. } = self.plan()?;
        let tol = self.graze_tol.unwrap_or(GRAZE_TOL_DEFAULT);
        let (host, selection, plan, quanta, stale, alloc0) = {
            let layer = ctx.layer::<MeshLayer>()?;
            let e = layer.get(source).ok_or(OpError::UnknownEntity(source))?;
            (e.mesh.clone(), e.selection.clone(), e.plan.clone(), e.quanta, e.stale, layer.alloc().clone())
        };
        let src = host.as_read();
        if src.dim() != MeshDim::Three {
            return Err(OpError::Invalid(format!("{source} is not a 3D mesh")));
        }
        ctx.step(0, 2, "sweeping")?;
        let mut alloc: SerialAlloc = alloc0.clone();
        let (fin, sweeps) = sweep_tagged_mesh(src, &dirs, tol, MeshBuilder::new(), &mut alloc).map_err(invalid)?;
        ctx.step(1, 2, "inserting")?;
        let new = fin.mesh.mesh_id();
        let mut entry = MeshEntry::new(Box::new(fin.mesh), selection, None, quanta);
        entry.plan = plan;
        entry.stale = stale;
        entry.derived_from = Some(source);
        insert_mesh(ctx, entry, &alloc0, alloc, "mesh")?;
        ctx.record_successors(source, &[source, new])?;
        let mut note = String::new();
        for (k, s) in sweeps.iter().enumerate() {
            let [x, y, z] = s.direction;
            let _ = write!(note, "k={k} direction=({x:?}, {y:?}, {z:?})");
            if let Some(w) = &weights {
                let _ = write!(note, " weight={:?}", w[k]);
            }
            let _ = writeln!(note, " max_level={} cycles={} cyclic_cells={} max_scc={}", s.max_level, s.cycles, s.cyclic_cells, s.max_scc);
        }
        ctx.info("sweep.directions", note, &[new]);
        let cyc: Vec<usize> = (0..sweeps.len()).filter(|&k| sweeps[k].cycles > 0).collect();
        if !cyc.is_empty() {
            ctx.warn(
                "sweep.cycles",
                format!(
                    "{} of {} directions have cycles (strongly connected components of 2 or more cells; not broken): k = {cyc:?}",
                    cyc.len(),
                    sweeps.len()
                ),
                &[new],
            );
        }
        Ok(())
    }
}
