//! A coded op refusal reaches `EngineError::refusal()`; the kind string and the text stay as they were.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sm_engine::{ApplyOptions, EngineError, Workspace};
use sm_op_api::{ApplyCtx, OpError, Plugin, Registry, RegistryError, TypedOp};

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct Coded {}
impl TypedOp for Coded {
    const NAME: &'static str = "refusal.coded";
    fn apply(&self, _: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        Err(OpError::invalid_code("demo.bad_thing", "the thing is bad"))
    }
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct Plain {}
impl TypedOp for Plain {
    const NAME: &'static str = "refusal.plain";
    fn apply(&self, _: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        Err(OpError::Invalid("demo.bad_thing: the thing is bad".into()))
    }
}

struct P;
impl Plugin for P {
    fn id(&self) -> &str {
        "demo.refusal"
    }
    fn register(&self, r: &mut Registry) -> Result<(), RegistryError> {
        r.register::<Coded>()?;
        r.register::<Plain>()?;
        Ok(())
    }
}

fn fail(op: &str) -> EngineError {
    let mut ws = Workspace::builder().plugin(P).memory().expect("ws");
    ws.apply_json(op, serde_json::json!({}), &ApplyOptions::default()).expect_err("must fail")
}

#[test]
fn a_coded_refusal_is_visible_and_the_text_and_kind_equal_the_legacy_form() {
    let (c, p) = (fail("refusal.coded"), fail("refusal.plain"));
    assert_eq!(c.refusal(), Some("demo.bad_thing"));
    assert_eq!(p.refusal(), None, "a legacy uncoded error has no refusal");
    assert_eq!(c.to_string().replace("refusal.coded", "refusal.plain"), p.to_string());
    assert_eq!(c.code(), p.code());
}

#[test]
fn errors_that_wrap_no_op_refusal_have_none() {
    assert_eq!(EngineError::ReadOnly.refusal(), None);
    assert_eq!(EngineError::BadRequest("x".into()).refusal(), None);
}
