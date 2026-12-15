//! W6-5 EST: the cell estimate errs high on every route (ruling F11 item 6).
//!
//! `mesh.plan` prints the estimate (`Driver::estimate_cells`, or its face form), `mesh.run` makes
//! the mesh; each row asserts `actual <= estimate` and, for a mesh of at least `MIN_ACT` cells,
//! `estimate <= factor * actual`. Rows are in-repo shapes and the committed `ref_pin_h2` deck, plus
//! the `openmc-mini-3x3` corpus deck when `SM_REFCORPUS_DIR` (default
//! `~/.cache/smart-mesh/refcorpus`) has it. The table is printed (`--nocapture`).
//!
//! Factors: structured routes (hex by map, ogrid or pave plus sweep; wedges by trimesh plus sweep)
//! `STRUCTURED_FACTOR`; tets `TET_FACTOR`. Both hold for a uniform size on the in-repo shapes.
//! They do not hold on the corpus pin at a fine size (`openmc-pin`, hex, `mesh.size` 0.05: 2.91; with `mesh.default_size` 2.88): that row
//! states `CORPUS_PIN_FACTOR`, the real maximum on the table. A graded size field that
//! coarsens inward (the thickness field on the pin and mini decks) can make the estimate higher
//! than the factor: the estimate sees the boundary spacing only. Those rows state their own
//! factor.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use sm_protocol::{Endpoint, Request};
use sm_server::{Server, standard_with};

/// Upper factor on structured routes with a uniform size (the measured worst is 2.3: `pave` around
/// a hole at 0.1).
const STRUCTURED_FACTOR: f64 = 2.5;
/// Upper factor on the corpus `openmc-pin` hex row at size 0.05, where the estimate is 2.91 times the
/// cells (`mesh.size 0.05` on all volumes; 2.88 with `mesh.default_size`; the largest ratio of the whole table; the thin gaps of the pin make `pave` and `ogrid` denser
/// than the density factors say). The statement "at most 2.5" holds on the in-repo shapes only.
const CORPUS_PIN_FACTOR: f64 = 3.0;
/// Upper factor on tets with a uniform size (the measured worst is 1.4 here, 2.3 on the intake rows).
const TET_FACTOR: f64 = 2.0;
/// The upper factor is only checked from this many cells: a mesh of a handful of cells has no
/// proportion to keep.
const MIN_ACT: u64 = 50;

fn server() -> Server {
    Server::new(standard_with(Some("tester".into()), Some("2026-12-14T00:00:00Z".into()))).expect("server")
}

