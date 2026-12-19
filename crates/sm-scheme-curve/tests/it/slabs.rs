//! Level-layer slabs (W6-11 CURVE): `equal` puts a node at every cut, the other schemes refuse.

use core::f64::consts::FRAC_PI_2;
use proptest::prelude::*;
use sm_core::{EntityId, Point3, Vector3};
use sm_geom_api::{Circle, Frame, Interval, Line, ParametricCurve};
use sm_scheme_api::stubs::{self as stub, brick_setup};
use sm_scheme_api::{
    Driver, EdgeSlabs, Firm, Firmness, IntervalRequest, MeshInput, MeshIntent, Params, ReferenceCornerPicker, ReferenceIntervalSolver,
    SchemeChoice, SchemeRegistry, ScopedThreads, Sequential, Target, WholeFaces,
};
use sm_scheme_curve::engine::{Spec, node_params, slab_node_params};
use sm_scheme_curve::{CurveKind, CurveScheme};
use sm_topo_api::{CurveCarrier, Sense, TopologyView, TopologyViewExt};

fn carrier(lo: f64, hi: f64, sense: Sense) -> CurveCarrier {
    CurveCarrier { curve: EntityId::new(sm_core::EntityKind::Curve, 0).unwrap(), range: Interval::new(lo, hi), sense }
}

fn line() -> Line {
    Line::new(Point3::new(0.0, 0.0, 0.0), Vector3::new(1.0, 0.0, 0.0)).unwrap()
}

fn assert_near(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol, "{what}: {a} vs {b}");
}

#[test]
fn marks_at_0_3_and_0_55_with_counts_3_2_4_put_nodes_at_the_analytic_places() {
    let fr = slab_node_params(&line(), carrier(0.0, 1.0, Sense::Forward), &[0.3, 0.55], &[3, 2, 4]).unwrap();
    assert_eq!(fr.len(), 8);
    let mut want = Vec::new();
    want.extend((1..=3).map(|k| f64::from(k) * 0.1));
    want.extend((1..=2).map(|j| 0.3 + f64::from(j) * 0.125));
    want.extend((1..=3).map(|i| 0.55 + f64::from(i) * 0.1125));
    for (i, (a, b)) in fr.iter().zip(&want).enumerate() {
        assert_near(*a, *b, 1e-15, &format!("node {}", i + 1));
    }
    // The cuts are nodes, bit for bit: node 3 is 0.3 and node 5 is 0.55.
    assert_eq!(fr[2], 0.3);
    assert_eq!(fr[4], 0.55);
}

#[test]
fn the_length_and_the_parameter_range_do_not_matter_on_a_line() {
    let a = slab_node_params(&line(), carrier(0.0, 1.0, Sense::Forward), &[0.3, 0.55], &[3, 2, 4]).unwrap();
    let b = slab_node_params(&line(), carrier(2.0, 9.5, Sense::Forward), &[0.3, 0.55], &[3, 2, 4]).unwrap();
    for (x, y) in a.iter().zip(&b) {
        assert_near(*x, *y, 1e-15, "range");
    }
}

