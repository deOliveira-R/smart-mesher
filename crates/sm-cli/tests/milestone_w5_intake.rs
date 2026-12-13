//! W5 intake milestone (`docs/design/w5/plan.md` section 5 item 2, `drafts/intake.md`
//! INT-MILESTONE, rulings OR-ac, OR-l/OR-r/OR-o, OR-m, OR-n, OR-s, OR-an, OR-at).
//!
//! `tools/intake/manifest.json` has one row per public model: the reference corpus (14 OpenMC
//! decks, 11 STEP files), the repo STEP and OpenMC fixtures, and the nine `model.xml` exports.
//! Each row says what must happen (`expect`: `import`, `mesh` or `refused:<code>`), with which
//! import options, the analytic volumes, a time budget and, for the M2 rows, the recorded sizing.
//! Every row runs in its own `smesh --json run` process (so a crash or a hang is one failed row),
//! and the table is printed (run `tools/intake/run.sh`, or
//! `cargo test -p sm-cli --test milestone_w5_intake -- --nocapture`).
//!
//! | check | what |
//! |---|---|
//! | `intake_table` | every row's outcome equals its `expect`; a refusal carries a code listed in an `ERRORS.md` and its typed code (`error.data.refusal`) equals the code its text parse finds; `csg.kernel` and `Internal` only with a linked `W6-BL-n` that `backlog-w6.md` lists; volumes match the analytic values; M2 rows pass `mesh.auto` + `mesh.run` + `mesh.to_poly` + `mesh.validate` with a bounded volume deficit; M1 count |
//! | `manifest_is_consistent` | row ids are unique, every corpus model and `model.xml` export has a row, refusal codes are documented, repo paths exist |
//! | `table_is_deterministic` | the fast rows give the same table digest twice and with `RAYON_NUM_THREADS=1` |
//!
//! Hosts. Repo rows run everywhere (CI). Corpus rows, and repo rows marked `slow`, run only when
//! the reference corpus is present (`SM_REFCORPUS_DIR`, default `~/.cache/smart-mesh/refcorpus`);
//! without it they are skipped with a logged line, and the milestone counts as met only after a
//! local run with the corpus. `SM_INTAKE_PRINTED=1` also runs the printed (not asserted) mesh
//! attempts. `SM_INTAKE_JOBS` sets the number of rows run at once (default 4).
//!
//! Membership (600 oracle points) lives in sm-csgbrep (sm-cli has no sm-boolean dev-dependency);
//! a row's `membership` field names the test, and the table repeats it.
#![allow(missing_docs)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::Value;

/// Wall-clock cap of a printed (not asserted) mesh attempt, as in the scout.
const PRINTED_CAP_S: u64 = 240;

#[derive(Deserialize, Clone, Default, Debug)]
struct Sizing {
    /// `curvature`, `thickness` or absent (default size or `size`).
    #[serde(rename = "fn")]
    func: Option<String>,
    k: Option<f64>,
    tol: Option<f64>,
    h_max: Option<f64>,
    /// Uniform `mesh.size`.
    size: Option<f64>,
}

#[derive(Deserialize, Clone, Default, Debug)]
struct MeshSpec {
    /// Script lines between the import and the sizing (for example `model.defeature()`).
    #[serde(default)]
    pre: String,
    #[serde(default)]
    sizing: Sizing,
    /// Asserted (M2) or only printed.
    #[serde(default)]
    assert: bool,
    /// Largest relative volume difference of the tet mesh against the model. The tet surface is
    /// chordal: inscribed on convex patches (a deficit), circumscribed on concave ones (a surplus).
    #[serde(default = "default_deficit")]
    deficit_max: f64,
    /// The recorded failure of a printed row (informational).
    #[serde(default)]
    note: String,
}

fn default_deficit() -> f64 {
    0.05
}