fn b64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            out.push(if i <= c.len() { T[((n >> (18 - 6 * i)) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

fn imported(dir: &Path) -> Server {
    let geometry = std::fs::read(dir.join("geometry.xml")).expect("geometry.xml");
    let materials = std::fs::read(dir.join("materials.xml")).expect("materials.xml");
    let mut s = server();
    s.call(Request::Apply {
        op: "model.import_openmc".into(),
        params: json!({"geometry": {"inline": b64(&geometry)}, "materials": {"inline": b64(&materials)}}),
        version: None,
    })
    .unwrap_or_else(|e| panic!("import: {e} {}", e.data));
    s
}

fn script(s: &mut Server, text: &str) -> Value {
    s.call(Request::ScriptRun { text: text.into(), path: None, includes: Default::default() })
        .unwrap_or_else(|e| panic!("script: {e} {}\n{text}", e.data["rendered"].as_str().unwrap_or("")))
}

fn pin_deck() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sm-csgio/tests/fixtures/openmc/ref_pin_h2")
}

fn corpus_deck(name: &str) -> Option<PathBuf> {
    let root = std::env::var_os("SM_REFCORPUS_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".cache/smart-mesh/refcorpus")))?;
    let d = root.join(name);
    d.join("geometry.xml").exists().then_some(d)
}

fn mini_deck() -> Option<PathBuf> {
    corpus_deck("openmc-mini-3x3")
}

fn number(out: &str, key: &str) -> u64 {
    out.lines()
        .find_map(|l| l.strip_prefix(key))
        .and_then(|r| r.trim().parse().ok())
        .unwrap_or_else(|| panic!("no `{key}` in the output:\n{out}"))
}

/// The schemes of the planned surfaces and volumes (`pave`, `ogrid`, ...), for the table.
fn schemes(out: &str) -> String {
    let mut v: Vec<String> =
        out.lines().filter_map(|l| l.strip_prefix("ent ")).filter(|l| !l.starts_with("curve")).map(str::to_owned).collect();
    v.sort();
    v.dedup();
    v.iter().map(|s| s.replace(' ', ":")).collect::<Vec<_>>().join(",")
}

/// One row of the table.
struct Row {
    name: String,
    est: u64,
    act: u64,
    factor: f64,
    schemes: String,
}

impl Row {
    fn ratio(&self) -> f64 {
        self.est as f64 / self.act as f64
    }
    fn print(&self) {
        println!(
            "{:<34} estimate {:>9} actual {:>9} ratio {:>5.2} (limit {:.1}) {}",
            self.name,
            self.est,
            self.act,
            self.ratio(),
            self.factor,
            self.schemes
        );
    }
    /// The failure of the property, if any.
    fn failure(&self) -> Option<String> {
        if self.est < self.act {
            return Some(format!("{}: estimate {} is below the {} cells made", self.name, self.est, self.act));
        }
        (self.act >= MIN_ACT && self.ratio() > self.factor).then(|| {
            format!("{}: estimate {} is {:.2}x the {} cells made (limit {})", self.name, self.est, self.ratio(), self.act, self.factor)
        })
    }
}

/// The plan's estimate, then the mesh, of the script `body` (after the model and the sizing).
const POST: &str = "let pl = mesh.plan(targets: all volumes)\nprint \"estimated\", pl.estimated_cells\nfor en in pl.entities {\n  print \"ent\", en.kind, en.scheme\n}\nlet m = mesh.run(targets: all volumes)\nlet mi = mesh.info(mesh: m.mesh[0])\nprint \"cells\", mi.cells\n";

fn row(name: &str, mut s: Server, body: &str, factor: f64) -> Row {
    let v = script(&mut s, &format!("{body}{POST}"));
    let out = v["output"].as_str().unwrap_or_default();
    Row { name: name.to_owned(), est: number(out, "estimated"), act: number(out, "cells"), factor, schemes: schemes(out) }
}

/// The bottom caps (flat, below z = 0), for forcing the cap scheme of a swept volume.
fn caps(scheme: &str) -> String {
    format!(
        "let caps = all faces - all faces\n\
         for f in all faces {{\n  let fm = model.measure(entity: f)\n  \
         if (fm.bbox.hi[2] - fm.bbox.lo[2]) < 0.000000001 and fm.bbox.lo[2] < 0.0 {{\n    set caps = caps | f\n  }}\n}}\n\
         mesh.scheme(targets: caps, scheme: \"{scheme}\")\nmesh.scheme(targets: all volumes, scheme: \"sweep\")\n\
         let au = mesh.auto(strategy: \"default\")\n"
    )
}

const BRICK: &str = "let b = model.create_brick(x: 2.0, y: 3.0, z: 1.5)\n";
const CYL: &str = "let c = model.create_cylinder(height: 2.0, radius: 1.0)\n";
const SPHERE: &str = "let c = model.create_sphere(radius: 1.0)\n";
const HEX6: &str = "let c = model.create_prism(sides: 6, height: 1.0, radius: 1.0)\n";
/// A pin cell's water: a square with a round hole (thin gap to the sides), where `pave` makes
/// about 2.7 times the cells `area / h^2` suggests.
const HOLE: &str = "let b = model.create_brick(x: 1.26, y: 1.26, z: 1.0)\nlet c = model.create_cylinder(height: 3.0, radius: 0.475)\n\
                    let r = model.subtract(targets: [b.body], tools: [c.body])\n";
/// An L-shaped prism: the swept face is meshed by `submap`.
const LSHAPE: &str = "let a = model.create_brick(x: 2.0, y: 1.0, z: 1.0)\nlet b = model.create_brick(x: 1.0, y: 2.0, z: 1.0)\n\
                      model.move(entities: [b.body], delta: [-0.5, 0.5, 0.0])\nlet u = model.unite(bodies: [a.body, b.body])\n";
const MIXED: &str = "let c = model.create_cylinder(height: 2.0, radius: 1.0)\nlet sp = model.create_sphere(radius: 1.0)\n\
                     model.move(entities: [sp.body], delta: [4.0, 0.0, 0.0])\n";

fn size(h: f64) -> String {
    format!("mesh.default_size(size: {h})\n")
}

fn auto(strategy: &str) -> String {
    format!("let au = mesh.auto(strategy: \"{strategy}\")\n")
}

fn report(rows: &[Row]) {
    println!("\n{:<34} {:>18} {:>16} {:>11}", "row", "estimate", "actual", "ratio");
    let mut failures = Vec::new();
    for r in rows {
        r.print();
        failures.extend(r.failure());
    }
    assert!(failures.is_empty(), "the estimate must err high, within the stated factor:\n{}", failures.join("\n"));
}

#[test]
fn structured_routes_err_high_within_the_factor() {
    let f = STRUCTURED_FACTOR;
    let mut rows = Vec::new();
    // Map: exact.
    for h in [0.5, 0.2] {
        rows.push(row(&format!("brick map {h}"), server(), &format!("{BRICK}{}{}", size(h), auto("hex_only")), f));
    }
    // Wedges by trimesh plus sweep.
    for h in [0.5, 0.2] {
        rows.push(row(&format!("brick wedge {h}"), server(), &format!("{BRICK}{}{}", size(h), auto("prism")), f));
        rows.push(row(&format!("hexagon wedge {h}"), server(), &format!("{HEX6}{}{}", size(h), auto("prism")), f));
        rows.push(row(&format!("cylinder wedge {h}"), server(), &format!("{CYL}{}{}", size(h), auto("prism")), f));
    }
    // Submap: an L-shaped face.
    for h in [0.5, 0.2, 0.1] {
        rows.push(row(&format!("L-shape default {h}"), server(), &format!("{LSHAPE}{}{}", size(h), auto("default")), f));
        rows.push(row(&format!("L-shape wedge {h}"), server(), &format!("{LSHAPE}{}{}", size(h), auto("prism")), f));
    }
    // O-grid plus sweep (the default picks ogrid at 0.5 to 0.2) and pave plus sweep (at 0.1).
    // The largest row (about 270,000 cells): the margin must not drift down with the count.
    rows.push(row("cylinder default 0.03", server(), &format!("{CYL}{}{}", size(0.03), auto("default")), f));
    for h in [0.5, 0.3, 0.2, 0.1] {
        rows.push(row(&format!("cylinder default {h}"), server(), &format!("{CYL}{}{}", size(h), auto("default")), f));
    }
    for sch in ["ogrid", "pave"] {
        for h in [0.5, 0.2, 0.1] {
            rows.push(row(&format!("cylinder {sch}+sweep {h}"), server(), &format!("{CYL}{}{}", size(h), caps(sch)), f));
        }
    }
    // A face with a hole: o-grid, or pave with the thin gap.
    for h in [0.5, 0.3, 0.1] {
        rows.push(row(&format!("brick-hole default {h}"), server(), &format!("{HOLE}{}{}", size(h), auto("default")), f));
    }
    rows.push(row("brick-hole pave 0.2", server(), &format!("{HOLE}{}{}", size(0.2), caps("pave")), f));
    rows.push(row("brick-hole wedge 0.2", server(), &format!("{HOLE}{}{}", size(0.2), auto("prism")), f));
    // The committed pin deck: a uniform size, and the thickness field (graded: its own factor).
    let thick = "mesh.default_size(function: \"thickness\", params: {k: 0.25, tol: 0.00035, h_max: 0.65})\n";
    rows.push(row("pin deck default 0.2", imported(&pin_deck()), &format!("{}{}", size(0.2), auto("default")), f));
    rows.push(row("pin deck default 0.3", imported(&pin_deck()), &format!("{}{}", size(0.3), auto("default")), f));
    rows.push(row("pin deck default 1.0", imported(&pin_deck()), &format!("{}{}", size(1.0), auto("default")), f));
    rows.push(row("pin deck thickness hex", imported(&pin_deck()), &format!("{thick}{}", auto("default")), 2.5));
    rows.push(row("pin deck thickness wedge", imported(&pin_deck()), &format!("{thick}{}", auto("prism")), 2.5));
    report(&rows);
}

#[test]
fn tets_err_high_within_the_factor() {
    let f = TET_FACTOR;
    let mut rows = Vec::new();
    for h in [0.5, 0.2] {
        rows.push(row(&format!("brick tet {h}"), server(), &format!("{BRICK}{}{}", size(h), auto("tet")), f));
        rows.push(row(&format!("cylinder tet {h}"), server(), &format!("{CYL}{}{}", size(h), auto("tet")), f));
        rows.push(row(&format!("sphere tet {h}"), server(), &format!("{SPHERE}{}{}", size(h), auto("tet")), f));
        rows.push(row(&format!("brick-hole tet {h}"), server(), &format!("{HOLE}{}{}", size(h), auto("tet")), f));
        rows.push(row(&format!("L-shape tet {h}"), server(), &format!("{LSHAPE}{}{}", size(h), auto("tet")), f));
    }
    // The largest tet rows (about 40,000 and 65,000 tets).
    rows.push(row("sphere tet 0.1", server(), &format!("{SPHERE}{}{}", size(0.1), auto("tet")), f));
    rows.push(row("cylinder tet 0.1", server(), &format!("{CYL}{}{}", size(0.1), auto("tet")), f));
    report(&rows);
}

#[test]
fn a_mixed_wedge_and_tet_model_errs_high() {
    let mut rows = Vec::new();
    for h in [0.5, 0.3, 0.1] {
        rows.push(row(&format!("cylinder+sphere prism {h}"), server(), &format!("{MIXED}{}{}", size(h), auto("prism")), STRUCTURED_FACTOR));
    }
    report(&rows);
}

#[test]
fn the_mini_3x3_deck_errs_high_on_the_hex_and_wedge_routes() {
    let Some(d) = mini_deck() else {
        println!("SKIP mini 3x3: openmc-mini-3x3 not found (set SM_REFCORPUS_DIR)");
        return;
    };
    let thick = "mesh.default_size(function: \"thickness\", params: {k: 0.25, tol: 0.00035, h_max: 0.65})\n";
    // The thickness field coarsens inward, so the estimate (boundary spacing) is above the cells.
    let z = "let vert = all edges - all edges\nfor e in all edges {\n  let me = model.measure(entity: e)\n  if (me.bbox.hi[2] - me.bbox.lo[2]) > 1.0 {\n    set vert = vert | e\n  }\n}\nmesh.intervals(targets: vert, count: 10)\n";
    let c03 = "mesh.size(targets: all volumes, size: 0.3)\n";
    // The rows the task opened with: 0.60 and 0.85 before (estimate over cells).
    let rows = [
        row("mini 3x3 size 0.3 hex_only", imported(&d), &format!("{c03}{}", auto("hex_only")), STRUCTURED_FACTOR),
        row("mini 3x3 size 0.3, z 10 hex_only", imported(&d), &format!("{c03}{z}{}", auto("hex_only")), STRUCTURED_FACTOR),
        row("mini 3x3 thickness, z 10 hex", imported(&d), &format!("{thick}{z}{}", auto("default")), STRUCTURED_FACTOR),
        row("mini 3x3 thickness hex", imported(&d), &format!("{thick}{}", auto("default")), 2.5),
        row("mini 3x3 thickness wedge", imported(&d), &format!("{thick}{}", auto("prism")), 2.5),
    ];
    report(&rows);
}

#[test]
fn the_corpus_pin_at_a_fine_size_is_the_largest_ratio_of_the_table() {
    let Some(d) = corpus_deck("openmc-pin") else {
        println!("SKIP openmc-pin: not found (set SM_REFCORPUS_DIR)");
        return;
    };
    let rows = [
        row("openmc-pin hex default_size 0.05", imported(&d), &format!("{}{}", size(0.05), auto("default")), CORPUS_PIN_FACTOR),
        row(
            "openmc-pin hex mesh.size 0.05",
            imported(&d),
            &format!("mesh.size(targets: all volumes, size: 0.05)\n{}", auto("hex_only")),
            CORPUS_PIN_FACTOR,
        ),
    ];
    report(&rows);
    // The row is the reason the stated factor is not 2.5: keep it above, not at, the structured limit.
    let worst = rows.iter().map(Row::ratio).fold(0.0, f64::max);
    assert!(worst > STRUCTURED_FACTOR, "the corpus pin is {worst:.2} at most: the 2.5 statement would hold, update the docs");
}
