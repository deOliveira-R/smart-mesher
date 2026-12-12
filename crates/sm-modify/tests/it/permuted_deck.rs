//! H5-MODIFY (2): deck roots are geometric, not index-based. A meshed brick with a translation deck
//! is rebuilt with its cell (and vertex) indices shuffled by a fixed seed; `mesh.htet` still pairs
//! the two walls (`deck_mismatch == 0`), while plain-index ranks (no deck roots) would not.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sm_core::{EntityId, EntityKind, Vector3};
use sm_engine::{DiagnosticPolicy, Verbosity};
use sm_layer_api::{LayerResultExt, MeshEntry, MeshLayer, insert_mesh, model_txn};
use sm_mesh::MeshBuilder;
use sm_mesh_api::{CellIx, FaceIx, FaceKind, MeshBuild, MeshEntityRef, MeshRead, SerialAlloc, VertexIx};
use sm_model_api::{BoundaryKind, Deck};
use sm_modify::{Closure, HtetOptions, htet};
use sm_op_api::{ApplyCtx, OpError, Plugin, Registry, RegistryError, TypedOp};
use sm_protocol::{Endpoint, Request};
use sm_server::{Server, standard_with};

const TIME: &str = "2026-12-08T00:00:00Z";
const SEED: u64 = 0x005e_ed0f_d3c4;

/// xorshift64* stream from an explicit seed.
fn shuffled(n: usize, seed: u64) -> Vec<usize> {
    let mut s = seed | 1;
    let mut next = move || {
        s ^= s >> 12;
        s ^= s << 25;
        s ^= s >> 27;
        s.wrapping_mul(0x2545_f491_4f6c_dd1d)
    };
    let mut p: Vec<usize> = (0..n).collect();
    for i in (1..n).rev() {
        p.swap(i, (next() % (i as u64 + 1)) as usize);
    }
    p
}

/// Rebuild a hex mesh with its cells (and, with `vertices`, its vertices) in a seeded random order,
/// keeping every classification, as a new mesh.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Permute {
    mesh: EntityId,
    vertices: bool,
}

impl TypedOp for Permute {
    const NAME: &'static str = "test.permute";
    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        let fail = |e: sm_mesh_api::MeshError| OpError::Failed(e.to_string());
        let quanta = ctx.layer::<sm_layer_api::ModelLayer>()?.hash_quanta();
        let (mesh, alloc0, alloc) = {
            let layer = ctx.layer::<MeshLayer>()?;
            let src = layer.get(self.mesh).ok_or(OpError::UnknownEntity(self.mesh))?.mesh();
            let alloc0 = layer.alloc().clone();
            let mut alloc = alloc0.clone();
            let (nv, nc) = (src.vertex_count(), src.cell_count());
            let vperm = if self.vertices { shuffled(nv, SEED) } else { (0..nv).collect() };
            let mut inv = vec![0u32; nv];
            for (new, &old) in vperm.iter().enumerate() {
                inv[old] = new as u32;
            }
            let mut b = MeshBuilder::new();
            for &old in &vperm {
                let v = b.add_vertex(src.point(old)).map_err(fail)?;
                b.set_class(MeshEntityRef::Vertex(v), src.vertex_class(VertexIx::new(old))).map_err(fail)?;
            }
            let by_verts: BTreeMap<Vec<u32>, FaceIx> = (0..src.face_count())
                .map(FaceIx::new)
                .map(|f| {
                    let mut k: Vec<u32> = src.face_vertices(f).iter().map(|v| v.0).collect();
                    k.sort_unstable();
                    (k, f)
                })
                .collect();
            for &c in &shuffled(nc, SEED ^ 0xabcd) {
                let ci = CellIx::new(c);
                let cs = src.cell_corners(ci).ok_or_else(|| OpError::Failed("cell without corners".into()))?;
                let shape = src.cell_shape(ci);
                let corners: Vec<VertexIx> = cs.iter().map(|v| VertexIx(inv[v.0 as usize])).collect();
                let added = b.add_cell_from_vertices(shape, &corners).map_err(fail)?;
                b.set_class(MeshEntityRef::Cell(added.cell), src.cell_class(ci)).map_err(fail)?;
                for (i, lf) in shape.local_faces().iter().enumerate() {
                    if added.reused[i] {
                        continue;
                    }
                    let mut k: Vec<u32> = lf.iter().map(|&j| cs[j as usize].0).collect();
                    k.sort_unstable();
                    let f = by_verts.get(&k).ok_or_else(|| OpError::Failed("face not found".into()))?;
                    b.set_class(MeshEntityRef::Face(added.faces[i].face()), src.face_class(*f)).map_err(fail)?;
                }
            }
            let fin = b.finish(&mut alloc).map_err(fail)?;
            (fin.mesh, alloc0, alloc)
        };
        insert_mesh(ctx, MeshEntry::new(Box::new(mesh), vec![], None, quanta), &alloc0, alloc, "mesh")
    }
}

