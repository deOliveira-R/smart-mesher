//! W6-11 LAYERS: level layers (`mesh.default_layers(mode: "level")`, `docs/design/w6/beavrs-quality.md`
//! section 12) on an analytic box and on the mini BEAVRS fixture.
//!
//! The analytic cases build a 2 x 2 x 10 box `C` whose vertical edges carry vertices at different heights,
//! because bricks next to it end at different heights (the imprint of a neighbour). With the option on,
//! every cell of `C` has its lower corners at one height and its upper corners at one height, and the layer
//! boundaries are the heights of the imprints plus the equal subdivisions of each slab. The fixture cases
//! mesh the 371 volumes of the 3x3 BEAVRS assembly (the settings of `beavrs_sweep.rs`) with the option off
//! and on and compare the two.

use std::collections::{BTreeMap, BTreeSet};

use crate::beavrs_sweep::{SIZING, lines, mini, nonconformal_faces, owner_volumes, sweepable};
use crate::prism::{imported, script};
use sm_core::EntityId;
use sm_layer_api::MeshLayer;
use sm_mesh_api::{CellIx, MeshRead};
use sm_server::{Server, standard_with};

/// Two heights this close are one (the horizontal test of a layer, in cm).
const FLAT: f64 = 1e-9;

/// The corner heights of every cell: `(volume serial, heights of the corners)`.
fn cell_heights(m: &dyn MeshRead) -> Vec<(u64, Vec<f64>)> {
    let co = m.coords();
    (0..m.cell_count())
        .map(|c| {
            let cx = CellIx::new(c);
            let z: Vec<f64> = m.cell_corners(cx).unwrap_or(&[]).iter().map(|v| co.z[v.get()]).collect();
            (m.cell_class(cx).entity.serial(), z)
        })
        .collect()
}

/// A cell is horizontal when its lower half of corners (by height) lie at one height and its upper half at one.
fn is_flat(z: &[f64]) -> bool {
    let mut z = z.to_vec();
    z.sort_by(f64::total_cmp);
    let h = z.len() / 2;
    let spread = |s: &[f64]| s[s.len() - 1] - s[0];
    z.len() >= 2 && spread(&z[..h]) <= FLAT && spread(&z[h..]) <= FLAT
}

/// Cells that are not horizontal, in total and per volume serial.
fn slanted(m: &dyn MeshRead) -> (usize, BTreeMap<u64, usize>) {
    let mut per: BTreeMap<u64, usize> = BTreeMap::new();
    let mut n = 0;
    for (v, z) in cell_heights(m) {
        if !is_flat(&z) {
            n += 1;
            *per.entry(v).or_default() += 1;
        }
    }
    (n, per)
}

// ------------------------------------------------------------------ the analytic box

/// `C` is 2 x 2 x 10 at `[0, 2]^2 x [0, 10]`. Four bricks on its sides end at 3 (right) and 7 (left).
const FOUR: &str = "model.create_brick(x: 2.0, y: 2.0, z: 10.0, center: [1.0, 1.0, 5.0])\n\
    model.create_brick(x: 2.0, y: 2.0, z: 3.0, center: [3.0, 1.0, 1.5])\n\
    model.create_brick(x: 2.0, y: 2.0, z: 7.0, center: [3.0, 1.0, 6.5])\n\
    model.create_brick(x: 2.0, y: 2.0, z: 7.0, center: [-1.0, 1.0, 3.5])\n\
    model.create_brick(x: 2.0, y: 2.0, z: 3.0, center: [-1.0, 1.0, 8.5])\n\
    model.imprint(bodies: all bodies)\nmodel.merge()\n";

/// `C` as above; two bricks stacked on its right side end together at 8 (one imprint height, on two columns).
const ONE: &str = "model.create_brick(x: 2.0, y: 2.0, z: 10.0, center: [1.0, 1.0, 5.0])\n\
    model.create_brick(x: 2.0, y: 2.0, z: 8.0, center: [3.0, 1.0, 4.0])\n\
    model.create_brick(x: 2.0, y: 2.0, z: 2.0, center: [3.0, 1.0, 9.0])\n\
    model.imprint(bodies: all bodies)\nmodel.merge()\n";

struct BoxRun {
    cells: Vec<(u64, Vec<f64>)>,
    /// The volume serial of `C`.
    c: u64,
    nonconformal: Vec<String>,
    out: String,
}

