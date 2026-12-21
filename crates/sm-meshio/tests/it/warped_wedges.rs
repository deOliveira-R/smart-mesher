//! W6-13 AUDIT (2): the exporters on a sound wedge block with warped side quads (ruling F24, consumer `sm-meshio`
//! of `twist-criterion.md` A.d). The block is four wedges around a slanted core: the four interior faces are warped
//! (twist 0.99 and 9.6 degrees for `delta` 0.02 and 0.2), the outer boundary is planar, the cell volumes are analytic.
//!
//! What a mapped-element reader (libMesh, MOOSE, Gmsh) computes from the node list that a writer wrote is the volume of the
//! trilinear prism: `mapped_volume` below integrates it (3-point triangle rule x 2-point Gauss: exact for this integrand) and
//! must give the analytic volume, with a positive Jacobian at the quadrature points and at the nodes (the test V2 of F24).

#![allow(clippy::needless_range_loop)]

use sm_mesh_api::reference::ReferenceMesh;
use sm_mesh_api::{CellIx, CellShape, MeshRead, SerialAlloc, cell_volume};
use sm_meshio::abaqus::{AbaqusOptions, write_abaqus};
use sm_meshio::cgns::{CgnsOptions, write_cgns};
use sm_meshio::fluent::{FluentOptions, write_fluent};
use sm_meshio::foam::{
    FoamOptions, WARP_TOLERANCE, build_polymesh, check_polymesh, concave_cell_count, face_warpage, read_polymesh_dir, write_polymesh,
};
use sm_meshio::gmsh::{GmshOptions, parse_msh4, write_msh4};
use sm_meshio::h5::read::read_file;
use sm_meshio::h5::{Dtype, Obj};
use sm_meshio::{VtuOptions, vtu_bytes};
use sm_testkit::meshes::{CellSpec, build_mesh};

type V3 = [f64; 3];

// ---- the constructed block (W6-13 AUDIT): copied into each crate's tests, a testkit candidate ----

/// Corner ring of the square column `[-1,1]^2 x [0,1]`, counter-clockwise from above.
const RING: [[f64; 2]; 4] = [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]];

/// Points of the slanted-core block: 0 = bottom core node (0,0,0), 1 = top core node `(delta,0,1)`,
/// 2..6 the bottom corners, 6..10 the top corners (same x, y as the bottom ones).
pub fn slanted_points(delta: f64) -> Vec<[f64; 3]> {
    let mut p = vec![[0.0, 0.0, 0.0], [delta, 0.0, 1.0]];
    p.extend(RING.iter().map(|c| [c[0], c[1], 0.0]));
    p.extend(RING.iter().map(|c| [c[0], c[1], 1.0]));
    p
}

/// Four wedges around the slanted core; cell `k` spans the corners `k` and `k+1` (k = 0: +y,
/// 1: -x, 2: -y, 3: +x). The outer boundary is the planar box `[-1,1]^2 x [0,1]`. The four
/// interior faces `(core0, bottom_k, top_k, core1)` are warped for `delta != 0`.
pub fn slanted_cells() -> Vec<CellSpec> {
    (0..4).map(|k| CellSpec::Template(CellShape::Wedge, vec![0, 2 + k, 2 + (k + 1) % 4, 1, 6 + k, 6 + (k + 1) % 4])).collect()
}

/// Analytic cell volumes: the cross-section is linear in z, so `V = (A_bottom + A_top)/2`:
/// `+y` and `-y` keep 1, `-x` gains `delta/2`, `+x` loses it. The total is the box volume 4.
pub fn slanted_volumes(delta: f64) -> [f64; 4] {
    [1.0, 1.0 + delta / 2.0, 1.0, 1.0 - delta / 2.0]
}

pub fn slanted_block(delta: f64) -> ReferenceMesh {
    build_mesh(&slanted_points(delta), &slanted_cells(), &mut SerialAlloc::new()).expect("slanted block")
}

const DELTAS: [f64; 2] = [0.02, 0.2];

fn pt(m: &dyn MeshRead, v: usize) -> V3 {
    let co = m.coords();
    [co.x[v], co.y[v], co.z[v]]
}

