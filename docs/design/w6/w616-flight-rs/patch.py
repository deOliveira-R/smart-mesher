#!/usr/bin/env python3
"""W6-16 RUST: copies of the W6-15 harnesses that trace through `glue.rs` (today's tracker AND the prototype rule).
    python3 patch.py <repo root> <stage: 3 | 4>
Every replacement must occur exactly the stated number of times, else this stops. Line sets, references, judges and
BOUNDS are not touched: what changes is which walker traces a line, and the labels."""
import re
import sys

ROOT, STAGE = sys.argv[1], sys.argv[2]
W = f"{ROOT}/docs/design/w6"


def sub(s, old, new, n=1):
    c = s.count(old)
    if c != n:
        sys.exit(f"patch: {old!r} occurs {c} times, expected {n}")
    return s.replace(old, new)


def cut_rs():
    s = open(f"{W}/w615-cut/cut.rs").read()
    a = s.index("/// Trace from `p0` along `d` to the end of the model")
    b = s.index("/// Consecutive pairs of exactly zero-length steps")
    s = s[:a] + """pub fn trace(t: &Walker, p0: V3, d: V3, sc: &mut Scratch) -> Line {
    let r = t.trace(p0, d, sc);
    Line { steps: r.steps, lost: r.lost, sum: r.sum }
}

""" + s[b:]
    a = s.index("/// Replay a lost line: the cause the tracker gives")
    b = s.index("/// Trace and judge every case (in parallel")
    s = s[:a] + """pub fn lost_replay(t: &Walker, p0: V3, d: V3, sc: &mut Scratch) -> (String, V3) {
    let r = t.trace(p0, d, sc);
    (r.cause, r.last)
}

""" + s[b:]
    s = sub(s, "use sm_rt::MeshTracker;\nuse sm_rt_api::{FaceAction, Scratch, StepEnd, Tracker};", "use crate::w616glue::{Scratch, Walker};")
    s = sub(s, "use sm_core::Vector3;\n", "")
    s = sub(s, "    pub t: &'a MeshTracker,", "    pub t: &'a Walker<'a>,")
    return s


def put(path, text):
    open(f"{ROOT}/crates/{path}", "w").write(text)


# stage 4 only: a PRINT of the first line of each failing figure the harness counts but gives no example of (no judge changes)
FIRSTS = """    for (fig, pred) in [("zero pairs", (|v: &Verdict| v.zero_pairs) as fn(&Verdict) -> bool), ("flicker", |v| v.flicker), ("ambiguous", |v| v.any() && v.in_surface), ("position off", |v| v.seq_pos)] {
        for (i, (_, r)) in res.iter().enumerate().filter(|(_, (_, r))| r.as_ref().is_some_and(|x| pred(&x.0))).take(if fig == "position off" { 8 } else { 1 }) {
            let (v, c) = (&r.as_ref().expect("filtered").0, &list[i].1);
            println!("W616|s4|first|{fig}|{label}|{name}|{}|o {:?} d {:?}|start {}|longest zero run {}|position error {:.3e}|{}", c.kind, c.o, c.d, c.start, v.max_zero_run, v.pos_err, v.detail);
        }
    }
"""

