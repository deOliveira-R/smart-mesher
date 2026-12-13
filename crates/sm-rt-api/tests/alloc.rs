//! The `Scratch` contract: after warm-up, locate / step / peek / closest allocate nothing while
//! the hierarchy depth is within `LEVEL_INLINE`. One test per file so no other thread perturbs
//! the counter; the count is also scoped to the measuring thread.
#![cfg(feature = "stubs")]

use sm_core::{Point3, Vector3};
use sm_rt_api::stub::{AnalyticWorld, RectLattice, Shape};
use sm_rt_api::{FaceAction, ResponseKind, Scratch, StepEnd, Tracker};
use std::alloc::{GlobalAlloc, Layout, System};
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

// SAFETY: every method forwards to `System` with the caller's arguments unchanged, so the
// `GlobalAlloc` contract is upheld exactly as `System` upholds it; only a counter is added.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if counting() {
            ALLOCS.fetch_add(1, Ordering::SeqCst);
        }
        // SAFETY: `l` is forwarded as given; the caller meets `System.alloc`'s contract.
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        // SAFETY: `p`/`l` come from a prior allocation through this allocator, i.e. from `System`.
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        if counting() {
            ALLOCS.fetch_add(1, Ordering::SeqCst);
        }
        // SAFETY: `p`/`l` came from `System` and `n` is forwarded as given.
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        if counting() {
            ALLOCS.fetch_add(1, Ordering::SeqCst);
        }
        // SAFETY: `l` is forwarded as given by the caller.
        unsafe { System.alloc_zeroed(l) }
    }
}

#[global_allocator]
static A: Counting = Counting;

fn walk(w: &dyn Tracker, sc: &mut Scratch) -> (usize, f64) {
    let mut events = 0;
    let mut acc = 0.0;
    for i in 0..200 {
        let f = f64::from(i);
        let d = Vector3::new(3.0, 1.0 + 0.01 * f, 0.5);
        let d = d * (1.0 / d.norm());
        let o = Point3::new(0.2, 0.3 + 0.05 * f, 0.4);
        let mut st = w.init_state(o, d, None, sc).unwrap();
        loop {
            let _ = w.distance_to_boundary(&st, f64::INFINITY, sc).unwrap();
            let s = w.step(&mut st, f64::INFINITY, sc).unwrap();
            acc += s.dist;
            events += 1;
            if matches!(s.end, StepEnd::Boundary { .. } | StepEnd::Lost(_)) {
                break;
            }
        }
        acc += w.closest(o, None, sc).unwrap().map_or(0.0, |c| c.dist);
        acc += f64::from(w.locate(o, None, None, sc).unwrap().cell.0);
    }
    (events, acc)
}

#[test]
fn queries_allocate_nothing_after_warm_up() {
    let shapes = vec![
        Shape::Sphere { center: Point3::new(0.0, 0.0, 0.0), radius: 1.0 },
        Shape::Box { lo: Point3::new(1.2, -0.3, -0.3), hi: Point3::new(1.8, 0.3, 0.3) },
    ];
    let l = RectLattice::new(Point3::new(0.0, 0.0, 0.0), [4.0; 3], [6, 5, 3]);
    let w = AnalyticWorld::with_lattice(shapes, l, [FaceAction::Respond(ResponseKind::Vacuum); 6]).unwrap();
    let mut sc = Scratch::new();
    let warm = walk(&w, &mut sc);
    let on = CountingOn::start();
    let before = ALLOCS.load(Ordering::SeqCst);
    let again = walk(&w, &mut sc);
    let used = ALLOCS.load(Ordering::SeqCst) - before;
    drop(on);
    assert_eq!(warm.0, again.0);
    assert!(again.0 > 1000, "the walk should be non-trivial: {} events", again.0);
    assert_eq!(used, 0, "{used} allocations in {} events", again.0);
}
