//! `.smsh` 1.2 `sweep_directions` (ruling E5): the op's direction table travels into the header.

use crate::common;

use sm_mesh::MeshBuilder;
use sm_mesh_api::reference::hex_block;
use sm_mesh_api::{MeshRead, SerialAlloc};
use sm_meshio::{MeshioError, SmshFile, SmshWriter};
use sm_poly::{QuadKind, Quadrature, SweepOrder, sweep_tagged_mesh};

fn op(directions: Option<Vec<[f64; 3]>>, quadrature: Option<Quadrature>) -> SweepOrder {
    SweepOrder { mesh: common::id(sm_core::EntityKind::Mesh, 1), directions, quadrature, graze_tol: None }
}

fn tagged(table: &sm_poly::SweepDirectionTable) -> sm_mesh::Mesh {
    let src = hex_block([3, 2, 2], [1.0; 3], &mut SerialAlloc::new()).unwrap();
    let (fin, sweeps) = sweep_tagged_mesh(&src, &table.directions, 1e-12, MeshBuilder::new(), &mut SerialAlloc::new()).unwrap();
    // The table equals what the sweep itself used, bit for bit.
    for (s, d) in sweeps.iter().zip(&table.directions) {
        assert_eq!(s.direction.map(f64::to_bits), d.map(f64::to_bits));
    }
    fin.mesh
}

#[test]
fn explicit_directions_round_trip_bit_exact_as_1_2() {
    let raw = vec![[1.0, 1.0, 1.0], [-1.0, 0.5, 0.25], [0.0, 0.0, -3.0]];
    let table = op(Some(raw.clone()), None).direction_table().unwrap();
    assert_eq!(table.quadrature, None);
    // Analytic: unit length and the same ray as the input.
    for (u, r) in table.directions.iter().zip(&raw) {
        let n = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt();
        assert!((u.iter().map(|x| x * x).sum::<f64>() - 1.0).abs() < 1e-15);
        for i in 0..3 {
            assert!((u[i] - r[i] / n).abs() < 1e-15);
        }
    }
    let m = tagged(&table);
    let bytes = SmshWriter::new(&m).sweep_directions(table.directions.clone(), None).to_bytes().unwrap();
    let f = SmshFile::parse(&bytes).unwrap();
    f.verify_checksums().unwrap();
    assert_eq!((f.header().version.major, f.header().version.minor), (1, 2));
    let sd = f.header().sweep_directions.as_ref().unwrap();
    assert_eq!(sd.quadrature, None);
    for (a, b) in sd.directions.iter().zip(&table.directions) {
        assert_eq!(a.map(f64::to_bits), b.map(f64::to_bits));
    }
    f.decode().unwrap();
    // Deterministic bytes.
    assert_eq!(bytes, SmshWriter::new(&m).sweep_directions(table.directions.clone(), None).to_bytes().unwrap());
}

#[test]
fn quadrature_name_and_table_order_travel() {
    let q = Quadrature { kind: QuadKind::LevelSymmetric, order: 4 };
    let table = op(None, Some(q)).direction_table().unwrap();
    assert_eq!(table.quadrature.as_deref(), Some("level_symmetric_4"));
    assert_eq!(table.directions.len(), 24);
    // S4 has 3 directions per octant: k = 0..3 is (+,+,+), k = 3..6 is (-,+,+).
    assert!(table.directions[0].iter().all(|&c| c > 0.0));
    assert!(table.directions[2].iter().all(|&c| c > 0.0));
    assert!(table.directions[3][0] < 0.0 && table.directions[3][1] > 0.0 && table.directions[3][2] > 0.0);
    let m = tagged(&table);
    let bytes = SmshWriter::new(&m).sweep_directions(table.directions.clone(), table.quadrature.clone()).to_bytes().unwrap();
    let f = SmshFile::parse(&bytes).unwrap();
    let sd = f.header().sweep_directions.as_ref().unwrap();
    assert_eq!(sd.quadrature.as_deref(), Some("level_symmetric_4"));
    assert_eq!(sd.directions, table.directions);
    // Raw header text carries the field (compact JSON).
    let hl = u64::from_le_bytes(bytes[8..16].try_into().unwrap()) as usize;
    let text = std::str::from_utf8(&bytes[16..16 + hl]).unwrap();
    assert!(text.contains("\"sweep_directions\":{\"directions\":[["), "{text}");
    assert!(text.contains("\"quadrature\":\"level_symmetric_4\""));
}

