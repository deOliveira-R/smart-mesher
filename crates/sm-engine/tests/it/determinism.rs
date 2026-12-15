//! Determinism: the same session gives bit-identical state hashes and bit-identical files for
//! repeated runs, 1 vs N rayon threads, and concurrent runs; error reporting does not depend on
//! scheduling either.

use crate::common;

use std::fs;

use common::*;
use sm_engine::{Durability, ProjectConfig};
use sm_op_api::{Hash256, Rev};
use sm_testkit::determinism;

fn in_pool<T: Send>(threads: usize, f: impl FnOnce() -> T + Send) -> T {
    rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("pool").install(f)
}

/// 200 ops over three branches, saved in bulk (above the parallel-write threshold), reopened
/// (above the parallel-read threshold). Returns every state hash seen and the hash of the files.
fn scenario(threads: usize) -> (Vec<Hash256>, Hash256) {
    in_pool(threads, || {
        let dir = TempDir::new("det");
        let p = dir.project("p");
        let (b, _) = builder();
        let mut ws = b.autosave(false).create(&p, ProjectConfig::new("det")).unwrap();
        let id = create(&mut ws, "a", 0);
        let mut hashes = Vec::new();
        for k in 0..100 {
            hashes.push(ws.apply(&Add { id, delta: k }, &opts()).unwrap().state);
        }
        let n50 = ws.log(None, 100).unwrap()[50].node;
        ws.fork("side", Some(n50)).unwrap();
        for k in 0..60 {
            let r = if k % 7 == 0 {
                ws.apply(&ScaleGain { id, factor: 1.5 }, &opts()).unwrap()
            } else {
                ws.apply(&Add { id, delta: -k }, &opts()).unwrap()
            };
            hashes.push(r.state);
        }
        ws.checkout(Rev::Ref("main".into())).unwrap();
        ws.fork("third", None).unwrap();
        for k in 0..40 {
            hashes.push(ws.apply(&Add { id, delta: 2 * k }, &opts()).unwrap().state);
        }
        ws.save().unwrap();
        ws.close().unwrap();

        let (b, _) = builder();
        let mut ws = b.open(&p).unwrap();
        for name in ["main", "side", "third"] {
            hashes.push(ws.state_at(&Rev::Ref(name.into())).unwrap().hash());
        }
        (hashes, tree_hash(&p))
    })
}

#[test]
fn sessions_are_bit_identical_across_runs_and_thread_counts() {
    let (hashes, files) = determinism::check(2, 4, scenario).expect("deterministic");
    assert_eq!(hashes.len(), 100 + 60 + 40 + 3);
    assert_ne!(files, Hash256::default());
}

#[test]
fn full_durability_writes_the_same_bytes() {
    let run = |dur: Durability| {
        let dir = TempDir::new("dur");
        let p = dir.project("p");
        let (b, _) = builder();
        let mut ws = b.durability(dur).create(&p, ProjectConfig::new("d")).unwrap();
        let id = create(&mut ws, "a", 0);
        add(&mut ws, id, 1);
        ws.close().unwrap();
        tree_hash(&p)
    };
    assert_eq!(run(Durability::Fast), run(Durability::Full));
}

#[test]
fn read_errors_do_not_depend_on_scheduling() {
    let dir = TempDir::new("errs");
    let p = dir.project("p");
    let (b, _) = builder();
    let mut ws = b.create(&p, ProjectConfig::new("e")).unwrap();
    let id = create(&mut ws, "a", 0);
    for k in 0..150 {
        add(&mut ws, id, k);
    }
    ws.close().unwrap();
    // Make several node files unreadable as UTF-8.
    let mut names: Vec<_> = fs::read_dir(p.join("timeline/ops")).unwrap().map(|e| e.unwrap().path()).collect();
    names.sort();
    for f in [&names[10], &names[90], &names[140]] {
        fs::write(f, [0xff, 0xfe, 0xfd]).unwrap();
    }
    let msg = |threads: usize| {
        in_pool(threads, || {
            let (b, _) = builder();
            b.open(&p).err().expect("must fail").to_string()
        })
    };
    let first = msg(1);
    assert!(first.contains(names[10].file_name().unwrap().to_str().unwrap()), "{first}");
    for _ in 0..3 {
        assert_eq!(msg(4), first);
        assert_eq!(msg(1), first);
    }
}

/// S22: one save of N ops (autosave off, `Durability::Full`) writes exactly the files that N
/// per-op saves write, `.cache` included, at 1 and at N threads. The batched directory sync is
/// covered by the siblings test below.
#[test]
fn one_save_of_many_ops_writes_the_same_files_as_a_save_per_op() {
    let run = |threads: usize, autosave: bool, ops: usize| {
        in_pool(threads, || {
            let dir = TempDir::new("batch");
            let p = dir.project("p");
            let (b, _) = builder();
            let mut ws = b.durability(Durability::Full).autosave(autosave).create(&p, ProjectConfig::new("d")).unwrap();
            let id = create(&mut ws, "a", 0);
            for k in 0..ops {
                add(&mut ws, id, k as i64);
            }
            ws.save().unwrap();
            let state = ws.state_hash();
            ws.close().unwrap();
            let mut files = tree(&p, false);
            files.remove(".cache/lock");
            (state, files)
        })
    };
    // The ops form a chain: every depth level holds one node, so no level reaches `PAR_MIN`
    // (the parallel per-level write) or has two nodes (the batched directory sync). This case
    // covers the sequential path and the ref and `.cache` writes; the siblings test below covers
    // the parallel one.
    for ops in [3, 70] {
        let per_op = run(1, true, ops);
        for threads in [1, 4] {
            assert_eq!(per_op, run(threads, false, ops), "{ops} ops, {threads} threads");
        }
    }
}

/// S22: a level of at least `PAR_MIN` (64) sibling nodes goes through the parallel per-level write
/// and the batched directory sync. One save writes the same files and state as a save per op, and
/// 1 thread equals 4.
#[test]
fn one_save_of_many_sibling_nodes_writes_the_same_files_as_a_save_per_op() {
    const SIBLINGS: usize = 70;
    let run = |threads: usize, autosave: bool| {
        in_pool(threads, || {
            let dir = TempDir::new("sib");
            let p = dir.project("p");
            let (b, _) = builder();
            let mut ws = b.durability(Durability::Full).autosave(autosave).create(&p, ProjectConfig::new("d")).unwrap();
            let id = create(&mut ws, "a", 0);
            add(&mut ws, id, 1);
            let base = ws.log(None, 1).unwrap()[0].node;
            // Each branch forks at `base` and adds one distinct node: SIBLINGS nodes at one depth.
            for k in 0..SIBLINGS {
                ws.fork(&format!("b{k:03}"), Some(base)).unwrap();
                add(&mut ws, id, 100 + k as i64);
            }
            ws.save().unwrap();
            let state = ws.state_hash();
            ws.close().unwrap();
            let mut files = tree(&p, false);
            files.remove(".cache/lock");
            // The siblings are all there as node files, and every branch ref too.
            assert!(files.keys().filter(|k| k.starts_with("timeline/refs/heads/b")).count() == SIBLINGS);
            (state, files)
        })
    };
    let per_op = run(1, true);
    for threads in [1, 4] {
        assert_eq!(per_op, run(threads, false), "{threads} threads");
    }
}
