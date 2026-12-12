//! H5-MODIFY (3): `refine_local` output is byte-identical on a 100k-cell case. The digest was
//! recorded before the per-leaf buffers became inline and is pinned here.

use sm_mesh::MeshBuilder;
use sm_mesh_api::reference::hex_block_with_edges;
use sm_mesh_api::{CellIx, MeshRead, SerialAlloc};
use sm_modify::{LocalOptions, refine_local};

struct Fnv(u64);

impl Fnv {
    fn put(&mut self, x: u64) {
        for b in x.to_le_bytes() {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

/// Digest of the geometry, the face loops of every cell and the two parent maps.
fn digest(m: &dyn MeshRead, coarse_of: &[CellIx], face_map: &[u32]) -> u64 {
    let mut h = Fnv(0xcbf2_9ce4_8422_2325);
    let c = m.coords();
    for v in 0..c.len() {
        for x in [c.x[v], c.y[v], c.z[v]] {
            h.put(x.to_bits());
        }
    }
    for ci in 0..m.cell_count() {
        h.put(0xffff_ffff);
        for sf in m.cell_faces(CellIx::new(ci)) {
            h.put(u64::from(sf.side() as u8));
            for v in m.face_vertices(sf.face()) {
                h.put(u64::from(v.0));
            }
            h.put(0xffff_fffe);
        }
    }
    for q in coarse_of {
        h.put(q.get() as u64);
    }
    for &f in face_map {
        h.put(u64::from(f));
    }
    h.0
}

#[test]
fn refine_local_is_byte_identical_on_100k_cells() {
    let n = 47u32;
    let src = hex_block_with_edges([n; 3], [1.0; 3], &mut SerialAlloc::new()).expect("block");
    assert_eq!(src.cell_count(), 103_823);
    let sel: Vec<bool> = (0..src.cell_count()).map(|c| c % 97 == 0).collect();
    let r = refine_local(
        &src,
        None,
        &LocalOptions { selected: &sel, levels: 1, balance: true, project: false },
        MeshBuilder::new(),
        &mut SerialAlloc::new(),
    )
    .expect("refine");
    let d = digest(&r.finished.mesh, &r.coarse_of, &r.face_map);
    assert_eq!(r.finished.mesh.cell_count(), 111_320);
    assert_eq!(d, 0xe6fb_1f40_d562_a7e3, "digest {d:#018x}");
}
