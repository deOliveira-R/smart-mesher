//! ACR: typed refusals keep the legacy text and `code()`.

use sm_op_api::*;

fn same(new: OpError, old: OpError) {
    assert_eq!(new.to_string(), old.to_string());
    assert_eq!(new.code(), old.code());
}

#[test]
fn refusal_text_and_code_match_legacy() {
    let (c, m) = ("csg.too_large", "too many faces: 9");
    same(OpError::invalid_code(c, m), OpError::Invalid(format!("{c}: {m}")));
    same(OpError::unsupported_code(c, m), OpError::Unsupported(format!("{c}: {m}")));
    same(OpError::failed_code(c, m), OpError::Failed(format!("{c}: {m}")));
    assert_eq!(OpError::invalid_code(c, m).to_string(), "invalid op parameters: csg.too_large: too many faces: 9");
    assert_eq!(OpError::invalid_code(c, m).code(), "invalid-params");
    assert_eq!(OpError::unsupported_code(c, m).code(), "unsupported");
    assert_eq!(OpError::failed_code(c, m).code(), "failed");
}

#[test]
fn accessors_and_passthroughs() {
    let e = OpError::unsupported_code("csg.unsupported", "torus");
    let r = e.refusal().expect("refusal");
    assert_eq!(r.kind, RefusalKind::Unsupported);
    assert_eq!(r.code, "csg.unsupported");
    assert_eq!(e.detail(), Some("torus"));
    assert_eq!(OpError::Failed("x".into()).detail(), Some("x"));
    assert!(OpError::Failed("x".into()).refusal().is_none());
    assert!(OpError::Cancelled.detail().is_none());
    let a = ApplyError::Op { name: "a.b".into(), source: e.clone() };
    assert_eq!(a.refusal(), Some(r));
    assert_eq!(TimelineError::Apply(a).refusal(), Some(r));
    let q = RegistryError::Query { name: "a.b".into(), source: Box::new(e.clone()) };
    assert_eq!(q.refusal(), Some(r));
    assert_eq!(ApplyError::Registry(q).refusal(), Some(r));
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "must be '<area>.<snake>'")]
fn bad_code_grammar_asserts() {
    let _ = OpError::failed_code("NotACode", "x");
}
