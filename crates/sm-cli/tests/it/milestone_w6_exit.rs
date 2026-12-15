//! W6 exit test, "lattice decks mesh at assembly scale" (ruling F9 item 1; definition W of
//! `docs/design/w6/exit-assembly.md` section 4): the wedge route on the stock binary.
//!
//! Script (no instrumentation, no `mesh.scheme` line, no `mesh.budget` line): import the OpenMC
//! deck; the `thickness` size function (`k 0.25, tol 0.00035, h_max 0.65`); 10 intervals on every
//! vertical edge; `mesh.auto(strategy: "prism")`; `mesh.plan` (the estimate is printed);
//! `mesh.run`; `mesh.preserve_volume` on the cylinder faces. Each leg runs in its own
//! `smesh --json run` process, once with `RAYON_NUM_THREADS=1` and once with rayon's default.
//!
//! | row | what |
//! |---|---|
//! | W1 | `mesh.auto` reports no `mesh.auto_prism_fallback` and no `mesh.auto_tet`: every volume is swept |
//! | W2 | every cell is a `Wedge`, and the count equals the measured one |
//! | W3 | `mesh.validate` clean before and after `mesh.preserve_volume` |
//! | W4 | after `mesh.preserve_volume`: each volume equals its CAD volume to 1e-9 (paired by entity id), each fuel pin equals `pi r^2 h` to 1e-12, the total equals the CAD total to 1e-12 |
//! | W5 | zero fails in every metric of the `openfoam` quality profile, before and after `mesh.preserve_volume` |
//! | W6 | topology and geometry hashes and the state hash equal for 1 thread and the default pool |
//!
//! Legs: `openmc-mini-3x3` runs in the gate; `openmc-assembly-17x17` is `#[ignore]`d (about
//! 3.5e6 wedges, minutes of CPU and several GB per run). The mini reads the in-repo fixture
//! `crates/sm-csgio/tests/fixtures/openmc/ref_mini3x3` (the corpus deck's geometry, byte for
//! byte), so it never skips. The assembly reads the reference corpus (`SM_REFCORPUS_DIR`,
//! default `~/.cache/smart-mesh/refcorpus`) and skips with a printed line when it is absent.
//!
//! Caps (ruling F14 item 2, tightened from F12 item 4), asserted only when `SM_QUIET_MACHINE=1` is
//! set (the laptop is shared, so wall time there is noise; set it on the pinned-CPU cloud machine,
//! `tools/cloud/run.sh exitcaps`): wall <= 85 s for the default-pool leg, wall <= 115 s and user+sys
//! CPU <= 115 s for the one-thread leg, peak resident memory <= 7 GB for each leg. They come from
//! the confirming run on merged main `ade9ead5`, job `20261215-210016-exitcap-main` (c3-standard-8):
//! 54.0 to 54.8 s at the default pool, 75.8 to 76.1 s at one thread, 4.7 GB. The measured wall, CPU
//! and peak memory are always printed. CPU and peak memory are sampled from `/proc/<pid>` every 20 ms while the child
//! runs (Linux; clock tick taken as 100 Hz), so they are read to within one sample of the end; on
//! other systems they are `n/a`, and with `SM_QUIET_MACHINE=1` that is a failure. Run the assembly with
//! `SM_REFCORPUS_DIR=... cargo test --release -p sm-cli --all-features --test it milestone_w6_exit -- --ignored --nocapture`.

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

/// Fuel radius and height of both decks (z = -10 to 10).
const FUEL_R: f64 = 0.4096;
const HEIGHT: f64 = 20.0;

struct Case {
    deck: &'static str,
    /// A deck directory in the repository, relative to this crate; `None` reads the corpus.
    fixture: Option<&'static str>,
    volumes: usize,
    wedges: u64,
    fuel_pins: usize,
    kill: Duration,
}

const MINI: Case = Case {
    deck: "openmc-mini-3x3",
    fixture: Some("../sm-csgio/tests/fixtures/openmc/ref_mini3x3"),
    volumes: 35,
    // 109,240 before W6-5; the translation-invariant triangle mesher (TRI, ruling F11 item 3) moved it.
    wedges: 109_480,
    fuel_pins: 8,
    kill: Duration::from_secs(900),
};
const ASSEMBLY: Case = Case {
    deck: "openmc-assembly-17x17",
    fixture: None,
    volumes: 1131,
    // 3,524,680 before W6-5; moved by the translation-invariant triangle mesher (TRI, F11 item 3).
    wedges: 3_531_240,
    fuel_pins: 264,
    kill: Duration::from_secs(7200),
};

