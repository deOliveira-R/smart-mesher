use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sm_core::EntityId;
use sm_op_api::{Hash256, Rev};

/// Export file format of `session.export`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum ExportFormat {
    /// The native mesh container.
    Smsh,
    /// VTK XML unstructured grid.
    Vtu,
    /// Exodus II file in classic netCDF (CDF-2 64-bit offset by default; no HDF5).
    Exodus,
    /// OpenFOAM `polyMesh` case directory (ASCII); the result lists the files in
    /// [`ExportResult::files`](crate::ExportResult::files).
    Openfoam,
    /// DAGMC `.h5m` (MOAB HDF5) file; options are validated by the exporter; see sm-server `mesh_export.rs` for the keys of each format.
    Dagmc,
    /// Gmsh `.msh` format 4.1 file; options are validated by the exporter; see sm-server `mesh_export.rs` for the keys of each format.
    Gmsh,
    /// The self-contained `.smrt` tracking image for the transport handover; no options.
    Smrt,
    /// Ansys Fluent ASCII `.msh` (polyhedra supported). Wire name `fluent`.
    ///
    /// The `.msh` extension belongs to [`Gmsh`](Self::Gmsh): a `.msh` path with no explicit
    /// `format` resolves to Gmsh, and Fluent is never inferred from any extension, so it always
    /// needs an explicit `format: "fluent"` (a `.msh` path is accepted with it, and `.cas` or
    /// other names are not inferred either). A server without the exporter answers
    /// `format-not-implemented`.
    Fluent,
    /// CGNS 4.x HDF5 file (`.cgns`; one unstructured zone, `NGON_n`/`NFACE_n` for polyhedra).
    /// Wire name `cgns`. A `.cgns` path infers it. A server without the exporter answers
    /// `format-not-implemented`.
    Cgns,
    /// Abaqus input deck (`.inp`). Wire name `abaqus`. A `.inp` path infers it. A server without the
    /// exporter answers `format-not-implemented`.
    Abaqus,
}

impl ExportFormat {
    /// Every format, in declaration order (the one table for name lookups).
    pub const ALL: [ExportFormat; 10] =
        [Self::Smsh, Self::Vtu, Self::Exodus, Self::Openfoam, Self::Dagmc, Self::Gmsh, Self::Smrt, Self::Fluent, Self::Cgns, Self::Abaqus];

    /// The format with wire name `name` (exact, lower case), if any.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.name() == name)
    }

    /// The wire name (the serde spelling), for example `"fluent"`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Smsh => "smsh",
            Self::Vtu => "vtu",
            Self::Exodus => "exodus",
            Self::Openfoam => "openfoam",
            Self::Dagmc => "dagmc",
            Self::Gmsh => "gmsh",
            Self::Smrt => "smrt",
            Self::Fluent => "fluent",
            Self::Cgns => "cgns",
            Self::Abaqus => "abaqus",
        }
    }

    /// The format a file extension (no dot, any case) names, if the protocol infers one:
    /// `smsh`, `vtu`, `exo`/`e`/`g`/`exodus`, `h5m`, `msh` (Gmsh, never Fluent), `smrt`,
    /// `cgns`, `inp`. OpenFOAM and Fluent are never inferred.
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "smsh" => Some(Self::Smsh),
            "vtu" => Some(Self::Vtu),
            "exo" | "e" | "g" | "exodus" => Some(Self::Exodus),
            "h5m" => Some(Self::Dagmc),
            "msh" => Some(Self::Gmsh),
            "smrt" => Some(Self::Smrt),
            "cgns" => Some(Self::Cgns),
            "inp" => Some(Self::Abaqus),
            _ => None,
        }
    }
}

/// Source of a `session.export`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum ExportSource {
    /// Export a volume mesh of the session (the default).
    #[default]
    Mesh,
    /// DAGMC only: facets from the B-rep, no volume mesh.
    Model,
}

impl ExportSource {
    fn is_default(&self) -> bool {
        *self == Self::Mesh
    }
}

/// Which timeline heads `script.record` records.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum RecordForks {
    /// Only the linear history up to the current position.
    #[default]
    Head,
    /// Every named ref (branches and tags) is recorded.
    Refs,
}

impl RecordForks {
    fn is_default(&self) -> bool {
        *self == Self::Head
    }
}

/// How often `script.record` embeds a state-hash check in the recorded script.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum RecordCheck {
    /// No checks.
    None,
    /// A check at each recorded tip.
    #[default]
    Tips,
    /// A check after every node.
    Every,
}