#[derive(Deserialize, Clone, Debug)]
struct Row {
    id: String,
    /// `openmc`, `step` or `model_xml`.
    kind: String,
    /// `repo:<path>` or `corpus:<id>`.
    src: String,
    #[serde(default)]
    options: Option<Value>,
    #[serde(default)]
    repair: Option<String>,
    /// `import`, `mesh` or `refused:<code>`.
    expect: String,
    /// Linked open task id (`W6-BL-n`) for `csg.kernel`.
    #[serde(default)]
    task: Option<String>,
    /// Sorted analytic volumes.
    #[serde(default)]
    volumes: Vec<f64>,
    #[serde(default)]
    total_volume: Option<f64>,
    /// The volumes fill the union bounding box.
    #[serde(default)]
    partition_box: bool,
    #[serde(default = "default_vol_tol")]
    vol_tol: f64,
    #[serde(default = "default_budget")]
    budget_s: u64,
    #[serde(default)]
    slow: bool,
    /// Part of the determinism subset.
    #[serde(default)]
    det: bool,
    #[serde(default)]
    mesh: Option<MeshSpec>,
    #[serde(default)]
    membership: Option<String>,
    /// `model_xml` rows: the `geometry.xml` + `materials.xml` pair it must equal.
    #[serde(default)]
    pair: Option<String>,
    /// Where the analytic values come from (documentation only).
    #[serde(default)]
    #[allow(dead_code)]
    basis: String,
}

fn default_vol_tol() -> f64 {
    1e-9
}

fn default_budget() -> u64 {
    120
}

#[derive(Deserialize)]
struct Manifest {
    m1_target: usize,
    m1_target_unadjusted: usize,
    corpus_openmc: Vec<String>,
    corpus_step: Vec<String>,
    model_xml: Vec<String>,
    rows: Vec<Row>,
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("repo root")
}

fn manifest() -> Manifest {
    let p = repo().join("tools/intake/manifest.json");
    let t = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    serde_json::from_str(&t).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn corpus_dir() -> Option<PathBuf> {
    let d = std::env::var_os("SM_REFCORPUS_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache/smart-mesh/refcorpus")))?;
    d.is_dir().then_some(d)
}

/// The error codes every `crates/*/ERRORS.md` lists (the emitting crate owns its codes).
fn documented_codes() -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut files: Vec<PathBuf> = std::fs::read_dir(repo().join("crates"))
        .expect("crates dir")
        .filter_map(|e| e.ok().map(|e| e.path().join("ERRORS.md")))
        .filter(|p| p.is_file())
        .collect();
    files.sort();
    assert!(files.len() >= 5, "found only {} ERRORS.md files", files.len());
    for f in files {
        let t = std::fs::read_to_string(&f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        for l in t.lines() {
            if let Some(rest) = l.strip_prefix("| `")
                && let Some(code) = rest.split('`').next()
                && code.contains('.')
                && code.chars().all(|c| c.is_ascii_lowercase() || c == '.' || c == '_')
            {
                out.insert(code.to_owned());
            }
        }
    }
    out
}

fn backlog_ids() -> BTreeSet<String> {
    let t = std::fs::read_to_string(repo().join("docs/design/w5/backlog-w6.md")).expect("backlog-w6.md");
    t.lines()
        .filter_map(|l| l.strip_prefix("| "))
        .filter_map(|r| r.split(' ').next())
        .filter(|id| id.starts_with("W6-BL-"))
        .map(str::to_owned)
        .collect()
}

/// A script literal for a JSON value (floats keep a decimal point).
fn lit(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => match n.as_i64() {
            Some(i) => i.to_string(),
            None => format!("{:?}", n.as_f64().unwrap_or(0.0)),
        },
        Value::String(s) => format!("{s:?}"),
        Value::Array(a) => format!("[{}]", a.iter().map(lit).collect::<Vec<_>>().join(", ")),
        Value::Object(m) => format!("{{{}}}", m.iter().map(|(k, v)| format!("{k}: {}", lit(v))).collect::<Vec<_>>().join(", ")),
    }
}

/// What one `smesh --json run` did.
#[derive(Clone, Debug, Default)]
struct Out {
    ok: bool,
    timeout: bool,
    /// Error kind in brackets (`failed`, `unsupported`, `invalid-params`, `internal`, ...).
    kind: String,
    /// Code found by parsing the message text (`csg.unbounded`, ...), or empty when it carries none.
    code: String,
    /// The typed code the CLI printed in `error.data.refusal` (the machine code of a coded refusal).
    refusal: Option<String>,
    msg: String,
    prints: Vec<String>,
    secs: f64,
}