/// A box volume or face by its bounding box.
struct Bb {
    id: String,
    lo: [f64; 3],
    hi: [f64; 3],
}

fn parse_bb(out: &str, key: &str) -> Vec<Bb> {
    lines(out, key)
        .filter_map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            let n: Vec<f64> = w.get(1..)?.iter().map(|x| x.parse().unwrap_or(f64::NAN)).collect();
            (n.len() == 6).then(|| Bb { id: w[0].to_owned(), lo: [n[0], n[2], n[4]], hi: [n[1], n[3], n[5]] })
        })
        .collect()
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// Mesh the box model: `level` switches the option, `top` sweeps every meshed volume downward from its top
/// cap (else upward from its bottom cap), `all` meshes every volume (else only `C`).
fn box_run(model: &str, level: bool, top: bool, all: bool) -> BoxRun {
    let mut s = Server::new(standard_with(Some("tester".into()), Some("2026-12-18T00:00:00Z".into()))).expect("server");
    let found = script(
        &mut s,
        &format!(
            "{model}for v in all volumes {{\n  let vm = model.measure(entity: v)\n  print \"vol\", v, vm.bbox.lo[0], vm.bbox.hi[0], vm.bbox.lo[1], vm.bbox.hi[1], vm.bbox.lo[2], vm.bbox.hi[2]\n}}\n\
             for f in all faces {{\n  let fm = model.measure(entity: f)\n  print \"face\", f, fm.bbox.lo[0], fm.bbox.hi[0], fm.bbox.lo[1], fm.bbox.hi[1], fm.bbox.lo[2], fm.bbox.hi[2]\n}}\n"
        ),
    );
    let out = found["output"].as_str().unwrap_or_default().to_owned();
    let (vols, faces) = (parse_bb(&out, "vol"), parse_bb(&out, "face"));
    // C is the 2 x 2 x 10 box at the origin.
    let cv = vols
        .iter()
        .find(|v| same(v.lo[0], 0.0) && same(v.hi[0], 2.0) && same(v.lo[1], 0.0) && same(v.hi[1], 2.0) && same(v.hi[2], 10.0))
        .expect("C");
    let meshed: Vec<&Bb> = if all { vols.iter().collect() } else { vec![cv] };
    // The cap of a volume at height `z`: the horizontal face with the volume's own footprint.
    let cap = |v: &Bb, z: f64| -> String {
        faces
            .iter()
            .find(|f| same(f.lo[2], z) && same(f.hi[2], z) && (0..2).all(|k| same(f.lo[k], v.lo[k]) && same(f.hi[k], v.hi[k])))
            .unwrap_or_else(|| panic!("a cap of {} at z = {z}", v.id))
            .id
            .clone()
    };
    let ends: Vec<(String, String, String)> = meshed
        .iter()
        .map(|v| {
            let (b, t) = (cap(v, v.lo[2]), cap(v, v.hi[2]));
            if top { (v.id.clone(), t, b) } else { (v.id.clone(), b, t) }
        })
        .collect();
    let mut setup = String::new();
    for (v, src, tgt) in &ends {
        setup.push_str(&format!("mesh.scheme(targets: [{v}], scheme: \"sweep\", params: {{source: [\"{src}\"], target: [\"{tgt}\"]}})\n"));
    }
    // Only the sources that no meshed volume has as its target are meshed by the triangle mesher; the others are copies.
    let roots: BTreeSet<&String> = ends.iter().filter(|(_, s, _)| !ends.iter().any(|(_, _, t)| t == s)).map(|(_, s, _)| s).collect();
    for r in roots {
        setup.push_str(&format!("mesh.scheme(targets: [{r}], scheme: \"trimesh\")\n"));
    }
    let layers = if level { "mesh.default_layers(mode: \"level\")\n" } else { "" };
    let sel = format!("[{}]", meshed.iter().map(|v| v.id.as_str()).collect::<Vec<_>>().join(", "));
    let v = script(
        &mut s,
        &format!(
            "{layers}mesh.size(targets: all volumes, size: 2.5)\n{setup}let au = mesh.auto(strategy: \"default\", targets: {sel})\nlet m = mesh.run(targets: {sel})\nprint \"mesh\", m.mesh[0]\n"
        ),
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let id: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().unwrap_or_else(|_| panic!("mesh id in {out}"));
    let state = s.workspace().state();
    let m = state.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
    BoxRun {
        cells: cell_heights(m),
        c: cv.id.trim_start_matches("Volume#").parse().expect("serial"),
        nonconformal: nonconformal_faces(m),
        out,
    }
}

/// The distinct corner heights of the cells of volume `v`, to 1e-9.
fn boundaries(r: &BoxRun, v: u64) -> BTreeSet<i64> {
    r.cells.iter().filter(|(c, _)| *c == v).flat_map(|(_, z)| z.iter().map(|x| (x * 1e9).round() as i64)).collect()
}

fn near(set: &BTreeSet<i64>, want: &[f64]) -> bool {
    let got: Vec<f64> = set.iter().map(|k| *k as f64 * 1e-9).collect();
    got.len() == want.len() && got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-8)
}