impl RecordCheck {
    fn is_default(&self) -> bool {
        *self == Self::Tips
    }
}

/// Which script `session.script` returns (ruling F13: the view is selectable).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum ScriptView {
    /// The lean script: the ops on the chain from the root to the branch tip. Undone and
    /// abandoned work is not in it.
    #[default]
    Path,
    /// The full process in order: every op as applied, and undo, redo, checkout and branch as
    /// statements, so a replay reproduces the timeline nodes, the refs and the tip.
    Journal,
}

impl ScriptView {
    fn is_default(&self) -> bool {
        *self == Self::Path
    }

    /// The wire name: `path` or `journal`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::Journal => "journal",
        }
    }
}

/// Every method name of the protocol, sorted. [`Request`]'s serde tags are exactly these.
pub const METHODS: &[&str] = &[
    "apply",
    "catalog",
    "query",
    "script.record",
    "script.run",
    "session.export",
    "session.hash",
    "session.open",
    "session.save",
    "session.script",
    "timeline.adopt",
    "timeline.branch",
    "timeline.checkout",
    "timeline.delete",
    "timeline.log",
    "timeline.redo",
    "timeline.status",
    "timeline.undo",
];

fn is_false(b: &bool) -> bool {
    !*b
}
fn is_null(v: &Value) -> bool {
    v.is_null()
}