/// Volume of the trilinear prism with nodes `x` (template order: bottom triangle, then top) and the smallest
/// Jacobian determinant over the quadrature points and the six nodes.
fn mapped_volume(x: &[V3; 6]) -> (f64, f64) {
    let shape = |s: f64, t: f64, z: f64| -> [f64; 6] {
        let l = 1.0 - s - t;
        [l * (1.0 - z), s * (1.0 - z), t * (1.0 - z), l * z, s * z, t * z]
    };
    // dN/ds, dN/dt, dN/dz
    let grad = |s: f64, t: f64, z: f64| -> ([f64; 6], [f64; 6], [f64; 6]) {
        let l = 1.0 - s - t;
        ([-(1.0 - z), 1.0 - z, 0.0, -z, z, 0.0], [-(1.0 - z), 0.0, 1.0 - z, -z, 0.0, z], [-l, -s, -t, l, s, t])
    };
    let _ = shape;
    let det = |s: f64, t: f64, z: f64| -> f64 {
        let (gs, gt, gz) = grad(s, t, z);
        let mut j = [[0.0; 3]; 3];
        for n in 0..6 {
            for k in 0..3 {
                j[0][k] += gs[n] * x[n][k];
                j[1][k] += gt[n] * x[n][k];
                j[2][k] += gz[n] * x[n][k];
            }
        }
        j[0][0] * (j[1][1] * j[2][2] - j[1][2] * j[2][1]) - j[0][1] * (j[1][0] * j[2][2] - j[1][2] * j[2][0])
            + j[0][2] * (j[1][0] * j[2][1] - j[1][1] * j[2][0])
    };
    let tri = [(1.0 / 6.0, 1.0 / 6.0), (2.0 / 3.0, 1.0 / 6.0), (1.0 / 6.0, 2.0 / 3.0)];
    let g = 0.5 / 3.0f64.sqrt();
    let (mut v, mut dmin) = (0.0, f64::INFINITY);
    for (s, t) in tri {
        for z in [0.5 - g, 0.5 + g] {
            let d = det(s, t, z);
            v += d / 6.0 * 0.5; // triangle weight 1/6 (area 1/2 over 3 points), Gauss weight 1/2
            dmin = dmin.min(d);
        }
    }
    for (s, t, z) in [(0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0), (1.0, 0.0, 1.0), (0.0, 1.0, 1.0)] {
        dmin = dmin.min(det(s, t, z));
    }
    (v, dmin)
}

/// The decoded cells of a writer: coordinates of the six nodes of each wedge, in the order written.
type Cells = Vec<[V3; 6]>;

/// Every written cell must be one of the mesh's cells (the same six points as a set) and give the analytic mapped volume
/// with a positive Jacobian; every cell of the mesh must appear once.
fn check_cells(who: &str, delta: f64, m: &ReferenceMesh, cells: &Cells) {
    assert_eq!(cells.len(), 4, "{who}: four wedges");
    let want = slanted_volumes(delta);
    let key = |p: V3| [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()];
    let mut seen = [false; 4];
    for c in cells {
        let mut got: Vec<[u64; 3]> = c.iter().map(|&p| key(p)).collect();
        got.sort_unstable();
        let k = (0..4)
            .find(|&k| {
                let mut w: Vec<[u64; 3]> = m.cell_corners(CellIx::new(k)).unwrap().iter().map(|v| key(pt(m, v.get()))).collect();
                w.sort_unstable();
                w == got
            })
            .unwrap_or_else(|| panic!("{who}: a written cell is not a cell of the mesh: {c:?}"));
        assert!(!seen[k], "{who}: cell {k} twice");
        seen[k] = true;
        let (v, dmin) = mapped_volume(c);
        assert!((v - want[k]).abs() < 1e-14, "{who} delta {delta} cell {k}: mapped volume {v} vs analytic {}", want[k]);
        assert!(dmin > 0.0, "{who} delta {delta} cell {k}: smallest Jacobian {dmin}");
    }
    assert!(seen.iter().all(|&s| s));
}

