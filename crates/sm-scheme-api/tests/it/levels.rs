//! W6-11 MARKS: level layers. The closure of layer heights over shared vertical edges (`close_levels`, pure), the count
//! rule and its tie, the edge direction, the weight limiter on the mini BEAVRS columns (data), and the planner pass on a
//! synthetic two-piece model. With the option off nothing changes (see also `freeze` and `intent_serde`).

use sm_core::{EntityId, Point3};
use sm_scheme_api::levels::{LevelClosure, LevelConfig, LevelError, close_levels, slab_count};
use sm_scheme_api::stubs as stub_schemes;
use sm_scheme_api::*;
use std::collections::BTreeMap;

fn eid(s: &str) -> EntityId {
    s.parse().unwrap_or_else(|_| panic!("id {s}"))
}
fn vol(n: u64) -> Target {
    Target::Volume(eid(&format!("TopoVolume#{n}")))
}
fn edge(n: u64) -> EntityId {
    eid(&format!("TopoEdge#{n}"))
}
fn col(steps: &[(u64, bool)], heights: &[f64]) -> LevelColumn {
    LevelColumn { steps: steps.iter().map(|(e, f)| (edge(*e), *f)).collect(), heights: heights.to_vec() }
}
fn lc(columns: Vec<LevelColumn>) -> LevelColumns {
    LevelColumns { columns, caps: Vec::new() }
}
/// Goal in intervals of every edge for the size 2.5: its length in the columns over 2.5.
fn size_goals(p: &[(Target, LevelColumns)], size: f64) -> impl Fn(EntityId) -> f64 {
    let mut len: BTreeMap<EntityId, f64> = BTreeMap::new();
    for (_, lc) in p {
        for c in &lc.columns {
            for (k, (e, _)) in c.steps.iter().enumerate() {
                len.insert(*e, (c.heights[k + 1] - c.heights[k]).abs());
            }
        }
    }
    move |e| len[&e] / size
}
fn run(p: &[(Target, LevelColumns)], goal: &dyn Fn(EntityId) -> f64) -> LevelClosure {
    close_levels(p, goal, &LevelConfig::default()).expect("closure")
}

/// Five pieces sharing vertical edges; heights 0, 3, 7, 10. P1 and P3 ask, P2 and P5 are reached, P4 is alone.
fn component() -> Vec<(Target, LevelColumns)> {
    vec![
        (vol(1), lc(vec![col(&[(1, true)], &[0., 10.]), col(&[(2, true), (3, true)], &[0., 3., 10.])])),
        (vol(2), lc(vec![col(&[(1, true)], &[0., 10.]), col(&[(4, true)], &[0., 10.])])),
        (vol(3), lc(vec![col(&[(4, true)], &[0., 10.]), col(&[(5, true), (6, true)], &[0., 7., 10.])])),
        (vol(4), lc(vec![col(&[(7, true)], &[0., 10.])])),
        (vol(5), lc(vec![col(&[(3, true)], &[3., 10.]), col(&[(8, true)], &[3., 10.])])),
    ]
}

#[test]
fn the_tie_of_the_count_rule_goes_down() {
    // 12.2: the nearest integer, an exact half goes DOWN (the solver's count); a length past the 1e-9 tolerance goes up.
    assert_eq!(slab_count(15.0, 10.0), 1);
    assert_eq!(slab_count(25.0, 10.0), 2);
    assert_eq!(slab_count(5.0, 10.0), 1);
    assert_eq!(slab_count(35.0, 10.0), 3);
    assert_eq!(slab_count(15.000001, 10.0), 2);
    assert_eq!(slab_count(0.2, 10.0), 1);
}