/// Splits `... failed [kind]: [invalid op parameters: ]code: text` into kind and code.
fn parse_error(msg: &str) -> (String, String) {
    let kind = msg.split_once('[').and_then(|(_, r)| r.split_once(']')).map(|(k, _)| k.to_owned()).unwrap_or_default();
    let mut rest = msg.split_once("]: ").map(|(_, r)| r).unwrap_or(msg);
    rest = rest.strip_prefix("invalid op parameters: ").unwrap_or(rest);
    let code = rest
        .split_once(':')
        .map(|(c, _)| c)
        .filter(|c| c.contains('.') && c.chars().all(|ch| ch.is_ascii_lowercase() || ch == '.' || ch == '_'))
        .unwrap_or("")
        .to_owned();
    (kind, code)
}

fn run_script(dir: &Path, script: &str, budget: Duration, threads: Option<&str>) -> Out {
    std::fs::write(dir.join("a.smesh"), script).expect("script");
    let outp = dir.join("out.json");
    let f = std::fs::File::create(&outp).expect("out");
    let mut c = Command::new(env!("CARGO_BIN_EXE_smesh"));
    c.args(["--json", "run", "a.smesh"]).current_dir(dir).stdout(f).stderr(Stdio::null());
    if let Some(t) = threads {
        c.env("RAYON_NUM_THREADS", t);
    }
    let t0 = Instant::now();
    let mut child = c.spawn().expect("spawn smesh");
    let status = loop {
        if let Some(s) = child.try_wait().expect("wait") {
            break Some(s);
        }
        if t0.elapsed() > budget {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut o = Out { secs: t0.elapsed().as_secs_f64(), ..Out::default() };
    let Some(status) = status else {
        o.timeout = true;
        o.msg = format!("timeout after {}s", budget.as_secs());
        return o;
    };
    let text = std::fs::read_to_string(&outp).unwrap_or_default();
    let Ok(j) = serde_json::from_str::<Value>(&text) else {
        o.kind = "no-json".into();
        o.msg = format!("exit {:?}, no JSON output (a crash)", status.code());
        return o;
    };
    let data = if let Some(e) = j.get("error") {
        let d = e.get("data").cloned().unwrap_or(Value::Null);
        let m = d["diagnostics"][0]["message"].as_str().or_else(|| e["message"].as_str()).unwrap_or("").to_owned();
        (o.kind, o.code) = parse_error(&m);
        o.refusal = d["refusal"].as_str().map(str::to_owned);
        o.msg = m;
        d
    } else {
        o.ok = status.success();
        j
    };
    for ev in data["events"].as_array().into_iter().flatten() {
        if ev["event"] == "print"
            && let Some(t) = ev["text"].as_str()
        {
            o.prints.push(t.to_owned());
        }
    }
    o
}

struct Sources {
    /// `(name in the run directory, path)`.
    files: Vec<(&'static str, PathBuf)>,
}

fn sources(r: &Row, corpus: Option<&Path>) -> Result<Sources, String> {
    let root = if let Some(p) = r.src.strip_prefix("repo:") {
        repo().join(p)
    } else if let Some(id) = r.src.strip_prefix("corpus:") {
        corpus.ok_or("corpus absent")?.join(id)
    } else {
        return Err(format!("bad src `{}`", r.src));
    };
    let one = |name: &'static str, p: PathBuf| -> Result<(&'static str, PathBuf), String> {
        if p.is_file() { Ok((name, p)) } else { Err(format!("missing {}", p.display())) }
    };
    let mut files = Vec::new();
    match r.kind.as_str() {
        "step" => {
            let p = if root.is_dir() {
                let mut v: Vec<PathBuf> = std::fs::read_dir(&root)
                    .map_err(|e| e.to_string())?
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.extension().is_some_and(|x| x == "step" || x == "stp"))
                    .collect();
                v.sort();
                v.into_iter().next().ok_or_else(|| format!("no STEP file in {}", root.display()))?
            } else {
                root
            };
            files.push(one("m.step", p)?);
        }
        "openmc" => {
            // Corpus decks may keep their files in a subdirectory.
            let g = find_named(&root, "geometry.xml").ok_or_else(|| format!("no geometry.xml under {}", root.display()))?;
            let m = g.with_file_name("materials.xml");
            files.push(one("geometry.xml", g)?);
            if m.is_file() {
                files.push(("materials.xml", m));
            }
        }
        "model_xml" => files.push(one("model.xml", root.join("model.xml"))?),
        k => return Err(format!("bad kind `{k}`")),
    }
    Ok(Sources { files })
}

fn find_named(root: &Path, name: &str) -> Option<PathBuf> {
    let direct = root.join(name);
    if direct.is_file() {
        return Some(direct);
    }
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(root).ok()?.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_dir()).collect();
    dirs.sort();
    dirs.iter().find_map(|d| find_named(d, name))
}