const SCRIPT_HEAD: &str = r#"let gs = session.stage("geometry.xml")
let ms = session.stage("materials.xml")
let imp = model.import_openmc(geometry: {sha256: gs.sha256}, materials: {sha256: ms.sha256})
mesh.default_size(function: "thickness", params: {k: 0.25, tol: 0.00035, h_max: 0.65})
let vert = all edges - all edges
for e in all edges {
  let me = model.measure(entity: e)
  if (me.bbox.hi[2] - me.bbox.lo[2]) > 1.0 {
    set vert = vert | e
  }
}
mesh.intervals(targets: vert, count: 10)
let au = mesh.auto(strategy: "prism")
let pl = mesh.plan(targets: all volumes)
print "estimated", pl.estimated_cells
let m = mesh.run(targets: all volumes)
let mi = mesh.info(mesh: m.mesh[0])
print "cells", mi.cells
print "shapes", mi.cell_shapes
let val = mesh.validate(mesh: m.mesh[0])
print "valid", val.valid, val.total
let q = mesh.quality(mesh: m.mesh[0], profile: "openfoam")
for mt in q.metrics {
  print "metric", mt.metric, mt.n_fail, mt.summary.max
}
let cyl = all faces - all faces
for f in all faces {
  let fm = model.measure(entity: f)
  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]
  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]
  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]
  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {
    set cyl = cyl | f
  }
}
mesh.preserve_volume(mesh: m.mesh[0], surfaces: cyl)
let mj = mesh.info(mesh: m.mesh[0])
print "final_hashes", mj.topology_hash, mj.geometry_hash
print "final_by_owner", mj.volume_by_owner
let val2 = mesh.validate(mesh: m.mesh[0])
print "final_valid", val2.valid, val2.total
let q2 = mesh.quality(mesh: m.mesh[0], profile: "openfoam")
for mt in q2.metrics {
  print "final_metric", mt.metric, mt.n_fail, mt.summary.max
}
for v in all volumes {
  let vm = model.measure(entity: v)
  print "cad", v, vm.volume
}
"#;

fn corpus_dir() -> Option<PathBuf> {
    let d = std::env::var_os("SM_REFCORPUS_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache/smart-mesh/refcorpus")))?;
    d.is_dir().then_some(d)
}

/// What one `smesh --json run` gave.
struct Run {
    prints: Vec<String>,
    /// Codes of the diagnostics of the `mesh.auto` op.
    auto_codes: Vec<String>,
    state: String,
    secs: f64,
    /// User+sys CPU seconds of the `smesh` process (last `/proc` sample); `None` off Linux.
    cpu: Option<f64>,
    /// Peak resident set in kB (`VmHWM`, last `/proc` sample); `None` off Linux.
    peak_kb: Option<u64>,
}

/// `(user+sys CPU seconds, VmHWM kB)` of a live process, from `/proc`.
fn proc_sample(pid: u32) -> (Option<f64>, Option<u64>) {
    let cpu = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok().and_then(|s| {
        let f: Vec<&str> = s.rsplit_once(") ")?.1.split(' ').collect();
        let (u, k): (f64, f64) = (f.get(11)?.parse().ok()?, f.get(12)?.parse().ok()?);
        Some((u + k) / 100.0)
    });
    let hwm = std::fs::read_to_string(format!("/proc/{pid}/status"))
        .ok()
        .and_then(|s| s.lines().find_map(|l| l.strip_prefix("VmHWM:")).and_then(|v| v.trim().trim_end_matches("kB").trim().parse().ok()));
    (cpu, hwm)
}

fn run(deck: &Path, name: &str, threads: Option<&str>, kill: Duration) -> Result<Run, String> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("milestone_w6_exit-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for f in ["geometry.xml", "materials.xml"] {
        std::fs::copy(deck.join(f), dir.join(f)).map_err(|e| format!("copy {f}: {e}"))?;
    }
    std::fs::write(dir.join("w.smesh"), SCRIPT_HEAD).map_err(|e| e.to_string())?;
    let outp = dir.join("out.json");
    let out = std::fs::File::create(&outp).map_err(|e| e.to_string())?;
    let mut c = Command::new(env!("CARGO_BIN_EXE_smesh"));
    c.args(["--json", "run", "w.smesh"]).current_dir(&dir).stdout(out).stderr(Stdio::null());
    // The N-thread leg removes the variable explicitly: under tools/ci/onethread.sh the test
    // process itself has RAYON_NUM_THREADS=1.
    match threads {
        Some(t) => c.env("RAYON_NUM_THREADS", t),
        None => c.env_remove("RAYON_NUM_THREADS"),
    };
    let t0 = Instant::now();
    let mut child = c.spawn().map_err(|e| format!("spawn smesh: {e}"))?;
    let (mut cpu, mut peak_kb) = (None, None);
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        let (c1, h1) = proc_sample(child.id());
        cpu = c1.or(cpu);
        peak_kb = h1.or(peak_kb);
        if t0.elapsed() > kill {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{name}: killed after {} s", kill.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let secs = t0.elapsed().as_secs_f64();
    let text = std::fs::read_to_string(&outp).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&dir);
    let j: Value = serde_json::from_str(&text).map_err(|_| format!("{name}: exit {:?}, no JSON output", status.code()))?;
    if let Some(e) = j.get("error") {
        let s = e.to_string();
        return Err(format!("{name}: the script failed: {}", &s[..s.len().min(3000)]));
    }
    let mut prints = Vec::new();
    let mut auto_codes = Vec::new();
    for ev in j["events"].as_array().into_iter().flatten() {
        if ev["event"] == "print"
            && let Some(t) = ev["text"].as_str()
        {
            prints.push(t.to_owned());
        }
        if ev["event"] == "op" && ev["op"] == "mesh.auto" {
            for d in ev["delta"]["diagnostics"].as_array().into_iter().flatten() {
                auto_codes.push(d["code"].as_str().unwrap_or("?").to_owned());
            }
        }
    }
    let state = j["state"].as_str().ok_or_else(|| format!("{name}: no state hash"))?.to_owned();
    Ok(Run { prints, auto_codes, state, secs, cpu, peak_kb })
}

