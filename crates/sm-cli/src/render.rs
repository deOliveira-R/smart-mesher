//! Output: `--json` prints the server's value verbatim; the human forms are short and stable.

use serde_json::Value;
use sm_protocol::{ApplyResult, ExportResult, HashResult, ScriptRecordResult, ScriptResult, SessionScriptResult, StatusResult};

use crate::{Failure, Io, Res};

fn line(io: &mut Io<'_>, text: &str) {
    // A closed pipe (`smesh log | head`) is not an error worth reporting.
    let _ = writeln!(io.stdout, "{text}");
}

fn compact(v: &Value) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

pub(crate) fn failure(io: &mut Io<'_>, json: bool, f: &Failure) {
    if json {
        let v = serde_json::json!({ "error": f.err });
        line(io, &compact(&v));
        return;
    }
    // A script rolled back on a shared mesh: say first that nothing of it was kept.
    if let Some(note) = f.err.data.get("rolled_back_note").and_then(Value::as_str) {
        let _ = writeln!(io.stderr, "{note}");
    }
    let _ = writeln!(io.stderr, "error[{}]: {}", f.err.kind, f.err.message);
    if !f.err.data.is_null() {
        let pretty = serde_json::to_string_pretty(&f.err.data).unwrap_or_default();
        let _ = writeln!(io.stderr, "{pretty}");
    }
    if f.exit == 2 {
        let _ = writeln!(io.stderr, "try `smesh --help`");
    }
}

/// A generic JSON value (query results).
pub(crate) fn value(io: &mut Io<'_>, json: bool, v: &Value) {
    if json {
        line(io, &compact(v));
    } else {
        line(io, &serde_json::to_string_pretty(v).unwrap_or_default());
    }
}

pub(crate) fn script(io: &mut Io<'_>, json: bool, r: &ScriptResult, raw: &Value, print_hash: bool) {
    if json {
        line(io, &compact(raw));
        return;
    }
    if !r.output.is_empty() {
        let _ = write!(io.stdout, "{}", r.output);
        if !r.output.ends_with('\n') {
            let _ = writeln!(io.stdout);
        }
    }
    let has_diag = match &r.diagnostics {
        Value::Null => false,
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
        _ => true,
    };
    if has_diag {
        let _ = writeln!(io.stderr, "diagnostics: {}", compact(&r.diagnostics));
    }
    // Per-op diagnostics (for example a `mesh.auto_tet` fallback), in script order.
    for e in &r.events {
        if matches!(e["event"].as_str(), Some("op" | "batch")) {
            for d in e["delta"]["diagnostics"].as_array().into_iter().flatten() {
                diagnostic(io, d);
            }
        }
    }
    if print_hash {
        line(io, &r.state.to_string());
    }
}

pub(crate) fn apply(io: &mut Io<'_>, json: bool, op: &str, r: &ApplyResult, raw: &Value) {
    if json {
        line(io, &compact(raw));
        return;
    }
    line(io, &format!("{op}: node {} state {}", r.node, r.state));
    for (role, ids) in &r.delta.outputs {
        let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
        line(io, &format!("  {role}: {}", ids.join(" ")));
    }
    for d in &r.delta.diagnostics {
        diagnostic(io, &serde_json::to_value(d).unwrap_or_default());
    }
}

/// One diagnostic as `severity: code: message` on stderr (shared by `apply` and `script`).
fn diagnostic(io: &mut Io<'_>, v: &Value) {
    let _ = writeln!(
        io.stderr,
        "{}: {}: {}",
        v["severity"].as_str().unwrap_or("note"),
        v["code"].as_str().unwrap_or(""),
        v["message"].as_str().unwrap_or("")
    );
}

pub(crate) fn hash(io: &mut Io<'_>, json: bool, r: &HashResult, raw: &Value, layers: bool) {
    if json {
        line(io, &compact(raw));
        return;
    }
    line(io, &r.state.to_string());
    if layers {
        for (name, h) in &r.layers {
            line(io, &format!("  {name}: {h}"));
        }
    }
}

