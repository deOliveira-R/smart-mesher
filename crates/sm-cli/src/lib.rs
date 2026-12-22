//! The `smesh` command line: a thin client of the smart-mesh protocol.
//!
//! Every subcommand is one [`sm_protocol::Request`] (preceded by `session.open` under `-p`, and
//! followed by `session.save` after a command that changes a project). The crate holds no
//! modeling or meshing logic and builds no workspace (one F13 exception uses `sm-engine`'s public API: the
//! closed-project `history` setting): [`run`] codes against
//! `dyn Endpoint`, so tests drive it with a recording fake and the binary hands it an in-process
//! [`sm_server::Server`] built from [`sm_server::standard`] ([`connect_standard`]).
//!
//! Exit codes: 0 success, 1 an op, script or server error, 2 a usage error, 3 (with `--seen`) a
//! command that ran on the mesh it saw and is saved on a side branch. With `--json` the
//! server's result is printed verbatim on stdout; a failure prints `{"error": {code, kind,
//! message, data?}}` instead, usage errors included (without `--json` they go to stderr as text).
//!
//! See `DESIGN.md` for positioning and the command table.
#![warn(missing_docs)]

mod args;
mod help;
mod render;
mod together;
mod warm;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use clap::Parser;
use serde_json::Value;
use sm_protocol::{
    ApplyResult, Endpoint, EntityId, ExportFormat, ExportResult, ExportSource, Hash256, HashResult, INTERNAL_ERROR, INVALID_PARAMS,
    RecordCheck, RecordForks, Request, Rev, RpcError, ScriptRecordResult, ScriptResult, ScriptView, SessionScriptResult, StatusResult,
};

pub use args::{Cli, Command, Format, Global, HistoryArg, OverlapArg, QualityProfile, SourceArg, ValidityArg, ViewArg, WarmAction};
pub use warm::Warm;

/// The `smesh --version` line.
pub fn version_line() -> String {
    format!("smesh {}", env!("CARGO_PKG_VERSION"))
}

/// The usage text printed without arguments.
pub fn usage() -> &'static str {
    "usage: smesh [--json] [-p DIR | --memory] [--author NAME] [--fixed-time TIME] [--seen NODE] <command>\n\
     \n\
     commands:\n\
     \x20 new <dir>                     create a project\n\
     \x20 run <script>                  run a command-language script\n\
     \x20 record [--forks refs]         print the timeline as a script\n\
     \x20 script [--view journal]       print the session as a script that reproduces it from cold\n\
     \x20 history [path|process]        show or change what the project keeps of the process\n\
     \x20 validity [flat|sound]         show or change what mesh.validate judges by\n\
     \x20 apply <op> <json>             apply one op\n\
     \x20 query <name> [json]           run a read-only query\n\
     \x20 log | status                  inspect the timeline\n\
     \x20 hash [--at rev]               print the state hash\n\
     \x20 checkout <rev>                move HEAD\n\
     \x20 fork <name> [--at hash]       branch and switch\n\
     \x20 adopt <branch> --into <b>     make <b> take the tip of <branch> (a saved conflict result)\n\
     \x20 branch --delete <name>        delete a branch you are not on\n\
     \x20 undo | redo                   step through the timeline\n\
     \x20 export <file> [--mesh id]     write .smsh, .vtu, .exo, .e, .g, .exodus, .h5m, .msh, .smrt, .cgns, .inp or (--format openfoam) a case dir\n\
     \x20 import-openmc <geometry.xml> [--materials f] [--overlap p]\n\
     \x20                               import an OpenMC deck as B-rep volumes\n\
     \x20 stage <file>                  store a file in the input store: {sha256, bytes}\n\
     \x20 validate [--mesh id] [--criterion flat|sound]  check a mesh (exit 1 when invalid)\n\
     \x20 quality [--mesh id] [--profile p] [--worst n]\n\
     \x20                               grade a mesh and suggest fixes\n\
     \x20 serve [--stdio | --ws addr]   serve JSON-RPC lines\n\
     \x20 mcp                           serve MCP over stdio\n\
     \x20 warm stop | status            stop or inspect the warm project server (--warm starts one)\n\
     \x20 help [op]                     list ops, or describe one\n\
     \n\
     try `smesh --help`"
}

/// How the endpoint is built: the parts of the command line that configure the session itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// Project directory to open after connecting; `None` = in-memory session.
    pub project: Option<PathBuf>,
    /// `--author`.
    pub author: Option<String>,
    /// `--fixed-time`, already validated as `YYYY-MM-DDTHH:MM:SSZ`.
    pub fixed_time: Option<String>,
    /// Save once at the end of the command instead of after every op: set for a project-backed
    /// command that is not `serve` or `mcp`. [`connect_standard`] turns autosave off for it; [`run`]
    /// then sends `session.save` after the command, and also after a failed one, so the ops
    /// that succeeded before the failure are kept as they were with per-op saves.
    pub batch_saves: bool,
    /// Whether this command may use, or start, the warm per-project server (`warm`).
    pub warm: Warm,
}

/// The streams a [`run`] reads and writes.
pub struct Io<'a> {
    /// Standard input (`apply -`, `serve`, `mcp`).
    pub stdin: &'a mut dyn BufRead,
    /// Standard output.
    pub stdout: &'a mut dyn Write,
    /// Standard error.
    pub stderr: &'a mut dyn Write,
}

/// Builds the endpoint for a run. Called once per run, after the arguments parsed.
pub type Connect<'a> = dyn FnMut(&Settings) -> Result<Box<dyn Endpoint>, String> + 'a;

