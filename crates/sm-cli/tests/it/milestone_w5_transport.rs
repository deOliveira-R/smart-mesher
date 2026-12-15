//! W5 transport milestone (plan `docs/design/w5/plan.md` section 5 item 1, draft W5-TR-INT).
//!
//! `tools/w5_transport.smesh` imports the OpenMC `pin` deck with `align_seams` (OR-ad), meshes it
//! `hex_only` with the `ogrid` `orth` option on the moderator end faces (OR-ae, E6), runs VOLFIT, runs
//! `mesh.sweep_order` on the result (explicit directions and S4) and meshes a single cylinder as tets
//! (`delaunay: "protect"`, `mesh.run conform`). This test judges the outputs from the decoded `.smsh`
//! files with code that shares nothing with the crates under test (fan rule, closure, Newell normals, Kosaraju).
//!
//! | row | what |
//! |---|---|
//! | A1 | leg A: all cells convex (1e-12), planar (1e-12), at most 64 faces, hex count = 13 layers x 369 |
//! | A2 | every region volume from the decoded `.smsh` equals its closed form (1e-12); total = model total |
//! | A3 | the 600 OpenMC oracle points through the `.smrt`: a mismatch lies inside the band of the fitted polygon |
//! | A4 | non-orthogonality <= 30 degrees (E4 b, E6); the printed numbers are pinned |
//! | A5 | decoded `.smsh`: closure (1e-12), fan rule (1e-12), `gc_*` when the file carries them |
//! | B1 | leg B: gate and encroachment counts of the CONFORM variants, the dual (refused, counted), reflex edges at 180 degrees, VOLTET |
//! | C1 | leg C: decoded `sweep.*` columns equal the in-memory ones, `k` maps to its direction, graph checks (1) to (4) |
//! | D1 | the scripted 3x3 lattice (`tools/w4_pin_ogrid.smesh`; `ref_mini3x3_h2` meshes: 22491 cells, max non-orth 67.4 degrees, so not E6-eligible): convex, <= 30 degrees, closure |
//! | I1 | CLI (default threads and 1 thread), Python and in-process agree on prints and file digests; pins |
//!
//! Corpus legs (`SM_REFCORPUS_DIR`, default `~/.cache/smart-mesh/refcorpus`) skip with a logged line when the directory is absent.
//! Run `cargo test -p sm-cli --test it milestone_w5_transport:: -- --nocapture` (and with `RAYON_NUM_THREADS=1`).

use crate::w3a_support;

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use sm_core::{EntityId, Point3};
use sm_layer_api::MeshLayer;
use sm_mesh_api::{MeshEntityKind, MeshRead, TagValues};
use sm_meshio::{SmshFile, SmshMesh};
use sm_protocol::{Endpoint, Request};
use sm_rt_api::{Scratch, Tracker};
use sm_server::{Server, standard_with};

use w3a_support::*;

const GEOMETRY_SHA: &str = "b4f59004dcb17ec94c2b17f75caa528dbe036e65828c5835cea28de52e246b46";
const MATERIALS_SHA: &str = "1998e8644ee0e165e98b569aec4b88251546df85deccca2a2fc9b6a7419b4015";
const FILES: [&str; 4] = ["a.smsh", "a_dirs.smsh", "a_s4.smsh", "a.smrt"];
const KEYS: [&str; 5] = ["h_model", "h_auto", "h_a", "h_sweep", "h_b"];
const NAMES: [&str; 4] = ["fuel", "void", "clad", "water"];
const RADII: [f64; 3] = [0.4, 0.42, 0.46];
const HEIGHT: f64 = 4.0;
const PITCH: f64 = 1.26;
/// Intervals on every circle; cells per layer: 81 + 36 * 6 (fuel disc and water annulus) + 36 + 36 (gap, clad).
const N_CIRCLE: f64 = 36.0;
const LAYERS: usize = 13;
const PER_LAYER: usize = 369;

/// Pins (every platform since C12): the four state hashes plus the leg B hash, then the file digests, then the oracle mismatch count.
const PINS: [&str; 5] = [
    "1bab8cdd9043ab85cd5f49b89c182e69400f535fffa36385420063e917a3cfd3",
    "99345c94dfdfae5214119137066c82712e8f4c0e5740f81bf14bf696381f2a1b",
    "91106afadcba54018c5db59c75263ecda09f46f46ecdc02b048a14fe34587463",
    "8048ef8bd1720833c04bbfe45cfd3611743d11904bb1038374fe4032eef2587c",
    "18a31f972ded93f6562552373c469b024676c68de3de771c85d44806629d4334",
];
const FILE_PINS: [(&str, &str); 4] = [
    ("a.smsh", "b1e21d3e3af20b5d26b268ed9c1d9f8cb8c793072339a9422abafc3e272c2953"),
    ("a_dirs.smsh", "e883d117c69ddbda54078e6e1cc57a1e78233fa219d31a3ac3661e801d5a85c6"),
    ("a_s4.smsh", "b766c53c38e8b4c9e9d2345d913552882c1a28850f9f4ee86c162c9fb09a8664"),
    ("a.smrt", "090dda8665b6f4f44598010aefbc153994cb4dd9716161354107aa2355ac325d"),
];
const MISMATCH_PIN: &str = "0";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("repo root")
}

fn fixture(name: &str) -> PathBuf {
    repo().join("crates/sm-csgio/tests/fixtures/openmc/pin").join(name)
}

fn script_path() -> PathBuf {
    repo().join("tools/w5_transport.smesh")
}

fn base() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("milestone_w5_transport-{}", std::process::id()))
}

fn scratch(name: &str) -> PathBuf {
    let d = base().join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("scratch dir");
    d
}

fn ts(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

struct Cleanup;

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(base());
    }
}

fn with_deck(dir: &Path) -> R<()> {
    for f in ["geometry.xml", "materials.xml"] {
        std::fs::copy(fixture(f), dir.join(f)).map_err(|x| format!("copy {f}: {x}"))?;
    }
    Ok(())
}

fn digest(p: &Path) -> R<String> {
    Ok(sha_hex(&read_bytes(p)?))
}

// ------------------------------------------------------------------ front ends

/// What one front end produced: the printed keys (the last value of a repeated key) and the file digests.
struct Front {
    prints: BTreeMap<String, String>,
    files: BTreeMap<String, String>,
    output: String,
}

impl Front {
    fn new(output: &str, dir: &Path, keep: bool) -> R<Self> {
        let mut files = BTreeMap::new();
        for f in FILES {
            files.insert(f.to_owned(), digest(&dir.join(f))?);
            if !keep {
                let _ = std::fs::remove_file(dir.join(f));
            }
        }
        Ok(Self { prints: printed(output), files, output: output.to_owned() })
    }
}

fn cli_memory(name: &str, threads: Threads) -> R<Front> {
    let dir = scratch(name);
    with_deck(&dir)?;
    let args = ["--memory", "run", &ts(&script_path()), "--author", AUTHOR, "--fixed-time", TIME];
    let out = ok_text(&args, Some(&dir), threads)?;
    Front::new(&out, &dir, false)
}

fn in_process() -> R<(Front, Server, PathBuf)> {
    let dir = scratch("inproc");
    let proj = dir.join("proj");
    let mut s = Server::create(standard_with(Some(AUTHOR.into()), Some(TIME.into())), &proj, "w5").map_err(e)?;
    with_deck(&proj)?;
    let v = s
        .call(Request::ScriptRun { text: read_text(&script_path()), path: None, includes: Default::default() })
        .map_err(|x| format!("script.run: {x} {}", x.data["rendered"].as_str().unwrap_or("")))?;
    let out = v["output"].as_str().ok_or_else(|| format!("script.run has no output: {v}"))?;
    let f = Front::new(out, &proj, true)?;
    Ok((f, s, proj))
}

const PY_DRIVER: &str = r#"
import hashlib, os, sys
import smartmesh as sm

TIME, AUTHOR, script, out = sys.argv[1:5]
os.makedirs(out, exist_ok=True)
os.chdir(out)
s = sm.Session.memory(author=AUTHOR, fixed_time=TIME)
with open(script, encoding="utf-8") as fh:
    r = s.run_script(fh.read())
p = {}
for line in r.output.splitlines():
    k, _, rest = line.partition(" ")
    p[k] = rest.strip()
for k in ("h_model", "h_auto", "h_a", "h_sweep", "h_b"):
    print("py_" + k + " " + p[k])
for f in ("a.smsh", "a_dirs.smsh", "a_s4.smsh", "a.smrt"):
    with open(f, "rb") as fh:
        print("py_file " + f + " " + hashlib.sha256(fh.read()).hexdigest())
    os.remove(f)
print("OK")
"#;