#[test]
fn a_hand_built_component_has_the_fixed_point_written_out_by_hand() {
    let base = component();
    let c = run(&base, &size_goals(&base, 2.5));
    let s = &c.stats;
    assert_eq!((s.pieces, s.heights, s.rounds), (5, 4, 3));
    // Round 1: P2 gains 3 (from P1 by edge 1) and 7 (from P3 by edge 4); round 2: P1 gains 7, P3 gains 3; round 3: P5 gains 7.
    assert_eq!(s.per_round, vec![2, 2, 1]);
    assert_eq!((s.asking, s.reached, s.reached_not_asking), (2, 4, 2));
    assert_eq!(s.distance, vec![2, 2]);
    assert_eq!(s.unreached, 1);
    assert_eq!((s.marked_edges, s.marks), (5, 7));
    assert_eq!(c.leveled, vec![vol(1), vol(2), vol(3), vol(5)]);
    // An edge of length 10 with cuts at 3 and 7 and goal 2.5 has counts [1, 2, 1].
    let by: BTreeMap<EntityId, &EdgeSlabs> = c.slabs.iter().map(|x| (x.edge, x)).collect();
    let e1 = by[&edge(1)];
    assert_eq!(e1.cuts, vec![0.3, 0.7]);
    assert_eq!(e1.counts, vec![1, 2, 1]);
    assert_eq!(e1.asked_by, vec![vol(1), vol(3)]);
    assert_eq!(e1.marks(), vec![(1, 0.3), (3, 0.7)]);
    assert_eq!(by[&edge(4)].counts, vec![1, 2, 1]);
    assert_eq!(by[&edge(3)].counts, vec![2, 1]);
    assert_eq!(by[&edge(5)].counts, vec![1, 2]);
    assert!(!by.contains_key(&edge(7)) && !by.contains_key(&edge(2)) && !by.contains_key(&edge(6)));
    // Every edge of a leveled piece has a count; the lone piece keeps the solver's.
    let totals: Vec<(u64, u32)> = c.totals.iter().map(|t| (t.edge.serial(), t.count)).collect();
    assert_eq!(totals, vec![(1, 4), (2, 1), (3, 3), (4, 4), (5, 3), (6, 1), (8, 3)]);
    // Layers per piece are the totals of any of its columns.
    assert_eq!(c.layers.iter().map(|x| x.1).collect::<Vec<_>>(), vec![4, 4, 4, 4, 3]);
    assert_eq!(c.layers, c.layers_rule, "the limiter refines nothing here");
}

#[test]
fn the_direction_of_an_edge_is_in_the_record() {
    // Edge 10 starts at the bottom, edge 11 on top. A column that walks down 11 has fwd = true; one that walks up has fwd = false.
    let mk = |walk_f_up: bool| {
        let f = if walk_f_up { col(&[(11, false)], &[0., 10.]) } else { col(&[(11, true)], &[10., 0.]) };
        vec![(vol(1), lc(vec![col(&[(10, true)], &[0., 10.]), f, col(&[(12, true), (13, true)], &[0., 8., 10.])]))]
    };
    for up in [false, true] {
        let p = mk(up);
        let c = run(&p, &size_goals(&p, 2.5));
        let by: BTreeMap<EntityId, &EdgeSlabs> = c.slabs.iter().map(|x| (x.edge, x)).collect();
        let (e, f) = (by[&edge(10)], by[&edge(11)]);
        assert_eq!((e.cuts.clone(), e.counts.clone()), (vec![0.8], vec![3, 1]), "walk up={up}");
        assert_eq!((f.cuts.clone(), f.counts.clone()), (vec![0.2], vec![1, 3]), "walk up={up}");
        assert_eq!(e.total(), f.total());
        // The node at the cut: from the start vertex of F (the top) the cut is at the node 1, 0.2 of the edge down.
        assert_eq!(f.marks(), vec![(1, 0.2)]);
    }
    // Two columns that give an edge different heights are refused naming the edge and the volumes.
    let bad = vec![(vol(1), lc(vec![col(&[(10, true)], &[0., 10.])])), (vol(2), lc(vec![col(&[(10, true)], &[10., 0.])]))];
    let err = close_levels(&bad, &size_goals(&bad, 2.5), &LevelConfig::default()).expect_err("direction");
    assert!(matches!(err, LevelError::Direction { .. }));
    let msg = err.to_string();
    assert!(msg.contains("TopoEdge#10") && msg.contains("TopoVolume#1") && msg.contains("TopoVolume#2"), "{msg}");
}

fn permutations(n: usize) -> Vec<Vec<usize>> {
    fn go(k: usize, a: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        if k == 1 {
            out.push(a.clone());
            return;
        }
        for i in 0..k {
            go(k - 1, a, out);
            let j = if k.is_multiple_of(2) { i } else { 0 };
            a.swap(j, k - 1);
        }
    }
    let mut out = Vec::new();
    go(n, &mut (0..n).collect(), &mut out);
    out
}