/// The import part of a script (stages, import, counts).
fn import_head(r: &Row, files: &Sources) -> String {
    let mut s = String::new();
    match r.kind.as_str() {
        "step" => {
            s += "let s = session.stage(\"m.step\")\n";
            let rep = r.repair.as_deref().map(|x| format!(", repair: {x:?}")).unwrap_or_default();
            s += &format!("let imp = model.import_step(source: {{sha256: s.sha256}}{rep})\n");
        }
        _ => {
            let (g, has_m) =
                (if r.kind == "model_xml" { "model.xml" } else { "geometry.xml" }, files.files.iter().any(|f| f.0 == "materials.xml"));
            s += &format!("let gs = session.stage(\"{g}\")\n");
            if has_m {
                s += "let ms = session.stage(\"materials.xml\")\n";
            }
            let m = if has_m { ", materials: {sha256: ms.sha256}" } else { "" };
            let o = r.options.as_ref().map(|o| format!(", options: {}", lit(o))).unwrap_or_default();
            s += &format!("let imp = model.import_openmc(geometry: {{sha256: gs.sha256}}{m}{o})\n");
        }
    }
    s += "print \"counts\", count(all vertices), count(all edges), count(all faces), count(all volumes)\n";
    s
}

const VOLUMES: &str = "for v in all volumes {\n  let me = model.measure(entity: v)\n  print \"vol\", me.volume\n  print \"bb\", me.bbox.lo[0], me.bbox.lo[1], me.bbox.lo[2], me.bbox.hi[0], me.bbox.hi[1], me.bbox.hi[2]\n}\n";

fn floats(prints: &[String], key: &str) -> Vec<Vec<f64>> {
    prints
        .iter()
        .filter_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix(' ')))
        .map(|r| r.split(|c: char| c == ',' || c.is_whitespace()).filter(|t| !t.is_empty()).filter_map(|t| t.parse().ok()).collect())
        .collect()
}

fn vols_of(prints: &[String]) -> Vec<f64> {
    let mut v: Vec<f64> = floats(prints, "vol").into_iter().filter_map(|x| x.first().copied()).collect();
    v.sort_by(f64::total_cmp);
    v
}

/// `(diagonal, smallest extent)` of the union of the printed volume boxes.
fn diag_of(prints: &[String]) -> Option<(f64, f64)> {
    let bbs = floats(prints, "bb");
    if bbs.is_empty() || bbs.iter().any(|b| b.len() != 6) {
        return None;
    }
    let (mut lo, mut hi, mut small) = ([f64::MAX; 3], [f64::MIN; 3], f64::MAX);
    for b in &bbs {
        for i in 0..3 {
            lo[i] = lo[i].min(b[i]);
            hi[i] = hi[i].max(b[i + 3]);
        }
        small = small.min((0..3).map(|i| b[i + 3] - b[i]).fold(f64::MAX, f64::min));
    }
    Some(((0..3).map(|i| (hi[i] - lo[i]).powi(2)).sum::<f64>().sqrt(), small))
}