fn vtu_cells(m: &ReferenceMesh) -> Cells {
    let b = vtu_bytes(m, &VtuOptions::default()).unwrap();
    let a = b.windows(13).position(|w| w == b"<AppendedData").expect("appended data");
    let pos = a + b[a..].iter().position(|&c| c == b'_').expect("appended marker");
    let head = String::from_utf8_lossy(&b[..pos]).into_owned();
    let data = &b[pos + 1..];
    assert!(head.contains("header_type=\"UInt64\""));
    let off_of = |name: &str| -> (usize, String) {
        let i = head.find(&format!("Name=\"{name}\"")).unwrap_or_else(|| panic!("no array {name}"));
        let tag = &head[head[..i].rfind("<DataArray").unwrap()..];
        let tag = &tag[..tag.find("/>").unwrap()];
        let get = |k: &str| {
            let j = tag.find(&format!("{k}=\"")).unwrap() + k.len() + 2;
            tag[j..j + tag[j..].find('"').unwrap()].to_owned()
        };
        (get("offset").parse().unwrap(), get("type"))
    };
    let block = |name: &str| -> (Vec<u8>, String) {
        let (o, ty) = off_of(name);
        let n = u64::from_le_bytes(data[o..o + 8].try_into().unwrap()) as usize;
        (data[o + 8..o + 8 + n].to_vec(), ty)
    };
    let (pb, pty) = block("Points");
    assert_eq!(pty, "Float64");
    let pts: Vec<V3> = pb.chunks(24).map(|c| [0, 8, 16].map(|k| f64::from_le_bytes(c[k..k + 8].try_into().unwrap()))).collect();
    let (cb, cty) = block("connectivity");
    let conn: Vec<usize> = match cty.as_str() {
        "Int64" | "UInt64" => cb.chunks(8).map(|c| u64::from_le_bytes(c.try_into().unwrap()) as usize).collect(),
        "Int32" | "UInt32" => cb.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap()) as usize).collect(),
        t => panic!("connectivity type {t}"),
    };
    let (tb, _) = block("types");
    assert_eq!(tb, vec![13u8; 4], "four VTK_WEDGE (13)");
    conn.chunks(6).map(|c| [0, 1, 2, 3, 4, 5].map(|k| pts[c[k]])).collect()
}

fn gmsh_cells(m: &ReferenceMesh, binary: bool) -> Cells {
    let mut out = Vec::new();
    write_msh4(m, &GmshOptions::default().with_binary(binary), &mut out).unwrap();
    let d = parse_msh4(&out).unwrap();
    assert_eq!(d.elements_by_type().get(&6).copied(), Some(4), "four Gmsh prisms (type 6)");
    let mut xyz = std::collections::BTreeMap::new();
    for b in &d.node_blocks {
        for (t, c) in b.tags.iter().zip(&b.coords) {
            xyz.insert(*t, *c);
        }
    }
    let mut cells = Vec::new();
    for b in d.element_blocks.iter().filter(|b| b.etype == 6) {
        for i in 0..b.tags.len() {
            let e = b.element(i);
            cells.push([0, 1, 2, 3, 4, 5].map(|k| xyz[&e[k]]));
        }
    }
    cells
}

fn abaqus_cells(m: &ReferenceMesh) -> Cells {
    let mut out = Vec::new();
    let r = write_abaqus(m, &AbaqusOptions::default(), &mut out).unwrap();
    assert_eq!(r.elements_by_type.get("C3D6").copied(), Some(4), "{:?}", r.elements_by_type);
    let text = String::from_utf8(out).unwrap();
    let mut nodes = std::collections::BTreeMap::new();
    let (mut in_nodes, mut in_el) = (false, false);
    let mut cells = Vec::new();
    for l in text.lines() {
        if l.starts_with('*') {
            in_nodes = l.starts_with("*NODE");
            in_el = l.starts_with("*ELEMENT") && l.contains("C3D6");
            continue;
        }
        let f: Vec<&str> = l.split(',').map(str::trim).collect();
        if in_nodes && f.len() == 4 {
            nodes.insert(f[0].parse::<u64>().unwrap(), [1, 2, 3].map(|k| f[k].parse::<f64>().unwrap()));
        } else if in_el && f.len() == 7 {
            let id: Vec<u64> = f[1..].iter().map(|s| s.parse().unwrap()).collect();
            cells.push([0, 1, 2, 3, 4, 5].map(|k| id[k]));
        }
    }
    cells.iter().map(|c| c.map(|n| nodes[&n])).collect()
}

