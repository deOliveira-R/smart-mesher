//! Mesh export formats that are not in `sm-fem`: DAGMC `.h5m`, Gmsh `.msh` 4.1, Fluent `.msh`,
//! CGNS `.cgns`, Abaqus `.inp` and the `.smrt` tracking image. Each is a pure function of the state and the options.

use serde_json::{Map, Value};
use sm_core::EntityId;
use sm_fem::region::RegionSplit;
use sm_fem::{FemError, FemLayer, Lowered, SetOrigin, SplitError, lower, lower_split};
use sm_layer_api::{MeshEntry, MeshLayer, ModelLayer};
use sm_meshio::abaqus::{AbaqusError, AbaqusOptions, PyramidPolicy, write_abaqus};
use sm_meshio::cgns::{CgnsError, CgnsOptions, write_cgns};
use sm_meshio::dagmc::{DagmcError, DagmcOptions, Graveyard, export_h5m};
use sm_meshio::fluent::{FluentError, FluentOptions, write_fluent};
use sm_meshio::gmsh::{GmshError, GmshOptions, PolyPolicy, write_msh4};
use sm_meshio::report::LossReport;
use sm_meshio::select::{Dimension, Pick, Select};
use sm_model_api::BoundaryKind;
use sm_op_api::State;
use sm_poly::SweepDirectionTable;
use sm_protocol::{ExportFormat, ExportNote};
use sm_rt::MeshTrackerBuilder;
use sm_rt_api::{
    BoundarySpec, BuildInput, BuildOptions, ComplementPolicy, MeshInput, PartitionOptions, RecoveryPolicy, RegionRule, RegionSet,
    ResponseKind, ResponseMap, RtError, Tracker,
};

use crate::error::SessionError;
use crate::host::export_error;

/// The formats this module writes.
pub(crate) fn handles(format: ExportFormat) -> bool {
    matches!(
        format,
        ExportFormat::Dagmc | ExportFormat::Gmsh | ExportFormat::Fluent | ExportFormat::Cgns | ExportFormat::Abaqus | ExportFormat::Smrt
    )
}

/// Bytes and loss notes (`code: detail xcount`) of one export.
pub(crate) struct Written {
    pub bytes: Vec<u8>,
    pub notes: Vec<ExportNote>,
}

/// The note of one `code: detail xcount` line. The `export.*` codes (what a selection or a
/// passthrough could not do) are warnings: the export worked but not as asked in full.
pub(crate) fn note_of(line: &str) -> ExportNote {
    let n = ExportNote::parse(line);
    if n.code.starts_with("export.") { ExportNote::warning(n.code, n.count, n.detail) } else { n }
}

pub(crate) fn notes_of(loss: &LossReport) -> Vec<ExportNote> {
    loss.items.iter().map(|i| note_of(&format!("{}: {} x{}", i.code, i.detail, i.count))).collect()
}

/// The options object of `format`: absent or `null` is empty; anything else must be an object
/// whose keys are all in `allowed`.
fn options_map<'a>(name: &str, options: Option<&'a Value>, allowed: &[&str]) -> Result<Option<&'a Map<String, Value>>, SessionError> {
    let listing = || if allowed.is_empty() { "no options".to_owned() } else { format!("options: {}", allowed.join(", ")) };
    match options {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(m)) => {
            if let Some(k) = m.keys().find(|k| !allowed.contains(&k.as_str())) {
                return Err(SessionError::bad_request(format!("unknown `{name}` option `{k}` ({})", listing())));
            }
            Ok(Some(m))
        }
        Some(_) => Err(SessionError::bad_request(format!("`options` of `{name}` must be an object ({})", listing()))),
    }
}

fn bool_option(name: &str, m: Option<&Map<String, Value>>, key: &str) -> Result<Option<bool>, SessionError> {
    match m.and_then(|m| m.get(key)) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(other) => Err(SessionError::bad_request(format!("`{name}` option `{key}` must be a boolean, found {other}"))),
    }
}

/// The parsed `select` option (`overwrite` is checked for shape here and read by
/// [`overwrite_option`]).
#[derive(Clone, Debug, Default)]
pub(crate) struct SelectOpt {
    pub select: Select,
}

fn pick_option(name: &str, key: &str, v: Option<&Value>) -> Result<Pick, SessionError> {
    let bad = |what: String| {
        SessionError::bad_request(format!("`{name}` option `select.{key}` {what} (expected \"all\" or a list of set names)"))
    };
    match v {
        None | Some(Value::Null) => Ok(Pick::All),
        Some(Value::String(s)) if s == "all" => Ok(Pick::All),
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| x.as_str().map(str::to_owned).ok_or_else(|| bad(format!("holds {x}, not a set name"))))
            .collect::<Result<Vec<_>, _>>()
            .map(Pick::Names),
        Some(other) => Err(bad(format!("is {other}"))),
    }
}