fn mesh_script(r: &Row, files: &Sources, m: &MeshSpec, diag: Option<(f64, f64)>) -> String {
    let mut s = import_head(r, files);
    s += &m.pre;
    if !m.pre.is_empty() && !m.pre.ends_with('\n') {
        s += "\n";
    }
    let z = &m.sizing;
    match z.func.as_deref() {
        Some(f) => {
            let (d, small) = diag.unwrap_or((1.0, 1.0));
            let tol = z.tol.unwrap_or(small / 200.0);
            let hm = z.h_max.unwrap_or(d / 8.0);
            let k = z.k.map(|k| format!(", k: {k:?}")).unwrap_or_default();
            s += &format!("mesh.default_size(function: \"{f}\", params: {{tol: {tol:?}, h_max: {hm:?}{k}}})\n");
        }
        None => {
            if let Some(sz) = z.size {
                s += &format!("mesh.size(targets: all volumes, size: {sz:?})\n");
            }
        }
    }
    s += "let au = mesh.auto(strategy: \"tet\")\nlet m = mesh.run(targets: all volumes)\nlet mi = mesh.info(mesh: m.mesh[0])\nprint \"cells\", mi.cells\n";
    s += "let vc = mesh.volume_check()\nprint \"vc\", vc.total_mesh_volume, vc.total_model_volume\n";
    s += "let tv = mesh.validate(mesh: m.mesh[0])\nprint \"valid\", tv.valid, tv.total\n";
    s += "let p = mesh.to_poly(mesh: m.mesh[0])\nlet pi = mesh.info(mesh: p.mesh[0])\nprint \"poly\", pi.cells\n";
    s += "let pv = mesh.validate(mesh: p.mesh[0])\nprint \"pvalid\", pv.valid, pv.total\n";
    s
}

fn word<'a>(prints: &'a [String], key: &str) -> Option<&'a str> {
    prints.iter().find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix(' ')))
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol * b.abs().max(1e-300)
}

/// One row's result.
struct RowOut {
    id: String,
    /// `ok`, `FAIL`, `skip`.
    status: &'static str,
    /// One table line (no times, so it can be hashed).
    line: String,
    /// The table line's times.
    secs: String,
    /// For the M1 count: the row is an OpenMC corpus deck that imported.
    m1_import: bool,
    /// Printed mesh attempt, if run.
    printed: Option<String>,
}