/// Connect to an in-process server over the standard distribution, with the author and clock of
/// `settings` applied to the builder. The project (if any) is opened later by [`run`] through
/// `session.open`, so the builder's author and clock stay in force for the project's new nodes.
pub fn connect_standard(settings: &Settings) -> Result<Box<dyn Endpoint>, String> {
    let author = settings.author.clone();
    let time = settings.fixed_time.clone();
    // A factory (not `Server::new`) so `session.open` can build the opened project's workspace.
    let batch = settings.batch_saves;
    let server = sm_server::Server::from_factory(move || sm_server::standard_with(author.clone(), time.clone()).autosave(!batch))
        .map_err(|e| e.to_string())?;
    Ok(Box::new(server))
}

fn engine_error(e: sm_engine::EngineError) -> RpcError {
    RpcError::application(e.code(), e.to_string())
}

/// [`connect_standard`], or the warm server of the project when `settings.warm` allows it and one
/// is (or can be) running. A cold connect first retires a live server of the project, which
/// holds its lock: the caller gets the cold behaviour, never a `Locked` error from a server it
/// did not know about.
pub fn connect_default(settings: &Settings) -> Result<Box<dyn Endpoint>, String> {
    if let Some(ep) = warm::attach(settings)? {
        return Ok(ep);
    }
    if let Some(p) = &settings.project {
        warm::retire(p)?;
    }
    connect_standard(settings)
}

/// The nearest directory at or above `start` that holds a `project.toml`.
pub fn discover_project(start: &Path) -> Option<PathBuf> {
    start.ancestors().find(|d| d.join("project.toml").is_file()).map(Path::to_path_buf)
}

/// A failed command: the exit code and the error reported to the user.
pub(crate) struct Failure {
    pub(crate) exit: i32,
    pub(crate) err: RpcError,
    /// The result was already printed; only the exit code remains to report.
    pub(crate) quiet: bool,
}

impl Failure {
    pub(crate) fn usage(msg: impl Into<String>) -> Self {
        Self { exit: 2, err: RpcError::new(INVALID_PARAMS, "usage", msg), quiet: false }
    }
    pub(crate) fn local(msg: impl Into<String>) -> Self {
        Self { exit: 1, err: RpcError::new(INTERNAL_ERROR, "io", msg), quiet: false }
    }
    pub(crate) fn rpc(err: RpcError) -> Self {
        Self { exit: 1, err, quiet: false }
    }
    /// Exit 1 after the report was printed (an invalid mesh); nothing more is written.
    pub(crate) fn reported() -> Self {
        Self { exit: 1, err: RpcError::new(INVALID_PARAMS, "invalid-mesh", "the mesh is not valid"), quiet: true }
    }
}

type Res<T> = Result<T, Failure>;

/// Parse `args` (including `argv[0]`), connect through `connect` and execute the command.
/// Returns the process exit code.
pub fn run<I, T>(args: I, connect: &mut Connect<'_>, io: &mut Io<'_>) -> i32
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
    let want_json = args.iter().skip(1).take_while(|a| *a != "--").any(|a| a == "--json");
    let cli = match Cli::try_parse_from(&args) {
        Ok(c) => c,
        Err(e) => {
            use clap::error::ErrorKind;
            return match e.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
                    let _ = write!(io.stdout, "{e}");
                    0
                }
                _ if want_json => {
                    let text = e.to_string();
                    let err = RpcError::new(INVALID_PARAMS, "usage", text.trim_end());
                    let _ = writeln!(io.stdout, "{}", serde_json::json!({ "error": err }));
                    2
                }
                ErrorKind::MissingSubcommand => {
                    let _ = writeln!(io.stderr, "{}", usage());
                    2
                }
                _ => {
                    let _ = write!(io.stderr, "{e}");
                    2
                }
            };
        }
    };
    let json = cli.global.json;
    let mut told = together::Told::default();
    let done = execute(&cli, connect, io, &mut told).and_then(|()| match &cli.command {
        // The project is created and closed by now (the server that made it is gone), so the
        // setting can be written, and recorded, like any later change.
        Command::New { dir, history: Some(h) } if *h == HistoryArg::Process => {
            sm_engine::set_project_history(dir, sm_engine::History::Process).map_err(|e| Failure::rpc(engine_error(e)))?;
            if !json {
                let _ = writeln!(io.stdout, "history: process");
            }
            Ok(())
        }
        _ => Ok(()),
    });
    if !json {
        render::together(io, &told, done.is_ok());
    }
    match done {
        // A command that ran on the mesh its writer saw and was saved on a side branch.
        Ok(()) if told.conflict.as_ref().is_some_and(|c| c.branch.is_some()) => 3,
        Ok(()) => 0,
        Err(f) => {
            if !f.quiet {
                render::failure(io, json, &f);
            }
            f.exit
        }
    }
}