/// One call. Serializes as `{"method": "...", "params": {...}}` (no `params` for unit
/// variants), the method/params part of a JSON-RPC request. Unset optional fields are omitted
/// on output and accepted missing or `null` on input. Unknown params fields are rejected
/// (`INVALID_PARAMS`) so a typo such as `creat` never silently changes meaning.
///
/// Plain serde parsing of `Request` is strict about the `params` key itself. The lenient shapes
/// real clients send are normalized by [`Envelope::from_value`](crate::Envelope::from_value),
/// the entry point for wire input.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "method", content = "params", deny_unknown_fields)]
#[non_exhaustive]
pub enum Request {
    /// List ops, queries and the batch schema: result is a [`CatalogResult`](crate::CatalogResult).
    #[serde(rename = "catalog")]
    Catalog,
    /// Apply one op: result is an [`ApplyResult`](crate::ApplyResult).
    #[serde(rename = "apply")]
    Apply {
        /// Registry name of the op.
        op: String,
        /// Op params (an object).
        params: Value,
        /// Payload version the params were written with; the current one when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        version: Option<u32>,
    },
    /// Run a read-only query: the result is the query's output value.
    #[serde(rename = "query")]
    Query {
        /// Query name.
        name: String,
        /// Query input.
        #[serde(default, skip_serializing_if = "is_null")]
        input: Value,
        /// Revision to evaluate at; the current state when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<Rev>,
    },
    /// Run command-language text: result is a [`ScriptResult`](crate::ScriptResult).
    ///
    /// Failure form (as `sm-server` answers it): if any statement yields an error diagnostic,
    /// the reply is an [`RpcError`](crate::RpcError) with `code` = [`APPLICATION_ERROR`](crate::APPLICATION_ERROR),
    /// `kind` = `"script-error"` and `message` = the message of the first error diagnostic.
    /// `data` is the [`ScriptResult`](crate::ScriptResult) JSON (`state`, `output`, `events`,
    /// `diagnostics`) plus two extra string fields: `rendered` (all diagnostics rendered as
    /// text with source excerpts) and `error_code` (the first error diagnostic's code). Partial
    /// state is kept: ops applied before the failing statement stay applied (one timeline node
    /// per op, or one `core.batch` node per `batch { }` block), and `data.state` is the hash of that real state. A script that fails to parse
    /// applies nothing. Execution stops at the first error.
    #[serde(rename = "script.run")]
    ScriptRun {
        /// Script source.
        text: String,
        /// Path of the script, for diagnostics and relative includes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        /// In-memory include files by name.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        includes: BTreeMap<String, String>,
    },
    /// Record the timeline as command-language text: result is a
    /// [`ScriptRecordResult`](crate::ScriptRecordResult).
    #[serde(rename = "script.record")]
    ScriptRecord {
        /// Which heads to record (default `head`).
        #[serde(default, skip_serializing_if = "RecordForks::is_default")]
        forks: RecordForks,
        /// Hash checks to embed (default `tips`).
        #[serde(default, skip_serializing_if = "RecordCheck::is_default")]
        check: RecordCheck,
        /// Replay the recorded text in a scratch session and report whether the hashes agree.
        #[serde(default, skip_serializing_if = "is_false")]
        verify: bool,
        /// Record ops as raw `apply` records instead of command sugar.
        #[serde(default, skip_serializing_if = "is_false")]
        raw: bool,
    },
    /// Return the session's script, so the same result can be produced from cold: result is a
    /// [`SessionScriptResult`](crate::SessionScriptResult). The `path` view is the lean chain of
    /// ops to the tip; the `journal` view is the full process (apply, undo, redo, checkout,
    /// branch). Staged inputs are named by relative path and content hash; the script checks
    /// both before its first op.
    #[serde(rename = "session.script")]
    Script {
        /// Which script (default `path`).
        #[serde(default, skip_serializing_if = "ScriptView::is_default")]
        view: ScriptView,
        /// Branch whose tip ends the `path` view; the current head when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        branch: Option<String>,
        /// Hash checks to embed (default `tips`).
        #[serde(default, skip_serializing_if = "RecordCheck::is_default")]
        check: RecordCheck,
        /// Replay the text in a scratch session and report whether the states agree.
        #[serde(default, skip_serializing_if = "is_false")]
        verify: bool,
    },
    /// Where the workspace stands: result is a [`StatusResult`](crate::StatusResult).
    #[serde(rename = "timeline.status")]
    Status,
    /// Node log, newest first, as an array of nodes.
    #[serde(rename = "timeline.log")]
    Log {
        /// Start node; HEAD when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<Hash256>,
        /// Maximum number of entries.
        limit: usize,
    },
    /// Move HEAD to a revision: result is a [`StatusResult`](crate::StatusResult).
    #[serde(rename = "timeline.checkout")]
    Checkout {
        /// Target revision.
        rev: Rev,
    },
    /// Create a branch and attach to it: result is a [`StatusResult`](crate::StatusResult).
    #[serde(rename = "timeline.branch")]
    Branch {
        /// Branch name.
        name: String,
        /// Node to branch at; the current position when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<Hash256>,
    },
    /// Make branch `into` point at the tip of `branch` and delete `branch`: result is a
    /// [`StatusResult`](crate::StatusResult). A fast-forward when `into`'s tip is an ancestor of
    /// `branch`'s; otherwise `into`'s old tip is first kept as branch `<into>.kept.<n>`. The
    /// requester ends attached to `into` (two-writers design, section 4).
    #[serde(rename = "timeline.adopt")]
    Adopt {
        /// The branch whose tip is adopted (deleted afterwards).
        branch: String,
        /// The branch that takes the tip.
        into: String,
    },
    /// Delete a branch (not the requester's own, nor the one the shared HEAD stands on): result
    /// is a [`StatusResult`](crate::StatusResult). Its nodes stay in the timeline.
    #[serde(rename = "timeline.delete")]
    Delete {
        /// The branch to delete.
        name: String,
    },
    /// Step back one node: result is a [`StatusResult`](crate::StatusResult).
    #[serde(rename = "timeline.undo")]
    Undo,
    /// Step forward one node: result is a [`StatusResult`](crate::StatusResult).
    #[serde(rename = "timeline.redo")]
    Redo,
    /// State hash: result is a [`HashResult`](crate::HashResult).
    #[serde(rename = "session.hash")]
    Hash {
        /// Revision to hash; the current state when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<Rev>,
    },
    /// Export a mesh: result is an [`ExportResult`](crate::ExportResult).
    #[serde(rename = "session.export")]
    Export {
        /// Output file path; none for inline-only output.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        /// Format; inferred from the path extension when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        format: Option<ExportFormat>,
        /// Mesh to export. When absent, the only mesh in the state is exported; no mesh or several
        /// meshes is an error (`no-mesh` / `ambiguous-mesh`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mesh: Option<EntityId>,
        /// Include provenance data.
        #[serde(default, skip_serializing_if = "is_false")]
        provenance: bool,
        /// Return the bytes base64-encoded in the result.
        #[serde(default, skip_serializing_if = "is_false")]
        inline: bool,
        /// Per-format options (an object), validated by the exporter; see sm-server
        /// `mesh_export.rs` for the keys of each format.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        options: Option<Value>,
        /// OpenFOAM only: split cells that fail checkMesh's determinant check. On when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        split_small_determinant: Option<bool>,
        /// OpenFOAM only: names of face (side) sets written as `empty` patches (2D cases).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        empty_patches: Vec<String>,
        /// OpenFOAM only: names of face (side) sets written as `wedge` patches (axisymmetric).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        wedge_patches: Vec<String>,
        /// OpenFOAM only: split warped faces into planar triangles. Off when absent.
        #[serde(default, skip_serializing_if = "is_false")]
        split_warped_faces: bool,
        /// What is exported. model: DAGMC only; facets from the B-rep, no volume mesh.
        #[serde(default, skip_serializing_if = "ExportSource::is_default")]
        source: ExportSource,
    },
    /// Persist pending state to disk: result is a [`StatusResult`](crate::StatusResult).
    #[serde(rename = "session.save")]
    Save,
    /// Open (or create) a project directory: result is a [`StatusResult`](crate::StatusResult).
    #[serde(rename = "session.open")]
    Open {
        /// Project directory.
        path: String,
        /// Create it when missing.
        #[serde(default, skip_serializing_if = "is_false")]
        create: bool,
    },
}