fn run_row(
    r: &Row,
    corpus: Option<&Path>,
    work: &Path,
    codes: &BTreeSet<String>,
    backlog: &BTreeSet<String>,
    threads: Option<&str>,
    printed: bool,
) -> RowOut {
    let mut fails: Vec<String> = Vec::new();
    let skip = |why: String| RowOut {
        id: r.id.clone(),
        status: "skip",
        line: format!("{:<34} {:<9} skip: {why}", r.id, r.kind),
        secs: String::new(),
        m1_import: false,
        printed: None,
    };
    let needs_corpus = r.src.starts_with("corpus:") || r.slow;
    if needs_corpus && corpus.is_none() {
        return skip(if r.slow { "slow row, no corpus on this host".into() } else { "corpus absent".into() });
    }
    let files = match sources(r, corpus) {
        Ok(f) => f,
        Err(e) => {
            return RowOut {
                id: r.id.clone(),
                status: "FAIL",
                line: format!("{:<34} {:<9} FAIL: {e}", r.id, r.kind),
                secs: String::new(),
                m1_import: false,
                printed: None,
            };
        }
    };
    let dir = work.join(&r.id);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("row dir");
    for (n, p) in &files.files {
        std::fs::copy(p, dir.join(n)).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    }
    let budget = Duration::from_secs(r.budget_s);
    let o = run_script(&dir, &(import_head(r, &files) + VOLUMES), budget, threads);
    let imported = o.ok && !o.prints.is_empty();
    let vols = vols_of(&o.prints);
    let mut outcome;
    match r.expect.strip_prefix("refused:") {
        Some(want) => {
            outcome = format!("refused {}", if o.code.is_empty() { "(untyped)" } else { &o.code });
            if o.ok {
                fails.push(format!("expected refused:{want}, but it imported ({} volumes)", vols.len()));
            } else if o.timeout {
                fails.push(format!("expected refused:{want}, timed out after {}s", r.budget_s));
            } else {
                if o.code != want {
                    fails.push(format!("expected code `{want}`, got `{}`: {}", o.code, short(&o.msg)));
                }
                if !codes.contains(&o.code) {
                    fails.push(format!("code `{}` is in no ERRORS.md", o.code));
                }
                if o.refusal.as_deref().unwrap_or("") != o.code {
                    fails.push(format!("typed code {:?} (data.refusal) != text code `{}`: {}", o.refusal, o.code, short(&o.msg)));
                }
                if o.kind.eq_ignore_ascii_case("internal") || o.msg.contains("(Internal)") {
                    fails.push(format!("an Internal error: {}", short(&o.msg)));
                }
            }
            if o.code == "csg.kernel" {
                match r.task.as_deref() {
                    Some(t) if backlog.contains(t) => outcome += &format!(" [{t}]"),
                    t => fails.push(format!("csg.kernel needs a linked backlog id, got {t:?}")),
                }
            }
        }
        None => {
            outcome = if o.timeout {
                "timeout".into()
            } else if imported {
                format!("import {}", o.prints.first().map(String::as_str).unwrap_or(""))
            } else {
                format!("refused {}", if o.code.is_empty() { "(untyped)" } else { &o.code })
            };
            if !imported {
                fails.push(format!("expected an import, got [{}] {}: {}", o.kind, o.code, short(&o.msg)));
            } else {
                if !r.volumes.is_empty() {
                    if vols.len() != r.volumes.len() {
                        fails.push(format!("volume count {} != analytic {}", vols.len(), r.volumes.len()));
                    } else {
                        for (i, (g, w)) in vols.iter().zip(&r.volumes).enumerate() {
                            if !close(*g, *w, r.vol_tol) {
                                fails.push(format!("volume {i}: {g:.12e} vs analytic {w:.12e}"));
                            }
                        }
                    }
                }
                let total: f64 = vols.iter().sum();
                if let Some(t) = r.total_volume
                    && !close(total, t, r.vol_tol)
                {
                    fails.push(format!("total volume {total:.12e} vs analytic {t:.12e}"));
                }
                if r.partition_box {
                    let bbs = floats(&o.prints, "bb");
                    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
                    for b in bbs.iter().filter(|b| b.len() == 6) {
                        for i in 0..3 {
                            lo[i] = lo[i].min(b[i]);
                            hi[i] = hi[i].max(b[i + 3]);
                        }
                    }
                    let bx: f64 = (0..3).map(|i| hi[i] - lo[i]).product();
                    if !close(total, bx, r.vol_tol) {
                        fails.push(format!("volumes sum {total:.12e} do not fill their box {bx:.12e}"));
                    }
                }
            }
        }
    }
    // The `model.xml` rows equal their pair.
    if let (Some(pair), true) = (&r.pair, imported) {
        let pr = Row { kind: "openmc".into(), src: format!("repo:{pair}"), pair: None, ..r.clone() };
        match sources(&pr, corpus) {
            Ok(pf) => {
                let pd = work.join(format!("{}-pair", r.id));
                let _ = std::fs::remove_dir_all(&pd);
                std::fs::create_dir_all(&pd).expect("pair dir");
                for (n, p) in &pf.files {
                    std::fs::copy(p, pd.join(n)).expect("copy pair");
                }
                let po = run_script(&pd, &(import_head(&pr, &pf) + VOLUMES), budget, threads);
                let strip = |p: &[String]| p.iter().filter(|l| !l.starts_with("bb")).cloned().collect::<Vec<_>>();
                if !po.ok || strip(&po.prints) != strip(&o.prints) {
                    fails.push("model.xml import differs from its geometry.xml + materials.xml pair (counts or volumes)".into());
                } else {
                    outcome += " = pair";
                }
            }
            Err(e) => fails.push(format!("pair: {e}")),
        }
    }
    let mut secs = format!("{:.1}s", o.secs);
    let mut printed_line = None;
    if imported && let Some(m) = &r.mesh {
        if m.assert || printed {
            // A printed attempt is capped as the scout's was.
            let mb = if m.assert { budget } else { Duration::from_secs(PRINTED_CAP_S) };
            let mo = run_script(&dir, &mesh_script(r, &files, m, diag_of(&o.prints)), mb, threads);
            secs += &format!(" +{:.1}s", mo.secs);
            let valid = |k: &str| word(&mo.prints, k).is_some_and(|w| w.starts_with("true"));
            let meshed = mo.ok && valid("valid") && valid("pvalid");
            let vc = floats(&mo.prints, "vc").first().cloned().unwrap_or_default();
            let deficit = (vc.len() == 2).then(|| (vc[1] - vc[0]) / vc[1]);
            let cells = word(&mo.prints, "cells").unwrap_or("-");
            let poly = word(&mo.prints, "poly").unwrap_or("-");
            let res = if meshed {
                format!("meshed tet {cells} -> poly {poly}, deficit {}", deficit.map(|d| format!("{d:.3e}")).unwrap_or_else(|| "-".into()))
            } else if mo.timeout {
                "mesh timeout".to_owned()
            } else {
                format!("mesh refused [{}] {} {}", mo.kind, mo.code, short(&mo.msg))
            };
            if m.assert {
                outcome += &format!("; {res}");
                if !meshed {
                    fails.push(format!("expected a valid poly mesh: {res}"));
                } else if let Some(d) = deficit
                    && d.abs() > m.deficit_max
                {
                    fails.push(format!("volume deficit {d:.3e} beyond +-{:.3e}", m.deficit_max));
                }
            } else {
                printed_line = Some(format!("{:<34} printed mesh: {res} ({:.1}s) {}", r.id, mo.secs, m.note));
            }
        } else {
            outcome += "; mesh attempt not run (SM_INTAKE_PRINTED=1)";
        }
    }
    let mem = r.membership.as_deref().map(|m| format!(" [membership: {m}]")).unwrap_or_default();
    let status = if fails.is_empty() { "ok" } else { "FAIL" };
    let mut line = format!("{:<34} {:<9} {:<26} {status:<4} {outcome}{mem}", r.id, r.kind, r.expect);
    for f in &fails {
        line += &format!("\n    FAIL {f}");
    }
    let m1 = r.kind == "openmc" && r.src.starts_with("corpus:") && imported;
    RowOut { id: r.id.clone(), status, line, secs, m1_import: m1, printed: printed_line }
}

