//! W3 front-end commands (`stage`, `validate`, `quality`, new export formats) against the
//! recording fake endpoint.
use crate::common;

use common::{canned, go, go_with};
use serde_json::{Value, json};
use sm_protocol::{ExportFormat, Request};

fn query_of(o: &common::Outcome) -> (String, Value) {
    match &o.requests[0] {
        Request::Query { name, input, at } => {
            assert!(at.is_none());
            (name.clone(), input.clone())
        }
        r => panic!("not a query: {r:?}"),
    }
}

fn validate_reply(valid: bool) -> common::Reply {
    Box::new(move |req| match req {
        Request::Query { .. } => Ok(json!({
            "schema_version": 1, "mesh": "Mesh#1", "valid": valid,
            "geometry_checked": true, "geometry_skipped_reason": null,
            "total": 1, "by_code": {"quality.inverted": 1}, "by_owner": [],
            "violations": [{
                "code": "quality.inverted", "severity": "error",
                "entity": {"id": "MeshCell#3", "index": 3}, "detail": "cell is inverted",
                "owner": "TopoVolume#1", "near": ["TopoFace#2", "TopoEdge#5"],
                "location": [0.5, 0.25, 1.0]
            }],
            "truncated": false
        })),
        r => canned(r),
    })
}

#[test]
fn export_exodus_and_openfoam_formats() {
    for (arg, want) in [("exodus", ExportFormat::Exodus), ("openfoam", ExportFormat::Openfoam)] {
        let o = go(&["export", "out", "--format", arg, "--memory"]);
        assert_eq!(o.code, 0, "{}", o.err);
        assert!(matches!(&o.requests[0], Request::Export { format: Some(f), .. } if *f == want));
    }
    let o = go(&["export", "a.exo", "--memory"]);
    assert!(matches!(&o.requests[0], Request::Export { format: Some(ExportFormat::Exodus), .. }));
    // A directory name cannot be inferred.
    let o = go(&["export", "case", "--memory"]);
    assert_eq!(o.code, 2);
    assert!(o.requests.is_empty());
}

#[test]
fn export_new_formats_are_named_and_msh_stays_gmsh() {
    for (arg, want) in [("fluent", ExportFormat::Fluent), ("cgns", ExportFormat::Cgns), ("abaqus", ExportFormat::Abaqus)] {
        let o = go(&["export", "out.msh", "--format", arg, "--memory"]);
        assert_eq!(o.code, 0, "{}", o.err);
        assert!(matches!(&o.requests[0], Request::Export { format: Some(f), .. } if *f == want));
    }
    for (file, want) in [
        ("a.cgns", ExportFormat::Cgns),
        ("a.inp", ExportFormat::Abaqus),
        ("a.msh", ExportFormat::Gmsh),
        ("a.CGNS", ExportFormat::Cgns),
        ("a.Msh", ExportFormat::Gmsh),
    ] {
        let o = go(&["export", file, "--memory"]);
        assert_eq!(o.code, 0, "{}", o.err);
        assert!(matches!(&o.requests[0], Request::Export { format: Some(f), .. } if *f == want), "{file}");
    }
}

/// Drift guard: the usage text names exactly the extensions `ExportFormat::from_extension` accepts.
#[test]
fn usage_lists_every_inferred_export_extension() {
    use ExportFormat::*;
    const CANDIDATES: [(&str, ExportFormat); 11] = [
        ("e", Exodus),
        ("g", Exodus),
        ("exodus", Exodus),
        ("exo", Exodus),
        ("msh", Gmsh),
        ("h5m", Dagmc),
        ("cgns", Cgns),
        ("inp", Abaqus),
        ("smsh", Smsh),
        ("vtu", Vtu),
        ("smrt", Smrt),
    ];
    let line = sm_cli::usage().lines().find(|l| l.trim_start().starts_with("export <file>")).expect("export line");
    let listed: Vec<&str> =
        line.split(|c: char| c.is_whitespace() || c == ',').filter(|w| w.starts_with('.') && w.len() > 1).map(|w| &w[1..]).collect();
    for ext in &listed {
        assert!(ExportFormat::from_extension(ext).is_some(), "usage lists .{ext}, which from_extension rejects");
    }
    for (ext, want) in CANDIDATES {
        assert_eq!(ExportFormat::from_extension(ext), Some(want), ".{ext}");
        assert_eq!(ExportFormat::from_extension(&ext.to_ascii_uppercase()), Some(want), ".{ext} in capitals");
        assert!(listed.contains(&ext), ".{ext} is inferred but missing from the usage text");
    }
    assert_eq!(listed.len(), CANDIDATES.len(), "{listed:?}");
}