fn settings_of(cli: &Cli) -> Res<Settings> {
    if let Some(t) = &cli.global.fixed_time
        && !is_rfc3339_utc(t)
    {
        return Err(Failure::usage(format!("--fixed-time `{t}` is not YYYY-MM-DDTHH:MM:SSZ")));
    }
    let project = match (&cli.global.project, cli.global.memory) {
        (Some(p), _) => Some(p.clone()),
        (None, true) => None,
        (None, false) if matches!(cli.command, Command::New { .. } | Command::Help { .. }) => None,
        (None, false) => std::env::current_dir().ok().and_then(|d| discover_project(&d)),
    };
    let batch_saves = project.is_some() && !matches!(cli.command, Command::Serve { .. } | Command::Mcp);
    // Commands that open an existing project and then act through the protocol may go warm. `new`,
    // the streams, `help`, the warm commands themselves and `run` on a project that does not
    // exist yet (it creates it) stay cold.
    let eligible = !matches!(
        cli.command,
        Command::New { .. }
            | Command::Serve { .. }
            | Command::Mcp
            | Command::Help { .. }
            | Command::Warm { .. }
            | Command::History { .. }
            | Command::Validity { .. }
    ) && project.as_ref().is_some_and(|p| p.join("project.toml").is_file());
    let want = cli.global.warm || std::env::var_os("SMESH_WARM").is_some_and(|v| v == "1");
    // Interactive entry points are warm by nature (F13): `mcp` and `serve` on an existing project
    // attach to its server, starting it on demand; `SMESH_WARM=0` keeps a private session.
    let has_project = project.as_ref().is_some_and(|p| p.join("project.toml").is_file());
    let interactive = has_project && !std::env::var_os("SMESH_WARM").is_some_and(|v| v == "0");
    let warm = match (&cli.command, eligible, want) {
        (Command::Mcp, ..) if interactive => Warm::Mcp,
        (Command::Serve { .. }, ..) if interactive => Warm::Serve,
        (_, false, _) => Warm::Never,
        (_, true, true) => Warm::Start,
        (_, true, false) => Warm::Attach,
    };
    Ok(Settings { project, author: cli.global.author.clone(), fixed_time: cli.global.fixed_time.clone(), batch_saves, warm })
}

/// `YYYY-MM-DDTHH:MM:SSZ` with every field in range (day checked against the month and leap years).
fn is_rfc3339_utc(s: &str) -> bool {
    let b = s.as_bytes();
    let shape = b.len() == 20
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            19 => *c == b'Z',
            _ => c.is_ascii_digit(),
        });
    if !shape {
        return false;
    }
    let n = |r: std::ops::Range<usize>| s[r].parse::<u32>().unwrap_or(u32::MAX);
    let (y, mo, d) = (n(0..4), n(5..7), n(8..10));
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let dim = match mo {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=dim).contains(&d) && n(11..13) < 24 && n(14..16) < 60 && n(17..19) < 60
}

fn execute(cli: &Cli, connect: &mut Connect<'_>, io: &mut Io<'_>, told: &mut together::Told) -> Res<()> {
    if let (Command::New { .. }, Some(p)) = (&cli.command, &cli.global.project) {
        return Err(Failure::usage(format!("`new` takes the directory as its argument; -p {} would be ignored", p.display())));
    }
    #[cfg(not(feature = "ws"))]
    if let Command::Serve { ws: Some(addr), .. } = &cli.command {
        return Err(Failure::usage(format!("--ws {addr}: this build has no WebSocket transport (sm-server's `ws` feature); use --stdio")));
    }
    let settings = settings_of(cli)?;
    if let Command::Warm { action } = &cli.command {
        return warm_command(*action, &settings, io);
    }
    if let Command::History { value } = &cli.command {
        return history_command(*value, &settings, cli.global.json, io);
    }
    if let Command::Validity { value } = &cli.command {
        return validity_command(*value, &settings, cli.global.json, io);
    }
    let mut restore = None;
    if let (Command::Run { script, .. }, Some(project)) = (&cli.command, &settings.project) {
        restore = run_header_validity(script, project, &settings, connect, io)?.map(|prev| (project.clone(), prev));
    }
    let done = execute_rest(cli, &settings, connect, io, told);
    // A failed run leaves the project's validity as it was.
    if let (Err(_), Some((project, prev))) = (&done, restore) {
        let _ = warm::retire(&project);
        let _ = match sm_engine::set_project_validity(&project, prev) {
            Ok(_) => writeln!(io.stderr, "note: the run failed; validity put back to {}", prev.name()),
            Err(e) => writeln!(io.stderr, "warning: the run failed and validity could not be put back to {}: {e}", prev.name()),
        };
    }
    done
}