#[test]
fn the_closure_is_the_same_for_every_order_and_thread_count() {
    let base = component();
    let goal10 = size_goals(&base, 2.5);
    let want = run(&base, &goal10);
    assert_eq!(permutations(4).len(), 24);
    for perm in permutations(base.len()) {
        let mut p: Vec<(Target, LevelColumns)> = perm.iter().map(|&i| base[i].clone()).collect();
        for (_, lc) in &mut p {
            lc.columns.reverse();
        }
        let got = run(&p, &goal10);
        assert_eq!(format!("{got:?}"), format!("{want:?}"), "order {perm:?}");
        // Slabs compare bit for bit.
        for (a, b) in got.slabs.iter().zip(&want.slabs) {
            assert_eq!(a.cuts.iter().map(|x| x.to_bits()).collect::<Vec<_>>(), b.cuts.iter().map(|x| x.to_bits()).collect::<Vec<_>>());
        }
    }
    let texts: Vec<String> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..4).map(|_| s.spawn(|| format!("{:?}", run(&base, &goal10)))).collect();
        hs.into_iter().map(|h| h.join().expect("thread")).collect()
    });
    assert!(texts.iter().all(|t| *t == format!("{want:?}")));
}

// ---------------------------------------------------------------- the mini BEAVRS columns (data)

struct Mini {
    pieces: Vec<(Target, LevelColumns)>,
    cap_cells: Vec<u64>,
    layers_today: Vec<u32>,
}

fn mini() -> Mini {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/levels-mini.json")).expect("levels-mini.json");
    let v: serde_json::Value = serde_json::from_str(&text).expect("json");
    let id = |x: &serde_json::Value| -> EntityId { x.as_str().and_then(|s| s.parse().ok()).expect("id") };
    let mut pieces = Vec::new();
    for p in v["pieces"].as_array().expect("pieces") {
        let columns = p["columns"]
            .as_array()
            .expect("columns")
            .iter()
            .map(|c| LevelColumn {
                steps: c["edges"]
                    .as_array()
                    .expect("edges")
                    .iter()
                    .zip(c["fwd"].as_array().expect("fwd"))
                    .map(|(e, f)| (id(e), f.as_bool().expect("bool")))
                    .collect(),
                heights: c["heights"].as_array().expect("h").iter().map(|x| x.as_f64().expect("f64")).collect(),
            })
            .collect();
        let caps = p["caps"]
            .as_array()
            .expect("caps")
            .iter()
            .map(|c| (id(&c["face"]), if c["side"] == "upper" { CapSide::Upper } else { CapSide::Lower }))
            .collect();
        pieces.push((Target::Volume(id(&p["target"])), LevelColumns { columns, caps }));
    }
    let csv = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/pieces-mini.csv")).expect("csv");
    let mut lines = csv.lines();
    let head: Vec<&str> = lines.next().expect("head").split(',').collect();
    let (ic, il, iv) = (
        head.iter().position(|h| *h == "cap_cells").expect("cap_cells"),
        head.iter().position(|h| *h == "layers_today").expect("layers_today"),
        head.iter().position(|h| *h == "volume").expect("volume"),
    );
    let (mut cap_cells, mut layers_today) = (Vec::new(), Vec::new());
    for (k, l) in lines.enumerate() {
        let f: Vec<&str> = l.split(',').collect();
        assert_eq!(Target::Volume(f[iv].parse().expect("volume id")), pieces[k].0, "csv row {k} is the piece {k} of the json");
        cap_cells.push(f[ic].parse().expect("cells"));
        layers_today.push(f[il].parse().expect("layers"));
    }
    Mini { pieces, cap_cells, layers_today }
}

/// Goals of the deck: the size 10 cm on every edge, from the heights of the fixture.
fn mini_goals(m: &Mini) -> impl Fn(EntityId) -> f64 {
    let mut len: BTreeMap<EntityId, f64> = BTreeMap::new();
    for (_, lc) in &m.pieces {
        for c in &lc.columns {
            for (k, (e, _)) in c.steps.iter().enumerate() {
                len.insert(*e, (c.heights[k + 1] - c.heights[k]).abs());
            }
        }
    }
    move |e| len[&e] / 10.0
}