#[test]
fn off_the_four_edge_box_has_slanted_layers_and_on_every_cell_is_horizontal_at_the_imprint_heights() {
    let off = box_run(FOUR, false, false, false);
    let n_off = off.cells.iter().filter(|(v, z)| *v == off.c && !is_flat(z)).count();
    assert!(n_off > 0, "the control: without the option the box has slanted cells ({})", off.out);
    let on = box_run(FOUR, true, false, false);
    let mine: Vec<_> = on.cells.iter().filter(|(v, _)| *v == on.c).collect();
    assert!(!mine.is_empty());
    assert!(mine.iter().all(|(_, z)| is_flat(z)), "a cell of C is slanted with the option on");
    // Imprints at 3 (right) and 7 (left), goal 2.5: slabs 3, 4, 3 take 1, 2, 1 intervals.
    let b = boundaries(&on, on.c);
    assert!(near(&b, &[0.0, 3.0, 5.0, 7.0, 10.0]), "layer boundaries {:?}", b.iter().map(|k| *k as f64 * 1e-9).collect::<Vec<_>>());
    // The cap of C has a centre node (4 triangles per layer): 4 layers of 4 cells. Without the option the
    // solver ties the k-th edge of every column (1.2 and 2.8 against 2.8 and 1.2 layers of goal) and gives
    // every column 2 layers, 8 cells: the count of this toy moves by design, and its cause is that tie, which
    // the closure replaces by the counts of the slabs.
    assert_eq!(mine.len(), 16);
    assert_eq!(off.cells.iter().filter(|(v, _)| *v == off.c).count(), 8);
}

#[test]
fn the_box_with_one_imprinted_column_has_the_same_layers_swept_from_the_bottom_and_from_the_top() {
    // The imprint at 8 sits on one vertical edge: slabs 8 and 2 take 3 and 1 intervals, the nodes of the
    // edge are at 0, 2.667, 5.333, 8, 10 whichever cap the sweep starts from.
    let want = [0.0, 8.0 / 3.0, 16.0 / 3.0, 8.0, 10.0];
    for top in [false, true] {
        let r = box_run(ONE, true, top, false);
        let mine: Vec<_> = r.cells.iter().filter(|(v, _)| *v == r.c).collect();
        assert!(!mine.is_empty());
        assert!(mine.iter().all(|(_, z)| is_flat(z)), "swept from the top: {top}");
        let b = boundaries(&r, r.c);
        assert!(near(&b, &want), "swept from the top: {top}: {:?}", b.iter().map(|k| *k as f64 * 1e-9).collect::<Vec<_>>());
    }
}

#[test]
fn meshing_the_neighbours_with_it_is_conformal_and_horizontal_everywhere() {
    let r = box_run(FOUR, true, false, true);
    assert!(r.nonconformal.is_empty(), "not conformal: {:?}", r.nonconformal);
    let bad = r.cells.iter().filter(|(_, z)| !is_flat(z)).count();
    assert_eq!(bad, 0, "slanted cells among all five volumes");
}

// ------------------------------------------------------------------ the mini BEAVRS fixture

/// The box of the 3x3 fixture: `(3 * 1.25984)^2 * 460`.
const BOX: f64 = 3.0 * 1.25984 * 3.0 * 1.25984 * 460.0;

/// What one meshed run of the sweepable volumes says (`mesh_sweepable` of `beavrs_sweep.rs`, with the option).
struct Mini {
    out: String,
    state: String,
    cells: usize,
    slanted: usize,
    slanted_volumes: BTreeMap<u64, usize>,
    nonconformal: Vec<String>,
}