fn execute_rest(cli: &Cli, settings: &Settings, connect: &mut Connect<'_>, io: &mut Io<'_>, told: &mut together::Told) -> Res<()> {
    // Read `-` input before connecting: waiting on a slow stdin must never happen inside a warm
    // connection, whose server drops a silent client after `SMESH_WARM_READ_SECS`.
    let pre = preread(cli, io)?;
    let mut ep = connect(settings).map_err(Failure::local)?;
    let ep: &mut dyn Endpoint = &mut *ep;
    // `--seen`: what the command last saw travels with it (two-writers design 1.5).
    let mut checked;
    let seen = cli.global.seen.clone().or_else(|| std::env::var("SMESH_SEEN").ok().filter(|s| !s.is_empty()));
    let ep: &mut dyn Endpoint = match &seen {
        Some(s) => {
            let seen = if s == "empty" { Rev::Empty } else { Rev::Node(parse_hash(s)?) };
            checked = together::SeenEp::new(ep, seen, told);
            &mut checked
        }
        None => ep,
    };
    let mut opened = false;
    match (&cli.command, &settings.project) {
        (Command::New { dir, .. }, _) => {
            // `session.open{create:true}` would open an existing project and report it as created.
            if dir.join("project.toml").is_file() {
                return Err(Failure::local(format!("{} already holds a project; `new` does not reuse it", dir.display())));
            }
            call(ep, Request::Open { path: path_str(dir), create: true })?;
            opened = true;
        }
        (cmd, Some(dir)) => {
            // `run` builds a project from nothing (plan §4.3), so it may create the directory.
            let st = call(ep, Request::Open { path: path_str(dir), create: matches!(cmd, Command::Run { .. }) })?;
            opened = true;
            // Autosave is off under `batch_saves`, so the repairs `open` makes (rebaselined nodes,
            // a missing `.cache/HEAD` after a clone, a dropped redo stack, the reflog) are not on
            // disk yet. Persist them now, as `serve` does, so a read-only command leaves the same
            // project and reports the same `dirty` as before.
            if settings.batch_saves && st.get("dirty").and_then(Value::as_bool) == Some(true) {
                call(ep, Request::Save)?;
            }
        }
        _ => {}
    }
    let streams = matches!(cli.command, Command::Serve { .. } | Command::Mcp);
    if opened && cli.command.mutates_or_creates() && !streams {
        // Save before anything reaches stdout, so a failed save never leaves a result line
        // followed by an error object (`--json` is exactly one line).
        let mut buf = Vec::new();
        let done = {
            let mut inner = Io { stdin: &mut *io.stdin, stdout: &mut buf, stderr: &mut *io.stderr };
            dispatch(cli, ep, &mut inner, pre)
        };
        if let Err(f) = done {
            // With batched saves the ops that succeeded before the failure are still only in
            // memory: keep them, as per-op saves did. The command's own error is the one reported.
            if settings.batch_saves {
                let _ = call(ep, Request::Save);
            }
            return Err(f);
        }
        call(ep, Request::Save)?;
        let _ = io.stdout.write_all(&buf);
        return Ok(());
    }
    dispatch(cli, ep, io, pre)?;
    if opened && cli.command.mutates_or_creates() {
        call(ep, Request::Save)?;
    }
    Ok(())
}

/// `smesh history [path|process]`: the setting is in `project.toml`, and changing it writes to the
/// project, so it works on a closed project (a warm server is told to retire first).
fn history_command(value: Option<HistoryArg>, settings: &Settings, json: bool, io: &mut Io<'_>) -> Res<()> {
    let Some(project) = &settings.project else {
        return Err(Failure::usage("`history` needs a project: pass -p DIR or run inside one"));
    };
    let name = |h: sm_engine::History| h.name();
    let (now, was) = match value {
        None => (sm_engine::project_history(project).map_err(|e| Failure::rpc(engine_error(e)))?, None),
        Some(v) => {
            let to = match v {
                HistoryArg::Path => sm_engine::History::Path,
                HistoryArg::Process => sm_engine::History::Process,
            };
            warm::retire(project).map_err(Failure::local)?;
            let prev = sm_engine::set_project_history(project, to).map_err(|e| Failure::rpc(engine_error(e)))?;
            (to, Some(prev))
        }
    };
    if json {
        let mut v = serde_json::json!({ "history": name(now) });
        if let Some(p) = was {
            v["previous"] = serde_json::json!(name(p));
        }
        let _ = writeln!(io.stdout, "{v}");
    } else {
        match was {
            Some(p) if p != now => {
                let _ = writeln!(io.stdout, "history: {} (was {})", name(now), name(p));
            }
            _ => {
                let _ = writeln!(io.stdout, "history: {}", name(now));
            }
        }
    }
    Ok(())
}

/// `smesh run`: a script names the validity of its source in its header (`sm_engine::script::header_validity`; every
/// export writes it, `flat` too); the project the script runs on takes that setting first, so the replay's `mesh.validate`
/// judges as the source did. A project that does not exist yet is created here with the header's setting. A script with
/// no such line (written by hand) leaves the project's setting as it is; so does a line with an unknown value, with a
/// note on stderr. Returns the setting to put back if the run fails (`None` when nothing changed).
fn run_header_validity(
    script: &Path,
    project: &Path,
    settings: &Settings,
    connect: &mut Connect<'_>,
    io: &mut Io<'_>,
) -> Res<Option<sm_engine::Validity>> {
    use sm_engine::script::{HeaderValidity, header_validity};
    let want = match std::fs::read_to_string(script).map(|t| header_validity(&t)) {
        Ok(HeaderValidity::Named(v)) => v,
        Ok(HeaderValidity::Unknown(value)) => {
            let _ = writeln!(
                io.stderr,
                "note: the script's header names validity {value:?}, which is not flat or sound; the setting is left as it is"
            );
            return Ok(None);
        }
        Ok(HeaderValidity::Absent) | Err(_) => return Ok(None),
    };
    if !project.join("project.toml").is_file() {
        if want == sm_engine::Validity::Flat {
            return Ok(None);
        }
        // Create the project through a short connection (it names the project as `run` would), then set it.
        {
            let mut ep = connect(settings).map_err(Failure::local)?;
            call(&mut *ep, Request::Open { path: path_str(project), create: true })?;
            call(&mut *ep, Request::Save)?;
        }
        warm::retire(project).map_err(Failure::local)?;
        sm_engine::set_project_validity(project, want).map_err(|e| Failure::rpc(engine_error(e)))?;
        let _ = writeln!(io.stderr, "note: validity set to {} for the new project, as the script's header names", want.name());
        return Ok(Some(sm_engine::Validity::Flat));
    }
    let have = sm_engine::project_validity(project).map_err(|e| Failure::rpc(engine_error(e)))?;
    if have == want {
        return Ok(None);
    }
    warm::retire(project).map_err(Failure::local)?;
    sm_engine::set_project_validity(project, want).map_err(|e| Failure::rpc(engine_error(e)))?;
    let _ = writeln!(io.stderr, "note: validity set to {} (was {}), as the script's header names", want.name(), have.name());
    Ok(Some(have))
}