if STAGE == "4":
    put("sm-rt/tests/it/w615cut.rs", sub(cut_rs(), "    let mut by_kind: std::collections::BTreeMap<String, Tally>", FIRSTS + "    let mut by_kind: std::collections::BTreeMap<String, Tally>"))
    g = open(f"{W}/w615-cut/gfam.rs").read()
    g = g[g.index("/// An ordinary tetrahedral mesh (Kuhn split"):]
    k = open(f"{W}/w615-cut/slanted.rs").read()
    ka = k.index("pub fn kuhn_mesh(")
    kb = k.index("/// The same line families as `rv_graze.rs`", ka)
    rv_a = k.index("fn w615_control_ordinary_tets() {")
    rv_b = k.index("/// The anatomy of the lines the cut mesh loses", rv_a)
    rv = "#[test]\n" + k[rv_a:rv_b]
    # both controls: today's tracker and the rule FORCED on the flat mesh (a flat mesh keeps today's tracker; stage 4
    # only measures)
    old = 'run_cases("tets-g", &format!("control jitter {jitter}"), &s, list.clone(), &interval_of);'
    g = sub(g, old, old + """
        let proto = Proto::from_mesh(&m);
        assert!(!proto.any_nonplanar, "the control is a flat mesh");
        let wf = Walker { t: &t, proto: Some(&proto) };
        let sf = Setup { m: &m, tmesh: &m, t: &wf, parent: &ident, surf: &surf, pos_scale: None, pos_floor: 0.0, edges: &ec };
        run_cases("flight-g", &format!("control jitter {jitter}"), &sf, list.clone(), &interval_of);
        both("g family", jitter, &wt, &wf, &list, &interval_of);""")
    g = sub(g, 'anatomy(&format!("control jitter {jitter}"), &t, &m, &ident, &list, &Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]));', "")
    g = sub(g, "let t = build(&m);", "let t = build(&m);\n        let wt = Walker { t: &t, proto: None };")
    g = sub(g, "t: &t, parent: &ident, surf: &surf, pos_scale: None, pos_floor: 0.0, edges: &ec };\n        run_cases(\"tets-g\"",
            "t: &wt, parent: &ident, surf: &surf, pos_scale: None, pos_floor: 0.0, edges: &ec };\n        run_cases(\"tets-g\"")
    g = sub(g, "crate::w615slanted::kuhn_mesh", "kuhn_mesh")
    rv = sub(rv, "let t = build(&m, 1e-9);", "let t = build(&m);")
    old = 'run_cases_hull("tets", &format!("control jitter {jitter}"), &m, &m, &t, &ident, &surf, list);'
    rv = sub(rv, old, """let wt = Walker { t: &t, proto: None };
        let proto = Proto::from_mesh(&m);
        let wf = Walker { t: &t, proto: Some(&proto) };
        let hull_iv = |c: &Case| {
            let (tin, tout) = Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]).clip(c.o, c.d)?;
            Some(if c.start { (0.0, tout) } else { (tin, tout) })
        };
        let ec = EdgeIdx::new(&m);
        for (name, w) in [("tets", &wt), ("flight", &wf)] {
            let s = Setup { m: &m, tmesh: &m, t: w, parent: &ident, surf: &surf, pos_scale: None, pos_floor: 0.0, edges: &ec };
            run_cases(name, &format!("control jitter {jitter}"), &s, list.clone(), &hull_iv);
        }
        both("rv edges", jitter, &wt, &wf, &list, &hull_iv);""")
    head = """//! Generated by patch.py from w615-cut/gfam.rs (the Kuhn control) and slanted.rs (`kuhn_mesh`, the rv control).
#![allow(unused_imports)]
use crate::common::*;
use crate::w615cut::{Case, EdgeIdx, Setup, Surf, V3, add, loop_pts, run_cases, unit};
use crate::w616flight::Proto;
use crate::w616glue::{Scratch, Walker};
use sm_mesh_api::{CellIx, FaceIx, MeshRead};
use sm_rt::{MeshTracker, MeshTrackerBuilder};
use sm_rt_api::{BoundarySpec, BuildInput, ComplementPolicy, RegionRule};

fn build(m: &dyn MeshRead) -> MeshTracker {
    let (regions, bnd, comp) = (RegionRule::ByVolumeClassification, BoundarySpec::default(), ComplementPolicy::Outside);
    let input = BuildInput::Mesh(sm_rt_api::MeshInput::new(m, &regions, &bnd, &comp));
    let mut o = opts_fail();
    o.planarity_tol = 1e-9;
    MeshTrackerBuilder.build_concrete(&input, &o).expect("build").0
}

fn interval_of(c: &Case) -> Option<(f64, f64)> {
    let hull = Convex::boxed([-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]);
    let (tin, tout) = hull.clip(c.o, c.d)?;
    Some(if c.start { (0.0, tout) } else { (tin, tout) })
}

/// Line by line: what the rule does on the lines today's tracker loses, and the reverse. Failing = lost or
/// `|sum - (t_out - t_in)| > SUM_TOL` (the bound of cut.rs).
fn both(set: &str, jitter: f64, today: &Walker, rule: &Walker, list: &[(String, Case)], iv: &(dyn Fn(&Case) -> Option<(f64, f64)> + Sync)) {
    use rayon::prelude::*;
    let res: Vec<Option<[bool; 4]>> = list
        .par_iter()
        .map_init(Scratch::new, |sc, (_, c)| {
            let (tin, tout) = iv(c)?;
            let p0 = add(c.o, c.d, tin);
            let [a, b] = [today, rule].map(|w| w.trace(p0, c.d, sc));
            let off = |r: &crate::w616glue::Traced| !r.lost && (r.sum - (tout - tin)).abs() > crate::w615cut::SUM_TOL;
            Some([a.lost, off(&a), b.lost, off(&b)])
        })
        .collect();
    let count = |f: &dyn Fn(&[bool; 4]) -> bool| res.iter().flatten().filter(|x| f(x)).count();
    println!(
        "W616|s4|{set}|jitter {jitter}|lines {}|today lost {} sum off {}|rule lost {} sum off {}|of today's lost: rule lost {} sum off {} clean {}|rule fails where today does not {}",
        res.iter().flatten().count(), count(&|x| x[0]), count(&|x| x[1]), count(&|x| x[2]), count(&|x| x[3]), count(&|x| x[0] && x[2]),
        count(&|x| x[0] && x[3]), count(&|x| x[0] && !x[2] && !x[3]), count(&|x| (x[2] || x[3]) && !(x[0] || x[1]))
    );
    let first = res.iter().zip(list).find(|(r, _)| r.is_some_and(|x| x[2] || x[3]));
    if let Some((_, (name, c))) = first {
        let (tin, tout) = iv(c).expect("interval");
        let r = rule.trace(add(c.o, c.d, tin), c.d, &mut Scratch::new());
        println!("W616|s4|first failing line of the rule|{set}|{name} {}|o {:?} d {:?}|want {} got {}|lost {} {}", c.kind, c.o, c.d, tout - tin, r.sum, r.lost, r.cause);
    }
}

"""
    put("sm-rt/tests/it/w616s4.rs", head + k[ka:kb] + g + "\n" + rv)

