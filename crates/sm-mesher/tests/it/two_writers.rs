//! The two-writer property test of docs/design/w6/two-writers.md 2.5, with the real ops of the
//! standard distribution on a merged 3x3 lattice, through the server.
//!
//! Two named writers (agents) and the typed command line (no writer field) act in random
//! interleavings: the mesh and intent ops, brick creation, merges, webcuts, deletions and
//! undo. Each writer keeps the state it last saw (`seen`). For every command of a named writer
//! that the check admitted at a tip that had moved since its `seen`, the command is run again on
//! the state at `seen` (S) and on the tip it was admitted at (N), and the conformance judge
//! asserts the four assertions of 2.5 (the same outcome, the same change up to the renaming of
//! what it created, no difference of its own, and nothing overwritten that changed in between;
//! that no id it names is reborn is part of the check itself). Besides:
//!
//! * a conflicting command leaves the shared branch where it was;
//! * a command that failed leaves the tip where it was;
//! * a writer's `seen` does not advance through a reply that did not list what moved.
//!
//! The runs are seeded from the case number (no clock, no thread).

use std::collections::BTreeMap;

use serde_json::{Value, json};
use sm_op_api::{Hash256, Rev};
use sm_protocol::{Endpoint, Envelope, Request, Response, WriterContext, WriterReply};
use sm_server::Server;

use crate::conformance::{Footprint, Probe, Rng, Verdict, full, judge, lattice, probe, random_steps, record, registry, state};

type Reply = (Result<Value, sm_protocol::RpcError>, Option<WriterReply>);

/// A client with the context of its last reply (as the warm CLI session and an agent keep it).
struct Client {
    ctx: Option<WriterContext>,
    n: u64,
    /// The state at each position this writer has seen (keyed by state hash).
    seen: BTreeMap<Hash256, Probe>,
}

impl Client {
    fn named(name: &str) -> Self {
        Self { ctx: Some(WriterContext::new(name)), n: 0, seen: BTreeMap::new() }
    }

    fn plain() -> Self {
        Self { ctx: None, n: 0, seen: BTreeMap::new() }
    }

    fn send(&mut self, s: &mut Server, req: Request) -> Reply {
        self.n += 1;
        let mut env = Envelope::new(json!(self.n), req);
        if let Some(c) = &self.ctx {
            env = env.with_writer(c.clone());
        }
        let Response { result, error, writer, .. } = s.handle(env);
        if let (Some(c), Some(w)) = (self.ctx.as_mut(), writer.as_ref()) {
            c.head = Some(w.head.clone());
            c.seen = Some(w.seen.clone());
            c.redo.clone_from(&w.redo);
        }
        (error.map_or_else(|| Ok(result.unwrap_or(Value::Null)), Err), writer)
    }

    /// Remember the state the writer has now seen, when it is the tip.
    fn remember(&mut self, s: &Server, w: &WriterReply) {
        if let (Rev::Node(h), Some(pos)) = (&w.seen, s.workspace().session().position())
            && *h == pos
        {
            self.seen.insert(pos, probe(s));
        }
    }
}

fn seen_of(c: &Client) -> Option<Rev> {
    c.ctx.as_ref().and_then(|x| x.seen.clone())
}

/// Counts of one run: (checked, conflicts, applied at the seen tip, failed).
type Counts = (usize, usize, usize, usize);

fn run_cases(cases: usize) -> Counts {
    const STEPS: usize = 24;
    let (mut checked, mut conflicts, mut applied_same_tip, mut failed) = (0usize, 0usize, 0usize, 0usize);
    for case in 0..cases {
        let mut rng = Rng(0x7_7001_0000 + case as u64);
        let mut s = lattice();
        let mut user = Client::plain();
        let mut writers: Vec<Client> = (0..2).map(|k| Client::named(&format!("w{case}x{k}"))).collect();
        for w in &mut writers {
            let (_, r) = w.send(&mut s, Request::Status);
            let r = r.expect("a named writer gets a reply");
            w.remember(&s, &r);
        }
        let mut fresh = 2;
        for step_no in 0..STEPS {
            let actor = rng.below(5);
            if actor >= 2 {
                // The typed command line: an op or an undo.
                if rng.below(6) == 0 {
                    let _ = user.send(&mut s, Request::Undo);
                } else {
                    let st = state(&s);
                    for t in random_steps(&mut rng, &st, true).into_iter().take(1) {
                        let _ = user.send(&mut s, Request::Apply { op: t.op, params: t.params, version: None });
                    }
                }
                continue;
            }
            let k = actor;
            let st = state(&s);
            let Some(t) = random_steps(&mut rng, &st, true).into_iter().next() else { continue };
            let tip_before = s.workspace().session().position();
            let n = probe(&s);
            let s_probe = match seen_of(&writers[k]) {
                Some(Rev::Node(h)) => writers[k].seen.get(&h),
                _ => None,
            }
            .map(|p| Probe { base: p.base.clone(), state: p.state.clone() });
            let seen_before = seen_of(&writers[k]);
            let (r, reply) = writers[k].send(&mut s, Request::Apply { op: t.op.clone(), params: t.params.clone(), version: None });
            let ctx = format!("case {case} step {step_no}: {} {}", t.op, t.params);
            let Some(reply) = reply else { panic!("{ctx}: a named writer gets a reply") };
            // The seen position does not advance through a reply that did not list what moved.
            if reply.moved.as_ref().is_some_and(|m| !m.listed) {
                assert_eq!(Some(reply.seen.clone()), seen_before, "{ctx}: seen advanced through an unlisted reply");
            }
            let tip_after = s.workspace().session().position();
            match (&r, &reply.conflict) {
                (Err(_), _) => {
                    failed += 1;
                    assert_eq!(tip_after, tip_before, "{ctx}: a failed command moved the tip");
                }
                (Ok(_), Some(c)) => {
                    conflicts += 1;
                    assert_eq!(tip_after, tip_before, "{ctx}: a conflicting command moved the shared branch ({c:?})");
                    // Its head is a side branch now: the writer starts again from the shared one.
                    writers[k] = Client::named(&format!("w{case}x{fresh}"));
                    fresh += 1;
                    let (_, r) = writers[k].send(&mut s, Request::Status);
                    let r = r.expect("reply");
                    writers[k].remember(&s, &r);
                }
                (Ok(_), None) => {
                    let Some(sp) = s_probe.filter(|_| seen_before.as_ref() != tip_before.map(Rev::Node).as_ref()) else {
                        applied_same_tip += 1;
                        writers[k].remember(&s, &reply);
                        continue;
                    };
                    checked += 1;
                    let reg = registry(&s);
                    let rec = record(&reg, &t);
                    match judge(&*full(&reg, &rec), &rec, &sp, &n, Footprint::Cobound) {
                        Verdict::Agrees { .. } => {}
                        Verdict::Inside(why) => panic!("{ctx}: admitted although the changes meet its uses: {why}"),
                        Verdict::Violation(which, why) => panic!("{ctx}: {which}: {why}"),
                    }
                    writers[k].remember(&s, &reply);
                }
            }
        }
    }
    (checked, conflicts, applied_same_tip, failed)
}