/// `smesh validity [flat|sound]`: the setting is in `project.toml`; like `history` it works on a
/// closed project (a warm server is told to retire first).
fn validity_command(value: Option<ValidityArg>, settings: &Settings, json: bool, io: &mut Io<'_>) -> Res<()> {
    let Some(project) = &settings.project else {
        return Err(Failure::usage("`validity` needs a project: pass -p DIR or run inside one"));
    };
    let (now, was) = match value {
        None => (sm_engine::project_validity(project).map_err(|e| Failure::rpc(engine_error(e)))?, None),
        Some(v) => {
            let to = match v {
                ValidityArg::Flat => sm_engine::Validity::Flat,
                ValidityArg::Sound => sm_engine::Validity::Sound,
            };
            warm::retire(project).map_err(Failure::local)?;
            let prev = sm_engine::set_project_validity(project, to).map_err(|e| Failure::rpc(engine_error(e)))?;
            (to, Some(prev))
        }
    };
    if json {
        let mut v = serde_json::json!({ "validity": now.name() });
        if let Some(p) = was {
            v["previous"] = serde_json::json!(p.name());
        }
        let _ = writeln!(io.stdout, "{v}");
    } else {
        match was {
            Some(p) if p != now => {
                let _ = writeln!(io.stdout, "validity: {} (was {})", now.name(), p.name());
            }
            _ => {
                let _ = writeln!(io.stdout, "validity: {}", now.name());
            }
        }
    }
    Ok(())
}

/// `smesh warm stop|status|serve`.
fn warm_command(action: WarmAction, settings: &Settings, io: &mut Io<'_>) -> Res<()> {
    let Some(project) = &settings.project else {
        return Err(Failure::usage("`warm` needs a project: pass -p DIR or run inside one"));
    };
    match action {
        WarmAction::Stop => {
            warm::retire(project).map_err(Failure::local)?;
            let _ = writeln!(io.stdout, "{}", warm::status(project));
            Ok(())
        }
        WarmAction::Status => {
            let _ = writeln!(io.stdout, "{}", warm::status(project));
            Ok(())
        }
        WarmAction::Serve => warm::serve(settings).map_err(Failure::local),
    }
}

impl Command {
    fn mutates_or_creates(&self) -> bool {
        self.mutates() || matches!(self, Command::New { .. })
    }
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn call(ep: &mut dyn Endpoint, req: Request) -> Res<Value> {
    ep.call(req).map_err(Failure::rpc)
}

fn typed<T: serde::de::DeserializeOwned>(v: Value, what: &str) -> Res<T> {
    serde_json::from_value(v).map_err(|e| Failure::local(format!("malformed `{what}` reply: {e}")))
}

/// `empty`, a 64-hex node hash, or a branch name.
pub(crate) fn parse_rev(s: &str) -> Res<Rev> {
    if s == "empty" {
        return Ok(Rev::Empty);
    }
    if s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return parse_hash(s).map(Rev::Node);
    }
    Ok(Rev::Ref(s.to_owned()))
}

fn parse_hash(s: &str) -> Res<Hash256> {
    s.parse::<Hash256>().map_err(|_| Failure::usage(format!("`{s}` is not a 64-digit lowercase hex node hash")))
}

fn parse_mesh(m: Option<&str>) -> Res<Option<EntityId>> {
    m.map(|m| m.parse::<EntityId>().map_err(|e| Failure::usage(format!("--mesh `{m}`: {e}")))).transpose()
}

/// One `Request::Query` whose input is `{mesh?, ...extra}`.
fn mesh_query(ep: &mut dyn Endpoint, name: &str, mesh: Option<EntityId>, extra: Vec<(&str, Value)>) -> Res<Value> {
    let mut input = serde_json::Map::new();
    if let Some(m) = mesh {
        input.insert("mesh".to_owned(), Value::String(m.to_string()));
    }
    for (k, v) in extra {
        input.insert(k.to_owned(), v);
    }
    call(ep, Request::Query { name: name.to_owned(), input: Value::Object(input), at: None })
}

/// Stage a file through `session.stage` (a script line, so any endpoint can do it): `{sha256, bytes}`.
fn stage_file(ep: &mut dyn Endpoint, file: &Path) -> Res<Value> {
    let full = std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf());
    let quoted = lang_string(&path_str(&full))?;
    let v = call(ep, Request::ScriptRun { text: format!("session.stage({quoted})\n"), path: None, includes: BTreeMap::new() })?;
    v["events"]
        .as_array()
        .and_then(|e| e.iter().find(|e| e["event"] == "session"))
        .map(|e| e["result"].clone())
        .filter(|r| r["sha256"].is_string())
        .ok_or_else(|| Failure::local("malformed `session.stage` reply"))
}

/// A path as a command-language string literal.
fn lang_string(s: &str) -> Res<String> {
    if s.chars().any(char::is_control) {
        return Err(Failure::usage("file name contains a control character"));
    }
    serde_json::to_string(s).map_err(|e| Failure::local(e.to_string()))
}

fn json_arg(s: &str, io: &mut Io<'_>) -> Res<Value> {
    let text = if s == "-" {
        let mut t = String::new();
        io.stdin.read_to_string(&mut t).map_err(|e| Failure::local(format!("reading stdin: {e}")))?;
        t
    } else {
        s.to_owned()
    };
    serde_json::from_str(&text).map_err(|e| Failure::usage(format!("params are not valid JSON: {e}")))
}