fn cgns_cells(m: &ReferenceMesh) -> Cells {
    let mut out = Vec::new();
    write_cgns(m, &CgnsOptions::default(), &mut out).unwrap();
    let root = read_file(&out).unwrap();
    let ints = |p: &str| -> Vec<i64> {
        let d = root.dataset(p).unwrap_or_else(|| panic!("no dataset {p}"));
        match d.dtype {
            Dtype::I32 => d.as_i32().into_iter().map(i64::from).collect(),
            Dtype::I64 => d.as_i64(),
            ref t => panic!("{t:?}"),
        }
    };
    let col = |k: &str| root.dataset(&format!("Base/Zone/GridCoordinates/Coordinate{k}/ data")).unwrap().as_f64();
    let (x, y, z) = (col("X"), col("Y"), col("Z"));
    let mut cells = Vec::new();
    let zone = root.dataset("Base/Zone/ data").map(|_| ()).is_some();
    assert!(zone);
    // find the sections by name: the writer names a standard section after its element type
    let g = match root.children.get("Base") {
        Some(Obj::Group(b)) => b,
        _ => panic!("no Base"),
    };
    let zg = match g.children.get("Zone") {
        Some(Obj::Group(b)) => b,
        _ => panic!("no Zone"),
    };
    for name in &zg.order {
        let p = format!("Base/Zone/{name}");
        if root.dataset(&format!("{p}/ElementConnectivity/ data")).is_none() {
            continue;
        }
        let etype = ints(&format!("{p}/ data"))[0];
        if etype != 14 {
            continue; // boundary TRI_3 / QUAD_4 sections
        }
        let conn = ints(&format!("{p}/ElementConnectivity/ data"));
        for c in conn.chunks(6) {
            cells.push([0, 1, 2, 3, 4, 5].map(|k| {
                let i = c[k] as usize - 1;
                [x[i], y[i], z[i]]
            }));
        }
    }
    cells
}

#[test]
fn node_list_writers_carry_the_warped_block_exactly_and_a_mapped_reader_gets_the_analytic_volumes() {
    for delta in DELTAS {
        let m = slanted_block(delta);
        let analytic = slanted_volumes(delta);
        for c in 0..4 {
            assert!((cell_volume(&m, CellIx::new(c)) - analytic[c]).abs() < 1e-14);
        }
        check_cells("vtu", delta, &m, &vtu_cells(&m));
        check_cells("gmsh ascii", delta, &m, &gmsh_cells(&m, false));
        check_cells("gmsh binary", delta, &m, &gmsh_cells(&m, true));
        check_cells("abaqus", delta, &m, &abaqus_cells(&m));
        check_cells("cgns", delta, &m, &cgns_cells(&m));
    }
}

/// Fluent writes faces: each warped quad is written as one four-node face between its two cells, unsplit and with no loss item.
#[test]
fn fluent_writes_each_warped_quad_as_one_face_between_its_two_cells() {
    for delta in DELTAS {
        let m = slanted_block(delta);
        let mut out = Vec::new();
        let r = write_fluent(&m, &FluentOptions::default(), &mut out).unwrap();
        assert_eq!((r.cells, r.cells_by_type.get(&6).copied()), (4, Some(4)), "four wedges (type 6)");
        let nfaces = m.face_count() as u64;
        assert_eq!(r.faces, nfaces, "one Fluent face per mesh face, none split");
        assert_eq!(r.interior_faces, 4);
        // The interior section holds the four warped quads; read the face lines of the first (interior) face section.
        let text = String::from_utf8(out).unwrap();
        // The interior zone is the section `(13 (3 first last 2 4)(` ... `))`: quad faces `n1 n2 n3 n4 c0 c1`, hex, 1-based.
        let start = text.find("(13 (3 ").expect("interior face section");
        let body = &text[start..];
        let body = &body[body.find("\n").unwrap() + 1..];
        let body = &body[..body.find("))").unwrap()];
        let mut got: Vec<(Vec<usize>, usize, usize)> = body
            .lines()
            .map(|l| {
                let f: Vec<usize> = l.split_whitespace().map(|x| usize::from_str_radix(x, 16).unwrap()).collect();
                assert_eq!(f.len(), 6, "{l}");
                let mut n = f[..4].to_vec();
                n.sort_unstable();
                (n, f[4], f[5])
            })
            .collect();
        got.sort();
        // The same faces from the mesh: the four interior faces, sorted node ids (1-based) and the cells either side.
        let mut want: Vec<(Vec<usize>, usize, usize)> = (0..m.face_count())
            .map(sm_mesh_api::FaceIx::new)
            .filter(|&f| m.face_right(f).is_some())
            .map(|f| {
                let mut n: Vec<usize> = m.face_vertices(f).iter().map(|v| v.get() + 1).collect();
                n.sort_unstable();
                assert_eq!(n.len(), 4);
                (n, m.face_left(f).get() + 1, m.face_right(f).unwrap().get() + 1)
            })
            .collect();
        want.sort();
        // Fluent lists (c0, c1) in its own order; compare as unordered pairs.
        let norm = |v: &mut Vec<(Vec<usize>, usize, usize)>| {
            v.iter_mut().for_each(|x| {
                if x.1 > x.2 {
                    std::mem::swap(&mut x.1, &mut x.2);
                }
            })
        };
        norm(&mut got);
        norm(&mut want);
        assert_eq!(got, want, "{delta}: the four warped quads are written whole, each between its two cells");
        assert!(r.loss.items.iter().all(|i| !i.code.contains("warp") && !i.code.contains("planar")), "{:?}", r.loss);
    }
}