fn line<'a>(r: &'a Run, key: &str) -> Option<&'a str> {
    r.prints.iter().find_map(|p| p.strip_prefix(key).and_then(|s| s.strip_prefix(' ')))
}

fn lines<'a>(r: &'a Run, key: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    r.prints.iter().filter_map(move |p| p.strip_prefix(key).and_then(|s| s.strip_prefix(' ')))
}

/// `TopoVolume#n: v` pairs of a printed map.
fn owner_volumes(s: &str) -> BTreeMap<u64, f64> {
    let mut out = BTreeMap::new();
    for part in s.split("TopoVolume#").skip(1) {
        if let Some((id, rest)) = part.split_once(": ") {
            let v = rest.split([',', '}']).next().unwrap_or("").trim();
            if let (Ok(id), Ok(v)) = (id.parse(), v.parse()) {
                out.insert(id, v);
            }
        }
    }
    out
}

/// Rows W1 to W5 on one run; returns the failures.
fn judge(case: &Case, r: &Run) -> Vec<String> {
    let mut bad = Vec::new();
    // W1
    for c in &r.auto_codes {
        if c == "mesh.auto_prism_fallback" || c == "mesh.auto_tet" {
            bad.push(format!("W1: mesh.auto reported {c}"));
        }
    }
    // W2
    let want = format!("{{Wedge: {}}}", case.wedges);
    if line(r, "shapes") != Some(want.as_str()) {
        bad.push(format!("W2: shapes {:?}, want {want}", line(r, "shapes")));
    }
    // W3
    for k in ["valid", "final_valid"] {
        if line(r, k) != Some("true 0") {
            bad.push(format!("W3: {k} {:?}", line(r, k)));
        }
    }
    // W4
    let mesh = owner_volumes(line(r, "final_by_owner").unwrap_or(""));
    let mut cad = BTreeMap::new();
    for l in lines(r, "cad") {
        if let Some((id, v)) = l.strip_prefix("Volume#").and_then(|s| s.split_once(' '))
            && let (Ok(id), Ok(v)) = (id.parse::<u64>(), v.parse::<f64>())
        {
            cad.insert(id, v);
        }
    }
    if cad.len() != case.volumes || mesh.len() != case.volumes {
        bad.push(format!("W4: {} CAD volumes and {} mesh owners, want {}", cad.len(), mesh.len(), case.volumes));
    }
    let fuel = PI * FUEL_R * FUEL_R * HEIGHT;
    let (mut worst, mut fuel_worst, mut n_fuel) = (0.0_f64, 0.0_f64, 0);
    for (id, c) in &cad {
        let Some(m) = mesh.get(id) else {
            bad.push(format!("W4: Volume#{id} has no mesh volume"));
            continue;
        };
        worst = worst.max((m - c).abs() / c);
        if ((c - fuel) / fuel).abs() < 1e-9 {
            n_fuel += 1;
            fuel_worst = fuel_worst.max((m - fuel).abs() / fuel);
        }
    }
    let (tm, tc): (f64, f64) = (mesh.values().sum(), cad.values().sum());
    println!(
        "  {}: volumes against CAD max rel {worst:.3e}; {n_fuel} fuel pins against pi r^2 h max rel {fuel_worst:.3e}; total {tm} against {tc}",
        case.deck
    );
    if worst > 1e-9 {
        bad.push(format!("W4: a volume differs from its CAD volume by {worst:.3e} relative (cap 1e-9)"));
    }
    if n_fuel != case.fuel_pins || fuel_worst > 1e-12 {
        bad.push(format!("W4: {n_fuel} fuel pins (want {}), worst {fuel_worst:.3e} relative (cap 1e-12)", case.fuel_pins));
    }
    if ((tm - tc) / tc).abs() > 1e-12 {
        bad.push(format!("W4: total {tm} against CAD {tc}"));
    }
    // W5
    for k in ["metric", "final_metric"] {
        let ms: Vec<&str> = lines(r, k).collect();
        if ms.len() < 6 {
            bad.push(format!("W5: {} `{k}` rows, want the 6 of the profile", ms.len()));
        }
        for m in ms {
            let f: Vec<&str> = m.split(' ').collect();
            if f.get(1) != Some(&"0") {
                bad.push(format!("W5: {k} {m}"));
            }
        }
    }
    bad
}

