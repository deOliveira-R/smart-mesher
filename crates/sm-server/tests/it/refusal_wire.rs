//! A coded op refusal is `data.refusal` on the wire; an uncoded error serialises as before.

use serde_json::{Value, json};
use sm_lang::HostError;
use sm_protocol::{Endpoint, Request, RpcError};
use sm_server::{Server, SessionError, standard};

fn apply(s: &mut Server, op: &str, params: Value) -> RpcError {
    s.call(Request::Apply { op: op.into(), params, version: None }).expect_err("must fail")
}

#[test]
fn a_coded_refusal_puts_its_code_in_data_and_keeps_kind_and_text() {
    let mut s = Server::new(standard()).expect("server");
    let e = apply(&mut s, "model.import_step", json!({"source": {"sha256": "0".repeat(64)}}));
    assert_eq!(e.kind, "invalid-params", "{e}");
    assert!(e.message.contains("invalid op parameters: step.input_missing: "), "{e}");
    assert_eq!(e.data, json!({"refusal": "step.input_missing"}));
}

#[test]
fn a_script_run_failure_carries_the_refusal_of_its_first_error() {
    let mut s = Server::new(standard()).expect("server");
    let text = format!("model.import_step(source: {{sha256: \"{}\"}})\n", "0".repeat(64));
    let e = s.call(Request::ScriptRun { text, path: None, includes: Default::default() }).expect_err("must fail");
    assert_eq!(e.kind, "script-error");
    assert_eq!(e.data["refusal"], "step.input_missing", "{}", e.data);
    assert_eq!(e.data["error_code"], "op-failed");
    let plain = s.call(Request::ScriptRun { text: "no.such_op()\n".into(), path: None, includes: Default::default() }).expect_err("fails");
    assert!(plain.data.get("refusal").is_none(), "{}", plain.data);
}

#[test]
fn an_uncoded_error_has_no_refusal_key_and_no_data() {
    let mut s = Server::new(standard()).expect("server");
    let e = apply(&mut s, "no.such_op", json!({}));
    assert_eq!(e.kind, "unknown-op");
    assert!(e.data.is_null(), "{}", e.data);
    let wire = serde_json::to_value(&e).expect("json");
    assert!(wire.get("data").is_none(), "{wire}");
}

#[test]
fn session_error_converts_the_refusal_to_data_and_to_the_host_error() {
    let plain = SessionError::new("failed", "m");
    assert!(RpcError::from(plain.clone()).data.is_null());
    assert_eq!(HostError::from(plain).refusal, None);
    let coded = SessionError::new("failed", "m").with_data(json!({"k": 1})).with_refusal(Some("a.b"));
    assert_eq!(RpcError::from(coded.clone()).data, json!({"k": 1, "refusal": "a.b"}));
    assert_eq!(HostError::from(coded).refusal.as_deref(), Some("a.b"));
}
