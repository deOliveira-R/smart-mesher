//! W6-12 TWIST, part B: the twist angle of every quad side face, and the Jacobian of every wedge and hex.
//! Not part of the suite: `run.sh` copies this file to `crates/sm-mesher/tests/it/w612twist.rs` on the cloud machine.
//!
//! Measures (definitions in `docs/design/w6/twist-criterion.md`, section A.c):
//! - `phi_opp`: the larger of the angles between the unit normals at opposite corners of the quad,
//!   `n_k = (p[k+1]-p[k]) x (p[k-1]-p[k])`; `cos(phi_opp)` is libMesh's `Quad::quality(WARP)`.
//! - `phi_all`: the largest of the six pairwise angles. The unnormalised normal of the bilinear patch is a
//!   convex combination of the four corner normals, so the patch is regular when every pairwise dot is positive.
//! - `m`: the validator's measure, distance of a vertex from the best plane over `sqrt(area)`, as `validate_geometry`.
//! - `flat`: OpenFOAM's face flatness (`meshCheck::faceFlatness`, fan about the area-weighted centre).
//! - per cell (wedge, hex): the Jacobian of the mapped element (libMesh `Prism6`, `Hex8`): exact positivity for the
//!   wedge (affine in the base, quadratic along each column), a 3x3x3 Gauss sample and the corners for the hex;
//!   the smallest corner scaled Jacobian; the smallest-over-largest Jacobian of the sample; the mapped volume
//!   (libMesh's quadrature) against `sm_mesh_api::cell_volume` (the fan rule).
//!
//! `report(label, mesh)` prints rows `W612|...`. The test `w612_twist` meshes the BEAVRS deck as the W6-11
//! harness does and reports before and after `mesh.preserve_volume`.
//!
//! Environment: `W612_DECK` (deck directory; default the 3x3 fixture), `W612_SCRIPT` (script text up to and
//! including `mesh.auto`).

use std::path::PathBuf;
use std::time::Instant;

use rayon::prelude::*;
use serde_json::json;
use sm_core::EntityId;
use sm_layer_api::MeshLayer;
use sm_mesh_api::{CellIx, CellShape, FaceIx, MeshEntityKind, MeshRead, cell_volume};
use sm_protocol::{Endpoint, Request};
use sm_quality::{CellStatus, Metric, Options, compute, validity};

use crate::beavrs_sweep::{SIZING, lines, mini};
use crate::prism::{imported, script};

type P3 = [f64; 3];

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: P3, k: f64) -> P3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: P3) -> f64 {
    dot(a, a).sqrt()
}
/// Angle between two vectors, accurate for tiny angles.
fn angle(a: P3, b: P3) -> f64 {
    norm(cross(a, b)).atan2(dot(a, b))
}

/// Measures of one quad (loop order).
#[derive(Clone, Copy, Debug)]
pub struct QuadM {
    pub phi_opp: f64,
    pub phi_all: f64,
    pub m: f64,
    pub flat: f64,
    pub emin: f64,
    pub emax: f64,
    /// |Sf . (fc - apex)| / 3 / area^1.5: the pyramid-volume difference of OpenFOAM's face centre against the vertex-mean apex.
    pub dvol: f64,
}

pub fn quad_measures(p: [P3; 4]) -> QuadM {
    let n: Vec<P3> = (0..4).map(|k| cross(sub(p[(k + 1) % 4], p[k]), sub(p[(k + 3) % 4], p[k]))).collect();
    let phi_opp = angle(n[0], n[2]).max(angle(n[1], n[3]));
    let mut phi_all: f64 = 0.0;
    for i in 0..4 {
        for j in i + 1..4 {
            phi_all = phi_all.max(angle(n[i], n[j]));
        }
    }
    // OpenFOAM face::areaAndCentre and faceFlatness.
    let avg = mul(add(add(p[0], p[1]), add(p[2], p[3])), 0.25);
    let mut sum_a = [0.0; 3];
    for k in 0..4 {
        sum_a = add(sum_a, cross(sub(p[(k + 1) % 4], p[k]), sub(avg, p[k])));
    }
    let len2 = norm(sum_a);
    let (flat, m, dvol) = if len2 > 0.0 {
        let hat = mul(sum_a, 1.0 / len2);
        let (mut san, mut sanc) = (0.0, [0.0; 3]);
        for k in 0..4 {
            let a = cross(sub(p[(k + 1) % 4], p[k]), sub(avg, p[k]));
            let an = dot(a, hat);
            san += an;
            sanc = add(sanc, mul(add(add(p[k], p[(k + 1) % 4]), avg), an));
        }
        let fc = if san > 1e-300 { mul(sanc, 1.0 / (3.0 * san)) } else { avg };
        let mut s = 0.0;
        for k in 0..4 {
            s += 0.5 * norm(cross(sub(p[(k + 1) % 4], p[k]), sub(fc, p[k])));
        }
        let area = 0.5 * len2;
        let dev = p.iter().map(|&q| dot(sub(q, avg), hat).abs()).fold(0.0, f64::max);
        let dvol = (dot(mul(sum_a, 0.5), sub(fc, avg)) / 3.0).abs() / area.powf(1.5);
        ((area / (s + 1e-150)).min(1.0), dev / area.sqrt(), dvol)
    } else {
        (1.0, 0.0, 0.0)
    };
    let e: Vec<f64> = (0..4).map(|k| norm(sub(p[(k + 1) % 4], p[k]))).collect();
    QuadM { phi_opp, phi_all, m, flat, emin: e.iter().cloned().fold(f64::MAX, f64::min), emax: e.iter().cloned().fold(0.0, f64::max), dvol }
}