/// Cells kept whole (the small-determinant split of INT-8 is on by default and is about the shape of a cell, not its warp).
fn plain() -> FoamOptions {
    FoamOptions::new().split_small_determinant(false)
}

fn opts_split(on: bool) -> FoamOptions {
    plain().split_warped_faces(on)
}

/// OpenFOAM pyramid volumes of the cells (cell centre estimate: mean of the face centres; face centre `fc`: area-weighted
/// centre of the fan about the vertex mean), written here independently of the crate.
fn pyramid_volumes(pm: &sm_meshio::foam::PolyMesh) -> Vec<f64> {
    let nc = pm.n_cells as usize;
    let geo: Vec<(V3, V3)> = (0..pm.n_faces())
        .map(|f| {
            let l = pm.face(f);
            let k = l.len() as f64;
            let mut est = [0.0; 3];
            for &v in l {
                for d in 0..3 {
                    est[d] += pm.points[v as usize][d] / k;
                }
            }
            let (mut sf, mut sw, mut swc) = ([0.0; 3], 0.0, [0.0; 3]);
            for e in 0..l.len() {
                let (a, b) = (pm.points[l[e] as usize], pm.points[l[(e + 1) % l.len()] as usize]);
                let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [est[0] - a[0], est[1] - a[1], est[2] - a[2]]);
                let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                let w = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                for d in 0..3 {
                    sf[d] += 0.5 * n[d];
                }
                sw += w;
                for d in 0..3 {
                    swc[d] += w * (a[d] + b[d] + est[d]) / 3.0;
                }
            }
            (sf, [swc[0] / sw, swc[1] / sw, swc[2] / sw])
        })
        .collect();
    let (mut x0, mut cnt, mut vol) = (vec![[0.0; 3]; nc], vec![0.0; nc], vec![0.0; nc]);
    let cells_of = |f: usize| -> Vec<(usize, f64)> {
        let mut v = vec![(pm.owner[f] as usize, 1.0)];
        if f < pm.n_internal() {
            v.push((pm.neighbour[f] as usize, -1.0));
        }
        v
    };
    for f in 0..pm.n_faces() {
        for (c, _) in cells_of(f) {
            cnt[c] += 1.0;
            for d in 0..3 {
                x0[c][d] += geo[f].1[d];
            }
        }
    }
    for c in 0..nc {
        for d in 0..3 {
            x0[c][d] /= cnt[c];
        }
    }
    for f in 0..pm.n_faces() {
        let (sf, fc) = geo[f];
        for (c, s) in cells_of(f) {
            vol[c] += s * (sf[0] * (fc[0] - x0[c][0]) + sf[1] * (fc[1] - x0[c][1]) + sf[2] * (fc[2] - x0[c][2])) / 3.0;
        }
    }
    vol
}