/// The `select` option of an exporter: `{"blocks", "sidesets", "nodesets": "all" | [names],
/// "dimension": "auto" | 2 | 3, "overwrite": bool}`. Absent or `null` is no selection. Only the
/// shape is checked here; set names are checked against the lowered mesh at export.
pub(crate) fn select_option(name: &str, m: Option<&Map<String, Value>>) -> Result<Option<SelectOpt>, SessionError> {
    let Some(v) = m.and_then(|m| m.get("select")).filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let bad = |what: String| {
        SessionError::bad_request(format!("`{name}` option `select` {what} (keys: blocks, sidesets, nodesets, dimension, overwrite)"))
    };
    let Value::Object(o) = v else { return Err(bad(format!("must be an object, found {v}"))) };
    if let Some(k) = o.keys().find(|k| !["blocks", "sidesets", "nodesets", "dimension", "overwrite"].contains(&k.as_str())) {
        return Err(bad(format!("has an unknown key `{k}`")));
    }
    let dimension = match o.get("dimension") {
        None | Some(Value::Null) => Dimension::Auto,
        Some(Value::String(s)) if s == "auto" => Dimension::Auto,
        Some(Value::String(s)) if s == "2" => Dimension::Two,
        Some(Value::String(s)) if s == "3" => Dimension::Three,
        Some(Value::Number(n)) if n.as_u64() == Some(2) => Dimension::Two,
        Some(Value::Number(n)) if n.as_u64() == Some(3) => Dimension::Three,
        Some(other) => return Err(bad(format!("`dimension` must be \"auto\", 2 or 3, found {other}"))),
    };
    match o.get("overwrite") {
        None | Some(Value::Null | Value::Bool(_)) => {}
        Some(other) => return Err(bad(format!("`overwrite` must be a boolean, found {other}"))),
    }
    let select = Select {
        blocks: pick_option(name, "blocks", o.get("blocks"))?,
        sidesets: pick_option(name, "sidesets", o.get("sidesets"))?,
        nodesets: pick_option(name, "nodesets", o.get("nodesets"))?,
        dimension,
    };
    Ok(Some(SelectOpt { select }))
}

/// The `select` option of `vtu` and `exodus`, whose only option it is.
pub(crate) fn select_only(name: &str, options: Option<&Value>) -> Result<Option<SelectOpt>, SessionError> {
    let m = options_map(name, options, &["select"])?;
    select_option(name, m)
}

/// The `select` of `smsh` (checked alongside `regions`).
pub(crate) fn smsh_select(options: Option<&Value>) -> Result<Option<SelectOpt>, SessionError> {
    let m = options_map("smsh", options, &["regions", "select"])?;
    select_option("smsh", m)
}

/// `select.overwrite` of any exporter's options (`true` when absent): whether an existing output
/// file may be replaced. A malformed `select` is left to the exporter's own check.
pub(crate) fn overwrite_option(options: Option<&Value>) -> bool {
    options.and_then(|o| o.get("select")).and_then(|s| s.get("overwrite")).and_then(Value::as_bool).unwrap_or(true)
}

/// The `regions` option of `smsh` and `smrt`: `{"split": ["lattice", "ring", "sector"]}` (any
/// subset; absent, `null` or an empty list is no split). Region sets of the same name rules go to
/// `.smsh` as `region/<name>` cell sets and to `.smrt` as tagged regions.
fn regions_option(name: &str, m: Option<&Map<String, Value>>) -> Result<RegionSplit, SessionError> {
    let bad = |what: String| {
        SessionError::bad_request(format!("`{name}` option `regions` {what} (expected {{\"split\": [\"lattice\", \"ring\", \"sector\"]}})"))
    };
    let Some(v) = m.and_then(|m| m.get("regions")).filter(|v| !v.is_null()) else {
        return Ok(RegionSplit::NONE);
    };
    let Value::Object(o) = v else { return Err(bad(format!("must be an object, found {v}"))) };
    if let Some(k) = o.keys().find(|k| k.as_str() != "split") {
        return Err(bad(format!("has an unknown key `{k}`")));
    }
    let names: Vec<String> = match o.get("split") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| x.as_str().map(str::to_owned).ok_or_else(|| bad(format!("`split` holds {x}, not a part name"))))
            .collect::<Result<_, _>>()?,
        Some(other) => return Err(bad(format!("`split` must be an array of names, found {other}"))),
    };
    RegionSplit::from_names(&names).map_err(|n| bad(format!("`split` names the unknown part `{n}`")))
}

/// The region split asked of an `smsh` export (`options` is checked: only `regions` is allowed).
pub(crate) fn smsh_split(options: Option<&Value>) -> Result<RegionSplit, SessionError> {
    let m = options_map("smsh", options, &["regions", "select"])?;
    regions_option("smsh", m)
}

fn split_error(e: SplitError) -> SessionError {
    match e {
        SplitError::Region(r) => SessionError::new(r.code(), r.to_string()),
        SplitError::Lower(f) => SessionError::from(&f),
        other => SessionError::internal(other.to_string()),
    }
}