/// Distance from `p` to the triangle `abc` (closest point, Ericson, Real-Time Collision Detection 5.1.5).
fn pt_tri_dist(p: P3, a: P3, b: P3, c: P3) -> f64 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return norm(ap);
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return norm(bp);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return norm(sub(p, add(a, mul(ab, d1 / (d1 - d3)))));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return norm(cp);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return norm(sub(p, add(a, mul(ac, d2 / (d2 - d6)))));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return norm(sub(p, add(b, mul(sub(c, b), w))));
    }
    let den = 1.0 / (va + vb + vc);
    norm(sub(p, add(add(a, mul(ab, vb * den)), mul(ac, vc * den))))
}

/// Largest distance from the bilinear patch of the quad (sampled on an `n x n` grid of the unit square, `n >= 2`)
/// to the four triangles of the fan about the vertex mean, and the validator's `dev` (largest distance of a vertex
/// from the plane through the vertex mean with the fan's area normal). The sampled maximum is a lower bound.
pub fn patch_fan_separation(p: [P3; 4], n: usize) -> (f64, f64) {
    let avg = mul(add(add(p[0], p[1]), add(p[2], p[3])), 0.25);
    let mut sa = [0.0; 3];
    for k in 0..4 {
        sa = add(sa, cross(sub(p[k], avg), sub(p[(k + 1) % 4], avg)));
    }
    let len = norm(sa);
    if len == 0.0 {
        return (0.0, 0.0);
    }
    let hat = mul(sa, 1.0 / len);
    let dev = p.iter().map(|&q| dot(sub(q, avg), hat).abs()).fold(0.0, f64::max);
    let mut worst: f64 = 0.0;
    for i in 0..n {
        for j in 0..n {
            let (s, t) = (i as f64 / (n - 1) as f64, j as f64 / (n - 1) as f64);
            let x = add(
                add(mul(p[0], (1.0 - s) * (1.0 - t)), mul(p[1], s * (1.0 - t))),
                add(mul(p[2], s * t), mul(p[3], (1.0 - s) * t)),
            );
            let d = (0..4).map(|k| pt_tri_dist(x, p[k], p[(k + 1) % 4], avg)).fold(f64::MAX, f64::min);
            worst = worst.max(d);
        }
    }
    (worst, dev)
}

/// Jacobian pieces of the libMesh `Prism6` map at `(xi, eta, zeta)`: `(J, |x_xi|, |x_eta|, |x_zeta|)`.
fn prism_j(x: &[P3; 6], xi: f64, eta: f64, ze: f64) -> (f64, f64, f64, f64) {
    let l = [1.0 - xi - eta, xi, eta];
    let lz = [(1.0 - ze) / 2.0, (1.0 + ze) / 2.0];
    let dl = [[-1.0, -1.0], [1.0, 0.0], [0.0, 1.0]];
    let (mut xs, mut xe, mut xz) = ([0.0; 3], [0.0; 3], [0.0; 3]);
    for j in 0..2 {
        for i in 0..3 {
            let p = x[3 * j + i];
            xs = add(xs, mul(p, dl[i][0] * lz[j]));
            xe = add(xe, mul(p, dl[i][1] * lz[j]));
            xz = add(xz, mul(p, l[i] * if j == 0 { -0.5 } else { 0.5 }));
        }
    }
    (dot(cross(xs, xe), xz), norm(xs), norm(xe), norm(xz))
}