if STAGE == "3":
    put("sm-mesher/tests/it/w615cut.rs", cut_rs())
    m = open(f"{W}/w615-cut/mini.rs").read()
    m = sub(m, "use crate::beavrs_sweep::{SIZING, lines, mini};", "use crate::beavrs_sweep::{SIZING, lines, mini};\nuse crate::w616flight::Proto;\nuse crate::w616glue::Walker;")
    m = sub(m, "use sm_rt_api::{BoundarySpec, BuildInput, BuildOptions, ComplementPolicy, RegionRule, Scratch, Tracker};",
            "use crate::w616glue::Scratch;\nuse sm_rt_api::{BoundarySpec, BuildInput, BuildOptions, ComplementPolicy, RegionRule, Tracker};")
    m = sub(m, "let tc = build(&c.mesh, 1e-9);", """let tc = build(&c.mesh, 1e-9);
    let proto = Proto::from_mesh(m);
    let wt = Walker { t: &ta, proto: None };
    let wf = Walker { t: &ta, proto: Some(&proto) };""")
    m = sub(m, "let check = |name: &str, t: &MeshTracker| {", "let check = |name: &str, t: &Walker| {")
    m = sub(m, 'check("uncut", &ta);', 'check("today", &wt);')
    m = sub(m, 'check("cut", &tc);', 'check("flight", &wf);')
    m = sub(m, "let run = |t: &MeshTracker| -> (f64, usize, usize) {", "let run = |t: &Walker| -> (f64, usize, usize) {")
    m = sub(m, "run(&ta)", "run(&wt)", 3)
    m = sub(m, "run(&tc)", "run(&wf)", 3)
    m = sub(m, "t: &ta, parent: &ident,", "t: &wt, parent: &ident,")
    m = sub(m, "let sc_ = Setup { m, tmesh: &c.mesh, t: &tc, parent: &c.parent, surf: &surf, pos_scale: Some(big), pos_floor, edges: &ec };",
            "let _ = ec;\n    let sc_ = Setup { m, tmesh: m, t: &wf, parent: &ident, surf: &surf, pos_scale: Some(big), pos_floor, edges: &eu };")
    for label in ("generic", "grazing", "g family"):
        m = sub(m, f'run_cases("uncut", "mini {label}", &su', f'run_cases("today", "mini {label}", &su')
        m = sub(m, f'run_cases("cut", "mini {label}", &sc_', f'run_cases("flight", "mini {label}", &sc_')
    put("sm-mesher/tests/it/w615mini.rs", m)

    g = open(f"{W}/w615-beavrs-graze/beavrs_graze.rs").read()
    a = g.index("fn trace(t: &MeshTracker, p0: V3")
    b = g.index("fn build(m: &dyn MeshRead) -> MeshTracker {")
    g = g[:a] + """fn trace(t: &Walker, p0: V3, d: V3, sc: &mut Scratch, want_chords: bool, want_cross: bool) -> Tr {
    let w = t.trace(p0, d, sc);
    let mut r = Tr { sum: 0.0, steps: 0, lost: w.lost, zero_pairs: 0, chords: Vec::new(), crossed: Vec::new() };
    let mut prev_zero = false;
    for &(c, dist) in &w.steps {
        if want_chords && r.chords.len() < 4096 {
            r.chords.push((c as usize, dist, r.sum + 0.5 * dist));
        }
        r.sum += dist;
        r.steps += 1;
        let z = dist == 0.0;
        r.zero_pairs += usize::from(z && prev_zero);
        prev_zero = z;
    }
    if want_cross {
        r.crossed = w.crossed;
    }
    r
}

""" + g[b:]
    g = sub(g, "use crate::prism::{imported, script};", "use crate::prism::{imported, script};\nuse crate::w616flight::Proto;\nuse crate::w616glue::{Scratch, Walker};")
    g = sub(g, "ComplementPolicy, FaceAction, RegionRule, Scratch, StepEnd, Tracker};", "ComplementPolicy, RegionRule, Tracker};")
    g = sub(g, "use sm_core::{EntityId, Point3, Vector3};", "use sm_core::EntityId;")
    g = sub(g, "    t: &'a MeshTracker,\n    bnd", "    t: &'a Walker<'a>,\n    bnd")
    g = sub(g, "let cx = Ctx { m, t: &tr, bnd: &bnd, big, check_cells };", """let proto = Proto::from_mesh(m);
    let wt = Walker { t: &tr, proto: None };
    let wf = Walker { t: &tr, proto: Some(&proto) };
    let cx = Ctx { m, t: &wt, bnd: &bnd, big, check_cells };
    let cf = Ctx { m, t: &wf, bnd: &bnd, big, check_cells };""")
    g = sub(g, 'run_set(&cx, "CONTROL", &set_pl, &geos, t0);', 'run_set(&cx, "CONTROL", &set_pl, &geos, t0);\n        run_set(&cf, "NONPLANAR flight", &set_np, &geos, t0);\n        run_set(&cf, "CONTROL flight", &set_pl, &geos, t0);')
    old = 'ordinary(&cx, "G (a random point of the bounding box)", &sg, &npa, t0);'
    g = sub(g, old, old + '\n        ordinary(&cf, "F flight", &sf, &npa, t0);\n        ordinary(&cf, "G flight", &sg, &npa, t0);')
    put("sm-mesher/tests/it/w615graze.rs", g)
