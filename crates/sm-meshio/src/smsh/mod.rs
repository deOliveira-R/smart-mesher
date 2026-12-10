//! The native `.smsh` container: a JSON header followed by 64-byte-aligned little-endian
//! arrays (see `SMSH_FORMAT.md` for the byte-level specification).

mod format;
mod reader;
mod writer;

pub use format::{
    ALIGN, ArrayInfo, DeckParams, DeckRecord, Dtype, ELEMENT_TYPES, ElementTypeInfo, ExtrusionInfo, GeometryCacheInfo, HashInfo, Header,
    LevelMapInfo, MAGIC, MeshInfo, MeshStats, PREAMBLE, Provenance, SetInfo, SweepDirectionsInfo, TagInfo, VERSION_MAJOR, VERSION_MINOR,
    VERSION_MINOR_SWEEP, Version, element_type_shape,
};
#[cfg(feature = "mmap")]
pub use reader::SmshMap;
pub use reader::{SmshExtrusion, SmshFile, SmshLevelMap, SmshMesh};
pub use writer::SmshWriter;
pub(crate) use writer::check_columns;