impl Request {
    /// The wire method name (an element of [`METHODS`]).
    pub fn method(&self) -> &'static str {
        match self {
            Request::Catalog => "catalog",
            Request::Apply { .. } => "apply",
            Request::Query { .. } => "query",
            Request::ScriptRun { .. } => "script.run",
            Request::ScriptRecord { .. } => "script.record",
            Request::Status => "timeline.status",
            Request::Log { .. } => "timeline.log",
            Request::Checkout { .. } => "timeline.checkout",
            Request::Branch { .. } => "timeline.branch",
            Request::Adopt { .. } => "timeline.adopt",
            Request::Delete { .. } => "timeline.delete",
            Request::Undo => "timeline.undo",
            Request::Redo => "timeline.redo",
            Request::Hash { .. } => "session.hash",
            Request::Export { .. } => "session.export",
            Request::Save => "session.save",
            Request::Script { .. } => "session.script",
            Request::Open { .. } => "session.open",
        }
    }

    /// True for methods without params (`catalog`, `timeline.status`, `timeline.undo`,
    /// `timeline.redo`, `session.save`). Their wire `params` may be absent, `null`, `{}` or `[]`.
    pub fn is_unit_method(method: &str) -> bool {
        matches!(method, "catalog" | "timeline.status" | "timeline.undo" | "timeline.redo" | "session.save")
    }

    /// JSON Schema of the whole request, for client and tool generation.
    ///
    /// The schema is **stricter than the wire**: it describes the canonical form, so it requires
    /// a `params` object for `session.hash` and `session.export` even though every field of
    /// those is optional. [`Envelope::from_value`](crate::Envelope::from_value) accepts them
    /// with `params` absent, `null`, `{}` or `[]` (and unit methods likewise). Validate wire
    /// input with `Envelope::parse`, not with this schema.
    pub fn json_schema() -> Value {
        serde_json::to_value(schemars::schema_for!(Request)).unwrap_or(Value::Null)
    }
}

#[cfg(test)]
mod export_format_table_tests {
    use super::ExportFormat;

    /// Exhaustive without a wildcard: a new variant fails to compile here until `ALL` is updated.
    fn index(f: ExportFormat) -> usize {
        match f {
            ExportFormat::Smsh => 0,
            ExportFormat::Vtu => 1,
            ExportFormat::Exodus => 2,
            ExportFormat::Openfoam => 3,
            ExportFormat::Dagmc => 4,
            ExportFormat::Gmsh => 5,
            ExportFormat::Smrt => 6,
            ExportFormat::Fluent => 7,
            ExportFormat::Cgns => 8,
            ExportFormat::Abaqus => 9,
        }
    }

    #[test]
    fn all_lists_every_variant_once_in_order() {
        for (i, f) in ExportFormat::ALL.into_iter().enumerate() {
            assert_eq!(index(f), i, "{f:?}");
        }
    }

    #[test]
    fn every_name_round_trips_and_matches_serde() {
        for f in ExportFormat::ALL {
            assert_eq!(ExportFormat::from_name(f.name()), Some(f));
            assert_eq!(serde_json::to_string(&f).unwrap(), format!("\"{}\"", f.name()));
        }
        assert_eq!(ExportFormat::from_name("Smsh"), None);
        assert_eq!(ExportFormat::from_name("nope"), None);
    }
}
