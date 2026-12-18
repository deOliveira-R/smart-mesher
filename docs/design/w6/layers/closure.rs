//! W6-11 LDESIGN (b): the closure of layer marks over shared vertical edges, counted from the
//! topology of a deck. Not part of the test suite: `closure.sh` copies it to
//! `crates/sm-mesher/tests/it/w611closure.rs` on the cloud machine.
//!
//! The deck is meshed once with the settings of `profile-beavrs.md` (the plan of that mesh gives the
//! columns of every swept piece and today's interval counts); then, with no new library code:
//!
//! * `U0(P)`: the heights of the vertices of the columns of piece `P` (the layer boundaries the piece
//!   asks for today: one set of heights per column).
//! * the closure: `M(e)` of a vertical edge `e` (heights `lo < hi`) is the union over the pieces that
//!   own `e` of their heights strictly inside `(lo, hi)`; `U(P)` grows by `M(e)` for every edge `e` of
//!   `P`, until nothing changes (the least fixed point: the same whatever the order).
//! * per piece: layers today (solved counts), layers wanted (equal cells per layer, the goal rule),
//!   cells of one layer (cells with three corners on the lowest plane), the thinnest layer against
//!   the flat-cell limit of the determinant, the rows the new interval problem would have.
//!
//! Prints `LDESIGN|<table>|...` rows; `LD_CSV` (a path) receives one row per piece.
//! Environment: `W611_DECK` (the deck directory), `W611_SCRIPT` (smesh text for the sizing, without the
//! import lines), `LD_GOAL` (axial goal, default 10), `LD_RULE` (`round` = nearest with exact halves down, the default; `up` = exact halves up; `ceil`),
//! `LD_DETMIN` (determinant limit, default 1e-3, the `openfoam` profile).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use sm_core::EntityId;
use sm_layer_api::{MeshLayer, ModelLayer};
use sm_mesh_api::{CellIx, FaceIx, MeshRead};
use sm_scheme_api::geom::vertex_point;
use sm_protocol::Endpoint;
use sm_topo_api::TopologyViewExt;

use crate::prism::imported;

fn envf(k: &str, d: f64) -> f64 {
    std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}

struct Col {
    edges: Vec<EntityId>,
    /// Per step, whether the walk from the start vertex follows the edge's own direction (start to end).
    fwd: Vec<bool>,
    /// Cluster index of the height of every vertex of the column (one more than `edges`).
    h: Vec<usize>,
    /// Heights themselves.
    z: Vec<f64>,
}

struct Piece {
    target: EntityId,
    /// The cap faces (source and target faces, with the `more` pairs of a set sweep) and whether each is the upper one (by height).
    caps: Vec<(EntityId, bool)>,
    members: Vec<u64>,
    cols: Vec<Col>,
}

fn parse_id(v: &serde_json::Value) -> Option<EntityId> {
    v.as_str()?.parse().ok()
}

/// Intervals of a stretch of length `len` for the size goal `goal`: the nearest integer, at least 1. An exact half
/// (`len / goal` = 1.5, as the 15 cm slab at goal 10) goes DOWN in `mode` 0 (the count the solver gives today, the
/// default) and UP in `mode` 1; `mode` 2 is the ceiling. The tolerance is 1e-9 on `len / goal`.
fn count_rule(len: f64, goal: f64, mode: u8) -> u32 {
    let x = len / goal;
    (match mode {
        0 => (x + 0.5 - 1e-9).floor(),
        1 => (x - 0.5 + 1e-9).ceil(),
        _ => x.ceil(),
    })
    .max(1.0) as u32
}

/// Flat-cell determinant of a prism of height `h` over the triangle `t`, to leading order in `h`:
/// `det ~ K h^2` with `K = 27 det(sum_i l_i n_i n_i^T) / (4 A^2)` (`n_i` the in-plane unit normals of
/// the sides, `l_i` their lengths, `A` the area). For an equilateral triangle of side `s`: `81 (h/s)^2`.
fn flat_k(t: &[[f64; 2]; 3]) -> f64 {
    let mut m = [[0.0f64; 2]; 2];
    for i in 0..3 {
        let (a, b) = (t[i], t[(i + 1) % 3]);
        let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
        let l = (ex * ex + ey * ey).sqrt();
        if l == 0.0 {
            return f64::NAN;
        }
        let (nx, ny) = (ey / l, -ex / l);
        m[0][0] += l * nx * nx;
        m[0][1] += l * nx * ny;
        m[1][1] += l * ny * ny;
    }
    let d2 = m[0][0] * m[1][1] - m[0][1] * m[0][1];
    let area = 0.5 * ((t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[2][0] - t[0][0]) * (t[1][1] - t[0][1])).abs();
    27.0 * d2 / (4.0 * area * area)
}

/// The engine'"'"'s `cell_determinant` of a perfect prism of height `h` over the triangle `t`: `det(M) / (tr(M) / 3)^3`,
/// `M = sum over the five faces of Sf Sf^T / |Sf|` (the formula of `beavrs-quality/prism.py`, checked there against the engine).
fn prism_det(t: &[[f64; 2]; 3], h: f64) -> f64 {
    let area2 = (t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[2][0] - t[0][0]) * (t[1][1] - t[0][1]);
    let q = if area2 < 0.0 { [t[0], t[2], t[1]] } else { *t };
    let a = 0.5 * area2.abs();
    let mut faces: Vec<[f64; 3]> = vec![[0.0, 0.0, a], [0.0, 0.0, a]];
    for i in 0..3 {
        let (p0, p1) = (q[i], q[(i + 1) % 3]);
        faces.push([(p1[1] - p0[1]) * h, -(p1[0] - p0[0]) * h, 0.0]);
    }
    let mut m = [[0.0f64; 3]; 3];
    for f in &faces {
        let k = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += f[i] * f[j] / k;
            }
        }
    }
    let d = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    d / ((m[0][0] + m[1][1] + m[2][2]) / 3.0).powi(3)
}