#[test]
fn the_mini_beavrs_columns_give_the_counts_of_the_design() {
    let m = mini();
    assert_eq!(m.pieces.len(), 371);
    // The convention of 12.3a on the data: 369 of the 1,670 columns walk downward, 723 steps run against the edge's own direction.
    let cols: Vec<&LevelColumn> = m.pieces.iter().flat_map(|p| p.1.columns.iter()).collect();
    assert_eq!(cols.len(), 1670);
    assert_eq!(cols.iter().filter(|c| c.heights[0] > c.heights[c.heights.len() - 1]).count(), 369);
    assert_eq!(cols.iter().flat_map(|c| c.steps.iter()).filter(|s| !s.1).count(), 723);
    let goal = mini_goals(&m);
    let c = run(&m.pieces, &goal);
    let s = &c.stats;
    // Counts that move only by design (12.2).
    assert_eq!(s.heights, 27);
    assert_eq!(s.rounds, 7);
    assert_eq!(s.per_round, vec![141, 117, 34, 13, 11, 7, 2]);
    assert_eq!((s.asking, s.reached, s.reached_not_asking), (35, 69, 60));
    assert_eq!(s.max_gained, 20);
    assert_eq!((s.edges, s.shared_edges), (911, 827));
    assert_eq!((s.marked_edges, s.marks), (154, 413));
    assert_eq!(s.distance, vec![35, 33, 22, 3, 2]);
    assert_eq!(s.unreached, 276);
    // The layers are already paid for: the closed heights give the solver's count in every piece, no cell is added.
    assert_eq!(s.layers_rule, 1937);
    let today: u64 = m.layers_today.iter().map(|x| u64::from(*x)).sum();
    assert_eq!(today, 1937);
    for (k, (t, l)) in c.layers.iter().enumerate() {
        assert_eq!(*l, m.layers_today[k], "layers of {t:?}");
    }
    // Cuts ascend along the edge's own direction, the counts follow that order, and the total is the edge's count.
    let totals: BTreeMap<EntityId, u32> = c.totals.iter().map(|t| (t.edge, t.count)).collect();
    for sl in &c.slabs {
        assert!(sl.cuts.windows(2).all(|w| w[0] < w[1]) && sl.cuts.iter().all(|f| *f > 0.0 && *f < 1.0), "{:?}", sl.edge);
        assert_eq!(sl.counts.len(), sl.cuts.len() + 1);
        assert!(sl.counts.iter().all(|n| *n >= 1));
        assert_eq!(totals[&sl.edge], sl.total());
        assert_eq!(sl.asked_by.len(), sl.cuts.len());
    }
}

fn limiter(m: &Mini, floor: f64) -> (LevelClosure, i64) {
    let goal = mini_goals(m);
    let c = close_levels(&m.pieces, &goal, &LevelConfig { weight_floor: floor, ..LevelConfig::default() }).expect("closure");
    let added: i64 =
        c.layers.iter().enumerate().map(|(k, (_, l))| (i64::from(*l) - i64::from(m.layers_today[k])) * m.cap_cells[k] as i64).sum();
    (c, added)
}

#[test]
fn the_weight_limiter_refines_the_thicker_slab_of_a_failing_pair() {
    let m = mini();
    // The floor 0.05 refines nothing (smallest weight 0.0554, 12.4).
    let (c, added) = limiter(&m, 0.05);
    assert_eq!((c.stats.layers, c.stats.refined, added), (1937, 0, 0));
    assert!(c.stats.min_weight >= 0.0554 - 1e-4 && c.stats.min_weight < 0.0555, "{}", c.stats.min_weight);
    assert_eq!((c.stats.pairs_within, c.stats.pairs_cross), (21, 25), "class pairs inside pieces and across the cap faces");
    assert_eq!(c.stats.classes, 26);
    // Higher floors show that the rule is the metric: counts of the limiter, restated if the count rule changes by design.
    for (floor, layers, cells) in [(0.10, 2147u64, 106_206i64), (0.15, 2458, 265_515), (0.20, 2788, 460_226)] {
        let (c, added) = limiter(&m, floor);
        assert_eq!((c.stats.layers, added), (layers, cells), "floor {floor}");
        assert!(c.stats.min_weight >= floor, "floor {floor}: {}", c.stats.min_weight);
    }
}