pub(crate) fn record(io: &mut Io<'_>, json: bool, r: &ScriptRecordResult, raw: &Value, output: Option<&std::path::Path>) {
    if json {
        line(io, &compact(raw));
        return;
    }
    for n in &r.notes {
        let _ = writeln!(io.stderr, "note: {n}");
    }
    match output {
        Some(p) => line(io, &format!("wrote {} ({} nodes, {} statements)", p.display(), r.nodes, r.statements)),
        None => {
            let _ = write!(io.stdout, "{}", r.text);
        }
    }
    if let Some(ok) = r.verified {
        let _ = writeln!(io.stderr, "verify: {}", if ok { "replay reproduces the hashes" } else { "REPLAY DIFFERS" });
    }
}

pub(crate) fn script_export(io: &mut Io<'_>, json: bool, r: &SessionScriptResult, raw: &Value, output: Option<&std::path::Path>) {
    if json {
        line(io, &compact(raw));
        return;
    }
    for n in &r.notes {
        let _ = writeln!(io.stderr, "note: {n}");
    }
    if !r.complete {
        let _ = writeln!(io.stderr, "warning: the script leaves out steps it cannot express; a replay differs there");
    }
    match output {
        Some(p) => line(io, &format!("wrote {} ({} view, {} nodes, {} statements)", p.display(), r.view, r.nodes, r.statements)),
        None => {
            let _ = write!(io.stdout, "{}", r.text);
        }
    }
    if let Some(ok) = r.verified {
        let _ = writeln!(io.stderr, "verify: {}", if ok { "replay reproduces the states" } else { "REPLAY DIFFERS" });
    }
}

/// Export notes on stderr (stdout is unchanged): every note in text mode, warnings only with
/// `--json`, so `smesh export --json | jq` still shows what the user should act on.
fn export_notes(io: &mut Io<'_>, json: bool, r: &ExportResult) {
    for n in &r.notes {
        if n.is_warning() {
            let _ = writeln!(io.stderr, "warning: {}: {}", n.code, n.detail);
        } else if !json {
            let _ = writeln!(io.stderr, "note: {}: {} (x{})", n.code, n.detail, n.count);
        }
    }
}

pub(crate) fn export(io: &mut Io<'_>, json: bool, r: &ExportResult, raw: &Value) {
    export_notes(io, json, r);
    if json {
        line(io, &compact(raw));
        return;
    }
    let path = r.path.as_deref().unwrap_or("<inline>");
    if r.files.is_empty() {
        line(io, &format!("wrote {path} ({} bytes, sha256 {})", r.bytes, r.sha256));
        return;
    }
    line(io, &format!("wrote {path} ({} files)", r.files.len()));
    for f in &r.files {
        line(io, &format!("  {} ({} bytes, sha256 {})", f.name, f.bytes, f.sha256));
    }
}

pub(crate) fn staged(io: &mut Io<'_>, json: bool, file: &std::path::Path, r: &Value) {
    if json {
        line(io, &compact(r));
        return;
    }
    line(io, &format!("staged {} ({} bytes, sha256 {})", file.display(), r["bytes"], text(&r["sha256"])));
}

/// A scalar as text, or `-` when absent or null.
fn text(v: &Value) -> String {
    match v {
        Value::Null => "-".to_owned(),
        Value::String(t) => t.clone(),
        o => compact(o),
    }
}

fn ids(v: &Value) -> String {
    match v.as_array() {
        Some(a) if !a.is_empty() => a.iter().map(text).collect::<Vec<_>>().join(","),
        _ => "-".to_owned(),
    }
}

fn point(v: &Value) -> String {
    match v.as_array() {
        Some(a) if a.len() == 3 => {
            let c: Vec<String> = a.iter().map(num).collect();
            format!("({})", c.join(", "))
        }
        _ => "-".to_owned(),
    }
}

fn num(v: &Value) -> String {
    v.as_f64().map_or_else(|| "-".to_owned(), |x| format!("{x:.6e}"))
}