/// The command's JSON argument, parsed before any connection exists (`None`: it has none).
fn preread(cli: &Cli, io: &mut Io<'_>) -> Res<Option<Value>> {
    match &cli.command {
        Command::Apply { params, .. } => json_arg(params, io).map(Some),
        Command::Query { input: Some(s), .. } => json_arg(s, io).map(Some),
        _ => Ok(None),
    }
}

fn dispatch(cli: &Cli, ep: &mut dyn Endpoint, io: &mut Io<'_>, pre: Option<Value>) -> Res<()> {
    let json = cli.global.json;
    match &cli.command {
        Command::New { dir, .. } => {
            let v = call(ep, Request::Status)?;
            render::status(
                io,
                json,
                &typed::<StatusResult>(v.clone(), "timeline.status")?,
                &v,
                Some(&format!("created project {}", dir.display())),
            )
        }
        Command::Run { script, print_hash } => {
            let text =
                std::fs::read_to_string(script).map_err(|e| Failure::usage(format!("cannot read script {}: {e}", script.display())))?;
            let includes = includes_of(script, &text);
            let req = Request::ScriptRun { text, path: Some(path_str(script)), includes };
            let v = call(ep, req)?;
            let r: ScriptResult = typed(v.clone(), "script.run")?;
            render::script(io, json, &r, &v, *print_hash);
            Ok(())
        }
        Command::Record { forks, check, verify, raw, output } => {
            let req = Request::ScriptRecord {
                forks: if forks == "refs" { RecordForks::Refs } else { RecordForks::Head },
                check: match check.as_str() {
                    "none" => RecordCheck::None,
                    "every" => RecordCheck::Every,
                    _ => RecordCheck::Tips,
                },
                verify: *verify,
                raw: *raw,
            };
            let v = call(ep, req)?;
            let r: ScriptRecordResult = typed(v.clone(), "script.record")?;
            if let Some(path) = output {
                std::fs::write(path, &r.text).map_err(|e| Failure::local(format!("cannot write {}: {e}", path.display())))?;
            }
            render::record(io, json, &r, &v, output.as_deref());
            if r.verified == Some(false) {
                return Err(Failure {
                    exit: 1,
                    err: RpcError::new(INTERNAL_ERROR, "record-unverified", "replaying the recorded script did not reproduce the hashes"),
                    quiet: json,
                });
            }
            Ok(())
        }
        Command::Script { view, branch, check, verify, output } => {
            let req = Request::Script {
                view: match view {
                    ViewArg::Path => ScriptView::Path,
                    ViewArg::Journal => ScriptView::Journal,
                },
                branch: branch.clone(),
                check: match check.as_str() {
                    "none" => RecordCheck::None,
                    "every" => RecordCheck::Every,
                    _ => RecordCheck::Tips,
                },
                verify: *verify,
            };
            let v = call(ep, req)?;
            let r: SessionScriptResult = typed(v.clone(), "session.script")?;
            if let Some(path) = output {
                std::fs::write(path, &r.text).map_err(|e| Failure::local(format!("cannot write {}: {e}", path.display())))?;
            }
            render::script_export(io, json, &r, &v, output.as_deref());
            if r.verified == Some(false) {
                return Err(Failure {
                    exit: 1,
                    err: RpcError::new(INTERNAL_ERROR, "script-unverified", "replaying the script did not reproduce the states"),
                    quiet: json,
                });
            }
            Ok(())
        }
        Command::Apply { op, payload_version, .. } => {
            let params = pre.unwrap_or(Value::Null);
            if !params.is_object() {
                return Err(Failure::usage("params must be a JSON object"));
            }
            let v = call(ep, Request::Apply { op: op.clone(), params, version: *payload_version })?;
            let r: ApplyResult = typed(v.clone(), "apply")?;
            render::apply(io, json, op, &r, &v);
            Ok(())
        }
        Command::Query { name, at, .. } => {
            let input = pre.unwrap_or(Value::Null);
            let at = at.as_deref().map(parse_rev).transpose()?;
            let v = call(ep, Request::Query { name: name.clone(), input, at })?;
            render::value(io, json, &v);
            Ok(())
        }
        Command::Log { limit, from } => {
            let from = from.as_deref().map(parse_hash).transpose()?;
            let st = call(ep, Request::Status)?;
            let status: StatusResult = typed(st.clone(), "timeline.status")?;
            let log = call(ep, Request::Log { from, limit: *limit })?;
            render::log(io, json, &status, &st, &log)
        }
        Command::Status => {
            let v = call(ep, Request::Status)?;
            render::status(io, json, &typed::<StatusResult>(v.clone(), "timeline.status")?, &v, None)
        }
        Command::Hash { at, layers } => {
            let at = at.as_deref().map(parse_rev).transpose()?;
            let v = call(ep, Request::Hash { at })?;
            let r: HashResult = typed(v.clone(), "session.hash")?;
            render::hash(io, json, &r, &v, *layers);
            Ok(())
        }
        Command::Checkout { rev } => {
            let rev = parse_rev(rev)?;
            let v = call(ep, Request::Checkout { rev })?;
            render::status(io, json, &typed::<StatusResult>(v.clone(), "timeline.checkout")?, &v, None)
        }
        Command::Fork { name, at } => {
            let at = at.as_deref().map(parse_hash).transpose()?;
            let v = call(ep, Request::Branch { name: name.clone(), at })?;
            render::status(io, json, &typed::<StatusResult>(v.clone(), "timeline.branch")?, &v, None)
        }
        Command::Adopt { branch, into } => {
            let v = call(ep, Request::Adopt { branch: branch.clone(), into: into.clone() })?;
            render::status(io, json, &typed::<StatusResult>(v.clone(), "timeline.adopt")?, &v, None)
        }
        Command::Branch { delete } => {
            let v = call(ep, Request::Delete { name: delete.clone() })?;
            render::status(io, json, &typed::<StatusResult>(v.clone(), "timeline.delete")?, &v, None)
        }
        Command::Undo => {
            let v = call(ep, Request::Undo)?;
            if !json {
                render::undid(io, &v);
            }
            render::status(io, json, &typed::<StatusResult>(v.clone(), "timeline.undo")?, &v, None)
        }
        Command::Redo => {
            let v = call(ep, Request::Redo)?;
            render::status(io, json, &typed::<StatusResult>(v.clone(), "timeline.redo")?, &v, None)
        }
        Command::Export {
            file,
            mesh,
            format,
            provenance,
            no_split_small_determinant,
            split_warped_faces,
            empty_patch,
            wedge_patch,
            option,
            source,
            regions,
        } => {
            let format = match format {
                Some(Format::Smsh) => ExportFormat::Smsh,
                Some(Format::Vtu) => ExportFormat::Vtu,
                Some(Format::Exodus) => ExportFormat::Exodus,
                Some(Format::Openfoam) => ExportFormat::Openfoam,
                Some(Format::Dagmc) => ExportFormat::Dagmc,
                Some(Format::Gmsh) => ExportFormat::Gmsh,
                Some(Format::Smrt) => ExportFormat::Smrt,
                Some(Format::Fluent) => ExportFormat::Fluent,
                Some(Format::Cgns) => ExportFormat::Cgns,
                Some(Format::Abaqus) => ExportFormat::Abaqus,
                None => match file.extension().and_then(|e| e.to_str()).and_then(ExportFormat::from_extension) {
                    Some(f) => f,
                    None => {
                        return Err(Failure::usage(format!(
                            "cannot infer the export format of {}; use a .smsh, .vtu, .exo (.e .g .exodus), .h5m, .msh (Gmsh), .smrt, .cgns or .inp name or pass --format (openfoam and fluent always need it)",
                            file.display()
                        )));
                    }
                },
            };
            let mesh = parse_mesh(mesh.as_deref())?;
            let mut options = parse_options(option)?;
            if !regions.is_empty() {
                let opts = options.get_or_insert_with(|| Value::Object(Default::default()));
                if let Value::Object(map) = opts {
                    if map.contains_key("regions") {
                        return Err(Failure::usage("--regions and --option regions=... both given"));
                    }
                    map.insert("regions".to_owned(), serde_json::json!({ "split": regions }));
                } else {
                    return Err(Failure::usage("--regions needs --option values given as KEY=VALUE pairs"));
                }
            }
            let req = Request::Export {
                path: Some(path_str(file)),
                format: Some(format),
                mesh,
                provenance: *provenance,
                inline: false,
                options,
                split_small_determinant: no_split_small_determinant.then_some(false),
                empty_patches: empty_patch.clone(),
                wedge_patches: wedge_patch.clone(),
                split_warped_faces: *split_warped_faces,
                source: match source {
                    Some(SourceArg::Model) => ExportSource::Model,
                    Some(SourceArg::Mesh) | None => ExportSource::Mesh,
                },
            };
            let v = call(ep, req)?;
            let r: ExportResult = typed(v.clone(), "session.export")?;
            render::export(io, json, &r, &v);
            Ok(())
        }
        Command::Stage { file } => {
            let staged = stage_file(ep, file)?;
            render::staged(io, json, file, &staged);
            Ok(())
        }
        Command::ImportOpenmc { geometry, materials, overlap, max_cells, no_reuse_lattices, align_seams, no_align_seams } => {
            let by_hash = |ep: &mut dyn Endpoint, f: &Path| -> Res<Value> {
                let r = stage_file(ep, f)?;
                Ok(serde_json::json!({ "sha256": r["sha256"] }))
            };
            let mut params = serde_json::Map::new();
            params.insert("geometry".to_owned(), by_hash(ep, geometry)?);
            if let Some(m) = materials {
                params.insert("materials".to_owned(), by_hash(ep, m)?);
            }
            let mut opts = serde_json::Map::new();
            if let Some(o) = overlap {
                opts.insert("overlap".to_owned(), Value::from(o.name()));
            }
            if let Some(n) = max_cells {
                opts.insert("max_cells".to_owned(), Value::from(*n));
            }
            if *no_reuse_lattices {
                opts.insert("reuse_lattices".to_owned(), Value::Bool(false));
            }
            if *align_seams {
                opts.insert("align_seams".to_owned(), Value::Bool(true));
            }
            if *no_align_seams {
                opts.insert("align_seams".to_owned(), Value::Bool(false));
            }
            if !opts.is_empty() {
                params.insert("options".to_owned(), Value::Object(opts));
            }
            let op = "model.import_openmc";
            let v = call(ep, Request::Apply { op: op.to_owned(), params: Value::Object(params), version: None })?;
            let r: ApplyResult = typed(v.clone(), "apply")?;
            render::apply(io, json, op, &r, &v);
            Ok(())
        }
        Command::Validate { mesh, criterion } => {
            let extra = criterion.iter().map(|c| ("criterion", Value::from(c.name()))).collect();
            let v = mesh_query(ep, "mesh.validate", parse_mesh(mesh.as_deref())?, extra)?;
            render::validate(io, json, &v);
            if v["valid"] == Value::Bool(false) {
                return Err(Failure::reported());
            }
            Ok(())
        }
        Command::Quality { mesh, profile, worst } => {
            let mut extra = Vec::new();
            if let Some(p) = profile {
                extra.push(("profile", Value::from(p.name())));
            }
            if let Some(w) = worst {
                extra.push(("worst_n", Value::from(*w)));
            }
            let v = mesh_query(ep, "mesh.quality", parse_mesh(mesh.as_deref())?, extra)?;
            render::quality(io, json, &v);
            Ok(())
        }
        Command::Serve { stdio: _, ws } => match ws {
            None => serve_stdio(ep, io),
            #[cfg(feature = "ws")]
            Some(addr) => serve_ws(ep, addr, io),
            #[cfg(not(feature = "ws"))]
            Some(_) => unreachable!("rejected in execute"),
        },
        Command::Mcp => sm_mcp::run_stdio(ep, &mut *io.stdin, &mut *io.stdout).map_err(|e| Failure::local(format!("mcp: {e}"))),
        Command::Warm { .. } | Command::History { .. } | Command::Validity { .. } => unreachable!("handled in execute"),
        Command::Help { op } => {
            let v = call(ep, Request::Catalog)?;
            let cat = typed(v.clone(), "catalog")?;
            help::show(io, json, &cat, &v, op.as_deref())
        }
    }
}