#[test]
fn the_limiter_gives_a_thin_pair_the_layers_it_needs_and_repeats() {
    // A slab of 1 cm under a slab of 30 cm, floor 0.05: the thick one gets ceil(30 / (19 x 1)) = 2 layers.
    let two = |h: [f64; 3]| vec![(vol(1), lc(vec![col(&[(1, true), (2, true)], &h), col(&[(3, true), (4, true)], &h)]))];
    let one_cm = |_: EntityId| 0.1; // goal so low that every slab is one layer
    let c = close_levels(&two([0., 1., 31.]), &one_cm, &LevelConfig::default()).expect("closure");
    assert_eq!(c.layers[0].1, 1 + 2);
    // Three slabs 30, 1, 30: both thick slabs are refined.
    let c = close_levels(
        &two([0., 30., 31.])
            .into_iter()
            .map(|(t, mut l)| {
                for k in &mut l.columns {
                    k.heights = vec![0., 30., 31.];
                }
                (t, l)
            })
            .collect::<Vec<_>>(),
        &one_cm,
        &LevelConfig::default(),
    )
    .expect("closure");
    assert_eq!(c.layers[0].1, 2 + 1);
    // A chain 1 / 100 / 1900: the 100 gets 6 layers of 16.7 against the 1; that makes the 1900 (one layer, fine against
    // the 100 as it was) too thick against 16.7, so it is refined in turn: ceil(1900 / (19 x 16.7)) = 6. One pass would stop at 1 + 6 + 1.
    let h = [0., 1., 101., 2001.];
    let chain = vec![(vol(1), lc(vec![col(&[(1, true), (2, true), (3, true)], &h), col(&[(4, true), (5, true), (6, true)], &h)]))];
    let c = close_levels(&chain, &one_cm, &LevelConfig::default()).expect("closure");
    assert_eq!(c.layers[0].1, 1 + 6 + 6);
    assert!(c.stats.min_weight >= 0.05 - 1e-9, "{}", c.stats.min_weight);
}

#[test]
fn a_cap_face_stacks_two_pieces_for_the_weight() {
    // Piece 1 ends at the face 7 (upper), piece 2 starts on it (lower): a 1 cm layer under a 30 cm one across the face.
    let mut a = lc(vec![col(&[(1, true)], &[0., 1.]), col(&[(2, true)], &[0., 1.])]);
    a.caps = vec![(eid("TopoFace#7"), CapSide::Upper)];
    let mut b = lc(vec![col(&[(3, true)], &[1., 31.]), col(&[(4, true)], &[1., 31.])]);
    b.caps = vec![(eid("TopoFace#7"), CapSide::Lower)];
    let p = vec![(vol(1), a), (vol(2), b)];
    let g = |_: EntityId| 0.1;
    let c = close_levels(&p, &g, &LevelConfig::default()).expect("closure");
    assert_eq!(c.stats.pairs_cross, 1);
    assert_eq!(c.layers, vec![(vol(1), 1), (vol(2), 2)]);
    // Without the caps the pieces are not known to be stacked.
    let p2: Vec<_> = p.iter().map(|(t, l)| (*t, LevelColumns { caps: Vec::new(), ..l.clone() })).collect();
    let c = close_levels(&p2, &g, &LevelConfig::default()).expect("closure");
    assert_eq!(c.layers, vec![(vol(1), 1), (vol(2), 1)]);
}

// ---------------------------------------------------------------- the planner pass

/// A volume scheme that gives canned columns (from its parameters, per volume) and adds no rows of its own.
struct Canned;

impl Scheme for Canned {
    fn name(&self) -> &str {
        "canned"
    }
    fn dim(&self) -> SchemeDim {
        SchemeDim::Volume
    }
    fn caps(&self, _: &Params) -> Caps {
        Caps::HEX
    }
    fn applicability(&self, _: &PlanCtx<'_>, _: Target, _: &Params) -> Applicability {
        Applicability::yes(10, "canned")
    }
    fn level_columns(&self, _: &IntervalCtx<'_>, _: Target, p: &Params) -> sm_scheme_api::Result<Option<LevelColumns>> {
        let Some(cols) = p.0.get("columns") else { return Ok(None) };
        let columns: Vec<LevelColumn> = serde_json::from_value(cols.clone()).map_err(|e| SchemeError::Input(e.to_string()))?;
        Ok(Some(LevelColumns { columns, caps: Vec::new() }))
    }
    fn generate(&self, _: &GenCtx<'_>, t: Target, _: &Params) -> Result<Patch, GenerateFailure> {
        Err(GenerateFailure::fatal(t, "canned", "plan only"))
    }
}

