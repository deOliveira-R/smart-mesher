//! The SOLVE-PROFILE reproducer: the real giant component of the mini BEAVRS fixture (87 classes,
//! 23 rows, 701 goal terms, 61 identical goal terms on a hub class). Before the merge of identical
//! goal terms it took about 9 s per phase in release mode inside `Search::row_extra`; the answer
//! below is the one the unmerged solver gives (pinned from a run of the code before the change).
use sm_core::EntityId;
use sm_scheme_api::{IntervalConstraint, IntervalSolver, Record};
use sm_sizing::IiaSolver;

type Dump = (Vec<EntityId>, Vec<Record<IntervalConstraint>>);

pub(crate) fn load() -> Dump {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/mini-giant-component.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("fixture")).expect("dump")
}

/// FNV-1a over `edge:count;` of the answer.
fn answer_hash(out: &[(EntityId, u32)]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for (e, c) in out {
        for b in format!("{e:?}:{c};").bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h
}

/// Pinned answer of the stock solver (the code before the merge of identical goal terms).
const STOCK_HASH: u64 = 0x1d88_71bc_2aa9_c4c9;

#[test]
fn the_mini_giant_component_gives_the_stock_answer() {
    let (edges, cons) = load();
    let out = IiaSolver::default().solve(&edges, &cons).expect("the component is feasible");
    let h = answer_hash(&out);
    assert_eq!(h, STOCK_HASH, "got {h:016x}");
}

#[test]
fn the_reproducer_is_identical_for_one_and_many_threads() {
    let (edges, cons) = load();
    let run = |n: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(n).build().expect("pool");
        pool.install(|| answer_hash(&IiaSolver::default().solve(&edges, &cons).expect("feasible")))
    };
    assert_eq!(run(1), run(4));
}