const HEXN: [[f64; 3]; 8] = [
    [-1.0, -1.0, -1.0],
    [1.0, -1.0, -1.0],
    [1.0, 1.0, -1.0],
    [-1.0, 1.0, -1.0],
    [-1.0, -1.0, 1.0],
    [1.0, -1.0, 1.0],
    [1.0, 1.0, 1.0],
    [-1.0, 1.0, 1.0],
];

fn hex_j(x: &[P3; 8], r: [f64; 3]) -> (f64, f64, f64, f64) {
    let (mut a, mut b, mut c) = ([0.0; 3], [0.0; 3], [0.0; 3]);
    for (k, n) in HEXN.iter().enumerate() {
        let (fx, fy, fz) = ((1.0 + n[0] * r[0]) / 2.0, (1.0 + n[1] * r[1]) / 2.0, (1.0 + n[2] * r[2]) / 2.0);
        a = add(a, mul(x[k], n[0] / 2.0 * fy * fz));
        b = add(b, mul(x[k], n[1] / 2.0 * fx * fz));
        c = add(c, mul(x[k], n[2] / 2.0 * fx * fy));
    }
    (dot(cross(a, b), c), norm(a), norm(b), norm(c))
}

/// libMesh Prism6 quadrature: 4-point triangle rule times 2-point Gauss in zeta.
const W2: [f64; 4] = [1.590_206_908_719_885_8e-1, 9.097_930_912_801_141_5e-2, 1.590_206_908_719_885_8e-1, 9.097_930_912_801_141_5e-2];
const XI: [f64; 4] = [1.550_510_257_216_821_9e-1, 6.449_489_742_783_178e-1, 1.550_510_257_216_821_9e-1, 6.449_489_742_783_178e-1];
const ET: [f64; 4] = [1.785_587_282_636_164_2e-1, 7.503_111_022_260_812e-2, 6.663_902_460_147_014e-1, 2.800_199_154_990_740_7e-1];

/// Result for one cell.
#[derive(Clone, Copy, Debug)]
pub struct CellM {
    pub fold: bool,
    pub inverted: bool,
    /// Smallest over largest Jacobian of the sample (corners and Gauss points).
    pub jratio: f64,
    /// |mapped volume - fan volume| / fan volume.
    pub vol_rel: f64,
}

pub fn cell_measures(shape: CellShape, x: &[P3], fan_volume: f64) -> Option<CellM> {
    match shape {
        CellShape::Wedge => {
            let x: [P3; 6] = x.try_into().ok()?;
            let mut vol = 0.0;
            for i in 0..4 {
                for z in [-1.0 / 3f64.sqrt(), 1.0 / 3f64.sqrt()] {
                    vol += W2[i] * prism_j(&x, XI[i], ET[i], z).0;
                }
            }
            let s = if vol < 0.0 { -1.0 } else { 1.0 };
            let mut fold = false;
            let (mut jmin, mut jmax) = (f64::MAX, f64::MIN);
            for (i, (xi, eta)) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)].into_iter().enumerate() {
                let _ = i;
                let f: Vec<f64> = [-1.0, 0.0, 1.0].iter().map(|&z| s * prism_j(&x, xi, eta, z).0).collect();
                // quadratic through the three samples; minimum on [-1, 1]
                let (a, b, c) = ((f[0] + f[2]) / 2.0 - f[1], (f[2] - f[0]) / 2.0, f[1]);
                let mut m = f[0].min(f[2]);
                if a > 0.0 && b.abs() < 2.0 * a {
                    let zs = -b / (2.0 * a);
                    m = m.min(a * zs * zs + b * zs + c);
                }
                fold |= m <= 0.0;
                for z in [-1.0, 0.0, 1.0] {
                    let j = s * prism_j(&x, xi, eta, z).0;
                    jmin = jmin.min(j);
                    jmax = jmax.max(j);
                }
            }
            Some(CellM { fold, inverted: vol <= 0.0 || fan_volume <= 0.0, jratio: jmin / jmax, vol_rel: ((vol.abs() - fan_volume.abs()) / fan_volume.abs()).abs() })
        }
        CellShape::Hex => {
            let x: [P3; 8] = x.try_into().ok()?;
            let g = 1.0 / 3f64.sqrt();
            let mut vol = 0.0;
            for a in [-g, g] {
                for b in [-g, g] {
                    for c in [-g, g] {
                        vol += hex_j(&x, [a, b, c]).0;
                    }
                }
            }
            let s = if vol < 0.0 { -1.0 } else { 1.0 };
            let (mut jmin, mut jmax) = (f64::MAX, f64::MIN);
            let mut fold = false;
            let gl = (0.6f64).sqrt();
            let pts = [-gl, 0.0, gl];
            for a in pts {
                for b in pts {
                    for c in pts {
                        let j = s * hex_j(&x, [a, b, c]).0;
                        jmin = jmin.min(j);
                        jmax = jmax.max(j);
                        fold |= j <= 0.0;
                    }
                }
            }
            for n in HEXN {
                let j = s * hex_j(&x, n).0;
                jmin = jmin.min(j);
                jmax = jmax.max(j);
                fold |= j <= 0.0;
            }
            Some(CellM { fold, inverted: vol <= 0.0 || fan_volume <= 0.0, jratio: jmin / jmax, vol_rel: ((vol.abs() - fan_volume.abs()) / fan_volume.abs()).abs() })
        }
        _ => None,
    }
}

