//! The coded refusals read exactly as the legacy `OpError::Invalid("step.<code>: ...")` text did,
//! with the same `code()`, and the typed code is the one `ERRORS.md` lists. Texts recorded from
//! the base commit.

use crate::common::*;

use std::collections::BTreeSet;
use std::sync::Arc;

use sm_cadio::{ImportStep, MemoryInputStore, OpenEdge, RepairMode, Source, StepError};
use sm_op_api::{ApplyError, OpError, RefusalKind, TimelineError};

fn op(source: Source) -> ImportStep {
    ImportStep {
        source,
        name: None,
        to_unit: None,
        assume_unit: None,
        weld_tol: None,
        solids: None,
        sheets: None,
        check: None,
        attributes: None,
        repair: None,
        sew_tol: None,
    }
}

fn op_error(e: TimelineError) -> OpError {
    match e {
        TimelineError::Apply(ApplyError::Op { source, .. }) => source,
        other => panic!("not an op error: {other:?}"),
    }
}

const INVALID: &str = "invalid op parameters: ";

fn step(code: &'static str, e: StepError, want: &str) -> (&'static str, OpError, String) {
    (code, e.into(), format!("{INVALID}{code}: {want}"))
}

/// Every error code of `ERRORS.md` with the text it had at the base commit.
#[test]
fn every_documented_error_code_keeps_its_text_and_kind() {
    let topo = sm_topo_api::TopoError::NotCoincident("x");
    let topo_text = format!("topology: {topo}");
    let mut table: Vec<(&'static str, OpError, String)> = vec![
        step("step.syntax", StepError::Syntax { line: 3, col: 4, msg: "m".into() }, "syntax error at 3:4: m"),
        step("step.truncated", StepError::Truncated { line: 3, col: 4, msg: "m".into() }, "unexpected end of input at 3:4: m"),
        step("step.too_deep", StepError::TooDeep { line: 3, col: 4, max: 256 }, "parameters nested deeper than 256 levels at 3:4"),
        step("step.too_large", StepError::TooLarge { bytes: 9, max: 8 }, "input of 9 bytes exceeds the 8 byte limit"),
        step("step.missing_entity", StepError::MissingEntity { id: 2, referenced_by: 1 }, "#1 references #2, which does not exist"),
        step("step.wrong_type", StepError::WrongType { id: 2, expected: "E".into(), found: "F".into() }, "#2 is F, expected E"),
        step("step.bad_param", StepError::BadParam { id: 2, entity: "E".into(), index: 1, msg: "m".into() }, "#2 E parameter 1: m"),
        step("step.cycle", StepError::Cycle { id: 2 }, "#2 is part of a reference cycle"),
        step(
            "step.too_many_instances",
            StepError::TooManyInstances { id: 2, limit: 5 },
            "#2: assembly flattening exceeds the limit of 5 placed instances",
        ),
        step(
            "step.decode_budget",
            StepError::DecodeBudget { id: 2, cost: 9, budget: 8 },
            "solid #2: the decoded solids and their copies would cost 9 units, over the budget of 8 the file's size allows (many solids over shared faces or placements)",
        ),
        step("step.unsupported", StepError::Unsupported { id: 2, entity: "E".into() }, "#2 E is not supported"),
        step("step.units", StepError::Units("u".into()), "u"),
        step("step.geometry_mismatch", StepError::GeometryMismatch { id: 2, msg: "m".into() }, "#2: m"),
        step(
            "step.open_shell",
            StepError::OpenShell { solid: 2, issues: vec![OpenEdge { edge: 7, net_uses: 1 }] },
            "solid #2 has an open shell: edge #7 (net 1 uses)",
        ),
        step("step.topology", StepError::Topology(topo), &topo_text),
        step("step.inline", StepError::Inline("i".into()), "i"),
        step("step.export", StepError::Export("x".into()), "export: x"),
        step("step.bad_option", StepError::BadOption("b".into()), "b"),
        step("step.empty_selection", StepError::EmptySelection, "export: the selection has no volume to write"),
    ];

    // The op-level codes, through real runs of the op.
    let st = Arc::new(MemoryInputStore::new());
    let mut s = session(cell_complex, Arc::clone(&st));
    let fake = "ab".repeat(32);
    st.put_unchecked(&fake, b"not what the hash says");
    let text = String::from_utf8(data("brick_2x3x4.stp")).expect("utf8");
    let stray = "#9011 = OFFSET_SURFACE('',#152,1.,.F.);\n#9000 = ADVANCED_FACE('',(#152),#9011,.T.);\n#9001 = OPEN_SHELL('',(#9000));\n#9002 = SHELL_BASED_SURFACE_MODEL('stray',(#9001));\nENDSEC;";
    let at = text.rfind("ENDSEC;").expect("endsec");
    let undecoded =
        format!("{}{}{}", &text[..at], stray, &text[at + "ENDSEC;".len()..]).replace("MANIFOLD_SOLID_BREP", "MANIFOLD_SOLID_BREX");
    let sheet = String::from_utf8(data("sheet_open_box.stp")).expect("utf8");
    let unclosable = sheet.replace("OPEN_SHELL('',(#93,#105,#117,#129,#141))", "OPEN_SHELL('',(#93,#105,#117))");
    let repairing = |src: &str| {
        let mut o = op(Source::inline(src.as_bytes()));
        o.repair = Some(RepairMode::Tolerant);
        o
    };
    let cases: Vec<(&'static str, ImportStep, String)> = vec![
        (
            "step.input_missing",
            op(Source::sha256("0".repeat(64))),
            format!("{INVALID}step.input_missing: input blob {} not found; stage it first", "0".repeat(64)),
        ),
        (
            "step.input_mismatch",
            op(Source::sha256(fake.clone())),
            format!(
                "{INVALID}step.input_mismatch: the staged blob for {fake} hashes to 8f2382ee8494174b5d22c0bc3ca8afd076273d404299893dec1fb5617d214e24"
            ),
        ),
        ("step.bad_sha256", op(Source::sha256("XYZ")), format!("{INVALID}step.bad_sha256: `XYZ` is not 64 lowercase hex digits")),
        (
            "step.validate",
            op(Source::inline(&bad("face_off_surface.stp"))),
            format!(
                "{INVALID}step.validate: the imported cells have 4 validation error(s): TopoFace#1 (GeometryMismatch): edge TopoEdge#5 is 5e-1 off the surface; TopoFace#1 (GeometryMismatch): edge TopoEdge#9 is 5e-1 off the surface; TopoFace#1 (GeometryMismatch): edge TopoEdge#7 is 5e-1 off the surface; TopoFace#1 (GeometryMismatch): edge TopoEdge#11 is 5e-1 off the surface"
            ),
        ),
        (
            "step.no_solids",
            op(Source::inline(sheet.as_bytes())),
            format!(
                "{INVALID}step.no_solids: the file contains no solid but 1 open shell(s) / 1 sheet(s); import with repair: \"tolerant\""
            ),
        ),
        (
            "step.sheet_undecoded",
            repairing(&undecoded),
            format!(
                "{INVALID}step.sheet_undecoded: sheet #9002 could not be decoded and was dropped: #9011 OFFSET_SURFACE is not supported"
            ),
        ),
        (
            "step.open_shell",
            repairing(&unclosable),
            format!(
                "{INVALID}step.open_shell: sheet #155 was not repaired: solid #155 has an open shell: edge #26 (net 1 uses), edge #36 (net -1 uses), edge #46 (net -1 uses), edge #51 (net 1 uses), edge #56 (net 1 uses), and 3 more"
            ),
        ),
    ];
    for (code, o, want) in cases {
        let e = op_error(run(&mut s, &o).expect_err(code));
        table.push((code, e, want));
    }
    for (code, e, want) in &table {
        assert_eq!(&e.to_string(), want, "{code}");
        assert_eq!(e.code(), "invalid-params", "{code}");
        let r = e.refusal().unwrap_or_else(|| panic!("{code}: not coded"));
        assert_eq!((&*r.code, r.kind), (*code, RefusalKind::Invalid));
    }

    // The ERRORS.md `## Errors` table lists these and the two helper-built codes.
    let md = include_str!("../../ERRORS.md");
    let errors = md.split("## Errors").nth(1).and_then(|t| t.split("## Notes").next()).expect("errors section");
    let listed: BTreeSet<&str> = errors.lines().filter_map(|l| l.strip_prefix("| `")).filter_map(|l| l.split('`').next()).collect();
    let mut pinned: BTreeSet<&str> = table.iter().map(|t| t.0).collect();
    // `step.unknown_cell` maps to `OpError::UnknownEntity`; the two helper codes are pinned in `src/op.rs`.
    pinned.extend(["step.unknown_cell", "step.split_closed_face", "step.attributes"]);
    assert_eq!(listed, pinned);
    let unknown = sm_core::EntityId::new(sm_core::EntityKind::TopoFace, 4).expect("id");
    let e = OpError::from(StepError::UnknownCell { cell: unknown });
    assert!(matches!(e, OpError::UnknownEntity(_)) && e.refusal().is_none());
}
