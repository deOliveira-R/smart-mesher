//! W5-TR-SWEEP: op `mesh.sweep_order` end to end through a session.
#![allow(missing_docs)]

use crate::common;

use common::id;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sm_core::{EntityId, EntityKind};
use sm_layer_api::{CoreLayers, MeshEntry, MeshLayer, ModelLayer, insert_mesh};
use sm_mesh_api::{MeshEntityKind, MeshRead, SerialAlloc, TagValues};
use sm_op_api::{
    ApplyCtx, Delta, DerivedCache, Engine, Hash256, Meta, Op, OpError, OpRecord, QuietControl, Registry, Services, Session, Severity,
    TimelineError, TypedOp,
};
use sm_poly::{PolyOptions, PolyPlugin, TopologyResolver, dualize};
use sm_testkit::lattice;

/// Test-only op: inserts a hex block (`hex`) or the cyclic barycentric dual fixture (`cyc`).
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Insert {
    kind: String,
}

impl TypedOp for Insert {
    const NAME: &'static str = "test.insert";
    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        let quanta = ctx.layer::<ModelLayer>()?.hash_quanta();
        let before = ctx.layer::<MeshLayer>()?.alloc().clone();
        let mut alloc = before.clone();
        let vols = vec![id(EntityKind::TopoVolume, 1)];
        let entry = match self.kind.as_str() {
            "hex" => {
                alloc = SerialAlloc::new();
                let m = sm_mesh_api::reference::hex_block([3, 3, 2], [1.0; 3], &mut alloc).expect("hex");
                MeshEntry::new(Box::new(m), vols, None, quanta)
            }
            "cyc" => {
                let lf = lattice::tet_kuhn([2; 3], [2.0; 3]).unwrap().perturbed(1, 0.1).unwrap();
                let (fin, _) = dualize(&lf.mesh, &PolyOptions::new(), &TopologyResolver(&lf.topo), sm_mesh::MeshBuilder::new(), &mut alloc)
                    .map_err(|e| OpError::Failed(e.to_string()))?;
                MeshEntry::new(Box::new(fin.mesh), vols, None, quanta)
            }
            other => panic!("unknown kind {other}"),
        };
        insert_mesh(ctx, entry, &before, alloc, "mesh")
    }
}

fn engine() -> Engine {
    let mut reg = Registry::new();
    reg.install(&CoreLayers::default()).expect("layers");
    reg.install(&PolyPlugin).expect("poly");
    reg.register::<Insert>().expect("test op");
    Engine::new(std::sync::Arc::new(reg), Services::new(), std::sync::Arc::new(DerivedCache::default())).expect("engine")
}

fn run_json(s: &mut Session, name: &str, params: serde_json::Value) -> Result<(Hash256, Delta), TimelineError> {
    let rec = OpRecord::new(name, 1, params).expect("record");
    let q = QuietControl::new();
    s.apply_record(rec, Meta::new("test", "", ""), &q.control())
}

fn session_with(kind: &str) -> Session {
    let mut s = Session::new(engine());
    let q = QuietControl::new();
    s.apply(&Insert { kind: kind.into() } as &dyn Op, Meta::new("test", "", ""), &q.control()).expect("insert");
    s
}

fn mesh_of(s: &Session, m: EntityId) -> std::sync::Arc<dyn sm_layer_api::MeshHost> {
    s.state().layer::<MeshLayer>().unwrap().get(m).unwrap().mesh.clone()
}

fn m(n: u64) -> EntityId {
    id(EntityKind::Mesh, n)
}

fn cell_tag(mesh: &dyn MeshRead, name: &str) -> Vec<i64> {
    match &mesh.tag(MeshEntityKind::Cell, name).unwrap_or_else(|| panic!("tag {name}")).values {
        TagValues::I64(v) => v.clone(),
        other => panic!("{name}: {other:?}"),
    }
}