const PHI_EDGES_DEG: [f64; 7] = [1e-3, 1e-2, 1e-1, 1.0, 10.0, 25.84, 90.0];
const M_EDGES: [f64; 4] = [1e-6, 1e-5, 1e-4, 1e-3];
/// Bins of the patch-to-fan separation over `dev`: the model quad's 1/4 and the neighbourhood of it.
const SEP_EDGES: [f64; 5] = [0.2, 0.25 + 1e-3, 0.3, 0.5, 1.0];
const FLAT_EDGES: [f64; 4] = [0.9999, 0.999, 0.9, 0.8];

#[derive(Clone, Default)]
struct Worst {
    phi: f64,
    face: u32,
    owner: Option<EntityId>,
    q: Option<(f64, f64, f64, f64, f64)>, // phi_all, m, flat, emin, emax
    pts: [P3; 4],
}

#[derive(Clone, Default)]
struct FaceAgg {
    quads: usize,
    phi_hist: [usize; 8],
    theta_hist: [usize; 8],
    theta_over_hist: [usize; 8],
    max_theta_over: f64,
    max_theta: f64,
    m_hist: [usize; 5],
    flat_lt: [usize; 4],
    regular_fail: usize,
    max_phi: f64,
    max_m: f64,
    max_dvol: f64,
    /// Quads over m 1e-6: patch-to-fan separation over dev, histogram (<0.2, 0.2..0.25, 0.25..0.3, 0.3..0.5, 0.5..1, >=1), its maximum, and the largest absolute separation.
    sep_hist: [usize; 6],
    max_sep_dev: f64,
    max_sep_abs: f64,
    min_flat: f64,
    top: Vec<Worst>,
    owners_over_m: Vec<EntityId>,
    /// The six lowest face ids with a layer-edge rotation over 90 degrees (face id, printed row): deterministic whatever the thread order.
    samples: Vec<(usize, String)>,
}

impl FaceAgg {
    fn merge(mut self, o: FaceAgg) -> FaceAgg {
        self.quads += o.quads;
        for i in 0..8 {
            self.phi_hist[i] += o.phi_hist[i];
            self.theta_hist[i] += o.theta_hist[i];
            self.theta_over_hist[i] += o.theta_over_hist[i];
        }
        self.max_theta = self.max_theta.max(o.max_theta);
        self.max_theta_over = self.max_theta_over.max(o.max_theta_over);
        for i in 0..5 {
            self.m_hist[i] += o.m_hist[i];
        }
        for i in 0..4 {
            self.flat_lt[i] += o.flat_lt[i];
        }
        self.regular_fail += o.regular_fail;
        self.max_phi = self.max_phi.max(o.max_phi);
        self.max_m = self.max_m.max(o.max_m);
        self.max_dvol = self.max_dvol.max(o.max_dvol);
        for i in 0..6 {
            self.sep_hist[i] += o.sep_hist[i];
        }
        self.max_sep_dev = self.max_sep_dev.max(o.max_sep_dev);
        self.max_sep_abs = self.max_sep_abs.max(o.max_sep_abs);
        self.min_flat = if self.quads == o.quads || self.min_flat == 0.0 { o.min_flat } else { self.min_flat.min(o.min_flat) };
        self.samples.extend(o.samples);
        self.samples.sort_by_key(|x| x.0);
        self.samples.truncate(6);
        self.top.extend(o.top);
        self.top.sort_by(|a, b| b.phi.total_cmp(&a.phi).then(a.face.cmp(&b.face)));
        self.top.truncate(15);
        self.owners_over_m.extend(o.owners_over_m);
        self
    }
}