/// A translation deck pairing model faces `a` and `b` by `vector`.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PairDeck {
    a: EntityId,
    b: EntityId,
    vector: [f64; 3],
}

impl TypedOp for PairDeck {
    const NAME: &'static str = "test.pair_deck";
    fn apply(&self, ctx: &mut ApplyCtx<'_>) -> Result<(), OpError> {
        let (a, b, v) = (self.a, self.b, self.vector);
        model_txn(
            ctx,
            |model, _| {
                let id =
                    model.add_boundary("pair", BoundaryKind::Deck(Deck::Translation { vector: Vector3::new(v[0], v[1], v[2]) })).or_op()?;
                model.assign_pairs(id, &[(a, b)]).or_op()?;
                Ok(())
            },
            |_, _| vec![],
        )
    }
}

struct Kit;

impl Plugin for Kit {
    fn id(&self) -> &str {
        "permuted-deck-kit"
    }
    fn register(&self, r: &mut Registry) -> Result<(), RegistryError> {
        r.register::<Permute>()?;
        r.register::<PairDeck>()?;
        Ok(())
    }
}

fn lit(v: &Value) -> String {
    match v {
        Value::String(t) if t.contains('#') => t.clone(),
        v => v.to_string(),
    }
}

fn apply(s: &mut Server, op: &str, params: Value) -> Value {
    let args: Vec<String> = params.as_object().expect("object").iter().map(|(k, v)| format!("{k}: {}", lit(v))).collect();
    let text = format!("{op}({})", args.join(", "));
    s.call(Request::ScriptRun { text, path: None, includes: Default::default() }).unwrap_or_else(|e| panic!("{op}: {e}"))
}

fn mesh<'a>(s: &'a Server, id: &str) -> &'a dyn MeshRead {
    let n: u64 = id.trim_start_matches("Mesh#").parse().expect("mesh id");
    s.workspace().state().layer::<MeshLayer>().expect("layer").get(EntityId::new(EntityKind::Mesh, n).expect("id")).expect("mesh").mesh()
}

/// The `mesh.htet` report of an apply result.
fn report(run: &Value) -> Value {
    let events = run["events"].as_array().cloned().unwrap_or_else(|| vec![run.clone()]);
    let d = events
        .iter()
        .filter(|e| e["op"] == "mesh.htet")
        .flat_map(|e| e["delta"]["diagnostics"].as_array().cloned().unwrap_or_default())
        .find(|d| d["code"] == "htet.report")
        .expect("htet.report");
    serde_json::from_str(d["message"].as_str().expect("text")).expect("json")
}

type Pt = [u64; 3];

fn pt(m: &dyn MeshRead, v: u32) -> Pt {
    let p = m.point(v as usize);
    [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()]
}

/// Per cell the sorted coordinates of its corners, as a sorted multiset (relabelling-free view).
fn cells_by_geometry(m: &dyn MeshRead) -> Vec<Vec<Pt>> {
    let mut out: Vec<Vec<Pt>> = (0..m.cell_count())
        .map(|c| {
            let mut cs: Vec<Pt> =
                m.cell_faces(CellIx::new(c)).iter().flat_map(|sf| m.face_vertices(sf.face()).to_vec()).map(|v| pt(m, v.0)).collect();
            cs.sort_unstable();
            cs.dedup();
            cs
        })
        .collect();
    out.sort_unstable();
    out
}

/// Boundary triangles on `x = x0` against those on `x = x1` shifted back: the size of the
/// symmetric difference (0 when the two walls are cut alike).
fn wall_mismatch(m: &dyn MeshRead, x0: f64, x1: f64) -> usize {
    let wall = |x: f64, shift: f64| -> BTreeSet<Vec<Pt>> {
        (0..m.face_count())
            .map(FaceIx::new)
            .filter(|&f| m.face_kind(f) == FaceKind::Boundary && m.face_vertices(f).iter().all(|v| m.point(v.get()).x == x))
            .map(|f| {
                let mut k: Vec<Pt> = m
                    .face_vertices(f)
                    .iter()
                    .map(|v| {
                        let p = m.point(v.get());
                        [(p.x + shift).to_bits(), p.y.to_bits(), p.z.to_bits()]
                    })
                    .collect();
                k.sort_unstable();
                k
            })
            .collect()
    };
    wall(x0, 0.0).symmetric_difference(&wall(x1, x0 - x1)).count()
}