/// A mesh entity `{id, index}`: its id, else the dense index.
fn entity(v: &Value) -> String {
    match v {
        Value::Null => "-".to_owned(),
        e => match e["id"].as_str() {
            Some(id) => id.to_owned(),
            None => format!("#{}", e["index"]),
        },
    }
}

pub(crate) fn validate(io: &mut Io<'_>, json: bool, v: &Value) {
    if json {
        line(io, &compact(v));
        return;
    }
    let valid = v["valid"].as_bool().unwrap_or(false);
    let cut = if v["truncated"] == Value::Bool(true) { ", list truncated" } else { "" };
    // The JSON omits `criterion` under flat and `information` at 0; the text always names them.
    let criterion = v["criterion"].as_str().unwrap_or("flat");
    let info = v["information"].as_u64().unwrap_or(0);
    line(
        io,
        &format!(
            "{}: {} ({} violations{cut}); criterion {criterion}, {info} information",
            text(&v["mesh"]),
            if valid { "valid" } else { "INVALID" },
            v["total"],
        ),
    );
    if v["geometry_checked"] == Value::Bool(false) {
        line(io, &format!("  geometry not checked: {}", text(&v["geometry_skipped_reason"])));
    }
    for x in v["violations"].as_array().into_iter().flatten() {
        line(
            io,
            &format!(
                "  {} {} entity={} owner={} near={} at={}",
                text(&x["severity"]),
                text(&x["code"]),
                entity(&x["entity"]),
                text(&x["owner"]),
                ids(&x["near"]),
                point(&x["location"])
            ),
        );
        if let Some(d) = x["detail"].as_str().filter(|d| !d.is_empty()) {
            line(io, &format!("      {d}"));
        }
    }
}

pub(crate) fn quality(io: &mut Io<'_>, json: bool, v: &Value) {
    if json {
        line(io, &compact(v));
        return;
    }
    line(
        io,
        &format!(
            "{}: verdict {} (profile {}, {} cells, dim {})",
            text(&v["mesh"]),
            text(&v["verdict"]),
            text(&v["profile"]),
            v["cells"],
            v["dim"]
        ),
    );
    let va = &v["validity"];
    line(io, &format!("  validity: {} valid, {} degenerate, {} inverted", va["n_valid"], va["n_degenerate"], va["n_inverted"]));
    for m in v["metrics"].as_array().into_iter().flatten() {
        let sm = &m["summary"];
        line(
            io,
            &format!(
                "  {} [{}]: min {} max {} mean {} n_warn {} n_fail {}",
                text(&m["metric"]),
                text(&m["entity"]),
                num(&sm["min"]),
                num(&sm["max"]),
                num(&sm["mean"]),
                m["n_warn"],
                m["n_fail"]
            ),
        );
        for w in m["worst"].as_array().into_iter().flatten() {
            line(
                io,
                &format!(
                    "      worst {} = {} grade={} owner={} at={}",
                    entity(&w["entity"]),
                    num(&w["value"]),
                    text(&w["grade"]),
                    text(&w["owner"]),
                    point(&w["location"])
                ),
            );
        }
    }
    for k in v["skipped"].as_array().into_iter().flatten() {
        line(io, &format!("  skipped: {}", compact(k)));
    }
    let sug = v["suggestions"].as_array().cloned().unwrap_or_default();
    if !sug.is_empty() {
        line(io, "  suggestions:");
    }
    for x in &sug {
        let avail = if x["available"] == Value::Bool(true) { "available" } else { "unavailable" };
        let op = x["op"].as_str().map_or(String::new(), |o| format!(" op={o}"));
        line(
            io,
            &format!(
                "    {} {} ({avail}{op}) targets={}: {}",
                text(&x["severity"]),
                text(&x["kind"]),
                ids(&x["targets"]),
                text(&x["reason"])
            ),
        );
    }
}