fn bin(x: f64, edges: &[f64]) -> usize {
    edges.iter().position(|&e| x < e).unwrap_or(edges.len())
}

/// Measure every quad side face of every wedge and hex of `m` and every wedge and hex cell; print rows `W612|...`.
pub fn report(label: &str, m: &dyn MeshRead) {
    let t0 = Instant::now();
    const CHUNK: usize = 1 << 15;
    let nf = m.count(MeshEntityKind::Face);
    let nc = m.count(MeshEntityKind::Cell);
    let pt = |co: &sm_mesh_api::Coords<'_>, v: usize| [co.x[v], co.y[v], co.z[v]];
    let agg = (0..nf.div_ceil(CHUNK))
        .into_par_iter()
        .map(|k| {
            let co = m.coords();
            let mut a = FaceAgg { min_flat: 1.0, ..Default::default() };
                        for f in k * CHUNK..((k + 1) * CHUNK).min(nf) {
                let fi = FaceIx::new(f);
                let l = m.face_vertices(fi);
                if l.len() != 4 {
                    continue;
                }
                let owner = m.face_left(fi);
                if !matches!(m.cell_shape(owner), CellShape::Wedge | CellShape::Hex) {
                    continue;
                }
                let p4 = [pt(&co, l[0].get()), pt(&co, l[1].get()), pt(&co, l[2].get()), pt(&co, l[3].get())];
                let q = quad_measures(p4);
                                a.quads += 1;
                let deg = q.phi_opp.to_degrees();
                a.phi_hist[bin(deg, &PHI_EDGES_DEG)] += 1;
                a.m_hist[bin(q.m, &M_EDGES)] += 1;
                for (i, &e) in FLAT_EDGES.iter().enumerate() {
                    if q.flat < e {
                        a.flat_lt[i] += 1;
                    }
                }
                if q.phi_all >= std::f64::consts::FRAC_PI_2 {
                    a.regular_fail += 1;
                }
                // Edge rotation across the layer: the two opposite edges that are not column edges of the owner cell.
                let theta = {
                    let off = if m.cell_shape(owner) == CellShape::Wedge { 3 } else { 4 };
                    let cr = m.cell_corners(owner).unwrap_or(&[]);
                    let ix = |v: sm_mesh_api::VertexIx| cr.iter().position(|c| *c == v);
                    (0..4)
                        .find(|&k| matches!((ix(l[k]), ix(l[(k + 1) % 4])), (Some(i), Some(j)) if i != j && i % off == j % off))
                        .map(|k| angle(sub(p4[(k + 2) % 4], p4[(k + 1) % 4]), sub(p4[(k + 3) % 4], p4[k])).to_degrees())
                };
                if let Some(t) = theta {
                    a.theta_hist[bin(t, &PHI_EDGES_DEG)] += 1;
                    a.max_theta = a.max_theta.max(t);
                    if q.m > 1e-6 {
                        a.theta_over_hist[bin(t, &PHI_EDGES_DEG)] += 1;
                        a.max_theta_over = a.max_theta_over.max(t);
                    }
                    if t > 90.0 && a.samples.len() < 6 {
                        let cr = m.cell_corners(owner).unwrap_or(&[]);
                        let ixs: Vec<Option<usize>> = l.iter().map(|v| cr.iter().position(|c| c == v)).collect();
                        a.samples.push((f as usize, format!("W612|{label}|theta_sample|face {f}|shape {:?}|corner indices {ixs:?}|points {:?}|phi_opp {:.4}|theta {t:.3}", m.cell_shape(owner), [pt(&co, l[0].get()), pt(&co, l[1].get()), pt(&co, l[2].get()), pt(&co, l[3].get())], deg)));
                    }
                }
                a.max_phi = a.max_phi.max(deg);
                a.max_m = a.max_m.max(q.m);
                a.max_dvol = a.max_dvol.max(q.dvol);
                a.min_flat = a.min_flat.min(q.flat);
                let ow = m.cell_class(owner).entity;
                if q.m > 1e-6 {
                    a.owners_over_m.push(ow);
                    let (sep, dev) = patch_fan_separation(p4, 9);
                    if dev > 0.0 {
                        a.sep_hist[bin(sep / dev, &SEP_EDGES)] += 1;
                        a.max_sep_dev = a.max_sep_dev.max(sep / dev);
                    }
                    a.max_sep_abs = a.max_sep_abs.max(sep);
                }
                a.top.push(Worst { phi: deg, face: f as u32, owner: Some(ow), q: Some((q.phi_all.to_degrees(), q.m, q.flat, q.emin, q.emax)), pts: p4 });
                if a.top.len() > 64 {
                    a.top.sort_by(|x, y| y.phi.total_cmp(&x.phi).then(x.face.cmp(&y.face)));
                    a.top.truncate(15);
                }
            }
            a.top.sort_by(|x, y| y.phi.total_cmp(&x.phi).then(x.face.cmp(&y.face)));
            a.top.truncate(15);
            a
        })
        .reduce(|| FaceAgg { min_flat: 1.0, ..Default::default() }, FaceAgg::merge);
    for (_, row) in &agg.samples {
        println!("{row}");
    }
    let mut over: Vec<EntityId> = agg.owners_over_m.clone();
    over.sort_unstable();
    over.dedup();
    let names = ["<1e-3", "1e-3..1e-2", "1e-2..1e-1", "1e-1..1", "1..10", "10..25.84", "25.84..90", ">=90"];
    println!("W612|{label}|quads|{}|volumes with a quad over m 1e-6: {}", agg.quads, over.len());
    println!("W612|{label}|phi_opp_deg_hist|{}", names.iter().zip(agg.phi_hist).map(|(n, c)| format!("{n}={c}")).collect::<Vec<_>>().join(" "));
    println!("W612|{label}|layer_edge_rotation_deg_hist|{} max {:.6}", names.iter().zip(agg.theta_hist).map(|(n, c)| format!("{n}={c}")).collect::<Vec<_>>().join(" "), agg.max_theta);
    println!("W612|{label}|layer_edge_rotation_deg_hist_faces_over_m_1e-6|{} max {:.6}", names.iter().zip(agg.theta_over_hist).map(|(n, c)| format!("{n}={c}")).collect::<Vec<_>>().join(" "), agg.max_theta_over);
    println!("W612|{label}|m_over_1e-6|{}|(self-check: the validator findings)", agg.m_hist[1..].iter().sum::<usize>());
    println!("W612|{label}|m_hist|{}", ["<1e-6", "1e-6..1e-5", "1e-5..1e-4", "1e-4..1e-3", ">=1e-3"].iter().zip(agg.m_hist).map(|(n, c)| format!("{n}={c}")).collect::<Vec<_>>().join(" "));
    println!(
        "W612|{label}|flatness_below|0.9999={} 0.999={} 0.9={} 0.8={}|patch_not_regular(phi_all>=90deg)={}|max_phi_opp_deg {:.6}|max_m {:.4e}|min_flat {:.9}|max |Sf.(fc-apex)|/3/area^1.5 {:.3e}",
        agg.flat_lt[0], agg.flat_lt[1], agg.flat_lt[2], agg.flat_lt[3], agg.regular_fail, agg.max_phi, agg.max_m, agg.min_flat, agg.max_dvol
    );
    println!(
        "W612|{label}|patch_fan_separation_over_dev_of_quads_over_m_1e-6|<0.2={} 0.2..0.251={} 0.251..0.3={} 0.3..0.5={} 0.5..1={} >=1={}|max {:.4}|largest absolute separation {:.4e}|(9x9 samples of the patch; a lower bound)",
        agg.sep_hist[0], agg.sep_hist[1], agg.sep_hist[2], agg.sep_hist[3], agg.sep_hist[4], agg.sep_hist[5], agg.max_sep_dev, agg.max_sep_abs
    );
    for w in &agg.top {
        let (sep, dev) = patch_fan_separation(w.pts, 41);
        println!("W612|{label}|worst_separation|face {}|{}|dev {:.4e}|patch-to-fan max {:.4e}|ratio {:.4}|(41x41 samples)", w.face, w.owner.map_or_else(|| "?".to_owned(), |o| o.to_string()), dev, sep, if dev > 0.0 { sep / dev } else { 0.0 });
        if let Some((pa, mm, fl, emin, emax)) = w.q {
            println!(
                "W612|{label}|worst|face {}|{}|phi_opp_deg {:.6}|phi_all_deg {:.6}|m {:.4e}|flat {:.9}|edge min {:.5} max {:.5}|aspect {:.1}",
                w.face,
                w.owner.map_or_else(|| "?".to_owned(), |o| o.to_string()),
                w.phi,
                pa,
                mm,
                fl,
                emin,
                emax,
                emax / emin
            );
        }
    }
    // Cells. The scaled Jacobian is sm-quality's (the one the quality profiles grade).
    let sj = compute(m, Metric::ScaledJacobian, &Options::default()).unwrap_or_default();
    let val = validity(m, &Options::default()).ok();
    #[derive(Clone)]
    struct CAgg {
        n: [usize; 2],
        fold: [usize; 2],
        inverted: [usize; 2],
        min_sj: [f64; 2],
        jratio: [f64; 2],
        vol_rel: f64,
        cells_by_group: [usize; 2],
    }
    let init = || CAgg { n: [0; 2], fold: [0; 2], inverted: [0; 2], min_sj: [f64::MAX; 2], jratio: [f64::MAX; 2], vol_rel: 0.0, cells_by_group: [0; 2] };
    let cagg = (0..nc.div_ceil(CHUNK))
        .into_par_iter()
        .map(|k| {
            let co = m.coords();
            let mut a = init();
            for c in k * CHUNK..((k + 1) * CHUNK).min(nc) {
                let ci = CellIx::new(c);
                let shape = m.cell_shape(ci);
                if !matches!(shape, CellShape::Wedge | CellShape::Hex) {
                    continue;
                }
                let Some(cr) = m.cell_corners(ci) else { continue };
                let x: Vec<P3> = cr.iter().map(|v| pt(&co, v.get())).collect();
                let Some(r) = cell_measures(shape, &x, cell_volume(m, ci)) else { continue };
                let g = usize::from(over.binary_search(&m.cell_class(ci).entity).is_ok());
                a.n[g] += 1;
                a.fold[g] += usize::from(r.fold);
                a.inverted[g] += usize::from(r.inverted);
                if let Some(&v) = sj.get(c).filter(|v| v.is_finite()) {
                    a.min_sj[g] = a.min_sj[g].min(v);
                }
                a.jratio[g] = a.jratio[g].min(r.jratio);
                a.vol_rel = a.vol_rel.max(r.vol_rel);
            }
            a
        })
        .reduce(init, |mut a, b| {
            for g in 0..2 {
                a.n[g] += b.n[g];
                a.fold[g] += b.fold[g];
                a.inverted[g] += b.inverted[g];
                a.min_sj[g] = a.min_sj[g].min(b.min_sj[g]);
                a.jratio[g] = a.jratio[g].min(b.jratio[g]);
                a.cells_by_group[g] += b.cells_by_group[g];
            }
            a.vol_rel = a.vol_rel.max(b.vol_rel);
            a
        });
    for (g, name) in ["other volumes", "volumes with a quad over m 1e-6"].iter().enumerate() {
        println!(
            "W612|{label}|cells|{name}|cells {}|folded (J<=0 somewhere) {}|volume<=0 {}|min scaled Jacobian (sm-quality) {:.6}|min J ratio (sample) {:.6}",
            cagg.n[g], cagg.fold[g], cagg.inverted[g], cagg.min_sj[g], cagg.jratio[g]
        );
    }
    if let Some(v) = &val {
        println!("W612|{label}|sm_quality_validity|valid {}|degenerate {}|inverted {}", v.n_valid, v.n_degenerate, v.n_inverted);
        let _ = CellStatus::Valid;
    }
    println!("W612|{label}|mapped_vs_fan_volume|max relative difference over all wedge and hex cells {:.3e}|{:.1}s", cagg.vol_rel, t0.elapsed().as_secs_f64());
}