/// The `.smsh` of the selected mesh with the region split lowered to `region/<name>` cell sets
/// (the same bytes as `sm_fem::export` plus those sets). `provenance` is the timeline hash to
/// record, as `session.export {provenance: true}` passes it.
pub(crate) fn write_smsh_split(
    state: &State,
    named: Option<EntityId>,
    provenance: Option<String>,
    split: &RegionSplit,
    sel: Option<&Select>,
    sweep: Option<&SweepDirectionTable>,
) -> Result<Written, SessionError> {
    let entry = select(state, named).map_err(|e| export_error(&e, state, named))?;
    let model = state
        .layer::<ModelLayer>()
        .ok_or_else(|| SessionError::new("no-model", "a region split needs the model layer (region tags come from the model)"))?;
    let none = FemLayer::default();
    let fem = state.layer::<FemLayer>().unwrap_or(&none);
    let alloc = state.layer::<MeshLayer>().map(MeshLayer::alloc).ok_or_else(|| SessionError::internal("mesh layer vanished"))?;
    let lowered = lower_split(model, entry, fem, alloc, split).map_err(split_error)?;
    // A selection composes with the split: the region sets (cell sets named `region/<name>`) of
    // the kept cells stay, whole and under the same names, and the others are dropped.
    let (lowered, mut notes) = match sel {
        Some(s) => sm_fem::select_lowered(lowered, s).map_err(|e| SessionError::from(&e))?,
        None => (lowered, Vec::new()),
    };
    let cut = sel.is_some_and(|s| !s.keeps_all_cells_and_sets());
    let id = entry.mesh().mesh_id();
    let mut maps = sm_fem::level_maps_of(state, id);
    if cut && !maps.is_empty() {
        notes
            .push(format!("export.select_levelmap_dropped: level maps of the whole mesh do not apply to the selected one x{}", maps.len()));
        maps.clear();
    }
    let mut writer = sm_fem::smsh_writer(&lowered, provenance.as_deref(), &maps);
    if let Some(t) = sweep {
        writer = writer.sweep_directions(t.directions.clone(), t.quadrature.clone());
    }
    let mut bytes = Vec::new();
    writer.write_to(&mut bytes).map_err(|e| SessionError::new("io", format!("writing the .smsh: {e}")))?;
    Ok(Written { bytes, notes: notes.iter().map(|l| note_of(l)).collect() })
}

/// The `.smsh` of a mesh that carries `mesh.sweep_order` tags, with the op's `sweep_directions`
/// in the header (format 1.2). Meshes without sweep tags never come here: they take the plain
/// `sm_fem::export` path, byte for byte as before.
pub(crate) fn write_smsh_sweep(
    state: &State,
    named: Option<EntityId>,
    provenance: Option<String>,
    sel: Option<&SelectOpt>,
    sweep: &SweepDirectionTable,
) -> Result<Written, SessionError> {
    let (lowered, mut notes) = lowered_selected(state, named, sel)?;
    let cut = sel.is_some_and(|s| !s.select.keeps_all_cells_and_sets());
    let entry = select(state, named).map_err(|e| export_error(&e, state, named))?;
    let mut maps = sm_fem::level_maps_of(state, entry.mesh().mesh_id());
    if cut && !maps.is_empty() {
        notes.push(note_of(&format!(
            "export.select_levelmap_dropped: level maps of the whole mesh do not apply to the selected one x{}",
            maps.len()
        )));
        maps.clear();
    }
    let writer =
        sm_fem::smsh_writer(&lowered, provenance.as_deref(), &maps).sweep_directions(sweep.directions.clone(), sweep.quadrature.clone());
    let mut bytes = Vec::new();
    writer.write_to(&mut bytes).map_err(|e| SessionError::new("io", format!("writing the .smsh: {e}")))?;
    Ok(Written { bytes, notes })
}

fn gmsh_options(options: Option<&Value>) -> Result<GmshOptions, SessionError> {
    let m = options_map("gmsh", options, &["binary", "polyhedra", "select"])?;
    let mut o = GmshOptions::default();
    if let Some(b) = bool_option("gmsh", m, "binary")? {
        o = o.with_binary(b);
    }
    if let Some(v) = m.and_then(|m| m.get("polyhedra")).filter(|v| !v.is_null()) {
        let p: PolyPolicy = serde_json::from_value(v.clone()).map_err(|_| {
            SessionError::bad_request(format!("`gmsh` option `polyhedra` must be \"error\", \"decompose\" or \"drop\", found {v}"))
        })?;
        o = o.with_polyhedra(p);
    }
    Ok(o)
}

/// The `abaqus` options: `polyhedra` (`"error"`, `"decompose"` or `"drop"`), `pyramids`
/// (`"error"`, `"c3d5"` or `"degenerate_hex"`), `nsets` (bool) and `select`.
fn abaqus_options(options: Option<&Value>) -> Result<AbaqusOptions, SessionError> {
    let m = options_map("abaqus", options, &["polyhedra", "pyramids", "nsets", "select"])?;
    let mut o = AbaqusOptions::default();
    if let Some(v) = m.and_then(|m| m.get("polyhedra")).filter(|v| !v.is_null()) {
        let p: PolyPolicy = serde_json::from_value(v.clone()).map_err(|_| {
            SessionError::bad_request(format!("`abaqus` option `polyhedra` must be \"error\", \"decompose\" or \"drop\", found {v}"))
        })?;
        o = o.with_polyhedra(p);
    }
    if let Some(v) = m.and_then(|m| m.get("pyramids")).filter(|v| !v.is_null()) {
        let p: PyramidPolicy = serde_json::from_value(v.clone()).map_err(|_| {
            SessionError::bad_request(format!("`abaqus` option `pyramids` must be \"error\", \"c3d5\" or \"degenerate_hex\", found {v}"))
        })?;
        o = o.with_pyramids(p);
    }
    if let Some(b) = bool_option("abaqus", m, "nsets")? {
        o = o.with_nsets(b);
    }
    Ok(o)
}