fn head_text(raw: &Value) -> String {
    match &raw["head"] {
        Value::String(s) => s.clone(),
        h => match (h.get("ref").and_then(Value::as_str), h.get("node").and_then(Value::as_str)) {
            (Some(r), _) => r.to_owned(),
            (_, Some(n)) => format!("detached {n}"),
            _ => compact(h),
        },
    }
}

fn status_lines(s: &StatusResult, raw: &Value) -> Vec<String> {
    let pos = s.position.map_or_else(|| "-".to_owned(), |p| p.to_string());
    let mut v = vec![
        format!("head:     {}", head_text(raw)),
        format!("node:     {pos} (depth {})", s.depth),
        format!("state:    {}", s.state),
        format!("nodes:    {}   redo: {}   dirty: {}", s.nodes, s.redo, s.dirty),
    ];
    if let Some(p) = &s.project {
        v.push(format!("project:  {p}"));
    }
    for (name, tip) in &s.branches {
        v.push(format!("branch:   {name} {tip}"));
    }
    v
}

pub(crate) fn status(io: &mut Io<'_>, json: bool, s: &StatusResult, raw: &Value, note: Option<&str>) -> Res<()> {
    if json {
        line(io, &compact(raw));
        return Ok(());
    }
    if let Some(n) = note {
        line(io, n);
    }
    for l in status_lines(s, raw) {
        line(io, &l);
    }
    Ok(())
}

/// `log`: nodes newest first, each tagged with the branches that point at it. The JSON form is
/// one object `{head, position, branches, nodes}` because the protocol's `timeline.log` returns
/// the nodes only.
pub(crate) fn log(io: &mut Io<'_>, json: bool, s: &StatusResult, status_raw: &Value, nodes: &Value) -> Res<()> {
    if json {
        let v = serde_json::json!({
            "head": status_raw["head"],
            "position": status_raw["position"],
            "branches": status_raw["branches"],
            "nodes": nodes,
        });
        line(io, &compact(&v));
        return Ok(());
    }
    line(io, &format!("HEAD {}", head_text(status_raw)));
    let empty = Vec::new();
    for n in nodes.as_array().unwrap_or(&empty) {
        let hash = n["node"].as_str().unwrap_or("?");
        let tags: Vec<&str> = s.branches.iter().filter(|(_, tip)| tip.to_string() == hash).map(|(b, _)| b.as_str()).collect();
        let tag = if tags.is_empty() { String::new() } else { format!(" ({})", tags.join(", ")) };
        let text = format!(
            "{} {}{tag}  {}  {} {}",
            hash.chars().take(12).collect::<String>(),
            n["op"].as_str().unwrap_or(""),
            n["author"].as_str().unwrap_or(""),
            n["time"].as_str().unwrap_or(""),
            n["message"].as_str().filter(|m| Some(*m) != n["op"].as_str()).unwrap_or("")
        );
        line(io, text.trim_end());
    }
    Ok(())
}

/// `Volume 7` for the id string `TopoVolume#7`.
fn human_id(id: &str) -> String {
    let (kind, n) = id.split_once('#').unwrap_or((id, ""));
    format!("{} {n}", kind.strip_prefix("Topo").unwrap_or(kind)).trim_end().to_owned()
}

/// After `undo`: when the step taken back was another writer's (the result's `undid` field), say
/// whose it was and how to put it back, on stderr.
pub(crate) fn undid(io: &mut Io<'_>, raw: &Value) {
    let Some(u) = raw.get("undid") else { return };
    let (Some(op), Some(who)) = (u["op"].as_str(), u["writer"].as_str()) else { return };
    let on = u["targets"]
        .as_array()
        .map(|t| t.iter().filter_map(Value::as_str).map(human_id).collect::<Vec<_>>().join(", "))
        .filter(|t| !t.is_empty())
        .map_or_else(String::new, |t| format!(" on {t}"));
    let _ = writeln!(io.stderr, "note: this undid {who}'s {op}{on} (smesh redo puts it back).");
}