/// Serve the viewer and WebSocket clients on `addr` until the process is stopped: one session shared by every
/// connection, static files on plain `GET`.
#[cfg(feature = "ws")]
fn serve_ws(ep: &mut dyn Endpoint, addr: &str, io: &mut Io<'_>) -> Res<()> {
    let listener = std::net::TcpListener::bind(addr).map_err(|e| Failure::local(format!("cannot listen on {addr}: {e}")))?;
    if let Ok(bound) = listener.local_addr() {
        let _ = writeln!(io.stderr, "smesh: serving the viewer and WebSocket at http://{bound}/");
    }
    sm_server::serve_http_ws_listener(ep, &listener, None, |e| eprintln!("smesh: connection ended: {e}"))
        .map_err(|e| Failure::local(format!("serve: {e}")))
}

/// JSON-RPC lines in, one reply line per request line out, until EOF. All protocol work is
/// `Endpoint::handle_text`.
fn serve_stdio(ep: &mut dyn Endpoint, io: &mut Io<'_>) -> Res<()> {
    let mut line = String::new();
    loop {
        line.clear();
        let n = io.stdin.read_line(&mut line).map_err(|e| Failure::local(format!("reading stdin: {e}")))?;
        if n == 0 {
            return Ok(());
        }
        if line.trim().is_empty() {
            continue;
        }
        let resp = ep.handle_text(line.trim_end());
        let text = serde_json::to_string(&resp).map_err(|e| Failure::local(e.to_string()))?;
        writeln!(io.stdout, "{text}").and_then(|()| io.stdout.flush()).map_err(|e| Failure::local(format!("writing stdout: {e}")))?;
    }
}