/// The `fluent` options: `cell_zones` (`"all"`, `"none"` or `{"names": [..]}`), `boundary_types`
/// (set name to a Fluent boundary type) and `select`.
fn fluent_options(options: Option<&Value>) -> Result<FluentOptions, SessionError> {
    let m = options_map("fluent", options, &["cell_zones", "boundary_types", "select"])?;
    let mut o = FluentOptions::default();
    let Some(m) = m else { return Ok(o) };
    if let Some(v) = m.get("cell_zones").filter(|v| !v.is_null()) {
        o.cell_zones = serde_json::from_value(v.clone()).map_err(|_| {
            SessionError::bad_request(format!("`fluent` option `cell_zones` must be \"all\", \"none\" or {{\"names\": [..]}}, found {v}"))
        })?;
    }
    if let Some(v) = m.get("boundary_types").filter(|v| !v.is_null()) {
        o.boundary_types = serde_json::from_value(v.clone()).map_err(|e| {
            SessionError::bad_request(format!(
                "`fluent` option `boundary_types` must map set names to one of wall, symmetry, pressure-inlet, pressure-outlet, velocity-inlet, mass-flow-inlet, outflow, pressure-far-field ({e})"
            ))
        })?;
    }
    Ok(o)
}

/// The `cgns` options: `layout` (`"auto"` or `"ngon"`), `cell_zones` (`"all"`, `"none"` or
/// `{"names": [..]}`), `boundary_types` (set name to a CGNS BC type) and `select`.
fn cgns_options(options: Option<&Value>) -> Result<CgnsOptions, SessionError> {
    let m = options_map("cgns", options, &["layout", "cell_zones", "boundary_types", "select"])?;
    let mut o = CgnsOptions::default();
    let Some(m) = m else { return Ok(o) };
    if let Some(v) = m.get("layout").filter(|v| !v.is_null()) {
        o.layout = serde_json::from_value(v.clone())
            .map_err(|_| SessionError::bad_request(format!("`cgns` option `layout` must be \"auto\" or \"ngon\", found {v}")))?;
    }
    if let Some(v) = m.get("cell_zones").filter(|v| !v.is_null()) {
        o.cell_zones = serde_json::from_value(v.clone()).map_err(|_| {
            SessionError::bad_request(format!("`cgns` option `cell_zones` must be \"all\", \"none\" or {{\"names\": [..]}}, found {v}"))
        })?;
    }
    if let Some(v) = m.get("boundary_types").filter(|v| !v.is_null()) {
        o.boundary_types = serde_json::from_value(v.clone()).map_err(|e| {
            SessionError::bad_request(format!("`cgns` option `boundary_types` must map set names to one of user-defined, wall, inflow, outflow, symmetry-plane, farfield ({e})"))
        })?;
    }
    Ok(o)
}

/// The `dagmc` options. `chord_tol` (a positive finite number) only applies to `source: model`
/// (`model` true); with a mesh it is refused rather than ignored.
pub(crate) fn dagmc_options(options: Option<&Value>, model: bool) -> Result<(DagmcOptions, Option<f64>), SessionError> {
    if model && options.and_then(|o| o.get("select")).is_some_and(|v| !v.is_null()) {
        return Err(SessionError::bad_request("`dagmc` option `select` does not apply to `source: model` (no volume mesh is used)"));
    }
    let m = options_map("dagmc", options, &["graveyard", "chord_tol", "select"])?;
    let mut o = DagmcOptions::default();
    match m.and_then(|m| m.get("graveyard")) {
        None | Some(Value::Null | Value::Bool(false)) => {}
        Some(Value::Bool(true)) => o.graveyard = Some(Graveyard::default()),
        Some(v @ Value::Object(_)) => {
            let g: Graveyard = serde_json::from_value(v.clone())
                .map_err(|e| SessionError::bad_request(format!("`dagmc` option `graveyard`: {e} (keys: scale, thickness_frac)")))?;
            o.graveyard = Some(g);
        }
        Some(other) => {
            return Err(SessionError::bad_request(format!(
                "`dagmc` option `graveyard` must be a boolean or {{scale, thickness_frac}}, found {other}"
            )));
        }
    }
    let chord = match m.and_then(|m| m.get("chord_tol")) {
        None | Some(Value::Null) => None,
        Some(v) => {
            if !model {
                return Err(SessionError::bad_request(
                    "`dagmc` option `chord_tol` only applies to `source: model` (a mesh is not re-faceted)",
                ));
            }
            match v.as_f64() {
                Some(x) if x.is_finite() && x > 0.0 => Some(x),
                _ => return Err(SessionError::bad_request(format!("`dagmc` option `chord_tol` must be a positive number, found {v}"))),
            }
        }
    };
    Ok((o, chord))
}

/// Pick the mesh as `sm_fem::export` does: the named one, else the only one.
pub(crate) fn select(state: &State, named: Option<EntityId>) -> Result<&MeshEntry, FemError> {
    let layer = state.layer::<MeshLayer>().ok_or(FemError::NoMeshLayer)?;
    let (id, entry) = match named {
        Some(id) => (id, layer.get(id).ok_or(FemError::UnknownMesh(id))?),
        None => {
            let mut it = layer.meshes();
            let first = it.next().ok_or(FemError::NoMesh)?;
            if it.next().is_some() {
                return Err(FemError::AmbiguousMesh(layer.len()));
            }
            first
        }
    };
    if entry.stale {
        return Err(FemError::StaleMesh(id));
    }
    Ok(entry)
}