/// The OpenFOAM exporter at its defaults leaves the warped quads whole (the split is opt-in); its `warp_tolerance` default
/// `1e-9` would split all four if turned on; either way the pyramid-rule volumes are the analytic ones and the files read back.
#[test]
fn openfoam_default_keeps_the_warped_quads_and_the_split_conserves_volume() {
    for delta in DELTAS {
        let m = slanted_block(delta);
        let analytic = slanted_volumes(delta);
        // Default: no split, no warp report, four warped faces (warpage above the 1e-9 default tolerance) written whole.
        let off = build_polymesh(&m, &plain()).unwrap();
        assert!(off.report.warp.is_none());
        let pm = &off.mesh;
        let warped: Vec<usize> = (0..pm.n_faces()).filter(|&f| face_warpage(pm, f) > WARP_TOLERANCE).collect();
        assert_eq!(warped.len(), 4, "{delta}");
        assert!(warped.iter().all(|&f| pm.face(f).len() == 4 && f < pm.n_internal()));
        let w: Vec<f64> = warped.iter().map(|&f| face_warpage(pm, f)).collect();
        eprintln!("delta {delta}: warpage of the four faces {w:?} (default tolerance {WARP_TOLERANCE})");
        let v = pyramid_volumes(pm);
        for c in 0..4 {
            assert!((v[c] - analytic[c]).abs() < 1e-14, "{delta} cell {c}: pyramid rule {} vs analytic {}", v[c], analytic[c]);
        }
        assert_eq!(pm.n_cells, 4);
        let issues = check_polymesh(pm, 1e-9);
        assert!(issues.is_empty(), "{delta}: {issues:?}");
        eprintln!("delta {delta}: concave cells (checkMesh face-plane rule) in the whole-quad export: {}", concave_cell_count(pm));
        // Opt-in split at the default tolerance.
        let on = build_polymesh(&m, &opts_split(true)).unwrap();
        let wr = on.report.warp.as_ref().expect("a warp report");
        assert_eq!((wr.faces_split, wr.pieces, wr.points_added, wr.cells_affected), (4, 16, 4, 4), "{delta}");
        eprintln!("delta {delta}: split report {wr:?}");
        let v2 = pyramid_volumes(&on.mesh);
        for c in 0..4 {
            assert!((v2[c] - analytic[c]).abs() < 1e-14, "{delta} split cell {c}");
        }
        // A tolerance above the largest warpage leaves them whole.
        let tol = w.iter().cloned().fold(0.0, f64::max) * 2.0;
        let high = build_polymesh(&m, &opts_split(true).warp_tolerance(tol)).unwrap();
        assert!(high.report.warp.is_none());
        // Round trip through the files: the cells, their faces and the points come back as written.
        let dir = std::env::temp_dir().join(format!("sm_w613_foam_{delta}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write_polymesh(&m, &plain(), &dir).unwrap();
        let back = read_polymesh_dir(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((back.n_cells, back.n_faces(), back.points.len()), (4, pm.n_faces(), pm.points.len()));
        for f in 0..pm.n_faces() {
            assert_eq!(back.face(f), pm.face(f), "face {f}");
            assert_eq!(back.owner[f], pm.owner[f], "face {f}");
        }
        let vb = pyramid_volumes(&back);
        for c in 0..4 {
            assert!((vb[c] - analytic[c]).abs() < 1e-14, "{delta} read back cell {c}");
        }
    }
}

#[test]
fn gmsh_round_trip_keeps_every_point_and_cell() {
    for delta in DELTAS {
        let m = slanted_block(delta);
        let mut out = Vec::new();
        write_msh4(&m, &GmshOptions::default(), &mut out).unwrap();
        let d = parse_msh4(&out).unwrap();
        assert_eq!(d.node_count(), 10);
        let pts: std::collections::BTreeSet<[u64; 3]> =
            d.node_blocks.iter().flat_map(|b| b.coords.iter().map(|c| c.map(f64::to_bits))).collect();
        let want: std::collections::BTreeSet<[u64; 3]> = slanted_points(delta).iter().map(|c| c.map(f64::to_bits)).collect();
        assert_eq!(pts, want, "every point comes back bit for bit");
    }
}

/// At its defaults the OpenFOAM export splits cells with a small checkMesh determinant (INT-8). For this block the split
/// is about the shape of the wedges (thin sectors), not their warp: the planar block (delta 0) and the warped ones split alike,
/// and the sub-cells' pyramid volumes add up to the block volume.
#[test]
fn openfoam_default_cell_split_does_not_depend_on_the_warp() {
    let counts: Vec<(u32, f64)> = [0.0, 0.02, 0.2]
        .iter()
        .map(|&delta| {
            let b = build_polymesh(&slanted_block(delta), &FoamOptions::new()).unwrap();
            let total: f64 = pyramid_volumes(&b.mesh).iter().sum();
            assert!((total - 4.0).abs() < 1e-12, "{delta}: {total}");
            eprintln!(
                "delta {delta}: default export has {} cells, {} faces, report {:?}",
                b.mesh.n_cells,
                b.mesh.n_faces(),
                b.report.loss.items.iter().map(|i| i.code.clone()).collect::<Vec<_>>()
            );
            (b.mesh.n_cells, total)
        })
        .collect();
    assert!(counts.iter().all(|c| c.0 == counts[0].0), "the cell count of the default export depends on the warp: {counts:?}");
}