const BRICK: &str = r#"
let b = model.create_brick(x: 2.0, y: 2.0, z: 2.0)
mesh.size(targets: all volumes, size: 1.0)
let au = mesh.auto(strategy: "default")
let m = mesh.run(targets: all volumes)
"#;

/// A server with the meshed brick `Mesh#1` and a translation deck on its x walls.
fn fixture() -> (Server, f64, f64) {
    let policy = DiagnosticPolicy { verbosity: Verbosity::Info, ..DiagnosticPolicy::default() };
    let mut s = Server::new(standard_with(Some("tester".into()), Some(TIME.into())).policy(policy).plugin(Kit)).expect("server");
    s.call(Request::ScriptRun { text: BRICK.into(), path: None, includes: Default::default() }).expect("brick");
    let (a, b, x0, x1) = {
        let m = mesh(&s, "Mesh#1");
        let xs: Vec<f64> = (0..m.vertex_count()).map(|v| m.point(v).x).collect();
        let (x0, x1) = (xs.iter().copied().fold(f64::INFINITY, f64::min), xs.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        let at = |x: f64| {
            (0..m.face_count())
                .map(FaceIx::new)
                .find(|&f| m.face_kind(f) == FaceKind::Boundary && m.face_vertices(f).iter().all(|v| m.point(v.get()).x == x))
                .map(|f| m.face_class(f).entity)
                .expect("wall")
        };
        (at(x0), at(x1), x0, x1)
    };
    apply(&mut s, "test.pair_deck", json!({"a": a.to_string(), "b": b.to_string(), "vector": [x1 - x0, 0.0, 0.0]}));
    (s, x0, x1)
}

/// Shuffled cells only: the refined mesh equals the unshuffled one up to relabelling.
#[test]
fn shuffled_cells_give_the_same_refined_mesh_up_to_relabelling() {
    let (mut s, x0, x1) = fixture();
    apply(&mut s, "test.permute", json!({"mesh": "Mesh#1", "vertices": false}));
    let base = apply(&mut s, "mesh.htet", json!({"mesh": "Mesh#1"}));
    let perm = apply(&mut s, "mesh.htet", json!({"mesh": "Mesh#2"}));
    let (rb, rp) = (report(&base), report(&perm));
    assert_eq!(rp["deck_pairs"], 1);
    assert_eq!(rp["deck_mismatch"], 0, "{rp}");
    assert_eq!(rb["deck_mismatch"], 0, "{rb}");
    let (mb, mp) = (mesh(&s, rb["mesh"].as_str().expect("id")), mesh(&s, rp["mesh"].as_str().expect("id")));
    assert_eq!(mb.cell_count(), mp.cell_count());
    assert_eq!(cells_by_geometry(mb), cells_by_geometry(mp));
    // The source really was shuffled.
    let (m1, m2) = (mesh(&s, "Mesh#1"), mesh(&s, "Mesh#2"));
    let corners = |m: &dyn MeshRead| -> Vec<Vec<u32>> {
        (0..m.cell_count()).map(|c| m.cell_corners(CellIx::new(c)).expect("hex").iter().map(|v| v.0).collect()).collect()
    };
    assert_ne!(corners(m1), corners(m2));
    assert_eq!(wall_mismatch(mp, x0, x1), 0);
}

/// Shuffled cells and vertices: the deck roots still pair the walls; plain-index ranks would not.
#[test]
fn shuffled_vertices_keep_the_deck_pairs_while_plain_index_ranks_would_not() {
    let (mut s, x0, x1) = fixture();
    apply(&mut s, "test.permute", json!({"mesh": "Mesh#1", "vertices": true}));
    let run = apply(&mut s, "mesh.htet", json!({"mesh": "Mesh#2"}));
    let rep = report(&run);
    assert_eq!(rep["deck_pairs"], 1);
    assert_eq!(rep["deck_mismatch"], 0, "{rep}");
    let done = mesh(&s, rep["mesh"].as_str().expect("id"));
    assert_eq!(wall_mismatch(done, x0, x1), 0, "geometric wall check on the op result");
    // The same mesh through the pure pass without roots: the walls are cut differently.
    let src = mesh(&s, "Mesh#2");
    let plain =
        htet(src, &HtetOptions { select: None, root: None, closure: Closure::default() }, MeshBuilder::new(), &mut SerialAlloc::new())
            .expect("plain htet");
    let n = wall_mismatch(&plain.finished.mesh, x0, x1);
    assert!(n > 0, "plain index ranks cut the two walls alike ({n}): the test does not discriminate");
}