#[test]
fn files_without_directions_keep_version_1_1() {
    let table = op(Some(vec![[1.0, 0.0, 0.0]]), None).direction_table().unwrap();
    let m = tagged(&table);
    // Sweep tags present but no directions given: byte-identical to the 1.1 writer's output
    // (no field, minor 1).
    let bytes = SmshWriter::new(&m).to_bytes().unwrap();
    let f = SmshFile::parse(&bytes).unwrap();
    assert_eq!(f.header().version.minor, 1);
    assert!(f.header().sweep_directions.is_none());
    let hl = u64::from_le_bytes(bytes[8..16].try_into().unwrap()) as usize;
    assert!(!std::str::from_utf8(&bytes[16..16 + hl]).unwrap().contains("sweep_directions"));
}

#[test]
fn a_1_1_reader_ignores_the_field() {
    // A 1.1 reader looks up only the fields it knows (SMSH_FORMAT.md section 2: unknown fields are
    // ignored), modelled here as lookups in the raw JSON.
    let table = op(None, Some(Quadrature { kind: QuadKind::LevelSymmetric, order: 2 })).direction_table().unwrap();
    let m = tagged(&table);
    let with = SmshWriter::new(&m).sweep_directions(table.directions.clone(), table.quadrature.clone()).to_bytes().unwrap();
    let without = SmshWriter::new(&m).to_bytes().unwrap();
    let parse = |b: &[u8]| {
        let hl = u64::from_le_bytes(b[8..16].try_into().unwrap()) as usize;
        serde_json::from_slice::<serde_json::Value>(&b[16..16 + hl]).unwrap()
    };
    let (a, b) = (parse(&with), parse(&without));
    assert_eq!(a["format"], "smsh");
    assert_eq!((a["version"]["minor"].as_u64(), b["version"]["minor"].as_u64()), (Some(2), Some(1)));
    assert_eq!(a["tags"].as_array().unwrap().len(), 3 * 8);
    // Every field a 1.1 reader knows is identical; the arrays (names, shapes, crcs) too.
    for key in ["format", "endian", "mesh", "sets", "tags", "geometry_cache", "decks", "element_types"] {
        assert_eq!(a[key], b[key], "{key}");
    }
    let arr =
        |h: &serde_json::Value| h["arrays"].as_array().unwrap().iter().map(|x| (x["name"].clone(), x["crc32"].clone())).collect::<Vec<_>>();
    assert_eq!(arr(&a), arr(&b));
    assert!(a.get("sweep_directions").is_some() && b.get("sweep_directions").is_none());
    // And this reader decodes the 1.2 file to the same mesh as the 1.1 file.
    let (da, db) = (SmshFile::parse(&with).unwrap().decode().unwrap(), SmshFile::parse(&without).unwrap().decode().unwrap());
    assert_eq!(da.tags, db.tags);
    assert_eq!(da.x, db.x);
}

#[test]
fn inconsistent_directions_are_refused() {
    let table = op(Some(vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]), None).direction_table().unwrap();
    let m = tagged(&table);
    let w = |d: Vec<[f64; 3]>| SmshWriter::new(&m).sweep_directions(d, None).to_bytes();
    assert!(matches!(w(table.directions[..1].to_vec()), Err(MeshioError::Inconsistent(_))), "count mismatch");
    assert!(matches!(w(vec![[2.0, 0.0, 0.0], [0.0, 1.0, 0.0]]), Err(MeshioError::Inconsistent(_))), "not unit");
    assert!(matches!(w(vec![[f64::NAN, 0.0, 0.0], [0.0, 1.0, 0.0]]), Err(MeshioError::Inconsistent(_))), "NaN");
    // No sweep tags at all.
    let plain = hex_block([2, 1, 1], [1.0; 3], &mut SerialAlloc::new()).unwrap();
    let e = SmshWriter::new(&plain).sweep_directions(table.directions.clone(), None).to_bytes();
    assert!(matches!(e, Err(MeshioError::Inconsistent(_))));
    assert_eq!(plain.cell_count(), 2);
}

#[test]
fn direction_table_refuses_bad_parameters() {
    assert!(op(None, None).direction_table().is_err());
    assert!(op(Some(vec![[0.0; 3]]), None).direction_table().is_err());
    assert!(op(None, Some(Quadrature { kind: QuadKind::LevelSymmetric, order: 5 })).direction_table().is_err());
}