/// The files a script pulls in with `include "path"`, read from disk next to the script so that
/// an in-memory session can resolve them (a project session also finds them in its directory).
/// Keys are the paths as written, and every include (nested ones too) is resolved against the
/// top script's directory, not the including file's: the server looks an include up by the key as
/// written, so one key must name one file (LANGUAGE.md §4.5 does not say otherwise). Unreadable files are left out: the server reports them with
/// the language's own diagnostic. Depth is capped at the language's include limit.
fn includes_of(script: &Path, text: &str) -> BTreeMap<String, String> {
    fn scan(dir: &Path, text: &str, depth: usize, out: &mut BTreeMap<String, String>) {
        if depth > 16 {
            return;
        }
        for line in text.lines() {
            let Some(rest) = line.trim_start().strip_prefix("include") else {
                continue;
            };
            let Some(rest) = rest.trim_start().strip_prefix('"') else {
                continue;
            };
            let Some((name, _)) = rest.split_once('"') else {
                continue;
            };
            if out.contains_key(name) {
                continue;
            }
            if let Ok(body) = std::fs::read_to_string(dir.join(name)) {
                out.insert(name.to_owned(), body.clone());
                scan(dir, &body, depth + 1, out);
            }
        }
    }
    let dir = script.parent().unwrap_or_else(|| Path::new("."));
    let mut out = BTreeMap::new();
    scan(dir, text, 0, &mut out);
    out
}

/// `--option KEY=VALUE` flags as the `options` object of `session.export`: the value is parsed as
/// JSON when it is valid JSON, else taken as a string. None when there are no flags.
fn parse_options(items: &[String]) -> Result<Option<Value>, Failure> {
    if items.is_empty() {
        return Ok(None);
    }
    let mut map = serde_json::Map::new();
    for item in items {
        let Some((k, v)) = item.split_once('=').filter(|(k, _)| !k.is_empty()) else {
            return Err(Failure::usage(format!("--option expects KEY=VALUE, got `{item}`")));
        };
        let value = serde_json::from_str(v).unwrap_or_else(|_| Value::String(v.to_owned()));
        if map.insert(k.to_owned(), value).is_some() {
            return Err(Failure::usage(format!("--option `{k}` given twice")));
        }
    }
    Ok(Some(Value::Object(map)))
}