fn mini_run(level: bool) -> Mini {
    let (ok, _) = sweepable();
    let list = ok.join(", ");
    let mut s = imported(&mini());
    let layers = if level { "mesh.default_layers(mode: \"level\")\n" } else { "" };
    let v = script(
        &mut s,
        &format!(
            "{layers}{SIZING}let sel = [{list}]\n\
             let au = mesh.auto(strategy: \"prism\", targets: sel)\n\
             let lr = mesh.level_report(targets: sel)\nprint \"report\", lr.pieces, lr.asking, lr.reached, lr.reached_not_asking, lr.marked_edges, lr.marks, lr.unreached, lr.layers_rule, lr.layers, lr.refined, lr.min_weight\nprint \"report_distance\", lr.distance\n\
             let m = mesh.run(targets: sel)\n\
             let val = mesh.validate(mesh: m.mesh[0])\nprint \"valid\", val.valid, val.total\nprint \"valid_codes\", val.by_code\n\
             let q0 = mesh.quality(mesh: m.mesh[0], profile: \"openfoam\")\nfor mt in q0.metrics {{\n  print \"pre\", mt.metric, mt.n_fail, mt.summary.max, mt.summary.min\n}}\n\
             let cyl = all faces - all faces\nfor f in all faces {{\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {{\n    set cyl = cyl | f\n  }}\n}}\n\
             mesh.preserve_volume(mesh: m.mesh[0], surfaces: cyl)\n\
             let mi = mesh.info(mesh: m.mesh[0])\nprint \"mesh\", m.mesh[0]\nprint \"cells\", mi.cells\nprint \"shapes\", mi.cell_shapes\nprint \"hashes\", mi.topology_hash, mi.geometry_hash\nprint \"by_owner\", mi.volume_by_owner\n\
             let val2 = mesh.validate(mesh: m.mesh[0])\nprint \"final_valid\", val2.valid, val2.total\nprint \"bycode\", val2.by_code\nlet val3 = mesh.validate(mesh: m.mesh[0], planarity: 0.001)\nprint \"loose\", val3.valid, val3.total\n\
             let q = mesh.quality(mesh: m.mesh[0], profile: \"openfoam\")\nfor mt in q.metrics {{\n  print \"metric\", mt.metric, mt.n_fail, mt.summary.max, mt.summary.min\n}}\n\
             for v in all volumes {{\n  let vm = model.measure(entity: v)\n  print \"cad\", v, vm.volume\n}}\n"
        ),
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let id: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().unwrap_or_else(|_| panic!("mesh id in {out}"));
    let state = s.workspace().state();
    let m = state.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
    let (slanted, slanted_volumes) = slanted(m);
    Mini { cells: m.cell_count(), slanted, slanted_volumes, nonconformal: nonconformal_faces(m), state: format!("{:?}", state.hash()), out }
}

/// `n_fail` of a metric of the `metric` (after the move) or `pre` rows.
fn n_fail(out: &str, key: &str, metric: &str) -> usize {
    lines(out, key)
        .find_map(|l| {
            let mut w = l.split_whitespace();
            (w.next() == Some(metric)).then(|| w.next().and_then(|n| n.parse().ok()))?
        })
        .unwrap_or_else(|| panic!("no `{key} {metric}` row in {out}"))
}

/// The total of a `valid` row (`true 0`, `false 37801`).
fn total(out: &str, key: &str) -> usize {
    lines(out, key)
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("no `{key}` row in {out}"))
}