#[test]
fn two_writers_with_random_interleavings_keep_the_guarantee() {
    let (checked, conflicts, same_tip, failed) = run_cases(120);
    eprintln!("checked {checked}, conflicts {conflicts}, applied at the seen tip {same_tip}, failed {failed}");
    assert!(checked >= 100, "the test must reach the admitted-at-a-moved-tip case, saw {checked}");
    assert!(conflicts >= 20, "and the conflicts, saw {conflicts}");
}

/// The runs are seeded: the same cases give the same counts twice.
#[test]
fn the_interleavings_are_seeded() {
    assert_eq!(run_cases(12), run_cases(12));
}

/// The cost of `ModelLayer::changes` on the BEAVRS assembly (12,043 volumes), when one volume
/// changed and when nothing did (two separate imports: equal content, no shared `Arc`). Run it in
/// the cloud on its own: `cargo test --release -p sm-mesher --test it model_changes_cost --
/// --ignored --nocapture`.
#[test]
#[ignore = "timing on the BEAVRS assembly: cloud only"]
fn model_changes_cost_on_beavrs() {
    use sm_layer_api::ModelLayer;
    use sm_op_api::{LayerType, RowChanges};
    use sm_topo_api::Dim;
    use std::time::Instant;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../sm-csgio/tests/fixtures/openmc/ref_beavrs_assembly");
    let model_of = |s: &Server| state(s).layer::<ModelLayer>().expect("model").clone();
    let mut s = crate::prism::imported(&dir);
    let base = model_of(&s);
    let (volumes, faces) = (base.host().cells(Dim::Volume).len(), base.host().cells(Dim::Face).len());
    let twin = model_of(&crate::prism::imported(&dir));
    // One volume changed: delete the body of the one in the middle of the cell list.
    let bodies = base.host().cells(Dim::Body).to_vec();
    let doomed = bodies[bodies.len() / 2];
    let r = s.call(Request::Apply { op: "model.delete".into(), params: json!({"bodies": [doomed.to_string()]}), version: None });
    r.unwrap_or_else(|e| panic!("delete {doomed}: {e} {}", e.data));
    let one = model_of(&s);
    let rows = |a: &ModelLayer, b: &ModelLayer| match LayerType::changes(a, b) {
        Some(RowChanges::Rows { ids, global }) => (ids.len(), global),
        _ => (usize::MAX, false),
    };
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1e3;
    let (mut t_same, mut t_none, mut t_one) = (Vec::new(), Vec::new(), Vec::new());
    let (mut n_none, mut n_one) = ((0, false), (0, false));
    for _ in 0..5 {
        let t = Instant::now();
        let r = rows(&base, &base.clone());
        t_same.push(ms(t));
        assert_eq!(r, (0, false));
        let t = Instant::now();
        n_none = rows(&twin, &base);
        t_none.push(ms(t));
        let t = Instant::now();
        n_one = rows(&one, &base);
        t_one.push(ms(t));
    }
    let med = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    eprintln!(
        "BEAVRS model.changes: {volumes} volumes, {faces} faces; shared Arc {:.3} ms; equal content, distinct Arcs {:.1} ms (rows {n_none:?}); one body deleted {:.1} ms (rows {n_one:?})",
        med(t_same),
        med(t_none),
        med(t_one)
    );
    assert_eq!(n_none, (0, false), "two imports of one deck are equal");
    assert!(n_one.0 > 0 && n_one.0 < 1000, "one deleted volume is a small set of rows: {n_one:?}");
}