fn short(s: &str) -> String {
    let t: String = s.chars().take(200).collect();
    t.replace('\n', " ")
}

fn run_rows(rows: &[&Row], threads: Option<&str>, printed: bool) -> Vec<RowOut> {
    let corpus = corpus_dir();
    let codes = documented_codes();
    let backlog = backlog_ids();
    let work = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("milestone_w5_intake-{}", std::process::id()))
        .join(format!("{:x}", rows.len() ^ threads.map_or(0, |_| 1)));
    let jobs: usize = std::env::var("SM_INTAKE_JOBS").ok().and_then(|j| j.parse().ok()).unwrap_or(4).max(1);
    let next = AtomicUsize::new(0);
    let results: std::sync::Mutex<BTreeMap<usize, RowOut>> = std::sync::Mutex::new(BTreeMap::new());
    std::thread::scope(|sc| {
        for _ in 0..jobs {
            sc.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    let Some(r) = rows.get(i) else { break };
                    let out = run_row(r, corpus.as_deref(), &work, &codes, &backlog, threads, printed);
                    results.lock().expect("lock").insert(i, out);
                }
            });
        }
    });
    // Only this call's tree: the tests of this file run at the same time.
    let _ = std::fs::remove_dir_all(&work);
    if let Some(p) = work.parent() {
        let _ = std::fs::remove_dir(p);
    }
    results.into_inner().expect("lock").into_values().collect()
}

