//! A coded op refusal reaches `HostError::refusal`; the kind and the text are the legacy ones.

use std::sync::Arc;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sm_lang::{EngineHost, Host, Interpreter, Options};
use sm_op_api::{ApplyCtx, DerivedCache, Engine, OpError, OpRecord, Registry, Services, TypedOp};

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct Coded {}
impl TypedOp for Coded {
    const NAME: &'static str = "refusal.coded";
    fn apply(&self, _: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        Err(OpError::failed_code("demo.bad_thing", "the thing is bad"))
    }
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct Plain {}
impl TypedOp for Plain {
    const NAME: &'static str = "refusal.plain";
    fn apply(&self, _: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        Err(OpError::Failed("demo.bad_thing: the thing is bad".into()))
    }
}

fn engine() -> Engine {
    let mut r = Registry::new();
    r.register::<Coded>().expect("coded");
    r.register::<Plain>().expect("plain");
    Engine::new(Arc::new(r), Services::new(), Arc::new(DerivedCache::default())).expect("engine")
}

#[test]
fn host_error_carries_the_refusal_and_the_text_stays() {
    let engine = engine();
    let mut h = EngineHost::new(&engine, engine.registry().new_state());
    let rec = |n: &str| OpRecord::new(n, 1, json!({})).expect("record");
    let c = h.apply(&rec("refusal.coded")).expect_err("coded");
    let p = h.apply(&rec("refusal.plain")).expect_err("plain");
    assert_eq!(c.refusal.as_deref(), Some("demo.bad_thing"));
    assert_eq!(p.refusal, None);
    assert_eq!(c.code, p.code);
    assert_eq!(c.message.replace("refusal.coded", "refusal.plain"), p.message);
}

#[test]
fn the_script_text_is_the_failed_kind_message_form_for_both() {
    let engine = engine();
    let text = |op: &str| {
        let mut h = EngineHost::new(&engine, engine.registry().new_state());
        let rep = Interpreter::new(&mut h, Options::default()).run_source("t.smesh", &format!("{op}()\n"));
        rep.diagnostics.iter().find(|d| d.is_error()).expect("error").message.clone()
    };
    let (c, p) = (text("refusal.coded"), text("refusal.plain"));
    assert!(c.contains("failed [failed]: "), "{c}");
    assert_eq!(c.replace("refusal.coded", "refusal.plain"), p);
}
