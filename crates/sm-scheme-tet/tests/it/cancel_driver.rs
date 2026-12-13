//! W6-BL-8: the scheme fills the `TetOptions` cancel hook from `GenCtx::is_cancelled`, so a token
//! cancelled while `tetmesh` runs makes the driver return `SchemeError::Cancelled`. Driven
//! through a real op so the test holds an `ApplyCtxScope` (as `sm-scheme-api/tests/it/acr.rs`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sm_core::Point3;
use sm_mesh_api::reference::ReferenceBuilder;
use sm_mesh_api::{MeshRead, SerialAlloc};
use sm_op_api::{ApplyCtx, CancelToken, Control, DerivedCache, Engine, NoProgress, OpError, Registry, Services, TypedOp};
use sm_scheme_api::stubs::{Equal, brick_setup};
use sm_scheme_api::{
    Driver, MeshInput, MeshIntent, ReferenceCornerPicker, ReferenceIntervalSolver, SchemeError, SchemeRegistry, Sequential, SizeField,
    SizingSpec, WholeFaces,
};
use std::cell::RefCell;
use std::sync::Arc;

thread_local! {
    static TOKEN: RefCell<Option<CancelToken>> = const { RefCell::new(None) };
    static OUT: RefCell<Option<(Result<usize, String>, usize)>> = const { RefCell::new(None) };
}

/// A constant size field that cancels the token on its first use, i.e. while `tetmesh` runs.
struct CancelsOnUse {
    token: Option<CancelToken>,
    calls: std::sync::atomic::AtomicUsize,
}

impl SizeField for CancelsOnUse {
    fn size(&self, p: Point3) -> f64 {
        // Only for a point strictly inside the brick [0, 4]^3: planning and the surface schemes
        // evaluate on the boundary, so the cancel lands inside `tetmesh`, not before it.
        let inside = [p.x, p.y, p.z].iter().all(|&c| c > 0.1 && c < 3.9);
        if inside {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if let Some(t) = &self.token {
                t.cancel();
            }
        }
        1.0
    }
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct MeshBrick {
    /// The size field cancels the token while `tetmesh` generates.
    cancel_in_tetmesh: bool,
}

impl TypedOp for MeshBrick {
    const NAME: &'static str = "t.mesh_brick";
    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        let token = TOKEN.with(|t| t.borrow().clone());
        let (topo, ids, model) = brick_setup([4.0, 4.0, 4.0]);
        let mut reg = SchemeRegistry::new();
        reg.register(Box::new(Equal)).expect("equal");
        reg.register(Box::new(crate::adapter::tri_test())).expect("tritest");
        sm_scheme_tet::register(&mut reg).expect("tetmesh");
        let (solver, picker) = (ReferenceIntervalSolver::default(), ReferenceCornerPicker);
        let field = CancelsOnUse { token: if self.cancel_in_tetmesh { token } else { None }, calls: 0.into() };
        let mut driver = Driver::new(&reg, &solver, &picker).with_cancel(ctx.scope());
        driver.size = Some(&field);
        let sel = [ids.volume];
        let input = MeshInput::new(&topo, &model, &WholeFaces, &sel);
        let mut intent = MeshIntent::default();
        intent.defaults.sizing = Some(SizingSpec::Constant { size: 1.0 });
        let r = driver.mesh(&input, &intent, &Sequential, ReferenceBuilder::new(), &mut SerialAlloc::new());
        let r = match r {
            Ok(m) => Ok(m.finished.mesh.count(sm_mesh_api::MeshEntityKind::Cell)),
            Err(SchemeError::Cancelled) => Err("cancelled".to_string()),
            Err(e) => Err(format!("other: {e}")),
        };
        OUT.with(|o| *o.borrow_mut() = Some((r, field.calls.load(std::sync::atomic::Ordering::Relaxed))));
        Ok(())
    }
}

/// The outcome and the number of size-field evaluations inside `tetmesh`.
fn run(pre_cancel: bool, cancel_in_tetmesh: bool) -> (Result<usize, String>, usize) {
    let mut r = Registry::new();
    r.register::<MeshBrick>().expect("register");
    let e = Engine::new(Arc::new(r), Services::new(), Arc::new(DerivedCache::default())).expect("engine");
    let token = CancelToken::new();
    if pre_cancel {
        token.cancel();
    }
    TOKEN.with(|t| *t.borrow_mut() = Some(token.clone()));
    OUT.with(|o| *o.borrow_mut() = None);
    let mut st = e.registry().new_state();
    let ctl = Control::new(&NoProgress, &token);
    let _ = e.apply(&mut st, &MeshBrick { cancel_in_tetmesh }, &ctl);
    OUT.with(|o| o.borrow_mut().take()).expect("the op ran")
}

/// Without a cancel the brick meshes (the neighbouring valid case).
#[test]
fn an_uncancelled_token_meshes() {
    let (r, calls) = run(false, false);
    assert!(r.expect("meshes") > 0);
    assert!(calls > 100, "{calls}");
}

/// A token already cancelled returns `Cancelled` at once.
#[test]
fn a_pre_cancelled_token_returns_cancelled() {
    let (r, calls) = run(true, false);
    assert_eq!(r, Err("cancelled".into()));
    assert_eq!(calls, 0, "tetmesh never ran");
}

/// The token is cancelled while `tetmesh` runs (the size field fires inside the scheme): the
/// hook the adapter filled from the `GenCtx` stops the tetrahedralization, and the driver returns
/// `Cancelled` instead of a mesh.
#[test]
fn cancelling_while_tetmesh_runs_returns_cancelled() {
    let (r, calls) = run(false, true);
    assert_eq!(r, Err("cancelled".into()));
    // The driver would also report `Cancelled` after a finished run; what proves the hook is that
    // `tetmesh` stopped within a few polls of the request instead of running to completion.
    let (_, full) = run(false, false);
    assert!(calls >= 1 && calls * 4 < full, "{calls} size evaluations after the request vs {full} in a full run");
}