fn python() -> R<Result<PathBuf, String>> {
    for var in ["W3C_PYTHON", "W3B_PYTHON"] {
        if let Some(p) = std::env::var_os(var) {
            return Ok(Ok(PathBuf::from(p)));
        }
    }
    let venv = Path::new(env!("CARGO_TARGET_TMPDIR")).join("w5-transport-venv");
    let o = Command::new("bash")
        .arg(repo().join("tools").join("w3b_python.sh"))
        .arg(&venv)
        .env("CARGO_TARGET_DIR", Path::new(env!("CARGO_TARGET_TMPDIR")).parent().expect("target dir"))
        .output()
        .map_err(|x| format!("run w3b_python.sh: {x}"))?;
    match o.status.code() {
        Some(0) => {
            let out = String::from_utf8_lossy(&o.stdout);
            Ok(Ok(PathBuf::from(out.lines().last().ok_or("w3b_python.sh printed nothing")?.trim())))
        }
        Some(3) => Ok(Err(String::from_utf8_lossy(&o.stderr).trim().to_owned())),
        _ => Err(format!("w3b_python.sh failed ({}): {}", o.status, String::from_utf8_lossy(&o.stderr))),
    }
}

fn python_lines() -> R<Result<Vec<String>, String>> {
    let py = match python()? {
        Ok(p) => p,
        Err(reason) => return Ok(Err(reason)),
    };
    let dir = scratch("python");
    let drv = dir.join("driver.py");
    std::fs::write(&drv, PY_DRIVER).map_err(e)?;
    let out = scratch("python-out");
    with_deck(&out)?;
    let o = Command::new(py)
        .arg("-I")
        .arg(&drv)
        .args([TIME, AUTHOR])
        .arg(script_path())
        .arg(&out)
        .output()
        .map_err(|x| format!("run python driver: {x}"))?;
    let text = String::from_utf8_lossy(&o.stdout).into_owned();
    if o.status.code() != Some(0) || !text.lines().any(|l| l == "OK") {
        return Err(format!("python driver exited {:?}:\n{text}\n{}", o.status.code(), String::from_utf8_lossy(&o.stderr)));
    }
    Ok(Ok(text.lines().map(str::to_owned).collect()))
}

fn line_after(lines: &[String], prefix: &str) -> String {
    lines.iter().find_map(|l| l.strip_prefix(prefix).and_then(|r| r.strip_prefix(' '))).map(str::to_owned).unwrap_or_default()
}

// ------------------------------------------------------------------ decoded `.smsh` geometry (independent of the crates)

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn decode(path: &Path) -> R<SmshMesh> {
    let b = read_bytes(path)?;
    SmshFile::parse(&b).map_err(e)?.decode().map_err(e)
}

/// The fan-rule geometry of a decoded mesh (`smartmesh.fan_vertex_mean.v1`), computed here.
struct Geo {
    face_area: Vec<V3>,
    face_apex: Vec<V3>,
    cell_volume: Vec<f64>,
    cell_centroid: Vec<V3>,
    /// `max_c |sum_f s_f A_f| / sum_f |A_f|`.
    closure: f64,
    /// `max_c |V - 1/3 sum_f s_f (apex_f - centroid_c) . A_f| / |V|`.
    fan: f64,
}

fn geo(d: &SmshMesh) -> Geo {
    let pt = |i: u32| [d.x[i as usize], d.y[i as usize], d.z[i as usize]];
    let nf = d.face_ids.len();
    let (mut area, mut apex) = (Vec::with_capacity(nf), Vec::with_capacity(nf));
    for f in 0..nf {
        let l = d.face_loop(f);
        let mut a = [0.0; 3];
        for &i in l {
            let p = pt(i);
            for k in 0..3 {
                a[k] += p[k] / l.len() as f64;
            }
        }
        let mut s = [0.0; 3];
        for i in 0..l.len() {
            let c = cross(sub(pt(l[i]), a), sub(pt(l[(i + 1) % l.len()]), a));
            for k in 0..3 {
                s[k] += 0.5 * c[k];
            }
        }
        area.push(s);
        apex.push(a);
    }
    let nc = d.cell_ids.len();
    let (mut vol, mut cen, mut closure, mut fan) = (Vec::with_capacity(nc), Vec::with_capacity(nc), 0.0f64, 0.0f64);
    for c in 0..nc {
        let faces: Vec<_> = d.cell_face_list(c).collect();
        // Reference point: the mean of the face apexes.
        let mut x0 = [0.0; 3];
        for sf in &faces {
            for k in 0..3 {
                x0[k] += apex[sf.face().get()][k] / faces.len() as f64;
            }
        }
        let (mut sum, mut mag, mut v, mut mom) = ([0.0; 3], 0.0, 0.0, [0.0; 3]);
        for sf in &faces {
            let f = sf.face().get();
            let s = sf.sign();
            for k in 0..3 {
                sum[k] += s * area[f][k];
            }
            mag += dot(area[f], area[f]).sqrt();
            // Side tetrahedra (x0, apex, p_i, p_i+1) of the fan.
            let l = d.face_loop(f);
            for i in 0..l.len() {
                let (p, q) = (pt(l[i]), pt(l[(i + 1) % l.len()]));
                let t = s * dot(sub(apex[f], x0), cross(sub(p, x0), sub(q, x0))) / 6.0;
                // Loop orientation: cross(p - x0, q - x0) points the way of the loop normal, outward for s = +1.
                v += t;
                for k in 0..3 {
                    mom[k] += t * (x0[k] + apex[f][k] + p[k] + q[k]) / 4.0;
                }
            }
        }
        let cv = [mom[0] / v, mom[1] / v, mom[2] / v];
        closure = closure.max(dot(sum, sum).sqrt() / mag);
        let rule: f64 = faces.iter().map(|sf| sf.sign() * dot(sub(apex[sf.face().get()], cv), area[sf.face().get()])).sum::<f64>() / 3.0;
        fan = fan.max((v - rule).abs() / v.abs());
        vol.push(v);
        cen.push(cv);
    }
    Geo { face_area: area, face_apex: apex, cell_volume: vol, cell_centroid: cen, closure, fan }
}

/// Sorted distinct z values of a decoded mesh, merging values within 1e-9 (layers of different volumes differ in the last bits).
fn z_levels(d: &SmshMesh) -> Vec<f64> {
    let mut zs: Vec<f64> = d.z.clone();
    zs.sort_by(f64::total_cmp);
    zs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    zs
}

fn model_volumes() -> [f64; 4] {
    let disc = |r: f64| PI * r * r * HEIGHT;
    [disc(RADII[0]), disc(RADII[1]) - disc(RADII[0]), disc(RADII[2]) - disc(RADII[1]), PITCH * PITCH * HEIGHT - disc(RADII[2])]
}

/// Volume per named cell set of a decoded file, from `cell_volume`.
fn set_volumes(d: &SmshMesh, vol: &[f64]) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    for set in &d.sets {
        if let sm_mesh_api::SetMembers::Cells(c) = &set.members {
            out.insert(set.name.clone(), c.iter().map(|x| vol[x.0 as usize]).sum());
        }
    }
    out
}

/// The file's own `gc_*` columns (E8, E4 c): per cell `|sum_f s_f A_f| <= 1e-12 sum_f |A_f|` and the fan rule
/// `V = 1/3 sum_f s_f (apex_f - centroid_c) . A_f` to 1e-12, all read from the columns, not recomputed from points.
/// Returns the file's `gc_cell_volume` (empty when the file has no cache; the row has failed then).
fn file_gc_rows(rows: &mut Rows, row: u8, label: &str, d: &SmshMesh) -> Vec<f64> {
    let Some(gc) = &d.geometry_cache else {
        rows.fail(row, format!("{label}: no gc_* columns"));
        return Vec::new();
    };
    rows.eq(row, &format!("{label}: gc_cell_volume length"), &gc.cell_volume.len(), &d.cell_ids.len());
    rows.eq(row, &format!("{label}: gc_face_area length"), &gc.face_area.len(), &d.face_ids.len());
    let (mut closure, mut fan) = (0.0f64, 0.0f64);
    for c in 0..d.cell_ids.len() {
        let (mut sum, mut mag, mut rule) = ([0.0; 3], 0.0, 0.0);
        let cen = [gc.cell_centroid[c].x, gc.cell_centroid[c].y, gc.cell_centroid[c].z];
        for sf in d.cell_face_list(c) {
            let f = sf.face().get();
            let a = [gc.face_area[f].x, gc.face_area[f].y, gc.face_area[f].z];
            let ap = [gc.face_apex[f].x, gc.face_apex[f].y, gc.face_apex[f].z];
            for k in 0..3 {
                sum[k] += sf.sign() * a[k];
            }
            mag += dot(a, a).sqrt();
            rule += sf.sign() * dot(sub(ap, cen), a) / 3.0;
        }
        let (cl, fa) = (dot(sum, sum).sqrt() / mag, (gc.cell_volume[c] - rule).abs() / gc.cell_volume[c].abs());
        if mag == 0.0 || !cl.is_finite() || !fa.is_finite() {
            rows.fail(row, format!("{label}: cell {c}: non-finite or degenerate gc columns (closure {cl}, fan {fa}, face area sum {mag})"));
            return gc.cell_volume.clone();
        }
        closure = closure.max(cl);
        fan = fan.max(fa);
    }
    rows.check(row, closure <= 1e-12, || format!("{label}: gc_face_area closure {closure:e} > 1e-12"));
    rows.check(row, fan <= 1e-12, || format!("{label}: gc_cell_volume vs fan rule on the gc columns {fan:e} > 1e-12"));
    rows.note(row, format!("{label}: gc columns closure {closure:.2e} fan {fan:.2e}"));
    gc.cell_volume.clone()
}