/// Write `format` (one of [`handles`]) of the selected mesh of `state`. Options are checked
/// before the mesh is touched, so a bad key is a request error whatever the state.
pub(crate) fn write(
    state: &State,
    format: ExportFormat,
    named: Option<EntityId>,
    options: Option<&Value>,
) -> Result<Written, SessionError> {
    match format {
        ExportFormat::Dagmc => {
            let (o, _) = dagmc_options(options, false)?;
            let sel = select_option("dagmc", options_map("dagmc", options, &["graveyard", "chord_tol", "select"])?)?;
            let (lowered, mut notes) = lowered_selected(state, named, sel.as_ref())?;
            let mut bytes = Vec::new();
            let rep = export_h5m((*lowered.mesh).as_read(), &o, &mut bytes).map_err(dagmc_error)?;
            notes.extend(notes_of(&rep.loss));
            Ok(Written { bytes, notes })
        }
        ExportFormat::Gmsh => {
            let o = gmsh_options(options)?;
            let sel = select_option("gmsh", options_map("gmsh", options, &["binary", "polyhedra", "select"])?)?;
            let (lowered, mut notes) = lowered_selected(state, named, sel.as_ref())?;
            let mut bytes = Vec::new();
            let rep = write_msh4((*lowered.mesh).as_read(), &o, &mut bytes).map_err(gmsh_error)?;
            notes.extend(notes_of(&rep.loss));
            Ok(Written { bytes, notes })
        }
        ExportFormat::Fluent => {
            let o = fluent_options(options)?;
            let sel = select_option("fluent", options_map("fluent", options, &["cell_zones", "boundary_types", "select"])?)?;
            let (lowered, mut notes) = lowered_selected(state, named, sel.as_ref())?;
            let mut bytes = Vec::new();
            let rep = write_fluent((*lowered.mesh).as_read(), &o, &mut bytes).map_err(fluent_error)?;
            notes.extend(notes_of(&rep.loss));
            Ok(Written { bytes, notes })
        }
        ExportFormat::Abaqus => {
            let o = abaqus_options(options)?;
            let sel = select_option("abaqus", options_map("abaqus", options, &["polyhedra", "pyramids", "nsets", "select"])?)?;
            let (lowered, mut notes) = lowered_selected(state, named, sel.as_ref())?;
            let mut bytes = Vec::new();
            let rep = write_abaqus((*lowered.mesh).as_read(), &o, &mut bytes).map_err(abaqus_error)?;
            notes.extend(notes_of(&rep.loss));
            Ok(Written { bytes, notes })
        }
        ExportFormat::Cgns => {
            let o = cgns_options(options)?;
            let sel = select_option("cgns", options_map("cgns", options, &["layout", "cell_zones", "boundary_types", "select"])?)?;
            let (lowered, mut notes) = lowered_selected(state, named, sel.as_ref())?;
            let mut bytes = Vec::new();
            let rep = write_cgns((*lowered.mesh).as_read(), &o, &mut bytes).map_err(cgns_error)?;
            notes.extend(notes_of(&rep.loss));
            Ok(Written { bytes, notes })
        }
        ExportFormat::Smrt => {
            let m = options_map("smrt", options, &["regions"])?;
            smrt(state, named, &regions_option("smrt", m)?)
        }
        // A format without a write arm is refused, never written as another format. The variants
        // are listed here for readability; the wildcard below catches any added later.
        other @ (ExportFormat::Smsh | ExportFormat::Vtu | ExportFormat::Exodus | ExportFormat::Openfoam) => {
            Err(SessionError::new("format-not-implemented", format!("export format `{}` is not implemented yet", other.name())))
        }
        // `ExportFormat` is non_exhaustive: a variant added later is refused too.
        other => Err(SessionError::new("format-not-implemented", format!("export format `{}` is not implemented yet", other.name()))),
    }
}

/// [`lowered`], then the selection (with its notes). The names of the selection are checked here,
/// against the lowered sets, so a bad one lists the names there are.
fn lowered_selected(state: &State, named: Option<EntityId>, sel: Option<&SelectOpt>) -> Result<(Lowered, Vec<ExportNote>), SessionError> {
    let low = lowered(state, named)?;
    match sel {
        None => Ok((low, Vec::new())),
        Some(s) => {
            let (low, notes) = sm_fem::select_lowered(low, &s.select).map_err(|e| SessionError::from(&e))?;
            Ok((low, notes.iter().map(|l| note_of(l)).collect()))
        }
    }
}

/// The selected mesh with the model's colors lowered onto it as sets (`mat:<set>` in DAGMC,
/// physical groups in Gmsh).
fn lowered(state: &State, named: Option<EntityId>) -> Result<Lowered, SessionError> {
    let entry = select(state, named).map_err(|e| export_error(&e, state, named))?;
    match state.layer::<ModelLayer>() {
        Some(model) => {
            let none = FemLayer::default();
            let fem = state.layer::<FemLayer>().unwrap_or(&none);
            let alloc = state.layer::<MeshLayer>().map(MeshLayer::alloc).ok_or_else(|| SessionError::internal("mesh layer vanished"))?;
            lower(model, entry, fem, alloc).map_err(|e| SessionError::from(&e))
        }
        None => Ok(Lowered::identity(entry)),
    }
}

/// The `.smrt` image of the mesh tracker for the selected mesh (default responses, vacuum
/// boundaries), built with the majorant partition ([`smrt_build_options`]). `rt.info` builds
/// the same tracker without the partition, so the structure hashes of the two differ.
fn smrt(state: &State, named: Option<EntityId>, split: &RegionSplit) -> Result<Written, SessionError> {
    let entry = select(state, named).map_err(|e| export_error(&e, state, named))?;
    let model = state
        .layer::<ModelLayer>()
        .ok_or_else(|| SessionError::new("no-model", "`smrt` export needs the model layer (region names come from the model)"))?;
    let spec = boundary_spec(model)?;
    let complement = ComplementPolicy::Outside;
    let (rules, lowered, notes) = if split.is_empty() { smrt_regions(state, named) } else { smrt_split_regions(state, named, split)? };
    let host = match &lowered {
        Some(l) => (*l.mesh).as_read(),
        None => entry.mesh(),
    };
    let input = BuildInput::Mesh(MeshInput::new(host, &rules, &spec, &complement));
    let opts = smrt_build_options();
    let (tracker, _) = MeshTrackerBuilder.build_concrete(&input, &opts).map_err(rt_error)?;
    let image = tracker.export_cache().ok_or_else(|| SessionError::new("smrt-unavailable", "the tracker exports no cache image"))?;
    let mut bytes = Vec::new();
    sm_rt::write_smrt(&mut bytes, &image).map_err(|e| SessionError::new("io", format!("encoding the tracking image: {e}")))?;
    Ok(Written { bytes, notes })
}