fn stamp(what: &str, t0: Instant) {
    println!("W612|stage|{what}|{:.1}", t0.elapsed().as_secs_f64());
}

const CYL: &str = "let cyl = all faces - all faces\nfor f in all faces {\n  let fm = model.measure(entity: f)\n  let fdx = fm.bbox.hi[0] - fm.bbox.lo[0]\n  let fdy = fm.bbox.hi[1] - fm.bbox.lo[1]\n  let fdz = fm.bbox.hi[2] - fm.bbox.lo[2]\n  if fdz > 0.5 and fm.area > ((fdx * fdx + fdy * fdy) ** 0.5) * fdz * 1.000001 {\n    set cyl = cyl | f\n  }\n}\n";

#[test]
#[ignore]
fn w612_twist() {
    let t0 = Instant::now();
    let deck = std::env::var("W612_DECK").map(PathBuf::from).unwrap_or_else(|_| mini());
    let layers = if std::env::var("W612_LEVEL").is_ok() { "mesh.default_layers(mode: \"level\")\n" } else { "" };
    let body = match std::env::var("W612_SCRIPT") {
        Ok(p) => format!("{layers}{}", std::fs::read_to_string(p).expect("script")),
        Err(_) => format!("{layers}{SIZING}let au = mesh.auto(strategy: \"prism\")\n"),
    };
    let mut s = imported(&deck);
    let v = script(
        &mut s,
        &format!("{body}let pl = mesh.plan(targets: all volumes)\nlet m = mesh.run(targets: all volumes)\nprint \"mesh\", m.mesh[0]\n{CYL}for f in cyl {{\n  print \"cyl\", f\n}}\n"),
    );
    let out = v["output"].as_str().unwrap_or_default().to_owned();
    let id: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().unwrap_or_else(|_| panic!("mesh id"));
    let cyl: Vec<String> = lines(&out, "cyl").map(str::to_owned).collect();
    stamp("mesh.run", t0);
    {
        let st = s.workspace().state();
        let m = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
        report("before_move", m);
    }
    s.call(Request::Apply { op: "mesh.preserve_volume".into(), params: json!({"mesh": id.to_string(), "surfaces": cyl}), version: None })
        .unwrap_or_else(|e| panic!("preserve: {e} {}", e.data));
    stamp("preserve_volume", t0);
    let st = s.workspace().state();
    let m = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
    report("after_move", m);
    stamp("done", t0);
}