/// The end test of LAYERS, option on against option off, on the mini fixture with the settings of
/// `beavrs_sweep.rs` (k 0.25, tol 3.5e-4, h_max 0.65, 10 cm axial).
///
/// Criteria (never edited to fit a result): no wedge is slanted, the mesh is conformal, every volume has its
/// CAD volume, the interpolation weight fails nowhere, and the mesh is valid at least as well as before
/// (the counts of the red gate, before and after the move, are not worse). The cell count is a count: the
/// closure predicts the option adds none.
#[test]
fn level_layers_make_every_wedge_of_the_mini_beavrs_mesh_horizontal() {
    let off = mini_run(false);
    let on = mini_run(true);
    let one = |r: &Mini, k: &str| lines(&r.out, k).next().unwrap_or("").to_owned();
    println!("LAYERS|cells|off {}|on {}", off.cells, on.cells);
    println!(
        "LAYERS|slanted|off {} in {} volumes|on {} in {} volumes",
        off.slanted,
        off.slanted_volumes.len(),
        on.slanted,
        on.slanted_volumes.len()
    );
    println!(
        "LAYERS|valid before the move|off {} {}|on {} {}",
        one(&off, "valid"),
        one(&off, "valid_codes"),
        one(&on, "valid"),
        one(&on, "valid_codes")
    );
    println!(
        "LAYERS|valid after the move|off {} {}|on {} {}",
        one(&off, "final_valid"),
        one(&off, "bycode"),
        one(&on, "final_valid"),
        one(&on, "bycode")
    );
    println!(
        "LAYERS|quality before the move|off {:?}|on {:?}",
        lines(&off.out, "pre").collect::<Vec<_>>(),
        lines(&on.out, "pre").collect::<Vec<_>>()
    );
    println!(
        "LAYERS|quality after the move|off {:?}|on {:?}",
        lines(&off.out, "metric").collect::<Vec<_>>(),
        lines(&on.out, "metric").collect::<Vec<_>>()
    );
    println!(
        "LAYERS|report (pieces asking reached reached_not_asking marked_edges marks unreached layers_rule layers refined min_weight)|{}|distance {}",
        one(&on, "report"),
        one(&on, "report_distance")
    );
    // The control: the defect exists without the option.
    assert!(off.slanted > 0, "without the option the fixture has slanted wedges");
    // The criterion: none with it, in any piece.
    assert_eq!(on.slanted, 0, "slanted wedges with the option on, per volume {:?}", on.slanted_volumes);
    assert!(on.nonconformal.is_empty(), "not conformal: {:?}", on.nonconformal);
    for r in [&off, &on] {
        for key in ["valid_codes", "bycode"] {
            let codes = one(r, key);
            assert!(
                codes.trim_matches(['{', '}']).split(',').all(|c| c.trim().is_empty() || c.trim().starts_with("geom.planar")),
                "{key}: {codes}"
            );
        }
        assert_eq!(one(r, "loose"), "true 0", "no face off by 1e-3");
        let shapes = one(r, "shapes");
        assert!(shapes.starts_with("{Wedge: ") && !shapes.contains(','), "wedges only: {shapes}");
    }
    // The interpolation weight is a criterion (openfoam fail below 0.05): it fails nowhere.
    assert_eq!(n_fail(&on.out, "metric", "interpolation_weight"), 0);
    let other: Vec<String> = lines(&on.out, "metric")
        .filter(|m| !m.starts_with("non_orthogonality") && !m.starts_with("cell_determinant"))
        .filter(|m| m.split_whitespace().nth(1) != Some("0"))
        .map(str::to_owned)
        .collect();
    assert!(other.is_empty(), "failed quality metrics: {other:?}");
    // The cells: predicted unchanged (a count; restated with its cause if it moves).
    assert_eq!(on.cells, off.cells, "cells with the option and without");
    // Every volume has its CAD volume, and the volumes tile the box.
    let (ok, n) = sweepable();
    let mesh = owner_volumes(&one(&on, "by_owner"));
    let cad: BTreeMap<u64, f64> = lines(&on.out, "cad")
        .filter_map(|l| {
            let (id, v) = l.strip_prefix("Volume#")?.split_once(' ')?;
            Some((id.parse().ok()?, v.parse().ok()?))
        })
        .collect();
    assert_eq!(cad.len(), n);
    assert_eq!(mesh.len(), ok.len(), "one mesh volume per sweepable volume");
    let worst = mesh.iter().map(|(id, m)| (m - cad[id]).abs() / cad[id]).fold(0.0_f64, f64::max);
    println!("LAYERS|worst volume against CAD|{worst:.3e}");
    assert!(worst < 1e-9, "a volume differs from its CAD volume by {worst:.3e} relative");
    let refused: f64 = cad.iter().filter(|(id, _)| !mesh.contains_key(id)).map(|(_, c)| c).sum();
    assert!(((mesh.values().sum::<f64>() + refused) - BOX).abs() < 1e-9 * BOX);
}