/// Region rule of the `.smrt` (Q2): regions are named after the blocks (the material groups that
/// become `mat:<name>` in `.h5m`) when every cell lies in a block; the lowered mesh that
/// carries the block sets is returned with the rule. Otherwise (no blocks, a cell in no block, or a
/// lowering error) regions are the volume ids and a warning note says why (R10).
///
/// Invariant: `ByCellSets` resolves names with `set_by_name`, the first match. `sm_fem::lower`
/// rejects block names that collide with mesh sets and emits blocks before sidesets, so a block
/// name is unique among the lowered sets. The ops `fem.block_add` and `fem.sideset_add` also
/// refuse a name already in use, so no two lowered sets share a name and the lookup cannot mis-pick.
fn smrt_regions(state: &State, named: Option<EntityId>) -> (RegionRule, Option<Lowered>, Vec<ExportNote>) {
    let fallback = |why: String| {
        let detail = format!("regions are named by volume id ({why}); fix the model so every volume is in a block (fem.block_add)");
        (RegionRule::ByVolumeClassification, None, vec![ExportNote::warning("smrt-region-names", 1, detail)])
    };
    let lowered = match lowered(state, named) {
        Ok(l) => l,
        Err(e) => return fallback(format!("block lowering failed: {e}")),
    };
    let names: Vec<String> = lowered.sets.iter().filter(|s| s.origin == SetOrigin::Block).map(|s| s.name.clone()).collect();
    if names.is_empty() {
        return fallback("the model has no blocks".to_owned());
    }
    let mesh = (*lowered.mesh).as_read();
    // Each cell has one volume with one color, so a cell is in at most one block set: the
    // blocks cover the mesh exactly when their sizes sum to the cell count.
    let covered: usize = lowered.sets.iter().filter(|s| s.origin == SetOrigin::Block).map(|s| s.len).sum();
    let total = mesh.cell_count();
    if covered != total {
        return fallback(format!("{} of {total} cells are in no block", total - covered.min(total)));
    }
    (RegionRule::ByCellSets(names), Some(lowered), Vec::new())
}

/// Region rule of a `.smrt` with a region split: one tagged region per region set. There is no
/// fallback: a split that cannot be made is an error (`regions-need-blocks`, ...).
fn smrt_split_regions(
    state: &State,
    named: Option<EntityId>,
    split: &RegionSplit,
) -> Result<(RegionRule, Option<Lowered>, Vec<ExportNote>), SessionError> {
    let entry = select(state, named).map_err(|e| export_error(&e, state, named))?;
    let model = state
        .layer::<ModelLayer>()
        .ok_or_else(|| SessionError::new("no-model", "a region split needs the model layer (region tags come from the model)"))?;
    let none = FemLayer::default();
    let fem = state.layer::<FemLayer>().unwrap_or(&none);
    let alloc = state.layer::<MeshLayer>().map(MeshLayer::alloc).ok_or_else(|| SessionError::internal("mesh layer vanished"))?;
    let lowered = lower_split(model, entry, fem, alloc, split).map_err(split_error)?;
    let sets: Vec<RegionSet> = lowered
        .regions
        .iter()
        .map(|r| r.tags.iter().fold(RegionSet::new(r.set.clone(), r.name.clone()), |s, (k, v)| s.with_tag(k.clone(), *v)))
        .collect();
    Ok((RegionRule::ByTaggedCellSets(sets), Some(lowered), Vec::new()))
}

/// Build options of the `.smrt` handover image. The majorant partition is on, so the file carries
/// the node sets and node bounds a transport code needs for delta tracking (`smrt_n_nodes`,
/// `smrt_node_set`); without it the opened tracker answers `SMRT_ERR_UNSUPPORTED` to those calls.
pub(crate) fn smrt_build_options() -> BuildOptions {
    let mut part = PartitionOptions::default();
    part.enabled = true;
    let mut opts = BuildOptions::default().with_partition(part);
    opts.recovery = RecoveryPolicy::Fail;
    opts
}

/// Boundary conditions as `rt.info` takes them with no response bindings: every response record
/// is vacuum.
fn boundary_spec(model: &ModelLayer) -> Result<BoundarySpec, SessionError> {
    let m = model.model();
    let mut responses = ResponseMap::new();
    let mut spec = BoundarySpec::default();
    for row in m.boundaries() {
        if matches!(row.kind, BoundaryKind::Response) {
            responses.entry(row.id).or_insert(ResponseKind::Vacuum);
        }
        for (face, fb) in m.boundary_faces(row.id) {
            spec.add_model_face(face, fb, &row.kind, &responses)
                .map_err(|i| SessionError::new("rt-build", format!("{}: {}", i.code, i.message)))?;
        }
    }
    Ok(spec)
}

