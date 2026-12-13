//! Hot-path geometry and mesh walking must not allocate. This file holds exactly one test so no
//! other test thread can perturb the counter; the count is also scoped to the measuring thread.

use sm_mesh_api::reference::hex_block;
use sm_mesh_api::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};

use std::cell::Cell;

thread_local! {
    // Const-init, no destructor: reading it inside the allocator never allocates or recurses.
    static COUNTING: Cell<bool> = const { Cell::new(false) };
}

/// Counts allocations of the current thread only while alive, so other threads of the test
/// process (libtest's main thread, the runner) cannot perturb the measured region.
struct CountingOn;

impl CountingOn {
    fn start() -> Self {
        COUNTING.with(|c| c.set(true));
        CountingOn
    }
}

impl Drop for CountingOn {
    fn drop(&mut self) {
        COUNTING.with(|c| c.set(false));
    }
}

fn counting() -> bool {
    // `try_with`: a thread being torn down is simply not counted.
    COUNTING.try_with(Cell::get).unwrap_or(false)
}

struct Counting;
static ALLOCS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if counting() {
            ALLOCS.fetch_add(1, Ordering::SeqCst);
        }
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        if counting() {
            ALLOCS.fetch_add(1, Ordering::SeqCst);
        }
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        if counting() {
            ALLOCS.fetch_add(1, Ordering::SeqCst);
        }
        unsafe { System.alloc_zeroed(l) }
    }
}

#[global_allocator]
static A: Counting = Counting;

#[test]
fn geometry_and_walking_over_dyn_mesh_read_allocate_nothing() {
    let m = hex_block([6, 5, 4], [1.0, 0.5, 2.0], &mut SerialAlloc::new()).unwrap();
    let dynm: &dyn MeshRead = black_box(&m);
    let (nf, nc) = (dynm.face_count(), dynm.cell_count());

    let on = CountingOn::start();
    let before = ALLOCS.load(Ordering::SeqCst);
    let mut acc = 0.0;
    for f in 0..nf {
        let a = face_area_vector(dynm, FaceIx::new(f));
        acc += a.x + a.y + a.z;
        let c = face_centroid(dynm, FaceIx::new(f));
        acc += c.x;
        let g = face_geometry(dynm, FaceIx::new(f));
        acc += g.apex.y;
    }
    let mut steps = 0usize;
    for c in 0..nc {
        let c = CellIx::new(c);
        acc += cell_volume(dynm, c);
        let (v, p) = cell_volume_centroid(dynm, c);
        acc += v + p.z;
        for &sf in dynm.cell_faces(c) {
            if let Some(n) = dynm.across(sf) {
                steps += n.get() & 1;
            }
            let _ = dynm.other_cell(sf.face(), c);
            acc += face_area_vector(dynm, sf.face()).dot(sm_core::Vector3::new(1.0, 0.0, 0.0)) * sf.sign();
        }
        let cols = dynm.columns();
        acc += cols.cell_faces.len() as f64;
        let _ = dynm.cell_corners(c);
        let _ = dynm.cell_shape(c);
    }
    let after = ALLOCS.load(Ordering::SeqCst);
    drop(on);
    black_box((acc, steps));
    assert_eq!(after - before, 0, "geometry and walking must not allocate");
    assert!(acc.is_finite());
    // The counter works: a real allocation is seen.
    let _on = CountingOn::start();
    let b4 = ALLOCS.load(Ordering::SeqCst);
    black_box(vec![1u8; 16]);
    assert!(ALLOCS.load(Ordering::SeqCst) > b4);
}