#[test]
fn fluent_export_passes_its_options_and_never_infers_from_msh() {
    let o = go(&[
        "export",
        "out.msh",
        "--format",
        "fluent",
        "--option",
        "boundary_types={\"inlet\":\"pressure-inlet\"}",
        "--option",
        "cell_zones=none",
        "--memory",
    ]);
    assert_eq!(o.code, 0, "{}", o.err);
    let Request::Export { format, options, .. } = &o.requests[0] else { panic!() };
    assert_eq!(*format, Some(ExportFormat::Fluent));
    assert_eq!(options.as_ref().expect("options"), &json!({"boundary_types": {"inlet": "pressure-inlet"}, "cell_zones": "none"}));
    // The same name with no `--format` is Gmsh, and a bare name is not guessed at.
    let o = go(&["export", "out.msh", "--memory"]);
    assert!(matches!(&o.requests[0], Request::Export { format: Some(ExportFormat::Gmsh), .. }));
}

#[test]
fn export_lists_the_files_of_a_multi_file_result() {
    let reply: common::Reply = Box::new(|req| match req {
        Request::Export { .. } => Ok(json!({
            "path": "case", "format": "openfoam", "bytes": 30, "sha256": common::h("a").to_string(),
            "files": [{"name": "constant/polyMesh/points", "bytes": 10, "sha256": common::h("p").to_string()}]
        })),
        r => canned(r),
    });
    let o = go_with(&["export", "case", "--format", "openfoam", "--memory"], "", reply);
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(o.out.contains("wrote case (1 files)"), "{}", o.out);
    assert!(o.out.contains("constant/polyMesh/points (10 bytes"), "{}", o.out);
}

#[test]
fn stage_runs_session_stage_and_prints_sha_and_bytes() {
    let sha = "cd".repeat(32);
    let sha2 = sha.clone();
    let reply: common::Reply = Box::new(move |req| match req {
        Request::ScriptRun { .. } => Ok(json!({
            "state": common::h("s").to_string(), "output": "", "diagnostics": [],
            "events": [{"event": "session", "command": "stage", "applied": true,
                        "result": {"sha256": sha2, "bytes": 7}}]
        })),
        r => canned(r),
    });
    let o = go_with(&["stage", "part.step", "--memory", "--json"], "", reply);
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(o.json(), json!({"sha256": sha, "bytes": 7}));
    let Request::ScriptRun { text, .. } = &o.requests[0] else { panic!() };
    assert!(text.starts_with("session.stage(\"") && text.contains("part.step"), "{text}");
    assert_eq!(o.requests.len(), 1);

    let o = go_with(&["stage", "a\"b.step", "--memory"], "", Box::new(|_| Ok(json!({"events": []}))));
    assert_eq!(o.code, 1, "no session event is a malformed reply");
}

#[test]
fn stage_server_error_is_exit_1() {
    let reply: common::Reply = Box::new(|_| Err(sm_protocol::RpcError::new(-32000, "script-error", "reading nope.step: not found")));
    let o = go_with(&["stage", "nope.step", "--memory"], "", reply);
    assert_eq!(o.code, 1);
    assert!(o.err.contains("script-error"), "{}", o.err);
}

#[test]
fn validate_builds_the_query_and_prints_violations() {
    let o = go_with(&["validate", "--mesh", "Mesh#1", "--memory"], "", validate_reply(true));
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(query_of(&o), ("mesh.validate".to_owned(), json!({"mesh": "Mesh#1"})));
    assert!(o.out.starts_with("Mesh#1: valid (1 violations)"), "{}", o.out);
    for needle in ["error quality.inverted", "entity=MeshCell#3", "owner=TopoVolume#1", "near=TopoFace#2,TopoEdge#5", "at=("] {
        assert!(o.out.contains(needle), "{needle} in {}", o.out);
    }
    let o = go_with(&["validate", "--memory"], "", validate_reply(true));
    assert_eq!(query_of(&o).1, json!({}));
}

#[test]
fn validate_exits_1_when_invalid_and_still_prints() {
    let o = go_with(&["validate", "--memory"], "", validate_reply(false));
    assert_eq!(o.code, 1);
    assert!(o.out.contains("INVALID"), "{}", o.out);
    assert!(o.err.is_empty(), "{}", o.err);
    let o = go_with(&["validate", "--memory", "--json"], "", validate_reply(false));
    assert_eq!(o.code, 1);
    assert_eq!(o.json()["valid"], json!(false));
    assert_eq!(o.out.trim().lines().count(), 1);
}

#[test]
fn validate_rejects_a_bad_mesh_id() {
    let o = go(&["validate", "--mesh", "nonsense", "--memory"]);
    assert_eq!(o.code, 2);
    assert!(o.requests.is_empty());
}

