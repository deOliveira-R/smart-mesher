//! The validity setting (`validity = "flat" | "sound"`, ruling F24): saved with the project,
//! reloaded, offered to queries as a project setting, and named by the script export.

use crate::common;

use std::fs;

use common::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sm_engine::{ProjectConfig, ScriptOptions, ScriptView, Validity, Workspace, project_validity, set_project_validity};
use sm_op_api::{OpError, Plugin, QueryCtx, Registry, RegistryError, Rev, State, TypedQuery};

/// A query that returns the `validity` setting the host offered, like `mesh.validate` reads it.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct Echo {}

#[derive(Debug, Serialize, JsonSchema)]
pub struct EchoOut {
    pub validity: Option<String>,
}

impl TypedQuery for Echo {
    const NAME: &'static str = "setting.validity";
    type Output = EchoOut;
    fn run(&self, _: &State, cx: &QueryCtx<'_>) -> Result<EchoOut, OpError> {
        Ok(EchoOut { validity: cx.setting("validity").map(str::to_owned) })
    }
}

struct EchoPlugin;

impl Plugin for EchoPlugin {
    fn id(&self) -> &str {
        "demo.echo"
    }
    fn register(&self, r: &mut Registry) -> Result<(), RegistryError> {
        r.register_query::<Echo>()?;
        Ok(())
    }
}

fn ws_builder() -> sm_engine::WorkspaceBuilder {
    builder().0.plugin(EchoPlugin)
}

fn got(ws: &Workspace) -> Option<String> {
    ws.query("setting.validity", &json!({})).unwrap()["validity"].as_str().map(str::to_owned)
}

#[test]
fn the_setting_defaults_to_flat_and_a_project_without_it_is_written_back_unchanged() {
    let dir = TempDir::new("validity-default");
    let p = dir.project("p");
    let mut ws = ws_builder().create(&p, ProjectConfig::new("n")).unwrap();
    assert_eq!(ws.validity(), Validity::Flat);
    assert_eq!(got(&ws), Some("flat".into()));
    create(&mut ws, "a", 1);
    ws.close().unwrap();
    let toml = fs::read_to_string(p.join("project.toml")).unwrap();
    assert!(!toml.contains("validity"), "{toml}");
    assert_eq!(project_validity(&p).unwrap(), Validity::Flat);
}

#[test]
fn the_setting_is_saved_reloaded_and_offered_to_queries() {
    let dir = TempDir::new("validity-saved");
    let p = dir.project("p");
    let mut ws = ws_builder().create(&p, ProjectConfig::new("n")).unwrap();
    let id = create(&mut ws, "a", 1);
    ws.set_validity(Validity::Sound).unwrap();
    assert_eq!((ws.validity(), got(&ws)), (Validity::Sound, Some("sound".into())));
    // The older state answers with the project's setting too: it is not part of the timeline.
    let first = ws.log(None, 10).unwrap()[0].node;
    assert_eq!(ws.query_at(&Rev::Node(first), "setting.validity", &json!({})).unwrap()["validity"], "sound");
    // Not a step: the timeline did not move.
    assert_eq!(ws.log(None, 10).unwrap().len(), 1);
    let toml = fs::read_to_string(p.join("project.toml")).unwrap();
    assert!(toml.contains("validity = \"sound\""), "{toml}");
    add(&mut ws, id, 2);
    ws.close().unwrap();
    // Reloaded with the project.
    assert_eq!(project_validity(&p).unwrap(), Validity::Sound);
    let ws = ws_builder().open(&p).unwrap();
    assert_eq!((ws.validity(), got(&ws)), (Validity::Sound, Some("sound".into())));
    ws.close().unwrap();
    // Back to the default: the key leaves the file again.
    assert_eq!(set_project_validity(&p, Validity::Flat).unwrap(), Validity::Sound);
    assert_eq!(set_project_validity(&p, Validity::Flat).unwrap(), Validity::Flat);
    assert!(!fs::read_to_string(p.join("project.toml")).unwrap().contains("validity"));
}

#[test]
fn the_closed_project_switch_is_seen_by_the_next_open_and_needs_a_project() {
    let dir = TempDir::new("validity-closed");
    let p = dir.project("p");
    ws_builder().create(&p, ProjectConfig::new("n")).unwrap().close().unwrap();
    assert_eq!(set_project_validity(&p, Validity::Sound).unwrap(), Validity::Flat);
    let ws = ws_builder().open(&p).unwrap();
    assert_eq!(got(&ws), Some("sound".into()));
    ws.close().unwrap();
    assert_eq!(set_project_validity(dir.project("nope"), Validity::Sound).unwrap_err().code(), "not-a-project");
}

