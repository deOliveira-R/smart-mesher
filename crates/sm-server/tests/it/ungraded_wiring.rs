//! H5-SERVER-4: `standard_with` wires `sm_sizing::is_ungraded_curvature` into the mesher, so a
//! tet scheme with `grade: "off"` curvature sizing emits `mesh.ungraded_simplex` and the default
//! grade does not.
use serde_json::Value;
use sm_protocol::{Endpoint, Request};
use sm_server::{Server, standard_with};

const CODE: &str = "mesh.ungraded_simplex";

/// `op:code` of every diagnostic of the `mesh.auto` and `mesh.run` events of a script run.
fn codes_of(grade: Option<&str>) -> Vec<String> {
    let mut s = Server::new(standard_with(Some("tester".into()), Some("2026-10-24T00:00:00Z".into()))).expect("server");
    let grade = grade.map(|g| format!(", grade: \"{g}\"")).unwrap_or_default();
    let text = format!(
        "let c = model.create_cylinder(height: 2.0, radius: 1.0)\n\
         mesh.default_size(function: \"curvature\", params: {{tol: 0.01, h_max: 0.5{grade}}})\n\
         mesh.auto(strategy: \"tet\")\n\
         let m = mesh.run(targets: c.volume)\n"
    );
    let run: Value = s
        .call(Request::ScriptRun { text, path: None, includes: Default::default() })
        .unwrap_or_else(|e| panic!("script failed: {e}\n{}", e.data["rendered"].as_str().unwrap_or("")));
    let mut out = Vec::new();
    for e in run["events"].as_array().expect("events") {
        let op = e["op"].as_str().unwrap_or_default();
        if op != "mesh.auto" && op != "mesh.run" {
            continue;
        }
        for d in e["delta"]["diagnostics"].as_array().cloned().unwrap_or_default() {
            out.push(format!("{op}:{}", d["code"].as_str().unwrap_or_default()));
        }
    }
    out
}

#[test]
fn grade_off_with_a_tet_scheme_warns_and_the_default_grade_does_not() {
    let off = codes_of(Some("off"));
    for op in ["mesh.auto", "mesh.run"] {
        assert!(off.contains(&format!("{op}:{CODE}")), "{op} missing the diagnostic: {off:?}");
    }
    let graded = codes_of(None);
    assert!(!graded.iter().any(|c| c.ends_with(CODE)), "{graded:?}");
}