fn rt_error(e: RtError) -> SessionError {
    match e {
        RtError::Build(issues) => {
            let first = issues.first().map(|i| format!("{}: {}", i.code, i.message)).unwrap_or_default();
            SessionError::new("rt-build", format!("tracker input has {} issue(s); first: {first} (run rt.check)", issues.len()))
        }
        other => SessionError::new("rt-build", other.to_string()),
    }
}

fn gmsh_error(e: GmshError) -> SessionError {
    match &e {
        GmshError::PolyhedraUnsupported { count, hint } => {
            SessionError::new("polyhedra-unsupported", format!("{e}; set the `polyhedra` option to \"decompose\" or \"drop\""))
                .with_data(serde_json::json!({ "count": count, "hint": hint }))
        }
        GmshError::NonconformingDecomposition { .. } => SessionError::new("nonconforming-decomposition", e.to_string()),
        GmshError::InvertedDecomposition { .. } => SessionError::new("inverted-decomposition", e.to_string()),
        GmshError::BadLabel { .. } => SessionError::new("bad-set-label", e.to_string()),
        GmshError::BadName(_) => SessionError::new("bad-set-name", e.to_string()),
        GmshError::Unsupported(_) => SessionError::new("unsupported", e.to_string()),
        GmshError::Mesh(_) => SessionError::new("mesh", e.to_string()),
        GmshError::Io(_) => SessionError::new("io", e.to_string()),
        _ => SessionError::new("export-failed", e.to_string()),
    }
}

fn fluent_error(e: FluentError) -> SessionError {
    match &e {
        FluentError::UnknownBoundary(_) => SessionError::bad_request(e.to_string()),
        FluentError::Mesh(sm_meshio::MeshioError::Unsupported(_)) => SessionError::new("unsupported", e.to_string()),
        FluentError::Mesh(sm_meshio::MeshioError::Foam(sm_meshio::foam::FoamError::UnknownSet(_))) => {
            SessionError::bad_request(e.to_string())
        }
        FluentError::Io(_) => SessionError::new("io", e.to_string()),
        _ => SessionError::new("export-failed", e.to_string()),
    }
}

fn abaqus_error(e: AbaqusError) -> SessionError {
    match &e {
        AbaqusError::PolyhedraUnsupported { count } => {
            SessionError::new("polyhedra-unsupported", format!("{e}")).with_data(serde_json::json!({ "count": count }))
        }
        AbaqusError::PyramidsUnsupported { count } => {
            SessionError::new("pyramids-unsupported", e.to_string()).with_data(serde_json::json!({ "count": count }))
        }
        AbaqusError::NonconformingDecomposition { .. } => SessionError::new("nonconforming-decomposition", e.to_string()),
        AbaqusError::InvertedDecomposition { .. } => SessionError::new("inverted-decomposition", e.to_string()),
        AbaqusError::Unsupported(_) => SessionError::new("unsupported", e.to_string()),
        AbaqusError::Mesh(_) => SessionError::new("mesh", e.to_string()),
        AbaqusError::Io(_) => SessionError::new("io", e.to_string()),
        _ => SessionError::new("export-failed", e.to_string()),
    }
}

fn cgns_error(e: CgnsError) -> SessionError {
    match &e {
        CgnsError::UnknownBoundary(_) => SessionError::bad_request(e.to_string()),
        CgnsError::Mesh(sm_meshio::MeshioError::Unsupported(_)) => SessionError::new("unsupported", e.to_string()),
        CgnsError::Mesh(sm_meshio::MeshioError::Foam(sm_meshio::foam::FoamError::UnknownSet(_))) => {
            SessionError::bad_request(e.to_string())
        }
        CgnsError::Io(_) => SessionError::new("io", e.to_string()),
        _ => SessionError::new("export-failed", e.to_string()),
    }
}