/// A curve scheme that honours slabs (it only plans here).
struct Placed;

impl Scheme for Placed {
    fn name(&self) -> &str {
        "placed"
    }
    fn dim(&self) -> SchemeDim {
        SchemeDim::Curve
    }
    fn caps(&self, _: &Params) -> Caps {
        Caps::NONE
    }
    fn applicability(&self, _: &PlanCtx<'_>, _: Target, _: &Params) -> Applicability {
        Applicability::yes(5, "places nodes at the cuts")
    }
    fn honours_slabs(&self, _: &Params) -> bool {
        true
    }
    fn generate(&self, _: &GenCtx<'_>, t: Target, _: &Params) -> Result<Patch, GenerateFailure> {
        Err(GenerateFailure::fatal(t, "placed", "plan only"))
    }
}

struct Two {
    topo: sm_topo_api::CellComplex,
    model: sm_model_api::Model,
    vols: [EntityId; 2],
    /// z-edges of brick A not shared, shared, and of brick B not shared.
    a_own: Vec<EntityId>,
    shared: Vec<EntityId>,
    b_own: Vec<EntityId>,
}

fn two_pieces() -> Two {
    let (topo, bricks, model) = stub_schemes::row_setup(2);
    let vols = [bricks[0].volume, bricks[1].volume];
    let z_edges = |v: EntityId| -> Vec<EntityId> {
        let sel = [v];
        let input = MeshInput::new(&topo, &model, &WholeFaces, &sel);
        let mut out = Vec::new();
        for f in input.piece_faces(Target::Volume(v)).expect("faces") {
            for e in input.face_edges(f) {
                let (a, b) = sm_topo_api::TopologyViewExt::edge_ends(&topo, e).expect("ends");
                let (pa, pb): (Point3, Point3) = (geom::vertex_point(&topo, a).expect("a"), geom::vertex_point(&topo, b).expect("b"));
                if (pa.z - pb.z).abs() > 1e-9 && !out.contains(&e) {
                    out.push(e);
                }
            }
        }
        out.sort();
        out
    };
    let (za, zb) = (z_edges(vols[0]), z_edges(vols[1]));
    assert_eq!((za.len(), zb.len()), (4, 4));
    let shared: Vec<EntityId> = za.iter().copied().filter(|e| zb.contains(e)).collect();
    assert_eq!(shared.len(), 2, "two bricks side by side share two vertical edges");
    Two {
        a_own: za.iter().copied().filter(|e| !shared.contains(e)).collect(),
        b_own: zb.iter().copied().filter(|e| !shared.contains(e)).collect(),
        shared,
        topo,
        model,
        vols,
    }
}

impl Two {
    fn registry(&self) -> SchemeRegistry {
        let mut r = stub_schemes::registry();
        r.register(Box::new(Canned)).expect("canned");
        r.register(Box::new(Placed)).expect("placed");
        r
    }
    /// Piece A asks (one column has a vertex at z = 3 that the others lack); piece B has plain columns of the shared edges and its own.
    fn intent(&self, mode: LayerMode) -> MeshIntent {
        let step = |e: EntityId| (e, true);
        let colj = |steps: Vec<(EntityId, bool)>, h: Vec<f64>| serde_json::to_value(LevelColumn { steps, heights: h }).expect("col");
        let a = serde_json::json!({ "columns": [
            colj(vec![step(self.shared[0])], vec![0., 10.]),
            colj(vec![step(self.shared[1])], vec![0., 10.]),
            colj(vec![step(self.a_own[0]), step(self.a_own[1])], vec![0., 3., 10.]),
        ]});
        let b = serde_json::json!({ "columns": [
            colj(vec![step(self.shared[0])], vec![0., 10.]),
            colj(vec![step(self.shared[1])], vec![0., 10.]),
            colj(vec![step(self.b_own[0])], vec![0., 10.]),
            colj(vec![step(self.b_own[1])], vec![0., 10.]),
        ]});
        let mut i = MeshIntent::default();
        // The faces are triangulated (the stub `map` would tie the counts of opposite sides, which the columns of this synthetic model do not honour).
        let sel = self.vols;
        let input = MeshInput::new(&self.topo, &self.model, &WholeFaces, &sel);
        for v in self.vols {
            for f in input.piece_faces(Target::Volume(v)).expect("faces") {
                i.set_scheme(f, SchemeChoice::new("tri", Firmness::Hard));
            }
        }
        i.set_scheme(self.vols[0], SchemeChoice::with_params("canned", a, Firmness::Hard));
        i.set_scheme(self.vols[1], SchemeChoice::with_params("canned", b, Firmness::Hard));
        // Goals: the real edges are 1 long, the columns are 10; set the goal of every z edge in intervals directly.
        for e in self.shared.iter().chain(&self.b_own) {
            i.set_intervals(*e, Firm::auto(IntervalRequest::Size(0.25)));
        }
        i.set_intervals(self.a_own[0], Firm::auto(IntervalRequest::Size(1.0 / 1.2)));
        i.set_intervals(self.a_own[1], Firm::auto(IntervalRequest::Size(1.0 / 2.8)));
        i.defaults = Defaults::new().with_layers(mode);
        i
    }
    fn plan(&self, intent: &MeshIntent, exec: Option<&dyn Executor>) -> sm_scheme_api::Result<Plan> {
        let reg = self.registry();
        let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
        let mut driver = Driver::new(&reg, &solver, &picker);
        if let Some(x) = exec {
            driver = driver.with_executor(x);
        }
        let sel = self.vols;
        let input = MeshInput::new(&self.topo, &self.model, &WholeFaces, &sel);
        driver.plan(&input, intent)
    }
}