/// FNV-1a 64 of the table lines (no times).
fn digest(out: &[RowOut]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for r in out {
        for b in r.line.bytes().chain(std::iter::once(b'\n')) {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

fn rows_where(m: &Manifest, f: impl Fn(&Row) -> bool) -> Vec<&Row> {
    m.rows.iter().filter(|r| f(r)).collect()
}

#[test]
fn intake_table() {
    let m = manifest();
    let printed = std::env::var_os("SM_INTAKE_PRINTED").is_some();
    let corpus = corpus_dir();
    println!(
        "host: {} {}; corpus: {}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        corpus.as_ref().map_or_else(|| "ABSENT (corpus legs skipped)".to_owned(), |c| c.display().to_string())
    );
    // `SM_INTAKE_ONLY=id,id` runs only those rows.
    let only: Option<Vec<String>> = std::env::var("SM_INTAKE_ONLY").ok().map(|v| v.split(',').map(str::to_owned).collect());
    let rows = rows_where(&m, |r| only.as_ref().is_none_or(|o| o.contains(&r.id)));
    let t0 = Instant::now();
    let out = run_rows(&rows, None, printed);
    println!("\n{:<34} {:<9} {:<26} {:<4} outcome", "row", "kind", "expect", "");
    for r in &out {
        println!("{}   [{}]", r.line, r.secs);
    }
    let pl: Vec<&String> = out.iter().filter_map(|r| r.printed.as_ref()).collect();
    if !pl.is_empty() {
        println!("\nprinted attempts (not asserted):");
        for l in pl {
            println!("{l}");
        }
    }
    let ran = out.iter().filter(|r| r.status != "skip").count();
    let skipped = out.len() - ran;
    let failed: Vec<&RowOut> = out.iter().filter(|r| r.status == "FAIL").collect();
    println!(
        "\nrows: {} ran, {} skipped, {} failed; table digest {}; wall {:.0}s",
        ran,
        skipped,
        failed.len(),
        digest(&out),
        t0.elapsed().as_secs_f64()
    );
    let corpus_decks: Vec<&RowOut> = out.iter().filter(|r| m.corpus_openmc.contains(&r.id)).collect();
    let imported = corpus_decks.iter().filter(|r| r.m1_import).count();
    let all_ran = corpus_decks.len() == m.corpus_openmc.len() && corpus_decks.iter().all(|r| r.status != "skip");
    if all_ran {
        println!(
            "M1: {imported} of {} corpus OpenMC decks import (target {}, adjusted from {} for the refused probes)",
            corpus_decks.len(),
            m.m1_target,
            m.m1_target_unadjusted
        );
        assert!(imported >= m.m1_target, "M1: {imported} of {} < target {}", corpus_decks.len(), m.m1_target);
    } else {
        println!("M1: corpus legs not run on this host; the milestone is not claimed met");
    }
    assert!(failed.is_empty(), "{} rows failed: {:?}", failed.len(), failed.iter().map(|r| r.id.as_str()).collect::<Vec<_>>());
}

#[test]
fn manifest_is_consistent() {
    let m = manifest();
    let codes = documented_codes();
    let backlog = backlog_ids();
    let mut ids = BTreeSet::new();
    for r in &m.rows {
        assert!(ids.insert(r.id.clone()), "duplicate row id {}", r.id);
        if let Some(c) = r.expect.strip_prefix("refused:") {
            assert!(codes.contains(c), "{}: refusal code `{c}` is in no ERRORS.md", r.id);
            if c == "csg.kernel" {
                let t = r.task.as_deref().unwrap_or("");
                assert!(backlog.contains(t), "{}: csg.kernel needs a W6-BL id from backlog-w6.md, got `{t}`", r.id);
            }
        } else {
            assert!(r.expect == "import" || r.expect == "mesh", "{}: bad expect `{}`", r.id, r.expect);
        }
        if r.expect == "mesh" {
            assert!(r.mesh.as_ref().is_some_and(|x| x.assert), "{}: a `mesh` row needs an asserted mesh spec", r.id);
        }
        if let Some(p) = r.src.strip_prefix("repo:") {
            assert!(repo().join(p).exists(), "{}: {p} does not exist", r.id);
        } else {
            assert!(r.src.starts_with("corpus:"), "{}: bad src", r.id);
        }
        if let Some(p) = &r.pair {
            assert!(repo().join(p).join("geometry.xml").is_file(), "{}: pair {p}", r.id);
        }
    }
    assert_eq!(m.corpus_openmc.len(), 14);
    assert_eq!(m.corpus_step.len(), 11);
    assert_eq!(m.model_xml.len(), 9);
    for id in m.corpus_openmc.iter().chain(&m.corpus_step).chain(&m.model_xml) {
        assert!(ids.contains(id), "no manifest row for {id}");
    }
    // Every task link is a real backlog id.
    for r in &m.rows {
        if let Some(t) = &r.task {
            assert!(backlog.contains(t), "{}: {t} is not in backlog-w6.md", r.id);
        }
    }
}

#[test]
fn table_is_deterministic() {
    let m = manifest();
    let rows = rows_where(&m, |r| r.det);
    assert!(rows.len() >= 6, "the determinism subset is too small");
    let a = digest(&run_rows(&rows, None, false));
    let b = digest(&run_rows(&rows, None, false));
    let one = digest(&run_rows(&rows, Some("1"), false));
    println!("determinism digests: {a} {b} {one} ({} rows)", rows.len());
    assert_eq!(a, b, "two runs differ");
    assert_eq!(a, one, "RAYON_NUM_THREADS=1 differs from the default");
}
