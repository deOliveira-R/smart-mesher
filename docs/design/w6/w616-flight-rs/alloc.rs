//! W6-16 RUST: heap allocations per step of the prototype walk, on the slanted block. A test binary of its own (the
//! counting allocator must not be in the timing binary). Copied to `crates/sm-rt/tests/w616alloc.rs` in a checkout only.
#![allow(unsafe_code, dead_code)]
#[path = "common/mod.rs"]
mod common;
#[path = "it/w616flight.rs"]
mod w616flight;

use common::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use w616flight::{End, NONE, Proto, Scratch, State};

struct Counting;
thread_local! {
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
}
fn bump() {
    let _ = ALLOCS.try_with(|a| a.set(a.get() + 1));
}
// SAFETY: every method forwards to `System` with the caller's arguments unchanged; only a counter is added.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        bump();
        // SAFETY: `l` is forwarded as given.
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        // SAFETY: `p`/`l` came from `System` through this allocator.
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        bump();
        // SAFETY: `p`/`l` came from `System` and `n` is forwarded as given.
        unsafe { System.realloc(p, l, n) }
    }
}
#[global_allocator]
static A: Counting = Counting;

#[test]
fn w616_allocations_per_step() {
    // the hex block with every interior vertex displaced: warped faces, many cells
    let mesh = warped_grid(6, 0.04);
    let p = Proto::from_mesh(&mesh);
    assert!(p.any_nonplanar);
    let mut sc = Scratch::default();
    let mut r = rng("w616-alloc");
    // rays from the middle of the block; the start cell is found by the rule itself (state outside, or relocation)
    let rays: Vec<([f64; 3], [f64; 3])> = (0..3000).map(|_| {
        let (o, d) = iur_line(&mut r, [0.5, 0.5, 0.5], 0.4);
        ([o[0] - 2.0 * d[0], o[1] - 2.0 * d[1], o[2] - 2.0 * d[2]], d)
    }).collect();
    // lines through mesh vertices: from one vertex towards another, so that exact stages run
    let mut rays = rays;
    let co = sm_mesh_api::MeshRead::coords(&mesh);
    let nv = sm_mesh_api::MeshRead::vertex_count(&mesh);
    for i in 0..1000 {
        let (a, b) = ((i * 37 + 11) % nv, (i * 101 + 97) % nv);
        let (p, q) = ([co.x[a], co.y[a], co.z[a]], [co.x[b], co.y[b], co.z[b]]);
        if a != b {
            rays.push((p, [q[0] - p[0], q[1] - p[1], q[2] - p[2]]));
        }
    }
    let pass = |count: bool, sc: &mut Scratch| {
        let (mut steps, mut plain, mut plain_alloc, mut exact, mut exact_alloc, mut lost) = (0u64, 0u64, 0usize, 0u64, 0usize, 0u64);
        for &(o, d) in &rays {
            let mut st = State::new(NONE, o, d);
            for _ in 0..1000 {
                let c0 = sc.count;
                let a0 = ALLOCS.with(Cell::get);
                let res = p.step(&mut st, f64::INFINITY, sc);
                let n = ALLOCS.with(Cell::get) - a0;
                let c1 = sc.count;
                steps += 1;
                if c1.exact_cmp == c0.exact_cmp && c1.exact_round == c0.exact_round && c1.edge_zero == c0.edge_zero && c1.degenerate_param == c0.degenerate_param {
                    plain += 1;
                    plain_alloc += n;
                } else {
                    exact += 1;
                    exact_alloc += n;
                }
                match res {
                    Ok((_, End::Boundary)) => break,
                    Ok(_) => {}
                    Err(_) => {
                        lost += 1;
                        break;
                    }
                }
            }
        }
        // the warm-up pass is the positive control of the counter: the scratch vectors grow there
        if !count {
            println!("W616|alloc|warm-up pass|allocations {}", plain_alloc + exact_alloc);
        }
        if count {
            println!("W616|alloc|rays {}|steps {steps}|lost {lost}|steps without an exact stage {plain} with {plain_alloc} allocations|steps with an exact stage {exact} with {exact_alloc} allocations", rays.len());
        }
    };
    pass(false, &mut sc);
    pass(true, &mut sc);
}

/// `n^3` hexahedra on `[0,1]^3`, interior vertices displaced by at most `w` (seeded).
fn warped_grid(n: usize, w: f64) -> sm_mesh_api::reference::ReferenceMesh {
    use sm_mesh_api::CellShape;
    use sm_testkit::meshes::{CellSpec, build_mesh};
    let mut r = sm_testkit::surf3::SplitMix64(0x616);
    let id = |i: usize, j: usize, k: usize| (k * (n + 1) + j) * (n + 1) + i;
    let mut pts = Vec::new();
    for k in 0..=n {
        for j in 0..=n {
            for i in 0..=n {
                let mut p = [i as f64 / n as f64, j as f64 / n as f64, k as f64 / n as f64];
                if [i, j, k].iter().all(|&x| x > 0 && x < n) {
                    for c in &mut p {
                        *c += w * r.unit();
                    }
                }
                pts.push(p);
            }
        }
    }
    let mut cells = Vec::new();
    for k in 0..n {
        for j in 0..n {
            for i in 0..n {
                let v = vec![id(i, j, k), id(i + 1, j, k), id(i + 1, j + 1, k), id(i, j + 1, k), id(i, j, k + 1), id(i + 1, j, k + 1), id(i + 1, j + 1, k + 1), id(i, j + 1, k + 1)];
                cells.push(CellSpec::Template(CellShape::Hex, v));
            }
        }
    }
    build_mesh(&pts, &cells, &mut sm_mesh_api::SerialAlloc::new()).expect("grid")
}