#[test]
fn quadrature_op_writes_tags_on_a_copy_and_reports_directions() {
    let mut s = session_with("hex");
    let (_, d) = run_json(&mut s, "mesh.sweep_order", json!({"mesh": "Mesh#1", "quadrature": {"kind": "level_symmetric", "order": 4}}))
        .expect("sweep");
    assert_eq!(d.outputs["mesh"], vec![m(2)]);
    assert_eq!(d.successors[&m(1)], vec![m(1), m(2)]);
    let src = mesh_of(&s, m(1));
    assert!(src.as_read().tags().is_empty(), "the source is untouched");
    let host = mesh_of(&s, m(2));
    let out = host.as_read();
    assert_eq!(out.cell_count(), 18);
    // 24 S4 directions x (level, scc, sccid)
    assert_eq!(out.tags().iter().filter(|t| t.name.starts_with("sweep.")).count(), 72);
    // direction 0 of S4 is (mu1, mu1, mu2): all components positive, so level = i + j + k
    let lvl = cell_tag(out, "sweep.level.0");
    assert_eq!(lvl.iter().copied().max(), Some(3 + 3 + 2 - 3));
    assert!(cell_tag(out, "sweep.scc.0").iter().all(|&x| x == 1));
    let note = d.diagnostics.iter().find(|x| x.code == "sweep.directions").expect("directions note");
    assert_eq!(note.severity, Severity::Info);
    assert_eq!(note.message.lines().count(), 24);
    assert!(note.message.starts_with("k=0 direction=(0.35002"), "{}", note.message);
    assert!(note.message.contains("weight=0.33333"), "{}", note.message);
    assert!(!d.diagnostics.iter().any(|x| x.code == "sweep.cycles"));
}

#[test]
fn explicit_directions_and_cycle_warning() {
    let mut s = session_with("hex");
    let (_, d) = run_json(&mut s, "mesh.sweep_order", json!({"mesh": "Mesh#1", "directions": [[0, 0, 2], [3, 0, 0]], "graze_tol": 1e-9}))
        .expect("sweep");
    let host = mesh_of(&s, m(2));
    // k = position in `directions`: the z sweep first, the x sweep second
    assert_eq!(cell_tag(host.as_read(), "sweep.level.0").iter().copied().max(), Some(1));
    assert_eq!(cell_tag(host.as_read(), "sweep.level.1").iter().copied().max(), Some(2));
    assert!(d.diagnostics.iter().any(|x| x.code == "sweep.directions" && x.message.lines().count() == 2));

    let mut c = session_with("cyc");
    let (_, d) = run_json(&mut c, "mesh.sweep_order", json!({"mesh": "Mesh#1", "directions": [[-0.517, 0.39, -0.734], [0.0, 0.0, 1.0]]}))
        .expect("sweep");
    let w = d.diagnostics.iter().find(|x| x.code == "sweep.cycles").expect("cycles are reported");
    assert_eq!(w.severity, Severity::Warning);
    assert!(w.message.contains("k = [0"), "{}", w.message);
    let host = mesh_of(&c, m(2));
    let scc = cell_tag(host.as_read(), "sweep.scc.0");
    assert_eq!(scc.iter().filter(|&&x| x == 2).count(), 2);
    let ids = cell_tag(host.as_read(), "sweep.sccid.0");
    let cyc: Vec<usize> = (0..scc.len()).filter(|&i| scc[i] == 2).collect();
    assert_eq!(ids[cyc[0]], ids[cyc[1]]);
    assert_eq!(ids[cyc[0]] as usize, cyc[0]);
}

#[test]
fn bad_parameters_are_refused_and_leave_the_state_alone() {
    let mut s = session_with("hex");
    let h0 = s.state().hash();
    for (params, what) in [
        (json!({"mesh": "Mesh#1"}), "neither"),
        (json!({"mesh": "Mesh#1", "directions": [[1, 0, 0]], "quadrature": {"kind": "level_symmetric", "order": 2}}), "both"),
        (json!({"mesh": "Mesh#1", "directions": [[0, 0, 0]]}), "zero direction"),
        (json!({"mesh": "Mesh#1", "directions": []}), "empty"),
        (json!({"mesh": "Mesh#1", "quadrature": {"kind": "level_symmetric", "order": 5}}), "order"),
        (json!({"mesh": "Mesh#1", "directions": [[1, 0, 0]], "graze_tol": 2.0}), "tolerance"),
    ] {
        let r = run_json(&mut s, "mesh.sweep_order", params);
        assert!(r.is_err(), "{what} must be refused");
        assert_eq!(s.state().hash(), h0, "{what}: state changed");
    }
}

#[test]
fn replay_gives_identical_state_hashes() {
    let params = json!({"mesh": "Mesh#1", "quadrature": {"kind": "level_symmetric", "order": 6}});
    let hashes: Vec<Hash256> = (0..2)
        .map(|_| {
            let mut s = session_with("cyc");
            run_json(&mut s, "mesh.sweep_order", params.clone()).expect("sweep").0
        })
        .collect();
    assert_eq!(hashes[0], hashes[1]);
}
