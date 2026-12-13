//! W6-0b EMIT-CSG: the text of every coded refusal (C3: moving to `*_code` changes no byte).
//! Literals were recorded from the base commit (`OpError::Invalid(format!("csg.x: ..."))` forms).
use crate::common::Rig;

use sm_cadio::Source;
use sm_csgbrep::{CsgbrepError, ImportOpenmc};
use sm_op_api::OpError;

fn import_err(geometry: serde_json::Value) -> String {
    let geometry: Source = serde_json::from_value(geometry).expect("source");
    let mut r = Rig::new();
    match r.run(&ImportOpenmc { geometry, materials: None, options: None }) {
        Ok(_) => panic!("expected a refusal"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn coded_errors_keep_their_exact_text_and_code() {
    // From<CsgbrepError> for OpError: every arm.
    let arms: Vec<(CsgbrepError, &str, &str)> = vec![
        (CsgbrepError::Unsupported { line: Some(7), what: "ellipsoid".into() }, "csg.unsupported: ellipsoid (deck line 7)", "unsupported"),
        (CsgbrepError::Unsupported { line: None, what: "ellipsoid".into() }, "csg.unsupported: ellipsoid", "unsupported"),
        (CsgbrepError::Invalid("bad deck".into()), "invalid op parameters: csg.invalid: bad deck", "invalid-params"),
        (
            CsgbrepError::Unbounded("cell 3".into()),
            "invalid op parameters: csg.unbounded: the deck is not bounded: cell 3",
            "invalid-params",
        ),
        (
            CsgbrepError::Overlap { a: "u1/c1".into(), b: "u1/c2".into(), volume: 0.5 },
            "csg.overlap: cells u1/c1 and u1/c2 overlap in a piece of volume 5e-1",
            "failed",
        ),
        (CsgbrepError::Kernel("boom".into()), "csg.kernel: boom", "failed"),
        (CsgbrepError::TooLarge("too many".into()), "invalid op parameters: csg.too_large: too many", "invalid-params"),
    ];
    for (e, text, code) in arms {
        let o: OpError = e.into();
        assert_eq!(o.to_string(), text);
        assert_eq!(o.code(), code);
    }
}

/// `csg.input_missing`/`csg.input_mismatch` need the `StepInputs` service (a server session) and
/// are covered by the sm-server staging tests; the rest go through the real op.
#[test]
fn input_refusals_of_the_op_keep_their_exact_text() {
    let cases = [
        (
            serde_json::json!({"inline": "!!!"}),
            "op 'model.import_openmc' failed: invalid op parameters: csg.inline: the inline geometry.xml is not valid base64: Invalid symbol 33, offset 0.",
        ),
        (
            serde_json::json!({"inline": "/w=="}),
            "op 'model.import_openmc' failed: invalid op parameters: csg.utf8: the geometry.xml is not UTF-8 text",
        ),
        (
            serde_json::json!({"sha256": "nothex"}),
            "op 'model.import_openmc' failed: invalid op parameters: csg.bad_sha256: `nothex` is not 64 lowercase hex digits",
        ),
    ];
    for (s, text) in cases {
        assert_eq!(import_err(s), text);
    }
}