fn short(r: &sm_protocol::Rev) -> String {
    match r {
        sm_protocol::Rev::Node(h) => h.to_string().chars().take(8).collect(),
        sm_protocol::Rev::Ref(n) => n.clone(),
        _ => "the empty state".to_owned(),
    }
}

fn kind_runs(rs: &[sm_protocol::IdRange]) -> String {
    rs.iter()
        .map(|r| {
            if r.end == r.first + 1 {
                format!("{}#{}", r.kind.name(), r.first)
            } else {
                format!("{}#{}..{}", r.kind.name(), r.first, r.end - 1)
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// What the others did in between, and what became of the command (`--seen`), on stderr.
/// `ok`: the command succeeded; a refused or failed one is never called applied.
pub(crate) fn together(io: &mut Io<'_>, told: &crate::together::Told, ok: bool) {
    let who = |s: &sm_protocol::MovedStep| s.writer.clone().unwrap_or_else(|| "user".to_owned());
    let steps = |m: &sm_protocol::Moved| {
        let mut by: Vec<String> = m.steps.iter().map(who).collect();
        by.dedup();
        let ops = m.steps.iter().map(|s| s.op.as_str()).collect::<Vec<_>>().join(", ");
        let mut t = format!("{} step{} by {} ({ops})", m.steps.len(), if m.steps.len() == 1 { "" } else { "s" }, by.join(" and "));
        if !m.taken_back.is_empty() {
            let back = m.taken_back.iter().map(|s| s.op.as_str()).collect::<Vec<_>>().join(", ");
            t.push_str(&format!(", {} taken back ({back})", m.taken_back.len()));
        }
        t
    };
    match (&told.conflict, &told.moved) {
        (Some(c), m) => {
            let since = m.as_ref().map_or_else(String::new, |m| format!(" node {}", short(&m.from)));
            let what: Vec<String> = c
                .uses
                .iter()
                .map(|id| match m {
                    Some(m) if m.reborn.iter().any(|r| r.kind == id.kind() && (r.first..r.end).contains(&id.serial())) => {
                        format!("{id} was taken back and created again: it is a different entity now")
                    }
                    _ => format!("{id} changed"),
                })
                .chain(c.settings.iter().map(|l| format!("the {l} settings changed")))
                .chain(c.everything.then(|| "it uses the whole mesh".to_owned()))
                .collect();
            let what = if what.is_empty() { "the check cannot tell what it uses".to_owned() } else { what.join("; ") };
            let steps = m.as_ref().map_or_else(String::new, |m| format!(" ({})", steps(m)));
            match &c.branch {
                Some(b) => {
                    let sh = &c.shared;
                    let _ = writeln!(
                        io.stderr,
                        "conflict: the mesh changed since{since}{steps} and your command uses what changed ({what}).\n          \
                         It ran on the mesh as you saw it and is saved on branch {b}; {sh} is untouched.\n          \
                         You are now on {b}.\n          \
                         keep {sh}:      smesh checkout {sh} && smesh branch --delete {b}\n          \
                         take this one:  smesh adopt {b} --into {sh}   ({sh}'s work is kept as {sh}.kept.<n> if it moved)\n          \
                         look at both:   smesh log (this branch), smesh checkout {sh} (the other)"
                    );
                }
                None => {
                    let _ = writeln!(
                        io.stderr,
                        "conflict: the mesh changed since{since}{steps} and your command uses what changed ({what}).\n          \
                         On the mesh as you saw it, it fails. Nothing was changed; you are still on {}. Look again before you retry.",
                        c.shared
                    );
                }
            }
        }
        (None, Some(m)) => {
            let _ = writeln!(
                io.stderr,
                "note: the mesh changed since node {} ({}). {}{}",
                short(&m.from),
                steps(m),
                if ok { "Your command does not use what changed; applied." } else { "Your command was not applied; the error follows." },
                if m.reborn.is_empty() {
                    String::new()
                } else {
                    format!("\n      Reborn (the same number names another entity now): {}", kind_runs(&m.reborn))
                }
            );
        }
        (None, None) => {}
    }
}