/// The file's `gc_cell_volume` column (empty without a cache; `geometry_rows` fails that case).
fn file_volumes(d: &SmshMesh) -> Vec<f64> {
    d.geometry_cache.as_ref().map(|g| g.cell_volume.clone()).unwrap_or_default()
}

/// The E4 (i) checks of one decoded file: `gc_*` hashes and values when present, closure, fan rule.
fn geometry_rows(rows: &mut Rows, row: u8, label: &str, d: &SmshMesh, g: &Geo) {
    rows.check(row, g.closure <= 1e-12, || format!("{label}: cell closure {:e} > 1e-12", g.closure));
    rows.check(row, g.fan <= 1e-12, || format!("{label}: fan rule {:e} > 1e-12", g.fan));
    match &d.geometry_cache {
        Some(gc) => {
            // The header's hashes are the mesh's hashes (the writer checks them against the mesh it writes).
            rows.eq(row, &format!("{label}: gc_cell_volume length"), &gc.cell_volume.len(), &g.cell_volume.len());
            let mut worst = 0.0f64;
            for (c, v) in gc.cell_volume.iter().enumerate() {
                worst = worst.max((v - g.cell_volume[c]).abs() / g.cell_volume[c].abs());
            }
            rows.check(row, worst <= 1e-12, || format!("{label}: gc_cell_volume vs fan rule {worst:e}"));
            let mut wa = 0.0f64;
            for (f, a) in gc.face_area.iter().enumerate() {
                let m = dot(g.face_area[f], g.face_area[f]).sqrt().max(1e-300);
                wa = wa.max(dot(sub([a.x, a.y, a.z], g.face_area[f]), sub([a.x, a.y, a.z], g.face_area[f])).sqrt() / m);
            }
            rows.check(row, wa <= 1e-12, || format!("{label}: gc_face_area vs fan rule {wa:e}"));
            rows.note(row, format!("{label}: gc_* present, rule {}", gc.rule));
        }
        None => rows.fail(row, format!("{label}: no geometry_cache in the file (E8: every .smsh carries gc_*)")),
    }
    file_gc_rows(rows, row, label, d);
    let _ = (&g.face_apex, &g.cell_centroid);
}

// ------------------------------------------------------------------ sweep graph checks (independent)