#[test]
#[ignore]
fn w611_closure() {
    let dir = PathBuf::from(std::env::var("W611_DECK").expect("W611_DECK"));
    let body = std::fs::read_to_string(std::env::var("W611_SCRIPT").expect("W611_SCRIPT")).expect("script");
    let goal = envf("LD_GOAL", 10.0);
    let rule_mode: u8 = match std::env::var("LD_RULE").as_deref() {
        Ok("up") => 1, // exact halves up
        Ok("ceil") => 2,
        _ => 0,
    };
    let detmin = envf("LD_DETMIN", 1e-3);
    let t0 = std::time::Instant::now();
    let mut s = imported(&dir);
    eprintln!("LDMARK base begin");
    let text = format!("{body}let m = mesh.run(targets: all volumes)\nprint \"mesh\", m.mesh[0]\n");
    let r = s.call(sm_protocol::Request::ScriptRun { text, path: None, includes: Default::default() });
    let out = match r {
        Ok(v) => v["output"].as_str().unwrap_or_default().to_owned(),
        Err(e) => panic!("script: {e} {}", e.data),
    };
    let id: EntityId = out.lines().find_map(|l| l.strip_prefix("mesh ")).expect("mesh line").trim().parse().expect("mesh id");
    eprintln!("LDMARK base end");
    println!("LDESIGN|stage|mesh.run done|{:.1}s", t0.elapsed().as_secs_f64());
    let state = s.workspace().state();
    let ml = state.layer::<ModelLayer>().expect("model");
    let topo = ml.topo();
    let entry = state.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh");
    let plan = entry.plan.as_ref().expect("plan").clone();
    let m: &dyn MeshRead = entry.mesh();

    // 1. The pieces and their columns.
    let mut pieces: Vec<Piece> = Vec::new();
    let mut schemes: BTreeMap<String, usize> = BTreeMap::new();
    let mut nonvertical = 0usize;
    let mut zs_all: Vec<f64> = Vec::new();
    let mut raw: Vec<(EntityId, Vec<u64>, Vec<(Vec<EntityId>, Vec<bool>, Vec<f64>)>, Vec<(EntityId, bool)>)> = Vec::new();
    for tp in &plan.problem.targets {
        *schemes.entry(tp.scheme.as_str().to_owned()).or_default() += 1;
        if tp.scheme.as_str() != "sweep" {
            continue;
        }
        let Some(v) = tp.target.entity() else { continue };
        let d = &tp.data.0;
        let members: Vec<u64> = d["members"].as_array().map(|a| a.iter().filter_map(parse_id).map(|e| e.serial()).collect()).unwrap_or_default();
        let mut cols = Vec::new();
        for c in d["columns"].as_array().cloned().unwrap_or_default() {
            let Some(v0) = parse_id(&c["vertex"]) else { continue };
            let mut cur = v0;
            let p0 = vertex_point(topo, cur).expect("vertex");
            let mut edges = Vec::new();
            let mut fwds = Vec::new();
            let mut z = vec![p0.z];
            for step in c["path"].as_array().cloned().unwrap_or_default() {
                let (Some(e), Some(fwd)) = (parse_id(&step[0]), step[1].as_bool()) else { continue };
                let (a, b) = topo.edge_ends(e).expect("ends");
                cur = if fwd { b } else { a };
                let p = vertex_point(topo, cur).expect("vertex");
                if (p.x - p0.x).abs() > 1e-7 || (p.y - p0.y).abs() > 1e-7 {
                    nonvertical += 1;
                }
                edges.push(e);
                fwds.push(fwd);
                z.push(p.z);
            }
            zs_all.extend(z.iter().copied());
            cols.push((edges, fwds, z));
        }
        let src_up = cols.first().is_some_and(|c| c.2.first() > c.2.last());
        let mut caps: Vec<(EntityId, bool)> = Vec::new();
        if let Some(f) = parse_id(&d["source"]) {
            caps.push((f, src_up));
        }
        if let Some(f) = parse_id(&d["target"]) {
            caps.push((f, !src_up));
        }
        for pr in d["more"].as_array().cloned().unwrap_or_default() {
            if let (Some(a), Some(b)) = (parse_id(&pr[0]), parse_id(&pr[1])) {
                caps.push((a, src_up));
                caps.push((b, !src_up));
            }
        }
        caps.sort();
        caps.dedup();
        raw.push((v, members, cols, caps));
    }
    println!("LDESIGN|schemes|{schemes:?}|pieces swept {}|columns with a non-vertical step {nonvertical}", raw.len());
    // Heights: clusters of the vertex z (model tolerance 1e-6), global, so that pieces agree on a height.
    zs_all.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut reps: Vec<f64> = Vec::new();
    for z in &zs_all {
        if reps.last().is_none_or(|r| z - r > 1e-6) {
            reps.push(*z);
        }
    }
    let idx = |z: f64| reps.partition_point(|r| *r < z - 1e-6);
    for (v, members, cols, caps) in raw {
        let cols = cols
            .into_iter()
            .map(|(edges, fwd, z)| Col { h: z.iter().map(|x| idx(*x)).collect(), edges, fwd, z })
            .collect();
        pieces.push(Piece { target: v, caps, members, cols });
    }
    println!("LDESIGN|heights|distinct vertex heights {}|from {:.6} to {:.6}", reps.len(), reps.first().copied().unwrap_or(0.0), reps.last().copied().unwrap_or(0.0));

    // The input of the closure as data (the fixture of the MARKS step): per piece, per column, the edges and the height of every vertex.
    if let Ok(path) = std::env::var("LD_EXPORT") {
        let ps: Vec<serde_json::Value> = pieces
            .iter()
            .map(|p| {
                serde_json::json!({
                    "target": p.target.to_string(),
                    "members": p.members,
                    "caps": p.caps.iter().map(|(f, up)| serde_json::json!({"face": f.to_string(), "side": if *up { "upper" } else { "lower" }})).collect::<Vec<_>>(),
                    "columns": p.cols.iter().map(|c| serde_json::json!({"edges": c.edges.iter().map(|e| e.to_string()).collect::<Vec<_>>(), "fwd": c.fwd, "heights": c.z})).collect::<Vec<_>>(),
                })
            })
            .collect();
        std::fs::write(path, serde_json::to_string(&serde_json::json!({"convention": "heights[k] is the coordinate z (the sweep axis, one scalar for the whole model) of vertex k of the column in walk order from the start vertex, strictly monotone (up or down); caps lists the faces that close the piece at its lowest and highest height; fwd[k] says whether step k follows edges[k] from its start vertex to its end vertex; an edge's own direction is start to end", "pieces": ps})).expect("json")).expect("export");
    }

    // 2. Edges: span (as heights, low to high) and the pieces that own them.
    let mut span: BTreeMap<EntityId, (usize, usize)> = BTreeMap::new();
    let mut owners: BTreeMap<EntityId, Vec<usize>> = BTreeMap::new();
    for (pi, p) in pieces.iter().enumerate() {
        for c in &p.cols {
            for (k, e) in c.edges.iter().enumerate() {
                let (a, b) = (c.h[k], c.h[k + 1]);
                span.insert(*e, (a.min(b), a.max(b)));
                let o = owners.entry(*e).or_default();
                if o.last() != Some(&pi) {
                    o.push(pi);
                }
            }
        }
    }
    // The own direction of every edge (start vertex to end vertex): its heights at the start and the end must agree in every column that walks it.
    let mut own_dir: BTreeMap<EntityId, (f64, f64)> = BTreeMap::new();
    let (mut dir_conflict, mut walked_back) = (0usize, 0usize);
    for p in &pieces {
        for c in &p.cols {
            for (k, e) in c.edges.iter().enumerate() {
                let (zs, ze) = if c.fwd[k] { (c.z[k], c.z[k + 1]) } else { (c.z[k + 1], c.z[k]) };
                if !c.fwd[k] {
                    walked_back += 1;
                }
                if let Some(prev) = own_dir.insert(*e, (zs, ze)) {
                    if (prev.0 - zs).abs() > 1e-6 || (prev.1 - ze).abs() > 1e-6 {
                        dir_conflict += 1;
                    }
                }
            }
        }
    }
    let down_edges = own_dir.values().filter(|(a, b)| b < a).count();
    let down_cols = pieces.iter().flat_map(|p| p.cols.iter()).filter(|c| c.z.first() > c.z.last()).count();
    let all_cols: usize = pieces.iter().map(|p| p.cols.len()).sum();
    println!("LDESIGN|direction|edges {}|edges whose own direction runs downward {down_edges}|column steps against the edge's own direction {walked_back}|columns walked downward {down_cols} of {all_cols}|edges seen with two different own directions {dir_conflict}", own_dir.len());
    let shared = owners.values().filter(|o| o.len() > 1).count();
    println!("LDESIGN|edges|vertical edges in the columns {}|owned by 2 or more pieces {shared}", span.len());

    // 3. U0 and the closure, with the round in which each height of each piece entered.
    let mut u: Vec<BTreeSet<usize>> = pieces.iter().map(|p| p.cols.iter().flat_map(|c| c.h.iter().copied()).collect()).collect();
    let u0 = u.clone();
    let mut entered: Vec<BTreeMap<usize, usize>> = vec![BTreeMap::new(); pieces.len()];
    let mut rounds = 0usize;
    let mut per_round: Vec<(usize, usize)> = Vec::new();
    loop {
        let mut add: Vec<(usize, usize)> = Vec::new();
        for (e, o) in &owners {
            if o.len() < 2 {
                continue;
            }
            let (lo, hi) = span[e];
            for &p in o {
                for &g in u[p].range(lo + 1..hi) {
                    for &q in o {
                        if q != p && !u[q].contains(&g) {
                            add.push((q, g));
                        }
                    }
                }
            }
        }
        add.sort_unstable();
        add.dedup();
        if add.is_empty() {
            break;
        }
        rounds += 1;
        let mut gained: BTreeSet<usize> = BTreeSet::new();
        for (q, g) in &add {
            u[*q].insert(*g);
            entered[*q].insert(*g, rounds);
            gained.insert(*q);
        }
        per_round.push((add.len(), gained.len()));
    }
    println!("LDESIGN|closure|rounds to the fixed point {rounds}|per round (new heights, pieces that gained) {per_round:?}");

    // 4. Marks on edges, final.
    let mut marked = 0usize;
    let mut marks_total = 0usize;
    let mut marks_foreign = 0usize;
    let mut marked_by_foreign: BTreeSet<EntityId> = BTreeSet::new();
    for (e, o) in &owners {
        let (lo, hi) = span[e];
        let mut m_e: BTreeSet<usize> = BTreeSet::new();
        for &p in o {
            m_e.extend(u[p].range(lo + 1..hi).copied());
        }
        // Marks an own-column vertex gives (inside the owner piece) are U0 marks; the others are foreign.
        let own: BTreeSet<usize> = o.iter().flat_map(|&p| u0[p].range(lo + 1..hi).copied()).collect();
        if !m_e.is_empty() {
            marked += 1;
            marks_total += m_e.len();
        }
        if m_e.len() > own.len() {
            marks_foreign += m_e.len() - own.len();
            marked_by_foreign.insert(*e);
        }
        // Marks that exist only because of another piece's heights on a shared edge: o.len() > 1 and the height is in one owner only.
    }
    println!(
        "LDESIGN|marks|edges with at least one mark {marked} of {}|marks (edge, height) {marks_total}|of which no owner of the edge asked for it by its own columns {marks_foreign} on {} edges",
        span.len(),
        marked_by_foreign.len()
    );
    // Marks asked inside one piece only (the piece's own columns), without any closure.
    let mut own_marked = 0usize;
    let mut own_marks = 0usize;
    for (e, o) in &owners {
        let (lo, hi) = span[e];
        let own: BTreeSet<usize> = o.iter().flat_map(|&p| u0[p].range(lo + 1..hi).copied()).collect();
        if !own.is_empty() {
            own_marked += 1;
            own_marks += own.len();
        }
    }
    println!("LDESIGN|marks_own|edges with a mark from the columns of an owner piece alone {own_marked}|marks {own_marks}");

    // 4b. Who is connected to whom. `potential`: pieces that own one vertical edge together. `spread`: pieces joined by an
    // edge across which a height travelled (an owner has a height strictly inside the edge that another owner did not have
    // in its own columns). The distance of every piece from the nearest asking piece along `spread` edges.
    let n = pieces.len();
    let mut dsu_p: Vec<usize> = (0..n).collect();
    let mut dsu_s: Vec<usize> = (0..n).collect();
    fn find(d: &mut Vec<usize>, x: usize) -> usize {
        let mut r = x;
        while d[r] != r {
            r = d[r];
        }
        let mut c = x;
        while d[c] != r {
            let nx = d[c];
            d[c] = r;
            c = nx;
        }
        r
    }
    let mut adj: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];
    let mut spread_edges = 0usize;
    for (e, o) in &owners {
        if o.len() < 2 {
            continue;
        }
        let (lo, hi) = span[e];
        for w in o.windows(2) {
            let (a, b) = (find(&mut dsu_p, w[0]), find(&mut dsu_p, w[1]));
            dsu_p[a] = b;
        }
        let mut travelled = false;
        for &p in o {
            for &g in u[p].range(lo + 1..hi) {
                if o.iter().any(|&q| q != p && !u0[q].contains(&g)) {
                    travelled = true;
                }
            }
        }
        if travelled {
            spread_edges += 1;
            for w in o.windows(2) {
                let (a, b) = (find(&mut dsu_s, w[0]), find(&mut dsu_s, w[1]));
                dsu_s[a] = b;
                adj[w[0]].insert(w[1]);
                adj[w[1]].insert(w[0]);
            }
        }
    }
    let comp_sizes = |d: &mut Vec<usize>| -> Vec<usize> {
        let mut m: BTreeMap<usize, usize> = BTreeMap::new();
        for i in 0..n {
            *m.entry(find(d, i)).or_default() += 1;
        }
        let mut v: Vec<usize> = m.into_values().collect();
        v.sort_unstable_by(|a, b| b.cmp(a));
        v
    };
    let (cp, cs) = (comp_sizes(&mut dsu_p), comp_sizes(&mut dsu_s));
    println!("LDESIGN|components|pieces joined by a shared vertical edge: {} components, largest {:?}", cp.len(), &cp[..cp.len().min(6)]);
    println!(
        "LDESIGN|components|pieces joined by an edge a height travelled across ({spread_edges} edges): {} components, of which with more than one piece {}, largest {:?}",
        cs.len(),
        cs.iter().filter(|c| **c > 1).count(),
        &cs[..cs.len().min(8)]
    );
    // Distance from the asking pieces along spread edges.
    let asking: Vec<usize> = (0..n).filter(|&i| pieces[i].cols.iter().any(|c| c.h.iter().copied().collect::<BTreeSet<_>>() != u0[i])).collect();
    let mut dist: Vec<Option<usize>> = vec![None; n];
    let mut frontier: Vec<usize> = asking.clone();
    for &a in &asking {
        dist[a] = Some(0);
    }
    let mut dd = 0usize;
    while !frontier.is_empty() {
        dd += 1;
        let mut next = Vec::new();
        for &x in &frontier {
            for &y in &adj[x] {
                if dist[y].is_none() {
                    dist[y] = Some(dd);
                    next.push(y);
                }
            }
        }
        frontier = next;
    }
    let mut dh: BTreeMap<usize, usize> = BTreeMap::new();
    for d in dist.iter().flatten() {
        *dh.entry(*d).or_default() += 1;
    }
    println!("LDESIGN|distance|pieces by distance from an asking piece along spread edges (0 = asks): {dh:?}|not reached {}", dist.iter().filter(|d| d.is_none()).count());
    // Marked edges whose owner set misses a volume of the topology that is not a swept piece (another scheme would read the nodes).
    let in_piece: BTreeSet<u64> = pieces.iter().flat_map(|p| p.members.iter().copied()).collect();
    let mut touches_other = 0usize;
    for (e, o) in &owners {
        let (lo, hi) = span[e];
        if !o.iter().any(|&p| u[p].range(lo + 1..hi).next().is_some()) {
            continue;
        }
        let mut other = false;
        for f in topo.coboundary(*e) {
            for v in topo.coboundary(f.cell) {
                if v.cell.kind() == sm_core::EntityKind::TopoVolume && !in_piece.contains(&v.cell.serial()) {
                    other = true;
                }
            }
        }
        if other {
            touches_other += 1;
        }
    }
    println!("LDESIGN|marked_edges_next_to_unswept_volumes|{touches_other}");
    let mut gl: Vec<f64> = reps.windows(2).map(|w| w[1] - w[0]).collect();
    gl.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!("LDESIGN|smallest_gaps_between_distinct_heights|{:?}", &gl[..gl.len().min(10)]);

    // 4c. What the plan holds on the marked edges: the scheme of the edge's row, and the copy classes of the plan.
    {
        let mut by_scheme: BTreeMap<String, usize> = BTreeMap::new();
        for (e, o) in &owners {
            let (lo, hi) = span[e];
            if !o.iter().any(|&p| u[p].range(lo + 1..hi).next().is_some()) {
                continue;
            }
            let name = plan
                .problem
                .targets
                .iter()
                .find(|t| t.target.entity() == Some(*e))
                .map_or_else(|| "(no row)".to_owned(), |t| t.scheme.as_str().to_owned());
            *by_scheme.entry(name).or_default() += 1;
        }
        println!("LDESIGN|marked_edge_rows|scheme of the plan row of each marked edge {by_scheme:?}|volume copy classes in the plan {}", plan.copies.len());
    }

    // 5. Cells of the mesh per piece: cap cells and the thinnest tolerable layer.
    let mut piece_of: BTreeMap<u64, usize> = BTreeMap::new();
    for (pi, p) in pieces.iter().enumerate() {
        for mb in &p.members {
            piece_of.insert(*mb, pi);
        }
    }
    let zlo: Vec<f64> = pieces.iter().map(|p| p.cols.iter().flat_map(|c| c.z.iter().copied()).fold(f64::INFINITY, f64::min)).collect();
    let mut cells = vec![0usize; pieces.len()];
    let mut cap_cells = vec![0usize; pieces.len()];
    let mut kmin = vec![f64::INFINITY; pieces.len()];
    let mut lmin = vec![f64::INFINITY; pieces.len()];
    let mut caps: Vec<Vec<[[f64; 2]; 3]>> = vec![Vec::new(); pieces.len()];
    let co = m.coords();
    let pt = |v: sm_mesh_api::VertexIx| [co.x[v.get()], co.y[v.get()], co.z[v.get()]];
    for c in 0..m.cell_count() {
        let cx = CellIx::new(c);
        let Some(&pi) = piece_of.get(&m.cell_class(cx).entity.serial()) else { continue };
        cells[pi] += 1;
        let Some(cs) = m.cell_corners(cx) else { continue };
        if cs.len() != 6 {
            continue;
        }
        let p: Vec<[f64; 3]> = cs.iter().map(|&v| pt(v)).collect();
        let low: Vec<&[f64; 3]> = p.iter().filter(|q| (q[2] - zlo[pi]).abs() < 1e-7).collect();
        if low.len() == 3 {
            cap_cells[pi] += 1;
            let t = [[low[0][0], low[0][1]], [low[1][0], low[1][1]], [low[2][0], low[2][1]]];
            caps[pi].push(t);
            let k = flat_k(&t);
            if k.is_finite() && k > 0.0 {
                kmin[pi] = kmin[pi].min(k);
            }
            for i in 0..3 {
                let (a, b) = (t[i], t[(i + 1) % 3]);
                lmin[pi] = lmin[pi].min(((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt());
            }
        }
    }

    // 6. Layers: today (solved counts) and wanted (goal rule over the closed heights).
    // Calibration of the rule on the solved counts of every column edge.
    let (mut agree, mut total) = (0usize, 0usize);
    // (length to 3 decimals as thousandths, solved count, rule count) -> number of column edges that disagree.
    let mut miss: BTreeMap<(i64, u32, u32), usize> = BTreeMap::new();
    let mut seen_edges: BTreeSet<EntityId> = BTreeSet::new();
    for p in &pieces {
        for c in &p.cols {
            for (k, e) in c.edges.iter().enumerate() {
                let len = (c.z[k + 1] - c.z[k]).abs();
                total += 1;
                let (got, want) = (plan.intervals(*e).unwrap_or(0), count_rule(len, goal, rule_mode));
                if got == want {
                    agree += 1;
                } else if seen_edges.insert(*e) {
                    *miss.entry(((len * 1000.0).round() as i64, got, want)).or_default() += 1;
                }
            }
        }
    }
    println!("LDESIGN|rule_misses|(length in thousandths of cm, solved, rule) -> edges: {miss:?}");
    println!("LDESIGN|rule|rule mode {rule_mode} (0 nearest, exact halves down: the solver's count; 1 nearest, exact halves up; 2 ceil) at goal {goal} reproduces the solved count of {agree} of {total} column edges");

    let mut csv = String::from("volume,members,columns,asks,heights0,heights,reached_from_outside,max_round,layers_today,layers_pred_today,layers_new,cap_cells,cells,added_cells,rows_today,rows_new,terms_new,thin_layers,min_layer,tmin,lmin\n");
    let (mut tot_cells, mut tot_added, mut n_reached, mut n_follow, mut n_ask) = (0usize, 0i64, 0usize, 0usize, 0usize);
    let (mut tot_added_dn, mut tot_added_solved) = (0i64, 0i64);
    let mut max_add_layers = 0i64;
    let mut max_add_heights = 0usize;
    let mut hist_add: BTreeMap<i64, usize> = BTreeMap::new();
    let (mut rows_today_sum, mut rows_new_sum, mut terms_new_sum) = (0usize, 0usize, 0usize);
    let mut thin_total = 0usize;
    let mut det_fail_perfect = 0usize;
    let mut worst_ratio = f64::INFINITY;
    let mut mismatch_cols = 0usize;
    let mut rule_off = 0usize;
    let mut gaps: Vec<(f64, String)> = Vec::new();
    for (pi, p) in pieces.iter().enumerate() {
        let tot = |c: &Col| -> u32 { c.edges.iter().map(|e| plan.intervals(*e).unwrap_or(0)).sum() };
        let today = p.cols.first().map(tot).unwrap_or(0);
        if p.cols.iter().any(|c| tot(c) != today) {
            mismatch_cols += 1;
        }
        let asks = p.cols.iter().any(|c| c.h.iter().copied().collect::<BTreeSet<_>>() != u0[pi]);
        let reached = u[pi].len() - u0[pi].len();
        let maxr = entered[pi].values().copied().max().unwrap_or(0);
        let hs: Vec<f64> = u[pi].iter().map(|&k| reps[k]).collect();
        let layers_of = |hs: &[f64], mode: u8| -> u32 { hs.windows(2).map(|w| count_rule(w[1] - w[0], goal, mode)).sum() };
        let layers_new = layers_of(&hs, rule_mode);
        let layers_new_dn = layers_of(&hs, 1);
        let hs0: Vec<f64> = u0[pi].iter().map(|&k| reps[k]).collect();
        // The rule applied to the piece as it is today: every column on its own heights (the largest column total).
        let pred_of = |mode: u8| -> u32 {
            p.cols.iter().map(|c| c.z.windows(2).map(|w| count_rule((w[1] - w[0]).abs(), goal, mode)).sum::<u32>()).max().unwrap_or(0)
        };
        let (pred_today, pred_today_dn) = (pred_of(rule_mode), pred_of(1));
        if !asks && pred_today != today {
            rule_off += 1;
        }
        let cap = cap_cells[pi];
        // Added cells, three ways: against the layers the rule gives to today's own heights (what the marks add; the rule of the run
        // and the exact-halves-up rule) and against the solved counts of today (which also holds what the solver did beyond the rule).
        let added = (i64::from(layers_new) - i64::from(pred_today)) * cap as i64;
        tot_cells += cells[pi];
        tot_added += added;
        tot_added_dn += (i64::from(layers_new_dn) - i64::from(pred_today_dn)) * cap as i64;
        tot_added_solved += (i64::from(layers_new) - i64::from(today)) * cap as i64;
        if asks {
            n_ask += 1;
        }
        if reached > 0 {
            n_reached += 1;
            if !asks {
                n_follow += 1;
            }
        }
        max_add_layers = max_add_layers.max(i64::from(layers_new) - i64::from(pred_today));
        max_add_heights = max_add_heights.max(reached);
        *hist_add.entry(i64::from(layers_new) - i64::from(pred_today)).or_default() += 1;
        // Rows of the new interval problem: for every height of the closed set, every column that has a vertex there ties its
        // prefix to the representative (one row less than the vertices at that height), and C increases strictly (one row per gap).
        let m_cols = p.cols.len();
        let mut rows_new = hs.len().saturating_sub(1);
        let mut terms_new = 0usize;
        for &g in &u[pi] {
            let mut k = 0usize;
            for c in &p.cols {
                if let Some(pos) = c.h.iter().position(|x| *x == g) {
                    k += 1;
                    terms_new += pos;
                }
            }
            rows_new += k.saturating_sub(1);
        }
        let rows_today = m_cols.saturating_sub(1);
        rows_today_sum += rows_today;
        rows_new_sum += rows_new;
        terms_new_sum += terms_new;
        let tmin = if kmin[pi].is_finite() { (detmin / kmin[pi]).sqrt() } else { 0.0 };
        let minl = hs.windows(2).map(|w| w[1] - w[0]).fold(f64::INFINITY, f64::min);
        let thin = hs.windows(2).filter(|w| w[1] - w[0] < tmin).count();
        thin_total += thin;
        // Perfect prisms of the cap triangles over the layers of the closed heights (equal cells in a slab): how many fail the
        // determinant limit, against the same with the layers of today (the solved total spread evenly over the piece).
        let mut hcount: BTreeMap<u64, usize> = BTreeMap::new();
        for w in hs.windows(2) {
            let nl = count_rule(w[1] - w[0], goal, rule_mode);
            *hcount.entry(((w[1] - w[0]) / f64::from(nl)).to_bits()).or_default() += nl as usize;
        }
        let mut dfail = 0usize;
        for (hb, nlay) in &hcount {
            let h = f64::from_bits(*hb);
            dfail += nlay * caps[pi].iter().filter(|t| prism_det(t, h) < detmin).count();
        }
        det_fail_perfect += dfail;
        if tmin > 0.0 && minl.is_finite() {
            worst_ratio = worst_ratio.min(minl / tmin);
        }
        for w in hs.windows(2) {
            gaps.push((w[1] - w[0], format!("{}", p.target)));
        }
        csv.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:.6e},{:.6e},{:.6e}\n",
            p.target, p.members.len(), m_cols, u8::from(asks), hs0.len(), hs.len(), reached, maxr, today, pred_today, layers_new, cap, cells[pi], added, rows_today, rows_new, terms_new, thin, if minl.is_finite() { minl } else { 0.0 }, tmin, lmin[pi]
        ));
    }
    println!("LDESIGN|pieces|swept pieces {}|asking (columns of different heights) {n_ask}|reached from outside by the closure {n_reached}|of which did not ask {n_follow}", pieces.len());
    println!("LDESIGN|columns|pieces whose columns have different solved totals today {mismatch_cols}|pieces that do not ask whose predicted layers differ from the solved ones {rule_off}");
    println!("LDESIGN|bound|largest number of heights a piece gains from outside {max_add_heights}|largest layers added to one piece {max_add_layers}");
    println!("LDESIGN|added|layers added per piece, histogram {hist_add:?}");
    println!("LDESIGN|cells|cells of the swept pieces {tot_cells}|cells added by the marks (layers of the closed heights less layers of today's own heights, same rule, x cells of a layer) {tot_added} (rule of the run, mode {rule_mode}) {tot_added_dn} (exact halves up, mode 1)|share {:.4}|against the solved counts of today {tot_added_solved}", tot_added as f64 / tot_cells.max(1) as f64);
    println!("LDESIGN|rows|today (columns - 1 per piece) {rows_today_sum}|new {rows_new_sum}|prefix terms in the new rows {terms_new_sum}");
    gaps.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let band = |lo: f64, hi: f64| gaps.iter().filter(|g| g.0 >= lo && g.0 < hi).count();
    println!(
        "LDESIGN|thickness|layers (piece, boundary to boundary) by thickness in cm: <1e-4 {}; <1e-3 {}; <1e-2 {}; <0.1 {}; <0.5 {}; <1 {}; <5 {}; <10 {}; >=10 {}",
        band(0.0, 1e-4), band(1e-4, 1e-3), band(1e-3, 1e-2), band(1e-2, 0.1), band(0.1, 0.5), band(0.5, 1.0), band(1.0, 5.0), band(5.0, 10.0), band(10.0, 1e9)
    );
    for g in gaps.iter().take(12) {
        println!("LDESIGN|thinnest|{}|{:.6e}", g.1, g.0);
    }
    println!("LDESIGN|perfect_det|cells of perfect prisms (cap triangles x layers of the closed heights) that fail the determinant limit {detmin:e}: {det_fail_perfect}");
    println!("LDESIGN|thin|layers thinner than the flat-cell limit of the determinant ({detmin:e}) for the piece's cap triangles {thin_total}|smallest thickness over limit {worst_ratio:.4e}");
    if let Ok(path) = std::env::var("LD_CSV") {
        std::fs::write(path, csv).expect("csv");
    }


    // 6b. The interpolation weight (openfoam fail below 0.05, sm-quality fv.rs): for two cells stacked over one horizontal face the
    // centres sit at the middle of each layer, so min(w, 1 - w) = t / (t + H) for layers t <= H. Measured on today's mesh (every
    // internal horizontal face), then modelled on the closed heights (rule per slab) for the pairs inside a piece, across pieces
    // and against cells that are not swept; then the same with a limiter that refines the thicker slab of a failing pair.
    {
        // `LD_WFLOORS`: comma list of weight floors for the limiter (default 0.05, the openfoam fail limit); the first is the one of the face scan.
        let floors: Vec<f64> = std::env::var("LD_WFLOORS").ok().map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect()).filter(|v: &Vec<f64>| !v.is_empty()).unwrap_or_else(|| vec![0.05]);
        let floor = floors[0];
        let wmin = |a: f64, b: f64| a.min(b) / (a + b);
        // Slab classes: a slab is (edge, lower height, upper height); the slabs of the columns of a piece are tied, and two pieces share
        // a slab through the edge.
        let mut key_id: BTreeMap<(EntityId, usize, usize), usize> = BTreeMap::new();
        let mut dsu_c: Vec<usize> = Vec::new();
        let mut piece_slabs: Vec<Vec<(usize, usize, usize)>> = Vec::new();
        for (pi, p) in pieces.iter().enumerate() {
            let gs: Vec<usize> = u[pi].iter().copied().collect();
            let mut v = Vec::new();
            for w in gs.windows(2) {
                let mut first: Option<usize> = None;
                for c in &p.cols {
                    for (k, e) in c.edges.iter().enumerate() {
                        let (a, b) = (c.h[k].min(c.h[k + 1]), c.h[k].max(c.h[k + 1]));
                        if a <= w[0] && b >= w[1] {
                            let id = match key_id.get(&(*e, w[0], w[1])) {
                                Some(i) => *i,
                                None => {
                                    dsu_c.push(dsu_c.len());
                                    key_id.insert((*e, w[0], w[1]), dsu_c.len() - 1);
                                    dsu_c.len() - 1
                                }
                            };
                            match first {
                                None => first = Some(id),
                                Some(f) => {
                                    let (ra, rb) = (find(&mut dsu_c, f), find(&mut dsu_c, id));
                                    dsu_c[ra] = rb;
                                }
                            }
                        }
                    }
                }
                v.push((w[0], w[1], first.expect("a slab of the closed heights has a column edge")));
            }
            piece_slabs.push(v);
        }
        let mut cls_ix: BTreeMap<usize, usize> = BTreeMap::new();
        let mut cls_len: Vec<f64> = Vec::new();
        let mut pcls: Vec<Vec<usize>> = Vec::new();
        for slabs in &piece_slabs {
            let mut v = Vec::new();
            for &(g0, g1, id) in slabs {
                let r = find(&mut dsu_c, id);
                let n = cls_ix.len();
                let ci = *cls_ix.entry(r).or_insert_with(|| {
                    cls_len.push(reps[g1] - reps[g0]);
                    n
                });
                v.push(ci);
            }
            pcls.push(v);
        }
        let ncls = cls_len.len();
        let gsv: Vec<Vec<usize>> = u.iter().map(|x| x.iter().copied().collect()).collect();
        let cnt0: Vec<u32> = cls_len.iter().map(|l| count_rule(*l, goal, rule_mode)).collect();
        // Constraints: pairs of classes stacked over a face, with the number of faces; and (class, distance of the other centre to the face).
        let mut within: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        for (pi, v) in pcls.iter().enumerate() {
            for w in v.windows(2) {
                *within.entry((w[0], w[1])).or_default() += cap_cells[pi];
            }
        }
        // Today's mesh: every internal horizontal face.
        let max_serial = piece_of.keys().copied().max().unwrap_or(0) as usize;
        let mut pov = vec![u32::MAX; max_serial + 1];
        for (mb, pi) in &piece_of {
            pov[*mb as usize] = *pi as u32;
        }
        let cell_piece = |c: CellIx| -> Option<usize> {
            let s = m.cell_class(c).entity.serial() as usize;
            pov.get(s).copied().filter(|x| *x != u32::MAX).map(|x| x as usize)
        };
        let cell_z = |c: CellIx| -> Option<f64> {
            let cs = m.cell_corners(c)?;
            Some(cs.iter().map(|&v| co.z[v.get()]).sum::<f64>() / cs.len() as f64)
        };
        let mut cross: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        let mut other: BTreeMap<(usize, u64), usize> = BTreeMap::new();
        // (faces, minimum weight, faces below the floor) per kind today: same piece, two pieces, swept against other
        let mut today = [(0usize, f64::INFINITY, 0usize); 3];
        let mut unmodelled = 0usize;
        for f in 0..m.face_count() {
            let fi = FaceIx::new(f);
            if !m.face_active(fi) {
                continue;
            }
            let Some(nb) = m.face_right(fi) else { continue };
            let vs = m.face_vertices(fi);
            let (mut zmin, mut zmax, mut zsum) = (f64::INFINITY, f64::NEG_INFINITY, 0.0);
            for v in vs {
                let z = co.z[v.get()];
                zmin = zmin.min(z);
                zmax = zmax.max(z);
                zsum += z;
            }
            if zmax - zmin > 1e-7 {
                continue;
            }
            let zf = zsum / vs.len() as f64;
            let own = m.face_left(fi);
            let (Some(zo), Some(zn)) = (cell_z(own), cell_z(nb)) else { continue };
            let (d1, d2) = ((zo - zf).abs(), (zn - zf).abs());
            if d1 + d2 == 0.0 {
                continue;
            }
            let w = wmin(d1, d2);
            let (pa, pb) = (cell_piece(own), cell_piece(nb));
            let kind = match (pa, pb) {
                (Some(a), Some(b)) if a == b => 0,
                (Some(_), Some(_)) => 1,
                (None, None) => continue,
                _ => 2,
            };
            let t = &mut today[kind];
            t.0 += 1;
            t.1 = t.1.min(w);
            if w < floor {
                t.2 += 1;
            }
            // The slab of a swept cell next to the face, in the closed heights of its piece.
            let slab_of = |pi: usize, zc: f64| -> Option<usize> {
                let g = idx(zf);
                let gs = &gsv[pi];
                let j = gs.binary_search(&g).ok()?;
                if zc > zf { (j + 1 < gs.len()).then_some(pcls[pi][j]) } else { (j > 0).then(|| pcls[pi][j - 1]) }
            };
            match (pa, pb) {
                (Some(a), Some(b)) if a != b => match (slab_of(a, zo), slab_of(b, zn)) {
                    (Some(x), Some(y)) => *cross.entry((x.min(y), x.max(y))).or_default() += 1,
                    _ => unmodelled += 1,
                },
                (Some(a), None) => match slab_of(a, zo) {
                    Some(x) => *other.entry((x, d2.to_bits())).or_default() += 1,
                    None => unmodelled += 1,
                },
                (None, Some(b)) => match slab_of(b, zn) {
                    Some(x) => *other.entry((x, d1.to_bits())).or_default() += 1,
                    None => unmodelled += 1,
                },
                _ => {}
            }
        }
        // The stacked pairs from the cap faces alone (what `LevelColumns.caps` gives the planner) against the pairs found on the mesh.
        {
            let mut by_face: BTreeMap<EntityId, (Vec<usize>, Vec<usize>)> = BTreeMap::new(); // face -> (pieces for which it is the upper cap, lower cap)
            for (pi, p) in pieces.iter().enumerate() {
                for (f, up) in &p.caps {
                    let e = by_face.entry(*f).or_default();
                    if *up { e.0.push(pi) } else { e.1.push(pi) }
                }
            }
            let mut from_caps: BTreeSet<(usize, usize)> = BTreeSet::new();
            let mut same_side = 0usize;
            for (up, low) in by_face.values() {
                if up.len() > 1 || low.len() > 1 {
                    same_side += 1;
                }
                for &a in up {
                    for &b in low {
                        if let (Some(x), Some(y)) = (pcls[a].last(), pcls[b].first()) {
                            from_caps.insert((*x.min(y), *x.max(y)));
                        }
                    }
                }
            }
            let from_mesh: BTreeSet<(usize, usize)> = cross.keys().copied().collect();
            println!(
                "LDESIGN|caps|cap faces {}|shared by an upper and a lower cap {}|faces with two pieces on one side {same_side}|class pairs from the caps {}|from the mesh {}|equal {}|only caps {}|only mesh {}",
                by_face.len(),
                by_face.values().filter(|(u, l)| !u.is_empty() && !l.is_empty()).count(),
                from_caps.len(),
                from_mesh.len(),
                from_caps == from_mesh,
                from_caps.difference(&from_mesh).count(),
                from_mesh.difference(&from_caps).count()
            );
        }
        for (name, t) in ["same piece", "two pieces", "swept against other"].iter().zip(today.iter()) {
            println!("LDESIGN|weight_today|{name}|horizontal internal faces {}|smallest weight {:.4}|below {floor} {}", t.0, t.1, t.2);
        }
        println!("LDESIGN|weight_today|horizontal faces next to a swept cell whose slab could not be found in the closed heights {unmodelled}");
        let th = |c: usize, cnt: &[u32]| cls_len[c] / f64::from(cnt[c]);
        for &floor in &floors {
        let mut cnt = cnt0.clone();
        let report = |tag: &str, cnt: &[u32]| {
            let mut kinds = [(0usize, f64::INFINITY, 0usize, 0usize); 3]; // (faces, min weight, failing faces, failing pairs)
            let mut bands = [0usize; 6]; // faces by weight: <0.05, <0.06, <0.1, <0.2, <0.5, 0.5
            let mut add = |k: usize, w: f64, faces: usize| {
                let e = &mut kinds[k];
                e.0 += faces;
                e.1 = e.1.min(w);
                if w < floor {
                    e.2 += faces;
                    e.3 += 1;
                }
                let b = if w < floor { 0 } else if w < 0.06 { 1 } else if w < 0.1 { 2 } else if w < 0.2 { 3 } else if w < 0.4999 { 4 } else { 5 };
                bands[b] += faces;
            };
            for ((a, b), fcs) in &within {
                add(0, wmin(th(*a, cnt), th(*b, cnt)), *fcs);
            }
            for ((a, b), fcs) in &cross {
                add(1, wmin(th(*a, cnt), th(*b, cnt)), *fcs);
            }
            for ((a, db), fcs) in &other {
                add(2, wmin(th(*a, cnt) / 2.0, f64::from_bits(*db)), *fcs);
            }
            for (name, k) in ["inside a piece", "between pieces", "swept against other"].iter().zip(kinds.iter()) {
                println!("LDESIGN|weight_{tag}|floor {floor}|{name}|faces {}|smallest weight {:.4}|failing faces {}|failing class pairs {}", k.0, k.1, k.2, k.3);
            }
            println!("LDESIGN|weight_{tag}|floor {floor}|faces by weight: <{floor} {}; <0.06 {}; <0.1 {}; <0.2 {}; <0.5 {}; 0.5 {}", bands[0], bands[1], bands[2], bands[3], bands[4], bands[5]);
        };
        println!("LDESIGN|weight_model|floors {floors:?}|slab classes {ncls}|class pairs inside pieces {}|between pieces {}|against other {}", within.len(), cross.len(), other.len());
        report("rule", &cnt);
        // The worst pairs of the rule: lengths, counts and thicknesses.
        let mut worst: Vec<(f64, usize, usize)> = within.keys().chain(cross.keys()).map(|&(a, b)| (wmin(th(a, &cnt), th(b, &cnt)), a, b)).collect();
        worst.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap());
        for (w, a, b) in worst.iter().take(8) {
            println!("LDESIGN|weight_worst|{w:.4}|slab lengths {:.4} {:.4}|counts {} {}|layers {:.4} {:.4}", cls_len[*a], cls_len[*b], cnt[*a], cnt[*b], th(*a, &cnt), th(*b, &cnt));
        }
        // The limiter: the thicker layer of a failing pair gets the fewest layers that bring the pair to the floor; repeated.
        let ratio = 1.0 / floor - 1.0;
        let mut rounds_l = 0usize;
        let mut unfixable = 0usize;
        loop {
            let mut changed = false;
            for (a, b) in within.keys().chain(cross.keys()) {
                let (ta, tb) = (th(*a, &cnt), th(*b, &cnt));
                if wmin(ta, tb) >= floor {
                    continue;
                }
                let (thick, thin_t) = if ta > tb { (*a, tb) } else { (*b, ta) };
                let need = (cls_len[thick] / (ratio * thin_t) * (1.0 - 1e-12)).ceil() as u32;
                if need > cnt[thick] {
                    cnt[thick] = need;
                    changed = true;
                }
            }
            for (a, db) in other.keys() {
                let t = th(*a, &cnt);
                let d = f64::from_bits(*db);
                if wmin(t / 2.0, d) >= floor {
                    continue;
                }
                if t / 2.0 > d {
                    let need = (cls_len[*a] / (2.0 * ratio * d) * (1.0 - 1e-12)).ceil() as u32;
                    if need > cnt[*a] {
                        cnt[*a] = need;
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
            rounds_l += 1;
        }
        for (a, db) in other.keys() {
            if wmin(th(*a, &cnt) / 2.0, f64::from_bits(*db)) < floor {
                unfixable += 1;
            }
        }
        let changed_cls = (0..ncls).filter(|c| cnt[*c] != cnt0[*c]).count();
        let (mut layers_a, mut layers_b, mut cells_added) = (0i64, 0i64, 0i64);
        for (pi, v) in pcls.iter().enumerate() {
            let before: i64 = v.iter().map(|c| i64::from(cnt0[*c])).sum();
            let after: i64 = v.iter().map(|c| i64::from(cnt[*c])).sum();
            layers_a += before;
            layers_b += after;
            cells_added += (after - before) * cap_cells[pi] as i64;
        }
        println!("LDESIGN|weight_limiter|floor {floor}|rounds {rounds_l}|slab classes refined {changed_cls}|layers {layers_a} -> {layers_b}|cells added {cells_added} of {tot_cells}|constraints against other cells that refinement cannot fix {unfixable}");
        report("limited", &cnt);
        }
    }

    // 7. The fixed-count design, solved: the count of every vertical edge of a levelled piece is the sum over the slabs of
    // its closed marks (`count_rule` of each slab), given to the interval solver as hard counts (`mesh.intervals`). The mesh
    // is not generated (the nodes would not sit at the marks, no curve scheme honours them yet): what is measured is
    // that the solver accepts the counts together with every other row of the deck, and its steps.
    // `LD_FIX` lists the variants: `A` the edges of the pieces that ask or are reached, `B` only the edges with a mark.
    let variants = std::env::var("LD_FIX").unwrap_or_else(|_| "AB".into());
    if variants == "none" {
        println!("LDESIGN|stage|total|{:.1}s", t0.elapsed().as_secs_f64());
        return;
    }
    let leveled: Vec<bool> = (0..n).map(|i| u[i].len() > u0[i].len() || pieces[i].cols.iter().any(|c| c.h.iter().copied().collect::<BTreeSet<_>>() != u0[i])).collect();
    let mut fixed_a: BTreeMap<EntityId, u32> = BTreeMap::new();
    let mut fixed_b: BTreeMap<EntityId, u32> = BTreeMap::new();
    for (e, o) in &owners {
        let (lo, hi) = span[e];
        let mut hs: BTreeSet<usize> = BTreeSet::new();
        for &p in o {
            hs.extend(u[p].range(lo + 1..hi).copied());
        }
        let mut all: Vec<usize> = vec![lo];
        all.extend(hs.iter().copied());
        all.push(hi);
        let cnt: u32 = all.windows(2).map(|w| count_rule(reps[w[1]] - reps[w[0]], goal, rule_mode)).sum();
        if o.iter().any(|&p| leveled[p]) {
            fixed_a.insert(*e, cnt);
        }
        if !hs.is_empty() {
            fixed_b.insert(*e, cnt);
        }
    }
    for (name, fixed) in [("A", &fixed_a), ("B", &fixed_b)] {
        if !variants.contains(name) {
            continue;
        }
        let mut by_count: BTreeMap<u32, Vec<String>> = BTreeMap::new();
        for (e, c) in fixed {
            by_count.entry(*c).or_default().push(format!("Edge#{}", e.serial()));
        }
        let mut fix = String::new();
        for (c, es) in &by_count {
            fix.push_str(&format!("mesh.intervals(targets: [{}], count: {c})\n", es.join(", ")));
        }
        let mut s2 = imported(&dir);
        let t1 = std::time::Instant::now();
        eprintln!("LDMARK variant {name} begin");
        let text = format!("{body}{fix}let pl = mesh.plan(targets: all volumes)\nprint \"status\", pl.status\nprint \"estimated\", pl.estimated_cells\nif pl.status == \"infeasible\" {{\n  print \"why\", pl.failure.message\n}}\n");
        let r = s2.call(sm_protocol::Request::ScriptRun { text, path: None, includes: Default::default() });
        eprintln!("LDMARK variant {name} end");
        match r {
            Ok(v) => {
                let out = v["output"].as_str().unwrap_or_default().to_owned();
                for l in out.lines().filter(|l| l.starts_with("status") || l.starts_with("estimated") || l.starts_with("why")) {
                    println!("LDESIGN|fix{name}|{}", l.chars().take(1500).collect::<String>());
                }
            }
            Err(e) => println!("LDESIGN|fix{name}|script error {e} {}", e.data.to_string().chars().take(1500).collect::<String>()),
        }
        println!("LDESIGN|fix{name}|edges fixed {}|distinct counts {}|plan seconds {:.1}", fixed.len(), by_count.len(), t1.elapsed().as_secs_f64());
    }
    // And the baseline plan of the same script (no fixed counts), to compare the estimate and the steps.
    {
        let mut s2 = imported(&dir);
        eprintln!("LDMARK baseline begin");
        let text = format!("{body}let pl = mesh.plan(targets: all volumes)\nprint \"status\", pl.status\nprint \"estimated\", pl.estimated_cells\n");
        let r = s2.call(sm_protocol::Request::ScriptRun { text, path: None, includes: Default::default() });
        eprintln!("LDMARK baseline end");
        if let Ok(v) = r {
            for l in v["output"].as_str().unwrap_or_default().lines().filter(|l| l.starts_with("status") || l.starts_with("estimated")) {
                println!("LDESIGN|baseline|{l}");
            }
        }
    }
    println!("LDESIGN|stage|total|{:.1}s", t0.elapsed().as_secs_f64());
}