fn quality_reply() -> common::Reply {
    Box::new(|req| match req {
        Request::Query { .. } => Ok(json!({
            "schema_version": 1, "mesh": "Mesh#1", "profile": "openfoam", "cells": 8, "dim": 3,
            "verdict": "warn", "validity": {"n_valid": 8, "n_degenerate": 0, "n_inverted": 0},
            "metrics": [{
                "metric": "non_orthogonality", "entity": "face", "unit": "deg", "sense": "higher_is_worse",
                "count": 36, "undefined": 24, "n_sentinel": 0,
                "summary": {"min": 0.0, "max": 55.5, "mean": 10.25, "std_dev": 1.0},
                "threshold": {"warn": 50.0, "fail": 70.0, "fail_boundary": null},
                "n_warn": 2, "n_fail": 0, "histogram": {"lo": 0.0, "hi": 1.0, "counts": [], "below": 0, "above": 0},
                "worst": [{"entity": {"id": "MeshFace#9", "index": 9}, "value": 55.5, "grade": "warn",
                           "location": [0.0, 0.5, 0.5], "owner": "TopoFace#1", "near": []}],
                "clusters": []
            }],
            "skipped": [],
            "suggestions": [
                {"id": "smooth:x:y", "kind": "smooth", "severity": "warning", "metric": "non_orthogonality",
                 "targets": ["TopoVolume#1"], "op": "mesh.smooth", "args": null, "params": {}, "reason": "bad faces are spread", "available": true},
                {"id": "inspect:x:y", "kind": "inspect", "severity": "warning", "metric": "non_orthogonality",
                 "targets": [], "op": "mesh.flag_cells", "args": null, "params": {}, "reason": "look at them", "available": false}
            ]
        })),
        r => canned(r),
    })
}

#[test]
fn quality_builds_the_query_with_profile_and_worst() {
    let o = go_with(&["quality", "--mesh", "Mesh#1", "--profile", "openfoam", "--worst", "3", "--memory"], "", quality_reply());
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(query_of(&o), ("mesh.quality".to_owned(), json!({"mesh": "Mesh#1", "profile": "openfoam", "worst_n": 3})));
    for needle in [
        "verdict warn",
        "non_orthogonality [face]: min 0.000000e0 max 5.550000e1 mean 1.025000e1 n_warn 2 n_fail 0",
        "worst MeshFace#9",
        "smooth (available op=mesh.smooth)",
        "inspect (unavailable op=mesh.flag_cells)",
    ] {
        assert!(o.out.contains(needle), "{needle} in {}", o.out);
    }
    for p in ["generic", "fluent", "transport"] {
        let o = go_with(&["quality", "--profile", p, "--memory"], "", quality_reply());
        assert_eq!(query_of(&o).1, json!({"profile": p}));
    }
    let o = go(&["quality", "--profile", "bogus", "--memory"]);
    assert_eq!(o.code, 2);
}

#[test]
fn quality_json_is_the_server_value_and_exit_0_even_on_fail() {
    let o = go_with(&["quality", "--memory", "--json"], "", quality_reply());
    assert_eq!(o.code, 0);
    assert_eq!(o.json()["suggestions"][1]["available"], json!(false));
    assert_eq!(o.out.trim().lines().count(), 1);
}

/// W6-14 SMALLS (3): `--criterion` travels as the `criterion` parameter, the text names the criterion that judged and the
/// information count, and the JSON is the server's reply untouched (under flat it has neither key).
#[test]
fn validate_takes_a_criterion_and_the_text_names_it() {
    let o = go_with(&["validate", "--memory", "--criterion", "sound"], "", validate_reply(true));
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(query_of(&o).1, json!({"criterion": "sound"}));
    let o = go_with(&["validate", "--memory", "--criterion", "flat"], "", validate_reply(true));
    assert_eq!(query_of(&o).1, json!({"criterion": "flat"}));
    assert!(o.out.starts_with("Mesh#1: valid (1 violations); criterion flat, 0 information"), "{}", o.out);
    let sound: common::Reply = Box::new(|req| match req {
        Request::Query { .. } => Ok(json!({
            "schema_version": 1, "mesh": "Mesh#1", "valid": true, "criterion": "sound", "information": 3,
            "geometry_checked": true, "geometry_skipped_reason": null,
            "total": 3, "by_code": {"geom.planar": 3}, "by_owner": [], "violations": [], "truncated": false
        })),
        r => canned(r),
    });
    let o = go_with(&["validate", "--memory"], "", sound);
    assert!(o.out.starts_with("Mesh#1: valid (3 violations); criterion sound, 3 information"), "{}", o.out);
    let o = go_with(&["validate", "--memory", "--json"], "", validate_reply(true));
    assert!(o.json().get("criterion").is_none() && o.json().get("information").is_none());
    let o = go(&["validate", "--memory", "--criterion", "strict"]);
    assert_eq!(o.code, 2);
}