fn exit_case(case: &Case) {
    let deck = if let Some(fixture) = case.fixture {
        // In the repository, so this leg never skips (CI has no reference corpus).
        Path::new(env!("CARGO_MANIFEST_DIR")).join(fixture)
    } else {
        let Some(corpus) = corpus_dir() else {
            println!("SKIP milestone_w6_exit {}: reference corpus not found (set SM_REFCORPUS_DIR)", case.deck);
            return;
        };
        corpus.join(case.deck)
    };
    if case.fixture.is_some() {
        assert!(deck.join("geometry.xml").is_file(), "{}: fixture {} has no geometry.xml", case.deck, deck.display());
    }
    if !deck.join("geometry.xml").is_file() {
        println!("SKIP milestone_w6_exit {}: {} has no geometry.xml", case.deck, deck.display());
        return;
    }
    let many = run(&deck, "many", None, case.kill).unwrap_or_else(|e| panic!("{}: {e}", case.deck));
    let one = run(&deck, "one", Some("1"), case.kill).unwrap_or_else(|e| panic!("{}: {e}", case.deck));
    let mut bad = Vec::new();
    for (leg, r) in [("default threads", &many), ("1 thread", &one)] {
        println!(
            "milestone_w6_exit {} ({leg}): {:.1} s wall; {} s cpu; {} MB peak; estimated {:?}; cells {:?}; final hashes {:?}",
            case.deck,
            r.secs,
            r.cpu.map_or("n/a".to_owned(), |c| format!("{c:.1}")),
            r.peak_kb.map_or("n/a".to_owned(), |k| (k / 1024).to_string()),
            line(r, "estimated"),
            line(r, "cells"),
            line(r, "final_hashes")
        );
        for m in lines(r, "final_metric") {
            println!("  final_metric {m}");
        }
        bad.extend(judge(case, r).into_iter().map(|b| format!("{leg}: {b}")));
    }
    // Caps (F14 item 2), quiet machine only; only the 17x17 test (the corpus deck) is capped.
    if case.fixture.is_none() && std::env::var_os("SM_QUIET_MACHINE").is_some_and(|v| v == "1") {
        for (leg, r, wall_cap, cpu_cap) in [("default threads", &many, 85.0, None), ("1 thread", &one, 115.0, Some(115.0))] {
            if r.secs > wall_cap {
                bad.push(format!("cap: {leg}: {:.1} s wall exceeds {wall_cap} s", r.secs));
            }
            match (r.cpu, cpu_cap) {
                (Some(c), Some(cap)) if c > cap => bad.push(format!("cap: {leg}: {c:.1} s cpu exceeds {cap} s")),
                (None, Some(_)) => bad.push(format!("cap: {leg}: cpu not measurable here")),
                _ => {}
            }
            match r.peak_kb {
                Some(k) if k > 7_000_000 => bad.push(format!("cap: {leg}: peak {} MB exceeds 7 GB", k / 1024)),
                None => bad.push(format!("cap: {leg}: peak memory not measurable here")),
                _ => {}
            }
        }
    }
    // W6
    if line(&many, "final_hashes").is_none() || line(&many, "final_hashes") != line(&one, "final_hashes") {
        bad.push(format!("W6: mesh hashes {:?} (default) and {:?} (1 thread)", line(&many, "final_hashes"), line(&one, "final_hashes")));
    }
    if many.state != one.state {
        bad.push(format!("W6: state hashes {} (default) and {} (1 thread)", many.state, one.state));
    }
    assert!(bad.is_empty(), "{}: definition W fails:\n{}", case.deck, bad.join("\n"));
}

/// The mini 3x3 at full height through the wedge route (definition W, the smaller test).
#[test]
fn mini_3x3_wedge_route_meets_definition_w() {
    exit_case(&MINI);
}

/// The real 17x17 assembly at full height through the wedge route (definition W).
#[test]
#[ignore = "assembly scale: about 3.5e6 wedges, minutes of CPU and several GB per leg; run with --ignored and SM_REFCORPUS_DIR"]
fn assembly_17x17_wedge_route_meets_definition_w() {
    exit_case(&ASSEMBLY);
}