#[cfg(test)]
mod model_tests {
    use super::*;

    /// z = k x y on [-a,a] x [-b,b]: the opposite-corner angle is 2 atan(k sqrt(a^2+b^2)); for a = b the
    /// flatness is 1 / sqrt(1 + eps^2) with eps = k a^2.
    #[test]
    fn pure_twist_quad_has_the_analytic_angle_and_flatness() {
        for (a, b, k) in [(1.0, 1.0, 0.3), (1.0, 40.0, 0.004), (0.01, 5.0, 0.2)] {
            let z = k * a * b;
            let q = quad_measures([[a, -b, -z], [-a, -b, z], [-a, b, -z], [a, b, z]]);
            let phi = 2.0 * (k * (a * a + b * b).sqrt()).atan();
            assert!((q.phi_opp - phi).abs() < 1e-12, "{} {}", q.phi_opp, phi);
        }
        let (a, k) = (1.0, 0.25);
        let q = quad_measures([[a, -a, -k], [-a, -a, k], [-a, a, -k], [a, a, k]]);
        assert!((q.flat - 1.0 / (1.0 + k * k).sqrt()).abs() < 1e-12, "{}", q.flat);
    }

    /// The fan rule and the mapped Prism6 volume agree to rounding for a prism with warped sides.
    /// z = k x y on a square base: the patch-to-fan separation is dev/4 (model.py section 6).
    #[test]
    fn model_quad_separation_is_a_quarter_of_dev() {
        let k = 1e-3;
        let q = [[-1.0, -1.0, k], [1.0, -1.0, -k], [1.0, 1.0, k], [-1.0, 1.0, -k]];
        let (sep, dev) = patch_fan_separation(q, 41);
        assert!((dev - k).abs() < 1e-12, "dev {dev}");
        assert!((sep / dev - 0.25).abs() < 1e-3, "ratio {}", sep / dev);
    }

    #[test]
    fn prism_mapped_volume_equals_the_fan_volume() {
        let x = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.05, -0.1, 1.0], [1.2, 0.07, 1.0], [-0.1, 0.9, 1.0]];
        // fan volume by the divergence theorem about the first vertex
        let apex = |p: &[P3]| mul(p.iter().fold([0.0; 3], |s, &q| add(s, q)), 1.0 / p.len() as f64);
        let mut v = 0.0;
        let faces: [&[usize]; 5] = [&[0, 2, 1], &[3, 4, 5], &[0, 1, 4, 3], &[1, 2, 5, 4], &[2, 0, 3, 5]];
        for f in faces {
            let p: Vec<P3> = f.iter().map(|&i| x[i]).collect();
            let ap = apex(&p);
            let mut a = [0.0; 3];
            for k in 0..p.len() {
                a = add(a, mul(cross(sub(p[k], ap), sub(p[(k + 1) % p.len()], ap)), 0.5));
            }
            v += dot(a, sub(ap, x[0])) / 3.0;
        }
        let r = cell_measures(CellShape::Wedge, &x, v.abs()).unwrap();
        assert!(r.vol_rel < 1e-13, "{}", r.vol_rel);
        assert!(!r.fold);
    }
}