fn json<T: serde::Serialize>(x: &T) -> String {
    serde_json::to_string(x).expect("json")
}

#[test]
fn the_other_piece_carries_the_closed_mark_and_the_solve_gives_the_node_index() {
    let w = two_pieces();
    let plan = w.plan(&w.intent(LayerMode::Level), None).expect("plan");
    // Piece A asked; piece B has the mark on every edge it owns through the closure, and the shared edges carry it for both.
    let marked: Vec<EntityId> = plan.levels.iter().map(|s| s.edge).collect();
    let mut want: Vec<EntityId> = w.shared.iter().chain(&w.b_own).copied().collect();
    want.sort();
    assert_eq!(marked, want);
    for s in &plan.levels {
        assert_eq!((s.cuts.clone(), s.counts.clone()), (vec![0.3], vec![1, 3]), "{}", s.edge);
        assert_eq!(s.asked_by, vec![Target::Volume(w.vols[0])], "the asking piece is named");
        // The solved count of the edge is the total of its slabs; the mark is node 1 of 4, at 0.3 of the edge.
        assert_eq!(plan.intervals(s.edge), Some(4));
        assert_eq!(s.marks(), vec![(1, 0.3)]);
    }
    // Asking piece's own edges: one slab each, the counts of the slabs on either side of the height.
    assert_eq!((plan.intervals(w.a_own[0]), plan.intervals(w.a_own[1])), (Some(1), Some(3)));
    assert!(
        plan.problem.intervals.iter().any(|r| matches!(&r.origin, Origin::Levels { asked_by } if *asked_by == Target::Volume(w.vols[0])))
    );
    // The record is serialised and reads back.
    let back: Plan = serde_json::from_str(&json(&plan)).expect("plan json");
    assert_eq!(back.levels, plan.levels);
}

#[test]
fn level_plans_are_identical_for_one_and_many_threads() {
    let w = two_pieces();
    let i = w.intent(LayerMode::Level);
    let a = json(&w.plan(&i, None).expect("a"));
    let b = json(&w.plan(&i, Some(&ScopedThreads(4))).expect("b"));
    let c = json(&w.plan(&i, Some(&Sequential)).expect("c"));
    assert_eq!(a, b);
    assert_eq!(a, c);
}