#[test]
fn set_config_carries_the_setting() {
    let dir = TempDir::new("validity-config");
    let p = dir.project("p");
    let mut ws = ws_builder().create(&p, ProjectConfig::new("n")).unwrap();
    let mut c = ProjectConfig::new("n2");
    c.validity = Validity::Sound;
    ws.set_config(c).unwrap();
    assert_eq!(got(&ws), Some("sound".into()));
    ws.close().unwrap();
    assert_eq!(project_validity(&p).unwrap(), Validity::Sound);
}

#[test]
fn a_session_without_a_project_offers_no_setting() {
    let ws = ws_builder().memory().unwrap();
    assert_eq!((ws.validity(), got(&ws)), (Validity::Flat, None));
}

#[test]
fn the_script_export_always_names_the_setting() {
    let dir = TempDir::new("validity-script");
    let p = dir.project("p");
    let mut ws = ws_builder().create(&p, ProjectConfig::new("n")).unwrap();
    create(&mut ws, "a", 1);
    let flat: Vec<String> = [ScriptView::Path, ScriptView::Journal]
        .into_iter()
        .map(|v| ws.export_script(&ScriptOptions { view: v, ..Default::default() }).unwrap().text)
        .collect();
    // W6-15 REPLAY (1): the default is named too, so a replay on a project set to `sound` judges by `flat`.
    assert!(flat.iter().all(|t| t.contains("// project setting: validity \"flat\"")), "{flat:?}");
    ws.set_validity(Validity::Sound).unwrap();
    for (i, v) in [ScriptView::Path, ScriptView::Journal].into_iter().enumerate() {
        let t = ws.export_script(&ScriptOptions { view: v, ..Default::default() }).unwrap().text;
        assert!(t.contains("// project setting: validity \"sound\""), "{t}");
        // Only the one header line differs.
        let without =
            |t: &str| -> String { t.lines().filter(|l| !l.contains("project setting: validity")).map(|l| format!("{l}\n")).collect() };
        assert_eq!(without(&t), without(&flat[i]));
    }
}

/// W6-14 SMALLS (2): the header line is read back (`script_validity`), only from the leading comments.
#[test]
fn the_header_line_of_an_export_is_read_back() {
    use sm_engine::script::script_validity;
    let dir = TempDir::new("validity-header");
    let p = dir.project("p");
    let mut ws = ws_builder().create(&p, ProjectConfig::new("n")).unwrap();
    create(&mut ws, "a", 1);
    let text = |ws: &Workspace| ws.export_script(&ScriptOptions::default()).unwrap().text;
    assert_eq!(script_validity(&text(&ws)), Some(Validity::Flat));
    assert_eq!(script_validity("let a = 1\n"), None);
    ws.set_validity(Validity::Sound).unwrap();
    assert_eq!(script_validity(&text(&ws)), Some(Validity::Sound));
    // A body line that looks like the header is not one.
    assert_eq!(script_validity("let a = 1\n// project setting: validity \"sound\"\n"), None);
    assert_eq!(script_validity("// project setting: validity \"strict\"\n"), None);
    assert_eq!(script_validity("// x\n\n// project setting: validity \"flat\" (note)\n"), Some(Validity::Flat));
}

/// W6-16 SMALL (2): a header with no validity line is told apart from one that names an unknown value.
#[test]
fn an_unknown_value_in_the_header_is_told_apart_from_no_line() {
    use sm_engine::script::{HeaderValidity, header_validity};
    let line = |v: &str| format!("// project setting: validity \"{v}\"\n");
    assert_eq!(header_validity("let a = 1\n"), HeaderValidity::Absent);
    assert_eq!(header_validity("// a comment\n"), HeaderValidity::Absent);
    assert_eq!(header_validity(&format!("let a = 1\n{}", line("bogus"))), HeaderValidity::Absent);
    assert_eq!(header_validity(&line("flat")), HeaderValidity::Named(Validity::Flat));
    assert_eq!(header_validity(&line("sound")), HeaderValidity::Named(Validity::Sound));
    for v in ["bogus", "Sound", ""] {
        assert_eq!(header_validity(&line(v)), HeaderValidity::Unknown(v.to_owned()));
    }
}