#[test]
fn an_asymmetric_record_is_not_flipped_and_the_reversed_edge_is_the_mirror() {
    let l = 10.0;
    let fwd = carrier(0.0, l, Sense::Forward);
    let rev = carrier(0.0, l, Sense::Reversed);
    // Start vertex at the bottom: cut 0.2, counts [1, 3].
    let a = slab_node_params(&line(), fwd, &[0.2], &[1, 3]).unwrap();
    let want = [0.2, 0.2 + 0.8 / 3.0, 0.2 + 1.6 / 3.0];
    assert_eq!(a.len(), 3);
    for (x, w) in a.iter().zip(want) {
        assert_near(*x, w, 1e-15, "asymmetric");
    }
    assert_eq!(a[0], 0.2, "node 1 sits at the cut; a list applied backwards puts it at 0.8/3");
    // The same geometry with the edge's vertices exchanged: cut 0.8, counts [3, 1].
    let b = slab_node_params(&line(), rev, &[0.8], &[3, 1]).unwrap();
    assert_eq!(b.len(), 3);
    for (x, w) in b.iter().zip(a.iter().rev()) {
        assert_near(*x, 1.0 - w, 1e-15, "mirror");
    }
    // Positions along the line agree: the fractions of the reversed edge run from the high end.
    let pos = |cc: &CurveCarrier, f: f64| line().eval(sm_scheme_api::geom::edge_param(cc, f)).x;
    let mut pa: Vec<f64> = a.iter().map(|f| pos(&fwd, *f)).collect();
    let mut pb: Vec<f64> = b.iter().map(|f| pos(&rev, *f)).collect();
    pa.sort_by(f64::total_cmp);
    pb.sort_by(f64::total_cmp);
    for (x, y) in pa.iter().zip(&pb) {
        assert_near(*x, *y, 1e-13, "same points in space");
    }
}

#[test]
fn on_a_quarter_circle_the_nodes_are_equal_in_arc_length_and_sit_at_the_cuts() {
    let r = 2.0;
    let c = Circle::new(Frame::at(Point3::new(0.0, 0.0, 0.0)), r).unwrap();
    let cc = carrier(0.0, FRAC_PI_2, Sense::Forward);
    let (cuts, counts) = ([0.25, 0.6], [2u32, 3, 2]);
    let fr = slab_node_params(&c, cc, &cuts, &counts).unwrap();
    // The circle is uniform in angle: arc-length fractions are angle fractions.
    let mut arc = vec![0.0];
    let mut lo = 0.0;
    for (j, n) in counts.iter().enumerate() {
        let hi = cuts.get(j).copied().unwrap_or(1.0);
        arc.extend((1..=*n).map(|k| lo + f64::from(k) * (hi - lo) / f64::from(*n)));
        lo = hi;
    }
    assert_eq!(fr.len(), arc.len() - 2);
    for (f, a) in fr.iter().zip(&arc[1..]) {
        assert_near(*f, *a, 1e-14, "node at the cut or the slab");
    }
    for (k, cut) in [(2usize, 0.25), (5, 0.6)] {
        assert_near(fr[k - 1], cut, 1e-14, "cut");
    }
    // Slab lengths are equal in arc length inside a slab.
    let pts: Vec<Point3> =
        std::iter::once(0.0).chain(fr.iter().copied()).chain(std::iter::once(1.0)).map(|f| c.eval(FRAC_PI_2 * f)).collect();
    let chord = |i: usize| (pts[i + 1] - pts[i]).norm();
    assert_near(chord(2), chord(3), 1e-14, "slab 1");
    assert_near(chord(3), chord(4), 1e-14, "slab 1");
    assert_near(chord(0), chord(1), 1e-14, "slab 0");
}

#[test]
fn malformed_records_are_errors() {
    let cc = carrier(0.0, 1.0, Sense::Forward);
    assert!(slab_node_params(&line(), cc, &[0.3], &[1]).is_err(), "count of slabs");
    assert!(slab_node_params(&line(), cc, &[0.3], &[0, 2]).is_err(), "zero slab");
    assert!(slab_node_params(&line(), cc, &[0.6, 0.3], &[1, 1, 1]).is_err(), "descending cuts");
    assert!(slab_node_params(&line(), cc, &[1.0], &[1, 1]).is_err(), "cut at the end");
}

// ---- through the driver ----

fn registry() -> SchemeRegistry {
    let mut r = SchemeRegistry::new();
    sm_scheme_curve::register(&mut r).expect("register");
    r.register(Box::new(stub::Map)).unwrap();
    r.register(Box::new(stub::Sweep)).unwrap();
    r
}