/// Dependency edges `A -> B` (A upwind of B) of direction `w`: interior face, Newell unit normal left to right.
fn dependencies(d: &SmshMesh, w: V3, tol: f64) -> Vec<(u32, u32)> {
    let pt = |i: u32| [d.x[i as usize], d.y[i as usize], d.z[i as usize]];
    let mut out = Vec::new();
    for f in 0..d.face_ids.len() {
        if d.face_right[f] == u32::MAX || d.face_kind[f] != 0 {
            continue;
        }
        let l = d.face_loop(f);
        let mut n = [0.0; 3];
        for i in 0..l.len() {
            let c = cross(pt(l[i]), pt(l[(i + 1) % l.len()]));
            for k in 0..3 {
                n[k] += c[k];
            }
        }
        let m = dot(n, n).sqrt();
        if m == 0.0 {
            continue;
        }
        let wn = dot(w, n) / m;
        if wn > tol {
            out.push((d.face_left[f], d.face_right[f]));
        } else if wn < -tol {
            out.push((d.face_right[f], d.face_left[f]));
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Strongly connected components by Kosaraju, in topological order of the condensation: `comp[v]`.
fn kosaraju(n: usize, edges: &[(u32, u32)]) -> (Vec<u32>, usize) {
    let (mut adj, mut radj) = (vec![Vec::new(); n], vec![Vec::new(); n]);
    for &(a, b) in edges {
        adj[a as usize].push(b);
        radj[b as usize].push(a);
    }
    let mut seen = vec![false; n];
    let mut order = Vec::with_capacity(n);
    for s in 0..n {
        if seen[s] {
            continue;
        }
        seen[s] = true;
        let mut stack = vec![(s as u32, 0usize)];
        while let Some(&mut (v, ref mut i)) = stack.last_mut() {
            if let Some(&w) = adj[v as usize].get(*i) {
                *i += 1;
                if !seen[w as usize] {
                    seen[w as usize] = true;
                    stack.push((w, 0));
                }
            } else {
                order.push(v);
                stack.pop();
            }
        }
    }
    let mut comp = vec![u32::MAX; n];
    let mut nc = 0u32;
    for &s in order.iter().rev() {
        if comp[s as usize] != u32::MAX {
            continue;
        }
        let mut stack = vec![s];
        comp[s as usize] = nc;
        while let Some(v) = stack.pop() {
            for &w in &radj[v as usize] {
                if comp[w as usize] == u32::MAX {
                    comp[w as usize] = nc;
                    stack.push(w);
                }
            }
        }
        nc += 1;
    }
    (comp, nc as usize)
}

/// Brute-force components by transitive closure (small graphs): `rep[v]` = smallest member of v's component.
fn brute_components(n: usize, edges: &[(u32, u32)]) -> Vec<u32> {
    let mut reach = vec![vec![false; n]; n];
    for (i, r) in reach.iter_mut().enumerate() {
        r[i] = true;
    }
    for &(a, b) in edges {
        reach[a as usize][b as usize] = true;
    }
    for k in 0..n {
        let rk = reach[k].clone();
        for row in reach.iter_mut().filter(|r| r[k]) {
            for (x, y) in row.iter_mut().zip(&rk) {
                *x |= *y;
            }
        }
    }
    (0..n).map(|v| (0..n).find(|&u| reach[u][v] && reach[v][u]).expect("self") as u32).collect()
}

/// Levels (longest path on the condensation), component sizes and smallest members, per cell.
struct Expected {
    level: Vec<i64>,
    scc: Vec<i64>,
    sccid: Vec<i64>,
    cycles: usize,
    comp: Vec<u32>,
}

fn expected(n: usize, edges: &[(u32, u32)]) -> Expected {
    let (comp, nc) = kosaraju(n, edges);
    let mut size = vec![0i64; nc];
    let mut small = vec![i64::MAX; nc];
    for (v, &c) in comp.iter().enumerate() {
        size[c as usize] += 1;
        small[c as usize] = small[c as usize].min(v as i64);
    }
    let mut clevel = vec![0i64; nc];
    let mut cedges: Vec<(u32, u32)> = edges.iter().map(|&(a, b)| (comp[a as usize], comp[b as usize])).filter(|(a, b)| a != b).collect();
    cedges.sort_unstable();
    for &(a, b) in &cedges {
        // Components are numbered in topological order, so edges sorted by source see final source levels.
        clevel[b as usize] = clevel[b as usize].max(clevel[a as usize] + 1);
    }
    Expected {
        level: comp.iter().map(|&c| clevel[c as usize]).collect(),
        scc: comp.iter().map(|&c| size[c as usize]).collect(),
        sccid: comp.iter().map(|&c| small[c as usize]).collect(),
        cycles: size.iter().filter(|&&s| s >= 2).count(),
        comp,
    }
}

fn column(d: &SmshMesh, name: &str) -> Option<Vec<i64>> {
    d.tags.iter().find(|t| t.name == name).and_then(|t| match &t.values {
        TagValues::I64(v) => Some(v.clone()),
        _ => None,
    })
}

/// Graph checks (1) to (4) of the plan, for every direction of the file, against the file's tags.
fn graph_rows(rows: &mut Rows, label: &str, d: &SmshMesh, tol: f64) -> Vec<(usize, Expected)> {
    let Some(sd) = &d.header.sweep_directions else {
        rows.fail(6, format!("{label}: no sweep_directions in the header"));
        return vec![];
    };
    let n = d.cell_ids.len();
    let mut all = Vec::new();
    for (k, w) in sd.directions.iter().enumerate() {
        let edges = dependencies(d, *w, tol);
        let ex = expected(n, &edges);
        let (lv, sc, id) =
            (column(d, &format!("sweep.level.{k}")), column(d, &format!("sweep.scc.{k}")), column(d, &format!("sweep.sccid.{k}")));
        rows.check(6, lv.as_ref() == Some(&ex.level), || format!("{label} k={k}: sweep.level differs from the longest-path levels"));
        rows.check(6, sc.as_ref() == Some(&ex.scc), || format!("{label} k={k}: sweep.scc differs from the component sizes"));
        rows.check(6, id.as_ref() == Some(&ex.sccid), || format!("{label} k={k}: sweep.sccid differs from the smallest member"));
        // (1) every dependency raises the level or stays in one component.
        let bad1 = edges
            .iter()
            .filter(|&&(a, b)| ex.comp[a as usize] != ex.comp[b as usize] && ex.level[b as usize] < ex.level[a as usize] + 1)
            .count();
        rows.eq(6, &format!("{label} k={k}: check 1 violations"), &bad1, &0);
        // (2) a component with level > 0 has a member with an upwind neighbour outside it at exactly level - 1.
        let mut ok: BTreeMap<u32, bool> = BTreeMap::new();
        for &(a, b) in &edges {
            let (ca, cb) = (ex.comp[a as usize], ex.comp[b as usize]);
            if ca != cb && ex.level[b as usize] > 0 {
                let hit = ex.level[a as usize] == ex.level[b as usize] - 1;
                *ok.entry(cb).or_default() |= hit;
            }
        }
        let bad2 = (0..n).filter(|&v| ex.level[v] > 0 && !ok.get(&ex.comp[v]).copied().unwrap_or(false)).count();
        rows.eq(6, &format!("{label} k={k}: check 2 cells without a level - 1 feeder"), &bad2, &0);
        // (3) -w gives exactly the reversed edge set.
        let mut rev: Vec<(u32, u32)> = dependencies(d, [-w[0], -w[1], -w[2]], tol);
        let mut fwd: Vec<(u32, u32)> = edges.iter().map(|&(a, b)| (b, a)).collect();
        rev.sort_unstable();
        fwd.sort_unstable();
        rows.check(6, rev == fwd, || format!("{label} k={k}: dependency set of -w is not the reverse of w"));
        // (4) components against brute force (small meshes only).
        if n <= 200 {
            let br = brute_components(n, &edges);
            let ours: Vec<u32> = ex.sccid.iter().map(|&x| x as u32).collect();
            rows.check(6, br == ours, || format!("{label} k={k}: components differ from brute force"));
        }
        all.push((k, ex));
    }
    all
}

// ------------------------------------------------------------------ helpers over the in-process server

fn query(s: &mut Server, name: &str, input: Value) -> R<Value> {
    s.call(Request::Query { name: name.into(), input, at: None }).map_err(|x| format!("{name}: {x} {}", x.data))
}

fn with_mesh<T>(s: &Server, id: EntityId, f: impl FnOnce(&dyn MeshRead) -> T) -> T {
    let st = s.workspace().state();
    let l = st.layer::<MeshLayer>().expect("meshes");
    f(l.get(id).expect("mesh").mesh())
}

fn mesh_id(prints: &BTreeMap<String, String>, key: &str) -> EntityId {
    prints.get(key).and_then(|v| v.trim().parse::<EntityId>().ok()).unwrap_or_else(|| panic!("printed {key} is not a mesh id"))
}

/// Every `key a b ...` line of the output as `key -> [rest]`.
fn lines_of(output: &str, key: &str) -> Vec<Vec<String>> {
    output
        .lines()
        .filter_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix(' ')))
        .map(|r| r.split(' ').map(str::to_owned).collect())
        .collect()
}

fn fnum(prints: &BTreeMap<String, String>, key: &str) -> f64 {
    prints.get(key).and_then(|v| v.split(' ').next()).and_then(|v| v.parse().ok()).unwrap_or(f64::NAN)
}

fn pr(p: &BTreeMap<String, String>, k: &str) -> String {
    p.get(k).cloned().unwrap_or_default()
}

fn region_rank(name: &str) -> Option<usize> {
    NAMES.iter().position(|n| *n == name)
}

#[test]
fn graph_helpers_on_hand_graphs() {
    // 0 -> 1 -> 2 -> 1 (cycle {1,2}), 2 -> 3, 4 isolated.
    let edges = [(0, 1), (1, 2), (2, 1), (2, 3)];
    let ex = expected(5, &edges);
    assert_eq!(ex.scc, vec![1, 2, 2, 1, 1]);
    assert_eq!(ex.level, vec![0, 1, 1, 2, 0]);
    assert_eq!(ex.sccid, vec![0, 1, 1, 3, 4]);
    assert_eq!(ex.cycles, 1);
    assert_eq!(brute_components(5, &edges), vec![0, 1, 1, 3, 4]);
    // A diamond: levels 0, 1, 1, 2.
    let d = expected(4, &[(0, 1), (0, 2), (1, 3), (2, 3)]);
    assert_eq!(d.level, vec![0, 1, 1, 2]);
    assert_eq!(d.cycles, 0);
}

#[test]
fn milestone_w5_transport() {
    let _cleanup = Cleanup;
    let mut rows = Rows::default();
    let t0 = std::time::Instant::now();
    let one_thread = std::env::var("RAYON_NUM_THREADS").ok().as_deref() == Some("1");
    let (cli, one, inproc, py) = std::thread::scope(|sc| {
        let p = sc.spawn(python_lines);
        let a = sc.spawn(|| cli_memory("cli", Threads::Default));
        let c = (!one_thread).then(|| sc.spawn(|| cli_memory("one-thread", Threads::One)));
        let g = in_process();
        (a.join().expect("cli"), c.map(|c| c.join().expect("1t")), g, p.join().expect("python"))
    });
    println!("TIME front ends {:.1} s", t0.elapsed().as_secs_f64());
    let cli = cli.unwrap_or_else(|x| panic!("the CLI run failed: {x}"));
    // ---------------- I1: identity
    if let Some(o) = one {
        match o {
            Ok(f) => {
                rows.eq(7, "CLI 1 thread prints", &f.prints, &cli.prints);
                rows.eq(7, "CLI 1 thread files", &f.files, &cli.files);
            }
            Err(x) => rows.fail(7, format!("CLI 1 thread: {x}")),
        }
    }
    let (mut s, proj) = match inproc {
        Ok((f, s, proj)) => {
            rows.eq(7, "in-process prints", &f.prints, &cli.prints);
            rows.eq(7, "in-process files", &f.files, &cli.files);
            (s, proj)
        }
        Err(x) => panic!("in-process run failed: {x}"),
    };
    match &py {
        Ok(Ok(l)) => {
            for k in KEYS {
                rows.eq(7, &format!("python {k} vs CLI"), &line_after(l, &format!("py_{k}")), &pr(&cli.prints, k));
            }
            for (f, d) in &cli.files {
                rows.eq(7, &format!("python {f} vs CLI"), &line_after(l, &format!("py_file {f}")), d);
            }
        }
        Ok(Err(reason)) => {
            let fatal = std::env::var("CI").ok().as_deref() == Some("true");
            println!("{} I1 Python leg (wheel): {reason}", if fatal { "FAIL" } else { "SKIP" });
            if fatal {
                rows.fail(7, format!("Python wheel unavailable under CI=true: {reason}"));
            }
        }
        Err(x) => rows.fail(7, format!("Python leg: {x}")),
    }
    rows.eq(1, "geometry.xml sha256", &sha_hex(&read_bytes(&fixture("geometry.xml")).unwrap_or_default()), &GEOMETRY_SHA.to_owned());
    rows.eq(1, "materials.xml sha256", &sha_hex(&read_bytes(&fixture("materials.xml")).unwrap_or_default()), &MATERIALS_SHA.to_owned());
    rows.eq(1, "staged geometry sha256", &pr(&cli.prints, "sha_geometry"), &GEOMETRY_SHA.to_owned());

    leg_a(&mut rows, &cli, &s, &proj);
    leg_c(&mut rows, &cli, &s, &proj);
    leg_b(&mut rows, &cli, &mut s, &proj);
    lattice_control(&mut rows);
    println!("TIME legs {:.1} s", t0.elapsed().as_secs_f64());

    // ---------------- pins
    for k in KEYS {
        println!("HASH w5_transport {k} {}", pr(&cli.prints, k));
    }
    for (f, d) in &cli.files {
        println!("HASH w5_transport {f} {d}");
    }
    for (i, k) in KEYS.iter().enumerate() {
        rows.eq(8, &format!("pinned {k}"), &pr(&cli.prints, k), &PINS[i].to_owned());
    }
    for (f, d) in &cli.files {
        let pin = FILE_PINS.iter().find(|(n, _)| n == f).map(|(_, h)| (*h).to_owned());
        rows.eq(8, &format!("pinned digest of {f}"), &Some(d.clone()), &pin);
    }
    for (row, notes) in &rows.notes {
        for n in notes {
            println!("NOTE row{row} {n}");
        }
    }
    for (row, fails) in &rows.fails {
        for f in fails {
            println!("FAIL row{row} {f}");
        }
    }
    assert!(rows.fails.is_empty(), "failing rows: {:?}", rows.fails.keys().collect::<Vec<_>>());
}

// ------------------------------------------------------------------ leg A

fn leg_a(rows: &mut Rows, cli: &Front, s: &Server, proj: &Path) {
    let p = &cli.prints;
    let ncells = p.get("a_convex").and_then(|v| v.split(' ').nth(1)).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    // A1
    rows.eq(1, "hex cells = 13 layers x 369", &ncells, &(LAYERS * PER_LAYER));
    rows.eq(1, "a_shapes", &pr(p, "a_shapes"), &format!("{{Hex: {}}}", LAYERS * PER_LAYER));
    let convex = p.get("a_convex").and_then(|v| v.split(' ').next()).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    rows.eq(1, "convex_cells = cells", &convex, &ncells);
    rows.check(1, fnum(p, "a_convexity") < 1e-12, || format!("max_cell_convexity {}", pr(p, "a_convexity")));
    rows.check(1, fnum(p, "a_nonplanarity") < 1e-12, || format!("max_nonplanarity {}", pr(p, "a_nonplanarity")));
    let mf: Vec<usize> = pr(p, "a_max_faces").split(' ').filter_map(|v| v.parse().ok()).collect();
    rows.check(1, mf.len() == 3 && mf[0] <= 64 && mf[1] == 0 && mf[2] == ncells, || {
        format!("faces per cell / over cap / fast path: {mf:?}")
    });
    // A4: non-orthogonality
    let metric = lines_of(&cli.output, "a_metric").into_iter().find(|l| l[0] == "non_orthogonality").unwrap_or_default();
    let (mean, max): (f64, f64) = (metric[1].parse().unwrap_or(f64::NAN), metric[2].parse().unwrap_or(f64::NAN));
    rows.check(3, max <= 30.0, || format!("max non-orthogonality {max} > 30 degrees (E4 b, E6)"));
    rows.check(3, max < 26.1, || format!("max non-orthogonality {max} worse than the a3 measurement 26.07"));
    println!("NOTE A4 non-orthogonality mean {mean:.4} max {max:.3} degrees (a3 measured 4.0195 / 26.07)");
    for l in lines_of(&cli.output, "a_metric") {
        println!("NOTE A4 metric {}", l.join(" "));
    }
    println!("NOTE A1 cells {ncells}, convexity {}, nonplanarity {}", pr(p, "a_convexity"), pr(p, "a_nonplanarity"));

    // A2, A5 on the decoded a.smsh
    let d = match decode(&proj.join("a.smsh")) {
        Ok(d) => d,
        Err(x) => {
            rows.fail(4, format!("a.smsh: {x}"));
            return;
        }
    };
    let g = geo(&d);
    geometry_rows(rows, 5, "a.smsh", &d, &g);
    let gcv = file_volumes(&d);
    let sv = set_volumes(&d, &gcv);
    let want = model_volumes();
    for (k, name) in NAMES.iter().enumerate() {
        let v = sv.get(*name).copied().unwrap_or(f64::NAN);
        rows.check(2, ((v - want[k]) / want[k]).abs() < 1e-12, || format!("region {name}: decoded volume {v} vs closed form {}", want[k]));
        println!("NOTE A2 {name}: decoded {v:.15} closed form {:.15} rel {:.2e}", want[k], ((v - want[k]) / want[k]).abs());
    }
    let total: f64 = gcv.iter().sum();
    rows.check(2, ((total - PITCH * PITCH * HEIGHT) / total).abs() < 1e-12, || format!("mesh total {total}"));
    // The in-memory mesh agrees with the decoded one.
    let mid = mesh_id(p, "a_mesh");
    let mem: f64 = with_mesh(s, mid, |m| (0..m.cell_count()).map(|c| sm_mesh_api::cell_volume(m, sm_mesh_api::CellIx::new(c))).sum());
    rows.check(2, ((mem - total) / total).abs() < 1e-12, || format!("in-memory total {mem} vs decoded {total}"));
    // 14 z levels, 13 layers.
    let zs = z_levels(&d);
    rows.eq(1, "distinct z levels", &zs.len(), &(LAYERS + 1));
    // A3: oracle points.
    oracle_rows(rows, &d, &proj.join("a.smrt"));
}

/// Vertex radius of each fitted circle read off the decoded mesh (nodes at z = -2 within 2% of the radius).
fn fitted_radii(d: &SmshMesh) -> [f64; 3] {
    let mut out = [0.0f64; 3];
    for (k, r) in RADII.iter().enumerate() {
        for i in 0..d.x.len() {
            if (d.z[i] + 2.0).abs() < 1e-12 {
                let rr = d.x[i].hypot(d.y[i]);
                if rr > r * 0.98 && rr < r * 1.02 {
                    out[k] = out[k].max(rr);
                }
            }
        }
    }
    out
}

fn oracle_rows(rows: &mut Rows, d: &SmshMesh, smrt: &Path) {
    let tracker = match read_bytes(smrt).and_then(|b| sm_rt::read_smrt(&b).map_err(e)).and_then(|i| sm_rt::load_image(&i).map_err(e)) {
        Ok(t) => t,
        Err(x) => {
            rows.fail(2, format!("a.smrt: {x}"));
            return;
        }
    };
    {
        let regions = tracker.regions();
        let mut names: Vec<&str> = regions.0.iter().map(|r| r.name.as_str()).collect();
        names.sort_unstable();
        let mut want = NAMES.to_vec();
        want.sort_unstable();
        rows.eq(3, ".smrt regions are the block names", &names, &want);
    }
    let vr = fitted_radii(d);
    // The fitted polygon is regular (36 equal intervals): apothem = vertex radius cos(pi / 36).
    let half = PI / N_CIRCLE;
    let band: Vec<(f64, f64)> = RADII.iter().zip(vr).map(|(&r, v)| ((v * half.cos()).min(r), v.max(r))).collect();
    println!("NOTE A3 fitted vertex radii {vr:?}, bands {band:?}");
    let o: Value = match serde_json::from_str(&read_text(&fixture("oracle.json"))) {
        Ok(v) => v,
        Err(x) => {
            rows.fail(2, format!("oracle.json: {x}"));
            return;
        }
    };
    let mat = o["cell_material"].as_object().cloned().unwrap_or_default();
    let (mut compared, mut equal, mut outside, mut mismatch) = (0usize, 0usize, 0usize, 0usize);
    let mut sc = Scratch::new();
    for pnt in o["points"].as_array().cloned().unwrap_or_default() {
        let q: Vec<f64> = pnt["p"].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default();
        let Some(cell) = pnt["cell"].as_u64() else {
            outside += 1;
            continue;
        };
        let Some(want) = mat.get(&cell.to_string()).and_then(Value::as_str).and_then(region_rank) else {
            rows.fail(2, format!("OpenMC cell {cell} has no known material"));
            continue;
        };
        compared += 1;
        let got = tracker
            .locate(Point3::new(q[0], q[1], q[2]), None, None, &mut sc)
            .ok()
            .and_then(|l| tracker.regions().get(l.region).map(|r| r.name.clone()))
            .and_then(|n| region_rank(&n));
        match got {
            Some(g) if g == want => equal += 1,
            Some(g) => {
                mismatch += 1;
                // Adjacent regions only, and the point inside the band of the circle between them.
                let k = g.min(want);
                let r = q[0].hypot(q[1]);
                rows.check(2, g.abs_diff(want) == 1 && r >= band[k].0 - 1e-12 && r <= band[k].1 + 1e-12, || {
                    format!("point {q:?} (r = {r}): OpenMC {} mesh {} outside the band {:?} of circle {k}", NAMES[want], NAMES[g], band[k])
                });
            }
            None => rows.fail(2, format!("point {q:?} is outside the mesh but inside OpenMC cell {cell}")),
        }
    }
    rows.eq(2, "oracle points: compared + outside", &(compared + outside), &600);
    println!(
        "NOTE A3 600 points: {outside} outside the deck, {compared} compared, {equal} equal to OpenMC, {mismatch} in the polygon band"
    );
    println!("MISMATCH w5_transport {mismatch}");
    rows.eq(2, "pinned oracle band mismatch count", &mismatch.to_string(), &MISMATCH_PIN.to_owned());
}

// ------------------------------------------------------------------ leg C

/// The S4 octant order rule: tag index `k` is table position `k`; octants `(+,+,+)`, `(-,+,+)`, `(+,-,+)`, `(-,-,+)`, then z negative.
fn octant_signs(o: usize) -> V3 {
    [if o & 1 == 1 { -1.0 } else { 1.0 }, if o & 2 == 2 { -1.0 } else { 1.0 }, if o & 4 == 4 { -1.0 } else { 1.0 }]
}

fn leg_c(rows: &mut Rows, cli: &Front, s: &Server, proj: &Path) {
    let p = &cli.prints;
    for (file, key) in [("a_dirs.smsh", "sweep_dirs_mesh"), ("a_s4.smsh", "sweep_s4_mesh")] {
        let d = match decode(&proj.join(file)) {
            Ok(d) => d,
            Err(x) => {
                rows.fail(6, format!("{file}: {x}"));
                continue;
            }
        };
        let gcv = file_gc_rows(rows, 6, file, &d);
        let total: f64 = gcv.iter().sum();
        rows.check(6, ((total - PITCH * PITCH * HEIGHT) / total).abs() < 1e-12, || format!("{file}: gc_cell_volume total {total}"));
        let (sv, want) = (set_volumes(&d, &gcv), model_volumes());
        for (k, name) in NAMES.iter().enumerate() {
            let v = sv.get(*name).copied().unwrap_or(f64::NAN);
            rows.check(6, ((v - want[k]) / want[k]).abs() < 1e-12, || {
                format!("{file}: region {name} gc volume {v} vs closed form {}", want[k])
            });
        }
        rows.eq(6, &format!("{file} format minor"), &d.header.version.minor, &2);
        // The in-memory columns equal the decoded ones.
        let mem: BTreeMap<String, Vec<i64>> = with_mesh(s, mesh_id(p, key), |m| {
            m.tags()
                .iter()
                .filter(|t| t.target == MeshEntityKind::Cell && t.name.starts_with("sweep."))
                .filter_map(|t| match &t.values {
                    TagValues::I64(v) => Some((t.name.clone(), v.clone())),
                    _ => None,
                })
                .collect()
        });
        let dec: BTreeMap<String, Vec<i64>> = d
            .tags
            .iter()
            .filter(|t| t.name.starts_with("sweep."))
            .filter_map(|t| column(&d, &t.name).map(|v| (t.name.clone(), v)))
            .collect();
        rows.check(6, !mem.is_empty() && mem == dec, || {
            format!("{file}: decoded sweep.* columns differ from the in-memory ones ({} vs {})", dec.len(), mem.len())
        });
        let sd = d.header.sweep_directions.clone();
        let dirs = sd.as_ref().map(|x| x.directions.clone()).unwrap_or_default();
        if file == "a_dirs.smsh" {
            let norm = |v: V3| {
                let m = dot(v, v).sqrt();
                [v[0] / m, v[1] / m, v[2] / m]
            };
            let want = [[0.0, 0.0, 1.0], norm([0.6, 0.0, 0.8]), norm([1.0, 2.0, 3.0])];
            rows.eq(6, "explicit directions: header table = the op's list (unit vectors)", &dirs.len(), &3);
            for (k, w) in want.iter().enumerate() {
                let dk = dirs.get(k).copied().unwrap_or([f64::NAN; 3]);
                rows.check(6, (0..3).all(|i| (dk[i] - w[i]).abs() <= 1e-15), || format!("direction {k}: {dk:?} vs {w:?}"));
            }
            rows.eq(6, "no quadrature name for explicit directions", &sd.as_ref().and_then(|x| x.quadrature.clone()), &None);
            // z sweep on the extruded hex mesh: level = layer, max = nz - 1, every scc 1.
            let zs = z_levels(&d);
            let lv = column(&d, "sweep.level.0").unwrap_or_default();
            let sc = column(&d, "sweep.scc.0").unwrap_or_default();
            let mut bad = 0usize;
            for c in 0..d.cell_ids.len() {
                let cz: f64 =
                    (d.cell_corner_offsets[c]..d.cell_corner_offsets[c + 1]).map(|i| d.z[d.cell_corners[i as usize] as usize]).sum::<f64>()
                        / (d.cell_corner_offsets[c + 1] - d.cell_corner_offsets[c]) as f64;
                let layer = zs.iter().filter(|&&z| z < cz - 1e-9).count() as i64 - 1;
                if lv.get(c) != Some(&layer) {
                    bad += 1;
                }
            }
            rows.eq(6, "z sweep: cells whose level is not their layer index", &bad, &0);
            rows.eq(6, "z sweep: max level = nz - 1", &lv.iter().copied().max(), &Some(LAYERS as i64 - 1));
            rows.check(6, sc.iter().all(|&x| x == 1), || "z sweep: an scc of size > 1".into());
        } else {
            rows.eq(6, "S4 quadrature name", &sd.as_ref().and_then(|x| x.quadrature.clone()), &Some("level_symmetric_4".to_owned()));
            let table = sm_poly::level_symmetric(4).expect("S4");
            rows.eq(6, "S4 has 24 directions", &dirs.len(), &24);
            for (k, q) in table.iter().enumerate() {
                // The header holds the op's normalised direction (the table's entries are unit to a rounding).
                let t = q.direction;
                let m = dot(t, t).sqrt();
                let h = dirs.get(k).copied().unwrap_or([f64::NAN; 3]);
                rows.check(6, (0..3).all(|i| (h[i] - t[i] / m).abs() <= 1e-15), || {
                    format!("S4 direction {k}: header {h:?} vs table {t:?}")
                });
                let sg = octant_signs(k / 3);
                let w = dirs.get(k).copied().unwrap_or([0.0; 3]);
                rows.check(6, (0..3).all(|i| w[i] * sg[i] > 0.0), || {
                    format!("S4 direction {k} {w:?} is not in octant {} (documented rule)", k / 3)
                });
            }
            rows.check(6, (dirs[0][0] - 0.350_021_2).abs() < 1e-7, || format!("S4 mu_1 {}", dirs[0][0]));
        }
        let all = graph_rows(rows, file, &d, 1e-12);
        let cyc: usize = all.iter().map(|(_, e)| e.cycles).sum();
        println!(
            "NOTE C1 {file}: {} directions, {} cells, SCCs of size >= 2 over all directions: {cyc}; max level per direction {:?}",
            all.len(),
            d.cell_ids.len(),
            all.iter().map(|(_, e)| e.level.iter().max().copied().unwrap_or(0)).collect::<Vec<_>>()
        );
        rows.eq(6, &format!("{file}: format-1.2 geometry cache absent or valid"), &d.header.version.major, &1);
    }
}

// ------------------------------------------------------------------ leg B

/// A single cylinder (r = 1, h = 2, curvature sizing tol 0.02 h_max 0.6) meshed as tets with `scheme_params` and `conform`.
fn cylinder_server(delaunay: Option<&str>, conform: bool) -> (Server, EntityId) {
    let mut s = Server::new(standard_with(Some("tester".into()), Some("2026-12-10T00:00:00Z".into()))).expect("server");
    let params = delaunay.map_or(String::new(), |d| format!(", params: {{delaunay: \"{d}\"}}"));
    let c = if conform { ", conform: {}" } else { "" };
    let text = format!(
        "let cy = model.create_cylinder(height: 2.0, radius: 1.0)\n\
         mesh.default_size(function: \"curvature\", params: {{tol: 0.02, h_max: 0.6}})\n\
         mesh.scheme(targets: cy.volume, scheme: \"tetmesh\"{params})\n\
         let bm = mesh.run(targets: cy.volume{c})\n\
         print \"mesh\", bm.mesh[0]\n"
    );
    let v = s
        .call(Request::ScriptRun { text, path: None, includes: Default::default() })
        .unwrap_or_else(|x| panic!("cylinder: {x} {}", x.data["rendered"].as_str().unwrap_or("")));
    let out = v["output"].as_str().expect("output").to_owned();
    let id = printed(&out).get("mesh").and_then(|m| m.parse::<EntityId>().ok()).expect("mesh id");
    (s, id)
}

fn tet_volume(m: &dyn MeshRead) -> f64 {
    (0..m.cell_count()).map(|c| sm_mesh_api::cell_volume(m, sm_mesh_api::CellIx::new(c))).sum()
}

/// Leg B guard (W6-BL-16): a circumcentric dual that builds must keep the tet volume, or the known limit is gone.
fn assert_dual_volume(rows: &mut Rows, s: &Server, label: &str, tet_vol: f64) {
    let st = s.workspace().state();
    let l = st.layer::<MeshLayer>().expect("meshes");
    let mut ids: Vec<_> = l.meshes().map(|(i, _)| i).collect();
    ids.sort();
    let pv = tet_volume(l.get(*ids.last().expect("poly")).expect("poly").mesh());
    let ok = ((pv - tet_vol) / tet_vol).abs() < 1e-12;
    rows.check(5, false, || {
        format!(
            "known limit gone: update W6-BL-16 ({label}: circumcentric dual built, poly volume {pv} vs tets {tet_vol}, volume match {ok})"
        )
    });
}

/// Leg B, report and known limit: the circumcentric dual of a faceted cylinder is refused at its wall cells.
fn leg_b(rows: &mut Rows, cli: &Front, s: &mut Server, proj: &Path) {
    let p = &cli.prints;
    let two_pi = 2.0 * PI;
    println!("NOTE B1 --- leg B: single cylinder r = 1, h = 2 (circumcentric dual; the pin deck is hex/polar, not circumcentric, W5 OR-d)");
    // The script's mesh (protect + conform): counts, reflex edges at 180 degrees (exact predicates in sm-poly).
    let bid = mesh_id(p, "b_mesh");
    rows.eq(5, "b_non_delaunay_faces", &pr(p, "b_non_delaunay_faces"), &"0".to_owned());
    rows.eq(5, "b_outside_circumcentres", &pr(p, "b_outside_circumcentres"), &"0".to_owned());
    rows.eq(5, "b_encroached (CONFORM acceptance 1)", &pr(p, "b_encroached"), &"0".to_owned());
    let (tv, reflex180, reflex185, n_tets) = with_mesh(s, bid, |m| {
        (tet_volume(m), sm_poly::reflex_wall_edges(m, 180.0).len(), sm_poly::reflex_wall_edges(m, 185.0).len(), m.cell_count())
    });
    println!(
        "NOTE B1 tets {n_tets}, tet volume {tv:.12} (2 pi = {two_pi:.12}, deficit {:.3e}), reflex wall edges: {reflex180} at 180, {reflex185} at 185",
        two_pi - tv
    );
    rows.check(5, tv < two_pi && tv > 0.97 * two_pi, || format!("faceted cylinder volume {tv} vs 2 pi"));
    // (i) the circumcentric dual, as the script's mesh.
    let h0 = s.call(Request::Hash { at: None }).map(|v| v["state"].clone()).map_err(e);
    let r = s.call(Request::Apply {
        op: "mesh.to_poly".into(),
        params: json!({"mesh": bid.to_string(), "dual": "circumcentric"}),
        version: None,
    });
    let h1 = s.call(Request::Hash { at: None }).map(|v| v["state"].clone()).map_err(e);
    rows.eq(5, "a refused to_poly leaves the state", &h1, &h0);
    match r {
        Ok(_) => {
            println!("NOTE B1 (i) circumcentric to_poly of the protected cylinder SUCCEEDED");
            assert_dual_volume(rows, s, "protected cylinder", tv);
        }
        Err(x) => {
            let msg = x.to_string();
            println!("NOTE B1 (i) KNOWN LIMIT, transport milestone leg B (i) not met: {}", msg.chars().take(260).collect::<String>());
            rows.check(5, msg.contains("not star-shaped") && msg.contains("could not be repaired"), || {
                format!("unexpected refusal: {msg}")
            });
            rows.check(5, reflex180 > 0, || "the refusal needs reflex wall edges on the faceted cylinder".into());
        }
    }
    // The CONFORM variants (A: restore, B: restore + conform, C: protect + conform) and the options-off chain.
    for (label, delaunay, conform) in [
        ("off", None, false),
        ("A restore", Some("restore"), false),
        ("A+B restore + conform", Some("restore"), true),
        ("C protect + conform", Some("protect"), true),
    ] {
        let (mut v, id) = cylinder_server(delaunay, conform);
        let (el, enc, vol) =
            with_mesh(&v, id, |m| (sm_poly::dual_eligibility(m), sm_poly::encroached_wall_triangles(m).len(), tet_volume(m)));
        let r = v.call(Request::Apply {
            op: "mesh.to_poly".into(),
            params: json!({"mesh": id.to_string(), "dual": "circumcentric"}),
            version: None,
        });
        let outcome = match &r {
            Ok(_) => "built".to_owned(),
            Err(x) => x.to_string().split(" --> ").next().unwrap_or("").chars().take(190).collect(),
        };
        println!(
            "NOTE B1 variant {label}: encroached {enc}, eligibility {:?}, volume {vol:.9}; circumcentric dual: {outcome}",
            el.map(|e| (e.non_delaunay_faces, e.outside_circumcentres, e.reflex_wall_edges))
        );
        if conform || delaunay == Some("restore") {
            // Barycentric works whatever the walls look like: its volume is the faceted tet volume.
            let b = v.call(Request::Apply {
                op: "mesh.to_poly".into(),
                params: json!({"mesh": id.to_string(), "dual": "barycentric", "keep_source": true}),
                version: None,
            });
            match b {
                Ok(_) => {
                    let st = v.workspace().state();
                    let l = st.layer::<MeshLayer>().expect("meshes");
                    let mut ids: Vec<_> = l.meshes().map(|(i, _)| i).collect();
                    ids.sort();
                    let pv = tet_volume(l.get(*ids.last().expect("poly")).expect("poly").mesh());
                    rows.check(5, ((pv - vol) / vol).abs() < 1e-12, || format!("{label}: barycentric volume {pv} vs tets {vol}"));
                }
                Err(x) => rows.fail(5, format!("{label}: barycentric to_poly: {x}")),
            }
        }
        if delaunay.is_none() {
            rows.check(5, r.as_ref().err().is_some_and(|x| x.to_string().contains("no valid circumcentric dual")), || {
                format!("options off: expected the strict gate refusal, got {outcome}")
            });
        }
        if r.is_ok() && conform && delaunay == Some("protect") {
            assert_dual_volume(rows, &v, label, vol);
        }
        if let Some(x) = r.err().filter(|_| conform && delaunay == Some("protect")) {
            let m = x.to_string();
            // Pin the class counts of the known limit (20 cells: 2 wall-edge, 11 wall-corner, 7 reflex-edge;
            // 18 cells: 3, 6, 9 before W6-5, moved by the translation-invariant triangle mesher, TRI).
            rows.check(5, m.contains("20 such cell(s): 2 wall-edge, 11 wall-corner, 7 reflex-edge"), || {
                format!("class counts moved: {}", m.chars().take(300).collect::<String>())
            });
        }
    }
    // (ii) VOLTET on the script's tet mesh, then the gate and the dual.
    let side = pr(p, "b_side").replace("Face#", "TopoFace#");
    let res = s.call(Request::Apply {
        op: "mesh.preserve_volume".into(),
        params: json!({"mesh": bid.to_string(), "surfaces": [side], "method": "radial"}),
        version: None,
    });
    match res {
        Ok(_) => {
            let (el, vol) = with_mesh(s, bid, |m| (sm_poly::dual_eligibility(m), tet_volume(m)));
            println!(
                "NOTE B1 (ii) after VOLTET: volume {vol:.12} (2 pi {two_pi:.12}, rel {:.2e}), eligibility {:?}",
                (vol - two_pi) / two_pi,
                el.map(|e| (e.non_delaunay_faces, e.outside_circumcentres))
            );
            rows.check(5, ((vol - two_pi) / two_pi).abs() < 1e-12, || format!("VOLTET volume {vol} vs 2 pi"));
            let r = s.call(Request::Apply {
                op: "mesh.to_poly".into(),
                params: json!({"mesh": bid.to_string(), "dual": "circumcentric", "keep_source": true}),
                version: None,
            });
            println!(
                "NOTE B1 (ii) circumcentric after VOLTET: {}",
                r.map_or_else(|x| x.to_string().split(" --> ").next().unwrap_or("").chars().take(200).collect(), |_| "built".to_owned())
            );
        }
        Err(x) => rows.fail(5, format!("VOLTET: {x}")),
    }
    // Leg C on leg B: the tet mesh of leg B (its circumcentric dual was refused, nothing is substituted).
    println!("NOTE C1 leg C on leg B: no circumcentric mesh exists (refused above); the sweep below is on the tet mesh");
    let v = s.call(Request::ScriptRun {
        text: format!("let sw = mesh.sweep_order(mesh: {bid}, quadrature: {{kind: \"level_symmetric\", order: 4}})\nsession.export(\"b_s4.smsh\", mesh: sw.mesh[0])\n"),
        path: None,
        includes: Default::default(),
    });
    match v {
        Ok(_) => match decode(&proj.join("b_s4.smsh")) {
            Ok(d) => {
                let all = graph_rows(rows, "b_s4.smsh (tets)", &d, 1e-12);
                println!(
                    "NOTE C1 b_s4.smsh: {} tets, SCCs of size >= 2 per direction {:?}",
                    d.cell_ids.len(),
                    all.iter().map(|(_, e)| e.cycles).collect::<Vec<_>>()
                );
            }
            Err(x) => rows.fail(6, format!("b_s4.smsh: {x}")),
        },
        Err(x) => rows.fail(6, format!("sweep_order on the tet mesh: {x}")),
    }
}

// ------------------------------------------------------------------ the scripted lattice (D1)

fn lattice_control(rows: &mut Rows) {
    let dir = scratch("lattice");
    let mut s = Server::create(standard_with(Some(AUTHOR.into()), Some(TIME.into())), dir.join("proj"), "w5l").map_err(e).expect("server");
    let text = read_text(&repo().join("tools/w4_pin_ogrid.smesh"));
    let v = match s.call(Request::ScriptRun { text, path: None, includes: Default::default() }) {
        Ok(v) => v,
        Err(x) => {
            rows.fail(9, format!("w4_pin_ogrid: {x} {}", x.data["rendered"].as_str().unwrap_or("")));
            return;
        }
    };
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let mid = printed(&out).get("mesh").and_then(|m| m.parse::<EntityId>().ok()).expect("mesh id");
    let info = query(&mut s, "mesh.poly_info", json!({"mesh": mid.to_string()})).expect("poly_info");
    let cells = info["cells"].as_u64().unwrap_or(0);
    rows.eq(9, "lattice convex cells", &info["convex_cells"].as_u64().unwrap_or(1), &cells);
    rows.check(9, info["max_cell_convexity"].as_f64().unwrap_or(1.0) < 1e-12, || {
        format!("lattice convexity {}", info["max_cell_convexity"])
    });
    let q = query(&mut s, "mesh.quality", json!({"mesh": mid.to_string(), "profile": "openfoam"})).expect("quality");
    let no = q["metrics"].as_array().and_then(|m| m.iter().find(|x| x["metric"] == "non_orthogonality").cloned()).unwrap_or_default();
    let (mean, max) = (no["summary"]["mean"].as_f64().unwrap_or(f64::NAN), no["summary"]["max"].as_f64().unwrap_or(f64::NAN));
    println!(
        "NOTE D1 scripted 3x3 lattice (ref_mini3x3_h2 meshes but at 67.4 degrees max non-orth, PROBE): {cells} cells, convexity {}, non-orthogonality mean {mean:.3} max {max:.2} (PROBE 5.26 / 28.0)",
        info["max_cell_convexity"]
    );
    rows.check(9, max <= 30.0, || format!("lattice non-orthogonality {max} > 30"));
    rows.check(9, max <= 28.1, || format!("lattice non-orthogonality {max} worse than PROBE 28.0"));
    let path = dir.join("proj").join("lat.smsh");
    if let Err(x) = s.call(Request::ScriptRun {
        text: format!("session.export(\"lat.smsh\", mesh: {mid})\n"),
        path: None,
        includes: Default::default(),
    }) {
        rows.fail(9, format!("export: {x}"));
        return;
    }
    match decode(&path) {
        Ok(d) => {
            let g = geo(&d);
            geometry_rows(rows, 9, "lat.smsh", &d, &g);
            let gcv = file_volumes(&d);
            let total: f64 = gcv.iter().sum();
            rows.check(9, ((total - 9.0 * 1.5876) / total).abs() < 1e-12, || format!("lattice total {total}"));
            let sv = set_volumes(&d, &gcv);
            let disk = PI * 0.16;
            rows.check(9, ((sv.get("fuel").copied().unwrap_or(0.0) - 9.0 * disk) / (9.0 * disk)).abs() < 1e-12, || {
                format!("fuel set {:?}", sv.get("fuel"))
            });
            rows.check(9, ((sv.get("moderator").copied().unwrap_or(0.0) - 9.0 * (1.5876 - disk)) / total).abs() < 1e-12, || {
                format!("moderator set {:?}", sv.get("moderator"))
            });
        }
        Err(x) => rows.fail(9, format!("lat.smsh: {x}")),
    }
}

// ------------------------------------------------------------------ corpus legs (skip when the corpus is absent)

fn corpus_dir() -> PathBuf {
    std::env::var_os("SM_REFCORPUS_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".cache/smart-mesh/refcorpus")))
        .unwrap_or_default()
}

/// Leg B on the STEP pin of the reference corpus (`step-clean-pin`, size 0.1), and leg C on its tets.
#[test]
fn corpus_step_pin_leg_b() {
    let step = corpus_dir().join("step-clean-pin/step-clean-pin.step");
    if !step.is_file() {
        println!("SKIP corpus_step_pin_leg_b: {} not found (set SM_REFCORPUS_DIR)", step.display());
        return;
    }
    // Own tree: the tests of this file run concurrently in one process.
    struct StepCleanup(PathBuf);
    impl Drop for StepCleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("milestone_w5_transport-step-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("step dir");
    let _cleanup = StepCleanup(dir.clone());
    let mut rows = Rows::default();
    let proj = dir.join("proj");
    let mut s = Server::create(standard_with(Some(AUTHOR.into()), Some(TIME.into())), &proj, "w5s").map_err(e).expect("server");
    std::fs::copy(&step, proj.join("pin.step")).expect("copy step");
    let text = "let st = session.stage(\"pin.step\")\n\
        let imp = model.import_step(source: {sha256: st.sha256})\n\
        mesh.size(targets: all volumes, size: 0.1)\n\
        mesh.scheme(targets: all volumes, scheme: \"tetmesh\", params: {delaunay: \"protect\"})\n\
        let m = mesh.run(targets: all volumes, conform: {})\n\
        print \"mesh\", m.mesh[0]\n\
        let sw = mesh.sweep_order(mesh: m.mesh[0], quadrature: {kind: \"level_symmetric\", order: 4})\n\
        session.export(\"step_s4.smsh\", mesh: sw.mesh[0])\n";
    let t = std::time::Instant::now();
    let v = s
        .call(Request::ScriptRun { text: text.into(), path: None, includes: Default::default() })
        .unwrap_or_else(|x| panic!("step pin: {x} {}", x.data["rendered"].as_str().unwrap_or("")));
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let id = printed(&out).get("mesh").and_then(|m| m.parse::<EntityId>().ok()).expect("mesh id");
    let (el, enc, vol, n, r180) = with_mesh(&s, id, |m| {
        (
            sm_poly::dual_eligibility(m),
            sm_poly::encroached_wall_triangles(m).len(),
            tet_volume(m),
            m.cell_count(),
            sm_poly::reflex_wall_edges(m, 180.0).len(),
        )
    });
    println!(
        "NOTE B2 STEP pin 0.1 ({:.1} s): {n} tets, volume {vol:.9}, encroached {enc}, eligibility {:?}, reflex wall edges at 180: {r180}",
        t.elapsed().as_secs_f64(),
        el.as_ref().map(|e| (e.non_delaunay_faces, e.outside_circumcentres, e.interior_faces, e.wall_triangles))
    );
    let r = s.call(Request::Apply {
        op: "mesh.to_poly".into(),
        params: json!({"mesh": id.to_string(), "dual": "circumcentric", "keep_source": true}),
        version: None,
    });
    match r {
        Ok(_) => println!("NOTE B2 STEP pin: circumcentric to_poly built"),
        Err(x) => {
            let m = x.to_string();
            println!(
                "NOTE B2 STEP pin: circumcentric to_poly refused: {}",
                m.split(" --> ").next().unwrap_or("").chars().take(300).collect::<String>()
            );
            println!("NOTE B2 this output is not an E4 transport mesh (W5 OR-e)");
        }
    }
    match decode(&proj.join("step_s4.smsh")) {
        Ok(d) => {
            let all = graph_rows(&mut rows, "step_s4.smsh (tets)", &d, 1e-12);
            println!(
                "NOTE C2 STEP pin tets: {} cells, SCCs of size >= 2 per direction {:?}",
                d.cell_ids.len(),
                all.iter().map(|(_, e)| e.cycles).collect::<Vec<_>>()
            );
        }
        Err(x) => rows.fail(6, format!("step_s4.smsh: {x}")),
    }
    for (row, fails) in &rows.fails {
        for f in fails {
            println!("FAIL row{row} {f}");
        }
    }
    assert!(rows.fails.is_empty());
}

/// Leg A's recipe on the lattice deck: 36 intervals per circle, `orth` on the moderator end faces, `hex_only`, VOLFIT on every cylinder face.
const MINI: &str = r#"
for e in all edges {
  let me = model.measure(entity: e)
  let dx = me.bbox.hi[0] - me.bbox.lo[0]
  let dy = me.bbox.hi[1] - me.bbox.lo[1]
  let dz = me.bbox.hi[2] - me.bbox.lo[2]
  if me.length > ((dx * dx + dy * dy + dz * dz) ** 0.5) * 1.000001 {
    mesh.intervals(targets: e, count: 36)
  }
}
mesh.size(targets: all volumes, size: 0.3)
for f in all faces {
  let mf = model.measure(entity: f)
  let w = mf.bbox.hi[0] - mf.bbox.lo[0]
  if w > 1.25 and mf.bbox.hi[2] - mf.bbox.lo[2] < 0.01 and mf.bbox.lo[2] < 0.0 and mf.area < 1.5 {
    mesh.scheme(targets: f, scheme: "ogrid", params: {orth: true})
  }
}
let au = mesh.auto(strategy: "hex_only")
let m = mesh.run(targets: all volumes)
print "cells", mesh.info(mesh: m.mesh[0]).cells
let cyl = all faces - all faces
for f in all faces {
  let bb = model.measure(entity: f).bbox
  if bb.hi[2] - bb.lo[2] > 1.5 and bb.hi[0] - bb.lo[0] > 0.8 and bb.hi[1] - bb.lo[1] > 0.8 and bb.hi[0] - bb.lo[0] < 1.22 {
    set cyl = cyl | f
  }
}
print "ncyl", count(cyl)
mesh.preserve_volume(mesh: m.mesh[0], surfaces: cyl)
let pj = mesh.poly_info(mesh: m.mesh[0])
print "convex", pj.convex_cells, pj.cells, pj.max_cell_convexity, pj.max_nonplanarity
let q = mesh.quality(mesh: m.mesh[0], profile: "openfoam")
for mt in q.metrics {
  print "metric", mt.metric, mt.summary.mean, mt.summary.max
}
"#;

/// PROBE item 2 at INT: `ref_mini3x3_h2` with `align_seams` and `hex_only` (reported; the leg falls back to the scripted lattice).
#[test]
fn mini3x3_h2_probe() {
    let dir = repo().join("crates/sm-csgio/tests/fixtures/openmc/ref_mini3x3_h2");
    let mut s = Server::new(standard_with(Some("tester".into()), Some("2026-12-10T00:00:00Z".into()))).expect("server");
    let b64 = |p: PathBuf| {
        const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let b = std::fs::read(p).expect("deck");
        let mut o = String::new();
        for c in b.chunks(3) {
            let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
            for i in 0..4 {
                o.push(if i <= c.len() { T[((n >> (18 - 6 * i)) & 63) as usize] as char } else { '=' });
            }
        }
        o
    };
    s.call(Request::Apply {
        op: "model.import_openmc".into(),
        params: json!({"geometry": {"inline": b64(dir.join("geometry.xml"))}, "materials": {"inline": b64(dir.join("materials.xml"))}, "options": {"align_seams": true}}),
        version: None,
    })
    .unwrap_or_else(|x| panic!("import: {x}"));
    let r = s.call(Request::ScriptRun { text: MINI.into(), path: None, includes: Default::default() });
    match r {
        Ok(v) => {
            let out = v["output"].as_str().unwrap_or("").to_owned();
            let c: Vec<String> = lines_of(&out, "convex").into_iter().next().unwrap_or_default();
            let no = lines_of(&out, "metric").into_iter().find(|l| l[0] == "non_orthogonality").unwrap_or_default();
            let met = no.get(2).and_then(|m| m.parse::<f64>().ok()).is_some_and(|m| m <= 30.0);
            println!(
                "NOTE D1 ref_mini3x3_h2 MESHED (hex_only + orth + VOLFIT): cells {}, convex {:?}, non-orthogonality mean {:?} max {:?} (E6 bound 30 degrees: {})",
                lines_of(&out, "cells")[0][0],
                c,
                no.get(1),
                no.get(2),
                if met { "met" } else { "NOT met, so the lattice leg uses the scripted lattice" }
            );
            assert_eq!(c.first(), c.get(1), "every cell convex");
        }
        Err(x) => {
            let m = x.data["rendered"].as_str().unwrap_or("").lines().next().unwrap_or("").chars().take(300).collect::<String>();
            println!("NOTE D1 ref_mini3x3_h2 refused here (leg A uses the scripted lattice): {m}");
        }
    }
}