pub(crate) fn dagmc_error(e: DagmcError) -> SessionError {
    match &e {
        DagmcError::OpenSurface { volume, edge, at } => {
            SessionError::new("open-surface", e.to_string()).with_data(serde_json::json!({ "volume": volume, "edge": edge, "at": at }))
        }
        DagmcError::NameTooLong { name } => {
            SessionError::new("name-too-long", e.to_string()).with_data(serde_json::json!({ "name": name }))
        }
        DagmcError::Unclassified { .. } => SessionError::new("unclassified-face", e.to_string()),
        DagmcError::InconsistentSense { .. } => SessionError::new("inconsistent-sense", e.to_string()),
        DagmcError::NonManifoldSurface { .. } => SessionError::new("non-manifold-surface", e.to_string()),
        DagmcError::Unsupported(_) => SessionError::new("unsupported", e.to_string()),
        DagmcError::Mesh(_) => SessionError::new("mesh", e.to_string()),
        DagmcError::Io(_) => SessionError::new("io", e.to_string()),
        _ => SessionError::new("export-failed", e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn option_keys_are_checked_per_format() {
        assert!(gmsh_options(Some(&json!({"binary": true, "polyhedra": "drop"}))).is_ok());
        assert!(gmsh_options(Some(&json!({"graveyard": true}))).is_err());
        assert!(dagmc_options(Some(&json!({"binary": true})), false).is_err());
        assert!(dagmc_options(Some(&json!({"graveyard": {"scale": 1.2}})), false).expect("object").0.graveyard.is_some());
        assert!(dagmc_options(Some(&json!({"graveyard": false})), false).expect("false").0.graveyard.is_none());
        assert!(gmsh_options(Some(&json!({"binary": "yes"}))).is_err());
        assert!(gmsh_options(Some(&json!({"polyhedra": "fix"}))).is_err());
        assert_eq!(dagmc_options(Some(&json!({"chord_tol": 0.25})), true).expect("model").1, Some(0.25));
        assert!(dagmc_options(Some(&json!({"chord_tol": 0.25})), false).is_err(), "a mesh is not re-faceted");
        assert!(dagmc_options(Some(&json!({"chord_tol": 0.0})), true).is_err());
        assert!(dagmc_options(Some(&json!({"chord_tol": "fine"})), true).is_err());
        assert!(options_map("smrt", Some(&json!({"x": 1})), &[]).is_err());
        let f = fluent_options(Some(&json!({"cell_zones": {"names": ["b1"]}, "boundary_types": {"inlet": "pressure-inlet"}})))
            .expect("fluent options");
        assert_eq!(f.boundary_types.len(), 1);
        assert!(fluent_options(Some(&json!({"binary": true}))).is_err());
        assert!(fluent_options(Some(&json!({"cell_zones": "some"}))).is_err());
        assert!(fluent_options(Some(&json!({"boundary_types": {"inlet": "porous"}}))).is_err());
        assert!(fluent_options(None).is_ok());
        let c = cgns_options(Some(&json!({"layout": "ngon", "cell_zones": "none", "boundary_types": {"inlet": "inflow"}})))
            .expect("cgns options");
        assert_eq!(c.boundary_types.len(), 1);
        assert!(cgns_options(Some(&json!({"binary": true}))).is_err());
        assert!(cgns_options(Some(&json!({"layout": "polyhedral"}))).is_err());
        assert!(cgns_options(Some(&json!({"boundary_types": {"inlet": "porous"}}))).is_err());
        assert!(cgns_options(None).is_ok());
        let a =
            abaqus_options(Some(&json!({"polyhedra": "decompose", "pyramids": "degenerate_hex", "nsets": false}))).expect("abaqus options");
        assert!(!a.nsets);
        assert!(abaqus_options(Some(&json!({"binary": true}))).is_err());
        assert!(abaqus_options(Some(&json!({"polyhedra": "fix"}))).is_err());
        assert!(abaqus_options(Some(&json!({"pyramids": "c3d5x"}))).is_err());
        assert!(abaqus_options(Some(&json!({"nsets": "yes"}))).is_err());
        assert!(abaqus_options(None).is_ok());
    }

    #[test]
    fn a_format_without_a_write_arm_is_refused_never_written_as_smrt() {
        let state = State::default();
        let f = ExportFormat::Smsh;
        assert!(!handles(f));
        let e = write(&state, f, None, None).err().expect("refused");
        assert_eq!(e.code, "format-not-implemented", "{f:?}");
        // The smrt arm is the only one that reaches the tracker (here: no model layer).
        let e = write(&state, ExportFormat::Smrt, None, None).err().expect("no model");
        assert_ne!(e.code, "format-not-implemented");
    }

    /// The split-face cube with one corner pushed through the opposite side (the fixture of
    /// `sm-meshio/tests/abaqus.rs`): the decomposition has a tetrahedron of volume <= 0.
    fn folded_cube() -> sm_mesh_api::reference::ReferenceMesh {
        use sm_testkit::meshes::{CellSpec, build_mesh};
        let mut p: Vec<[f64; 3]> =
            vec![[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.], [0., 0., 1.], [1., 0., 1.], [1., 1., 1.], [0., 1., 1.]];
        p[6] = [-0.5, -0.5, -0.5];
        let poly =
            vec![vec![0, 2, 1], vec![0, 3, 2], vec![4, 5, 6, 7], vec![0, 1, 5, 4], vec![1, 2, 6, 5], vec![2, 3, 7, 6], vec![3, 0, 4, 7]];
        build_mesh(&p, &[CellSpec::Poly(poly)], &mut sm_mesh_api::SerialAlloc::new()).expect("folded cube")
    }

    #[test]
    fn an_inverted_decomposition_is_its_own_kind_for_gmsh_and_abaqus() {
        let m = folded_cube();
        let g = write_msh4(&m, &GmshOptions::default().with_polyhedra(PolyPolicy::Decompose), &mut Vec::new()).expect_err("gmsh refuses");
        assert!(matches!(g, GmshError::InvertedDecomposition { .. }));
        assert_eq!(gmsh_error(g).code, "inverted-decomposition");
        let a = write_abaqus(&m, &AbaqusOptions::default().with_polyhedra(sm_meshio::abaqus::PolyPolicy::Decompose), &mut Vec::new())
            .expect_err("abaqus refuses");
        assert!(matches!(a, AbaqusError::InvertedDecomposition { .. }));
        assert_eq!(abaqus_error(a).code, "inverted-decomposition");
        // Next to, not instead of, the nonconforming kind.
        let n = GmshError::NonconformingDecomposition { face: 0 };
        assert_eq!(gmsh_error(n).code, "nonconforming-decomposition");
    }

    #[test]
    fn every_format_is_written_or_refused_by_name() {
        let state = State::default();
        for f in ExportFormat::ALL {
            if handles(f) {
                continue;
            }
            assert!(matches!(f, ExportFormat::Smsh | ExportFormat::Vtu | ExportFormat::Exodus | ExportFormat::Openfoam), "{f:?}");
            assert_eq!(write(&state, f, None, None).err().expect("refused").code, "format-not-implemented", "{f:?}");
        }
        assert_eq!(ExportFormat::ALL.iter().filter(|f| handles(**f)).count(), 6);
    }
}