/// The brick `[1, 1.5, 2]`: edge 0 is the x edge (length 1), edge 4 the y edge (1.5). `x` is the
/// scheme and the hard count of edge 0, `slabs` the record put on the plan for edge 0 (and `y_slabs` for edge 4).
fn generate(
    x: (&str, serde_json::Value, u32),
    slabs: Option<(Vec<f64>, Vec<u32>)>,
    y_slabs: Option<(Vec<f64>, Vec<u32>)>,
    threads: usize,
) -> Result<Vec<f64>, String> {
    let (topo, ids, model) = brick_setup([1.0, 1.5, 2.0]);
    let reg = registry();
    let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
    let driver = Driver::new(&reg, &solver, &picker);
    let sel = [ids.volume];
    let input = MeshInput::new(&topo, &model, &WholeFaces, &sel);
    let mut intent = MeshIntent::default();
    for (e, n) in [(0usize, x.2), (4, 3), (8, 4)] {
        intent.set_intervals(ids.edges[e], Firm::hard(IntervalRequest::Count(n)));
    }
    intent.set_scheme(
        ids.volume,
        SchemeChoice::with_params("sweep", serde_json::json!({ "source": [ids.faces[4]], "target": [ids.faces[5]] }), Firmness::Hard),
    );
    intent.set_scheme(ids.edges[0], SchemeChoice::with_params(x.0, x.1, Firmness::Hard));
    let mut plan = driver.plan(&input, &intent).map_err(|e| e.to_string())?;
    // `EdgeSlabs` is non-exhaustive and has no constructor: build it through its serde form.
    let record = |e: EntityId, s: (Vec<f64>, Vec<u32>)| -> EdgeSlabs {
        let asked = serde_json::to_value(vec![Target::Volume(ids.volume); s.0.len()]).unwrap();
        serde_json::from_value(serde_json::json!({ "edge": e, "cuts": s.0, "counts": s.1, "asked_by": asked })).unwrap()
    };
    let mut levels: Vec<EdgeSlabs> =
        slabs.map(|s| record(ids.edges[0], s)).into_iter().chain(y_slabs.map(|s| record(ids.edges[4], s))).collect();
    levels.sort_by_key(|s| s.edge);
    plan.levels = levels;
    let exec_seq = Sequential;
    let exec_par = ScopedThreads(threads);
    let patches = if threads <= 1 { driver.generate(&input, &plan, &exec_seq) } else { driver.generate(&input, &plan, &exec_par) }
        .map_err(|e| e.to_string())?;
    let e = ids.edges[0];
    let (a, _) = topo.edge_ends(e).unwrap();
    let p0 = match topo.carrier(a) {
        sm_topo_api::Carrier::Point(p) => *p,
        _ => unreachable!(),
    };
    let patch = patches.get(Target::Curve(e)).expect("curve patch");
    Ok(patch.nodes.iter().map(|n| (n.point - p0).norm()).collect())
}

fn equal() -> (&'static str, serde_json::Value, u32) {
    ("equal", serde_json::json!({}), 9)
}

#[test]
fn equal_through_the_driver_places_the_nodes_at_the_marks() {
    let d = generate(equal(), Some((vec![0.3, 0.55], vec![3, 2, 4])), None, 1).unwrap();
    assert_eq!(d.len(), 8);
    let mut want: Vec<f64> = (1..=3).map(|k| f64::from(k) * 0.1).collect();
    want.extend((1..=2).map(|j| 0.3 + f64::from(j) * 0.125));
    want.extend((1..=3).map(|i| 0.55 + f64::from(i) * 0.1125));
    for (x, w) in d.iter().zip(&want) {
        assert_near(*x, *w, 1e-14, "node");
    }
}

