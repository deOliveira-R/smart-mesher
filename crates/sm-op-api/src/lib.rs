//! `sm-op-api`: the frozen contract for operations and the timeline.
//!
//! * [`Op`] / [`TypedOp`]: serializable, versioned, deterministic state transitions.
//! * [`Registry`] / [`Plugin`]: open registration of ops, queries, layers and migrations by name.
//! * [`State`]: independent [`LayerType`] stores plus the entity table, copy-on-write.
//! * [`Engine`]: transactional apply with progress, cancellation, services and a derived cache.
//! * [`Timeline`] / [`Session`]: content-addressed op DAG with branches, undo and replay.
//!
//! The crate performs no file I/O: [`Timeline::to_files`] / [`Timeline::from_files`] expose the
//! on-disk layout as a path to text map, and `sm-engine` writes it. See `DESIGN.md`.

pub mod batch;
pub mod cache;
pub mod codec;
pub mod engine;
pub mod error;
pub mod hash;
pub mod layer;
pub mod op;
pub mod progress;
pub mod query;
pub mod registry;
pub mod services;
pub mod session;
pub mod state;
mod text;
pub mod timeline;

pub use batch::Batch;
pub use cache::{CacheStats, DerivedCache};
pub use codec::{CodecError, Value, canonical_bytes, canonicalize, from_value, to_params, to_value};
pub use engine::Engine;
pub use error::{ApplyError, CacheError, OpError, Refusal, RefusalKind, RegistryError, TimelineError};
pub use hash::{Hash256, ParseHashError, content_hash};
pub use layer::{Digest, Layer, LayerRole, LayerType, MapLayer, RowChanges, Successors, names};
pub use op::{ApplyCtx, ApplyCtxScope, Delta, Diagnostic, LayerUse, Op, OpRecord, Severity, TypedOp, UseSet, Uses};
pub use progress::{CancelToken, Control, NoProgress, Progress, QuietControl, RecordingProgress};
pub use query::{QueryCtx, QueryInfo, QueryInfoOwned, QueryType, TypedQuery};
pub use registry::{
    Cardinality, MAX_TOOL_NAME, Migration, OpInfo, OpInfoOwned, OpType, OutputRole, OutputRoleOwned, Plugin, Registry, X_ENTITY_KIND,
    X_POSITIONAL, valid_op_name, valid_role_name,
};
pub use services::Services;
pub use session::{Mark, PrepareBase, Prepared, ReflogEntry, ReplayPolicy, Rev, Session, WriterEnd};
pub use state::{Ancestry, IdRanges, KindSnapshot, Meeting, State, StateChanges, StateSnapshot};
pub use timeline::{Check, Head, Meta, NODE_DOMAIN, Node, NodeBody, Timeline, valid_ref_name};
