//! The smart-mesh command language: parser, entity lists, scripts, translation to Ops.
//!
//! See `LANGUAGE.md` for the language and `DESIGN.md` for the implementation.

pub mod ast;
pub mod complete;
pub mod diag;
pub mod entity;
pub mod eval;
pub mod help;
pub mod host;
pub mod interp;
pub mod kinds;
pub mod lexer;
pub mod parser;
pub mod print;
pub mod record;
pub mod replay;
pub mod schema;
pub mod span;
pub mod value;

pub use complete::{Candidate, CandidateKind, Completion};
pub use diag::{Diagnostic, Severity};
pub use entity::{EntitySet, Relations};
pub use host::{EngineHost, Host, HostError, PlanHost, QueryRelations, SessionCommand, TimelineCommand, TimelineHead};
pub use interp::{Event, Interpreter, Options, RunReport, respell_json};
pub use parser::{ParseLimits, ParseOutput, parse, parse_many, parse_with};
pub use print::{PrintError, Style, print_op};
pub use record::{
    Check, Forks, RecordError, RecordNote, RecordOptions, Recording, RefCheck, Requirement, VerifyReport, record_script, verify_recording,
};
pub use replay::ReplayHost;
pub use span::{Source, SourceMap, Span};
pub use value::Val;