#[test]
fn curvature_with_factor_zero_is_equal_and_the_other_schemes_refuse_naming_edge_and_asker() {
    let marks = Some((vec![0.3, 0.55], vec![3, 2, 4]));
    let e = generate(equal(), marks.clone(), None, 1).unwrap();
    let c = generate(("curvature", serde_json::json!({ "factor": 0.0 }), 9), marks.clone(), None, 1).unwrap();
    assert_eq!(e, c);
    for (name, p) in [
        ("bias", serde_json::json!({ "ratio": 1.2 })),
        ("dualbias", serde_json::json!({ "ratio": 1.2 })),
        ("stretch", serde_json::json!({ "first_size": 0.05 })),
        ("curvature", serde_json::json!({ "factor": 2.0 })),
    ] {
        let err = generate((name, p, 9), marks.clone(), None, 1).unwrap_err();
        assert!(err.contains("layer slabs asked by Volume") && err.contains("cannot place a node") && err.contains(name), "{name}: {err}");
    }
}

#[test]
fn only_equal_and_curvature_zero_honour_slabs() {
    use sm_scheme_api::Scheme;
    let none = Params::empty();
    assert!(CurveScheme::new(CurveKind::Equal).honours_slabs(&none));
    assert!(CurveScheme::new(CurveKind::Curvature).honours_slabs(&Params(serde_json::json!({ "factor": 0.0 }))));
    assert!(!CurveScheme::new(CurveKind::Curvature).honours_slabs(&Params(serde_json::json!({ "factor": 1.5 }))));
    for k in [CurveKind::Bias, CurveKind::Dualbias, CurveKind::Stretch] {
        assert!(!CurveScheme::new(k).honours_slabs(&none));
    }
}

#[test]
fn slabs_are_bit_identical_for_1_and_n_threads() {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().max(2));
    let run = |t: usize| {
        let d = generate(equal(), Some((vec![0.3, 0.55], vec![3, 2, 4])), None, t).unwrap();
        sm_testkit::determinism::hash_f64_bits(&d)
    };
    assert_eq!(run(1), run(threads));
    // The engine, with a count above the parallel threshold of the arc map.
    let big = |t: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(t).build().unwrap();
        pool.install(|| {
            let c = Circle::new(Frame::at(Point3::new(0.0, 0.0, 0.0)), 1.0).unwrap();
            slab_node_params(&c, carrier(0.0, FRAC_PI_2, Sense::Forward), &[0.3, 0.55], &[6000, 5000, 7000]).unwrap()
        })
    };
    sm_testkit::determinism::check_f64_bits(2, threads, big).unwrap();
}

proptest! {
    #![proptest_config(sm_testkit::strategies::config(32))]

    /// An edge that has no slabs gives the same bytes as before, whatever the plan holds for other edges.
    #[test]
    fn an_unmarked_edge_keeps_its_bytes(n in 1u32..60) {
        let plain = generate(("equal", serde_json::json!({}), n), None, None, 1).unwrap();
        let other = generate(("equal", serde_json::json!({}), n), None, Some((vec![0.5], vec![1, 2])), 1).unwrap();
        prop_assert_eq!(&plain, &other);
        // And it is today's `k / n` path.
        let fr = node_params(&line(), carrier(0.0, 1.0, Sense::Forward), n, &Spec::Equal).unwrap();
        prop_assert_eq!(fr, (1..n).map(|k| f64::from(k) / f64::from(n)).collect::<Vec<_>>());
        prop_assert_eq!(plain.len(), n as usize - 1);
    }

    /// Whatever the cuts and counts, the cuts are nodes and slabs are equal inside.
    #[test]
    fn the_cuts_are_nodes(mut cuts in proptest::collection::vec(0.01f64..0.99, 1..4), counts in proptest::collection::vec(1u32..9, 4)) {
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() < 0.02);
        let counts = &counts[..cuts.len() + 1];
        let fr = slab_node_params(&line(), carrier(0.0, 1.0, Sense::Forward), &cuts, counts).unwrap();
        let mut idx = 0usize;
        for (j, c) in cuts.iter().enumerate() {
            idx += counts[j] as usize;
            prop_assert_eq!(fr[idx - 1], *c);
        }
        prop_assert_eq!(fr.len(), counts.iter().sum::<u32>() as usize - 1);
    }
}