#[test]
fn a_disagreeing_count_is_refused_naming_the_edge_and_the_volume() {
    let w = two_pieces();
    // 1. A hard count of the user on a shared edge.
    let mut i = w.intent(LayerMode::Level);
    // A count is the goal of the edge, apportioned over its slabs: 7 gives 2 + 5 and agrees; 1 is below the 4 the other edges of the slab classes need.
    i.set_intervals(w.shared[0], Firm::hard(IntervalRequest::Count(7)));
    assert_eq!(w.plan(&i, None).expect("apportioned").intervals(w.shared[0]), Some(7));
    i.set_intervals(w.shared[0], Firm::hard(IntervalRequest::Count(1)));
    let msg = w.plan(&i, None).expect_err("refused").to_string();
    assert!(msg.contains(&w.shared[0].to_string()) && msg.contains("level layers need 4") && msg.contains(&w.vols[0].to_string()), "{msg}");
    // ... and the same count as the closure's is no conflict.
    let mut i = w.intent(LayerMode::Level);
    i.set_intervals(w.shared[0], Firm::hard(IntervalRequest::Count(4)));
    w.plan(&i, None).expect("agrees");
    // 2. A row of the plan that disagrees (a layer count of a sweep is a linear row on its columns): the solver's conflict names the level row.
    let mut i = w.intent(LayerMode::Level);
    i.intervals.push(IntervalConstraint::Linear { terms: vec![(w.a_own[0], 1), (w.a_own[1], 1)], rel: Rel::Eq, rhs: 9 });
    let msg = w.plan(&i, None).expect_err("refused").to_string();
    assert!(msg.contains("level layers need") && msg.contains(&w.vols[0].to_string()), "{msg}");
}

#[test]
fn an_edge_scheme_that_cannot_place_nodes_is_moved_or_refused() {
    let w = two_pieces();
    // Chosen by the auto list: the stub `equal` does not honour slabs, so the planner takes `placed` and records it.
    let plan = w.plan(&w.intent(LayerMode::Level), None).expect("plan");
    for s in &plan.levels {
        assert_eq!(plan.target(Target::Curve(s.edge)).expect("row").scheme.as_str(), "placed", "{}", s.edge);
    }
    assert!(plan.attempts.iter().any(|a| a.scheme.as_str() == "equal" && a.message.contains("level layers")));
    // Chosen by the user: refused, naming the edge and the scheme.
    let mut i = w.intent(LayerMode::Level);
    i.set_scheme(w.shared[0], SchemeChoice::new("equal", Firmness::Hard));
    let msg = w.plan(&i, None).expect_err("refused").to_string();
    assert!(msg.contains(&w.shared[0].to_string()) && msg.contains("`equal`") && msg.contains("switch level layers off"), "{msg}");
}

#[test]
fn level_layers_are_refused_with_instancing() {
    let w = two_pieces();
    let reg = w.registry();
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let mut driver = Driver::new(&reg, &solver, &picker);
    driver.options = DriverOptions::new().with_instances(InstanceMode::Detect);
    let sel = w.vols;
    let input = MeshInput::new(&w.topo, &w.model, &WholeFaces, &sel);
    let msg = driver.plan(&input, &w.intent(LayerMode::Level)).expect_err("refused").to_string();
    assert!(msg.contains("not combined with volume instancing"), "{msg}");
}

#[test]
fn with_the_option_off_the_plan_keeps_its_bytes() {
    let w = two_pieces();
    // Off: no record, no row, nothing in the serialised plan or intent.
    let off = w.intent(LayerMode::Off);
    let plan = w.plan(&off, None).expect("plan");
    assert!(plan.levels.is_empty() && !json(&plan).contains("levels") && !json(&plan).contains("Levels"));
    assert!(!json(&off).contains("layers"));
    // On, with schemes that return no columns: the plan bytes do not move either.
    let (topo, ids, model) = stub_schemes::brick_setup([1.0, 1.5, 2.0]);
    let reg = stub_schemes::registry();
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let driver = Driver::new(&reg, &solver, &picker);
    let sel = [ids.volume];
    let input = MeshInput::new(&topo, &model, &WholeFaces, &sel);
    let mut intent = MeshIntent::default();
    intent.set_scheme(
        ids.volume,
        SchemeChoice::with_params("sweep", serde_json::json!({ "source": [ids.faces[4]], "target": [ids.faces[5]] }), Firmness::Hard),
    );
    let a = json(&driver.plan(&input, &intent).expect("off"));
    intent.defaults.layers = LayerMode::Level;
    let b = json(&driver.plan(&input, &intent).expect("on"));
    assert_eq!(a, b);
    // The intent field reads back and round-trips.
    let s = json(&intent.defaults);
    assert!(s.contains("\"layers\":\"level\""), "{s}");
    assert_eq!(serde_json::from_str::<Defaults>(&s).expect("defaults").layers, LayerMode::Level);
}