/// CRITERION (end test of LAYERS): with the option on the mesh is valid at least as well as without it: the
/// findings of the red gate (`beavrs_sweep::the_mini_beavrs_mesh_is_valid_at_the_default_planarity`), before and
/// after the volume-preserving move, are not more. It is **red**: 37,801 and 50,367 without the option, 37,811 and
/// 50,409 with it. The per-face comparison of `docs/design/w6/layers/planar.rs` (job
/// `20261219-025031-w611-layers-planar4`) matches the quads of the two meshes by column (owner volume, model face,
/// centroid in x and y) and finds the extra findings are quads at 1.0 to 3.0 times the threshold
/// (`dev / sqrt(area) / 1e-6`), deviations of 2e-7 to 1e-6 cm, that a layer of another height moves across it: a
/// quad of the same deviation on a thinner layer has the smaller `sqrt(area)` and a larger ratio (Volume#527 and
/// #1158: 0.79 on the 8.16 cm layer without the option, 1.5 and 3.0 on the 0.562 cm layer with it; 16 each). The
/// quads at 118 times the threshold (7e-5 cm) of the old defect are in both meshes, one per column. The criterion
/// is not moved; the test fails until the orchestrator decides (a remedy in the shift, or a criterion argued on
/// its merits).
#[test]
fn the_levelled_mini_beavrs_mesh_is_valid_at_least_as_well_as_without_the_option() {
    let (off, on) = (mini_run(false), mini_run(true));
    for (key, what) in [("valid", "before the move"), ("final_valid", "after the move")] {
        let (a, b) = (total(&on.out, key), total(&off.out, key));
        println!("LAYERS|findings {what}|off {b}|on {a}");
        assert!(a <= b, "{what}: {a} findings with the option, {b} without");
    }
}

/// The same mesh with the option on, on a second run and on 1 and 4 threads (state, topology and geometry hash).
#[test]
fn the_levelled_mini_beavrs_mesh_is_deterministic_across_runs_and_threads() {
    let go = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("pool");
        pool.install(|| {
            let r = mini_run(true);
            (lines(&r.out, "hashes").next().unwrap_or("").to_owned(), r.state)
        })
    };
    let (one, four, again) = (go(1), go(4), go(1));
    assert!(!one.0.is_empty());
    assert_eq!(one, four, "1 thread against 4");
    assert_eq!(one, again, "run twice");
}

// ------------------------------------------------------------------ the switch

#[test]
fn the_default_weight_floor_is_the_openfoam_fail_limit_of_the_interpolation_weight() {
    use sm_quality::{FvMetric, Measure, Profile, rules};
    let fail = rules(Profile::OpenFoam).iter().find(|r| r.measure == Measure::Fv(FvMetric::InterpolationWeight)).map(|r| r.fail);
    assert_eq!(fail, Some(sm_scheme_api::intent::DEFAULT_LAYERS_WEIGHT_FLOOR));
}

#[test]
fn mesh_default_layers_switches_the_option_and_off_restores_the_intent_that_never_set_it() {
    use sm_mesher::IntentLayer;
    use sm_protocol::{Endpoint, Request};
    let mut s = Server::new(standard_with(Some("tester".into()), Some("2026-12-18T00:00:00Z".into()))).expect("server");
    let call =
        |s: &mut Server, params: serde_json::Value| s.call(Request::Apply { op: "mesh.default_layers".into(), params, version: None });
    let defaults = |s: &Server| s.workspace().state().layer::<IntentLayer>().expect("intent").intent().defaults.clone();
    let before = serde_json::to_string(&defaults(&s)).expect("json");
    call(&mut s, serde_json::json!({"mode": "level"})).expect("level");
    assert_eq!(defaults(&s).layers, sm_scheme_api::LayerMode::Level);
    assert_eq!(defaults(&s).layers_weight_floor, None, "the default floor is not stored");
    call(&mut s, serde_json::json!({"mode": "level", "weight_floor": 0.1})).expect("floor");
    assert_eq!(defaults(&s).layers_weight_floor, Some(0.1));
    call(&mut s, serde_json::json!({"mode": "off"})).expect("off");
    assert_eq!(serde_json::to_string(&defaults(&s)).expect("json"), before, "off serialises as an intent that never set it");
    for bad in [
        serde_json::json!({"mode": "off", "weight_floor": 0.1}),
        serde_json::json!({"mode": "level", "weight_floor": 0.0}),
        serde_json::json!({"mode": "level", "weight_floor": 0.9}),
    ] {
        assert!(call(&mut s, bad.clone()).is_err(), "{bad} is refused");
    }
}
