//! W6-16 RUST: PROTOTYPE of the flight-line rule (`flight2x` of `w615-flight/flight.py`, with the boundary case of
//! `w616-bound.md` section 2). A test-tree module: never part of a crate. It is a literal port; names follow the Python.
//!
//! FLOAT (what a tracker holds as f64): vertices, apex (vertex mean, the same operations as `sm-rt` `core.rs` `derive`),
//! positions, directions, `o2 = fl(o + dir)`, `flight_t`, track lengths.
//! EXACT: the edge signs (`sm_math::orient3d` of the line pair and the edge, as `core.rs`), the crossing parameters and
//! their order, and `fl(s)` (correctly rounded, as Python's `float(Fraction)`).
//! PERTURBATION (replaces the Python's numeric `2^-400 * pert(v)`): the same displacement with `eps` SYMBOLIC: every
//! quantity is a polynomial in `eps` with exact coefficients and its sign is that of the first non-zero coefficient.
//! It is NOT the simulation of simplicity of today's tracker: on exact zeros of an edge sign the two may differ.
//! PARAMETERS behind a filter: double-double value with an error bound; exact expansions only when the bound cannot
//! decide the order, the sign or the rounding.

use sm_core::Point3;
use sm_math::exact::{Expansion, two_diff, two_product, two_sum};
use sm_math::{Sign, orient3d};
use sm_mesh_api::{CellIx, FaceIx, MeshRead};
use std::cmp::Ordering;

pub const NONE: u32 = u32::MAX;
pub const TOL: f64 = 1e-6; // tol.linear: enumerates `locate` candidates only
const PLANARITY_TOL: f64 = 1e-9;

pub type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}
fn p3(a: V3) -> Point3 {
    Point3::new(a[0], a[1], a[2])
}

// ---- double-double with error bound -------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct Dd {
    hi: f64,
    lo: f64,
}

impl Dd {
    fn diff(a: f64, b: f64) -> Dd {
        let (x, y) = two_diff(a, b);
        Dd { hi: x, lo: y }
    }
    fn mul(self, o: Dd) -> Dd {
        let (p, e) = two_product(self.hi, o.hi);
        let e = e + (self.hi * o.lo + self.lo * o.hi);
        let (h, l) = two_sum(p, e);
        Dd { hi: h, lo: l }
    }
    fn add(self, o: Dd) -> Dd {
        let (s, e) = two_sum(self.hi, o.hi);
        let (t, f) = two_sum(self.lo, o.lo);
        let (s, e) = two_sum(s, e + t);
        let (h, l) = two_sum(s, e + f);
        Dd { hi: h, lo: l }
    }
    fn neg(self) -> Dd {
        Dd { hi: -self.hi, lo: -self.lo }
    }
    fn sub(self, o: Dd) -> Dd {
        self.add(o.neg())
    }
}

/// Relative error bound of a double-double sum of products, times the sum of the absolute terms.
const DD_ERR: f64 = 3.2e-30; // 2^-98

// ---- polynomials in eps --------------------------------------------------------------------------------------------

/// Coefficients of `eps^0 ..= eps^5`.
#[derive(Clone, Debug, Default)]
struct Poly([Expansion; 6]);

impl Poly {
    fn constant(e: Expansion) -> Poly {
        let mut p = Poly::default();
        p.0[0] = e;
        p
    }
    /// `a + eps b`
    fn lin(a: Expansion, b: f64) -> Poly {
        let mut p = Poly::default();
        p.0[0] = a;
        p.0[1] = Expansion::from_f64(b);
        p
    }
    fn add(&self, o: &Poly) -> Poly {
        Poly(core::array::from_fn(|k| self.0[k].add(&o.0[k])))
    }
    fn sub(&self, o: &Poly) -> Poly {
        Poly(core::array::from_fn(|k| self.0[k].sub(&o.0[k])))
    }
    fn mul(&self, o: &Poly) -> Poly {
        let mut r = Poly::default();
        for i in 0..6 {
            if self.0[i].is_zero() {
                continue;
            }
            for j in 0..6 - i {
                if o.0[j].is_zero() {
                    continue;
                }
                r.0[i + j] = r.0[i + j].add(&self.0[i].mul(&o.0[j]).compress());
            }
        }
        r
    }
    /// (order, sign) of the lowest non-zero coefficient; `None` for the zero polynomial.
    fn lead(&self) -> Option<(usize, i32)> {
        self.0.iter().enumerate().find(|(_, c)| !c.is_zero()).map(|(k, c)| (k, sgn(c.sign())))
    }
    fn sign(&self) -> i32 {
        self.lead().map_or(0, |x| x.1)
    }
}

fn sgn(s: Sign) -> i32 {
    match s {
        Sign::Negative => -1,
        Sign::Positive => 1,
        Sign::Zero => 0,
    }
}

fn det3<T>(x: &[T; 3], y: &[T; 3], z: &[T; 3], mul: impl Fn(&T, &T) -> T, add: impl Fn(&T, &T) -> T, sub: impl Fn(&T, &T) -> T) -> T {
    let c0 = sub(&mul(&y[1], &z[2]), &mul(&y[2], &z[1]));
    let c1 = sub(&mul(&y[2], &z[0]), &mul(&y[0], &z[2]));
    let c2 = sub(&mul(&y[0], &z[1]), &mul(&y[1], &z[0]));
    add(&add(&mul(&x[0], &c0), &mul(&x[1], &c1)), &mul(&x[2], &c2))
}

fn edet(x: &[Expansion; 3], y: &[Expansion; 3], z: &[Expansion; 3]) -> Expansion {
    det3(x, y, z, |a, b| a.mul(b).compress(), |a, b| a.add(b), |a, b| a.sub(b))
}

// ---- the line -----------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct Line {
    pub o: V3,
    pub d: V3,
    pub o2: V3,
    pub uf: V3,
    pub un: f64,
}

impl Line {
    pub fn new(o: V3, d: V3) -> Line {
        let o2 = add(o, d);
        let uf = sub(o2, o);
        Line { o, d, o2, uf, un: norm(uf) }
    }
    fn dex(&self) -> [Expansion; 3] {
        core::array::from_fn(|k| Expansion::from_diff(self.o2[k], self.o[k]))
    }
    /// `pos = fl(o + t uf)`: the only way a position is written while a line is held.
    pub fn pos_at(&self, t: f64) -> V3 {
        [self.o[0] + t * self.uf[0], self.o[1] + t * self.uf[1], self.o[2] + t * self.uf[2]]
    }
}

// ---- events -------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// Plane intersection `n.(A - o) / (n.dex)`.
    Plane,
    /// Line parallel to the triangle: the projected centroid.
    Centroid,
    /// Line IN the triangle: the crossing on the perturbed surface.
    Eps,
}

#[derive(Clone, Copy, Debug)]
pub struct Ev {
    /// Filtered value of `s`: `hi + lo` within `err`; `err` infinite for `Kind::Eps`.
    hi: f64,
    lo: f64,
    err: f64,
    kind: Kind,
    pub f: u32,
    pub j: u32,
    pub out: bool,
}

/// What the walk counted (not part of the rule).
#[derive(Clone, Copy, Debug, Default)]
pub struct Counters {
    pub steps: u64,
    pub fresh: u64,
    pub relocate: u64,
    pub enter: u64,
    pub miss: u64,
    /// Edge signs evaluated; of them exact zeros resolved by the perturbation.
    pub edge: u64,
    pub edge_zero: u64,
    /// Crossing parameters computed; of them: order or sign decided by exact arithmetic, `fl(s)` rounded by exact
    /// arithmetic, parameters of a parallel triangle or a line in a triangle (no filter).
    pub param: u64,
    pub exact_cmp: u64,
    pub exact_round: u64,
    pub degenerate_param: u64,
}

impl Counters {
    pub fn merge(&mut self, o: &Counters) {
        self.steps += o.steps;
        self.fresh += o.fresh;
        self.relocate += o.relocate;
        self.enter += o.enter;
        self.miss += o.miss;
        self.edge += o.edge;
        self.edge_zero += o.edge_zero;
        self.param += o.param;
        self.exact_cmp += o.exact_cmp;
        self.exact_round += o.exact_round;
        self.degenerate_param += o.degenerate_param;
    }
}

/// Reused buffers: after warm-up the filtered path of a step allocates nothing.
#[derive(Default)]
pub struct Scratch {
    ev: Vec<Ev>,
    ev2: Vec<Ev>,
    cells: Vec<u32>,
    faces: Vec<u32>,
    stack: Vec<u32>,
    pub count: Counters,
}

// ---- state --------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct State {
    pub cell: u32,
    pub pos: V3,
    pub dir: V3,
    pub entry: u32,
    /// flight_valid, flight_o, flight_dir, flight_t, entered_tri (face, triangle)
    pub fv: bool,
    pub fo: V3,
    pub fdir: V3,
    pub ft: f64,
    pub etri: Option<(u32, u32)>,
}

impl State {
    pub fn new(cell: u32, pos: V3, dir: V3) -> State {
        State { cell, pos, dir, entry: NONE, fv: false, fo: [0.0; 3], fdir: [0.0; 3], ft: 0.0, etri: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Limit,
    /// A limit reached while travelling outside the mesh.
    LimitOut,
    Face,
    Boundary,
    /// Travel outside the mesh, into it.
    Enter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    NoExit,
    Sense,
    Parity,
    EntryEventMissing,
    Candidates,
    Perturbation,
}

// ---- mesh ---------------------------------------------------------------------------------------------------------

struct Node {
    lo: V3,
    hi: V3,
    /// leaf: `start..start+n` of `order`; inner (`n == 0`): children `start`, `start + 1`
    start: u32,
    n: u32,
}

pub struct Proto {
    pos: Vec<V3>,
    fv_off: Vec<u32>,
    fv: Vec<u32>,
    pub left: Vec<u32>,
    pub right: Vec<u32>,
    pub apex: Vec<V3>,
    pub nrm: Vec<V3>,
    pub planar: Vec<bool>,
    c_off: Vec<u32>,
    c_face: Vec<u32>,
    /// perturbation direction of vertex `v` (id `v`) and of the apex of face `f` (id `nv + f`)
    pert: Vec<V3>,
    pub any_nonplanar: bool,
    /// box tree over all faces (point queries) and over the boundary faces (line queries)
    tree: Vec<Node>,
    order: Vec<u32>,
    btree: Vec<Node>,
    border: Vec<u32>,
}

/// Seeded perturbation directions for a mesh that does not come from the Python harness: integers in `+-[1, 2^20]` from
/// SplitMix64 of the id (depends on the id only).
pub fn seeded_pert(id: u64) -> V3 {
    let mut r = sm_testkit::surf3::SplitMix64(0x0616_F11E_u64.wrapping_add(id.wrapping_mul(1_000_003)));
    core::array::from_fn(|_| {
        let x = r.next_u64();
        let m = (x % (1 << 20) + 1) as f64;
        if x & (1 << 40) != 0 { m } else { -m }
    })
}

impl Proto {
    pub fn from_mesh(m: &dyn MeshRead) -> Proto {
        let co = m.coords();
        let nv = m.vertex_count();
        let pos: Vec<V3> = (0..nv).map(|v| [co.x[v], co.y[v], co.z[v]]).collect();
        let faces: Vec<(Vec<u32>, u32, u32)> = (0..m.face_count())
            .map(|f| {
                let f = FaceIx::new(f);
                (
                    m.face_vertices(f).iter().map(|v| v.get() as u32).collect(),
                    m.face_left(f).get() as u32,
                    m.face_right(f).map_or(NONE, |c| c.get() as u32),
                )
            })
            .collect();
        let cells: Vec<Vec<u32>> = (0..m.cell_count())
            .map(|c| m.cell_faces(CellIx::new(c)).iter().map(|s| s.face().get() as u32).collect())
            .collect();
        let pert = (0..nv + faces.len()).map(|i| seeded_pert(i as u64)).collect();
        Proto::from_tables(pos, &faces, &cells, pert)
    }

    /// `faces`: (loop, left cell, right cell or `NONE`), the loop normal pointing from left to right.
    pub fn from_tables(pos: Vec<V3>, faces: &[(Vec<u32>, u32, u32)], cells: &[Vec<u32>], pert: Vec<V3>) -> Proto {
        let nf = faces.len();
        let mut p = Proto {
            pos,
            fv_off: vec![0],
            fv: Vec::new(),
            left: Vec::with_capacity(nf),
            right: Vec::with_capacity(nf),
            apex: Vec::with_capacity(nf),
            nrm: Vec::with_capacity(nf),
            planar: Vec::with_capacity(nf),
            c_off: vec![0],
            c_face: Vec::new(),
            pert,
            any_nonplanar: false,
            tree: Vec::new(),
            order: Vec::new(),
            btree: Vec::new(),
            border: Vec::new(),
        };
        let mut boxes: Vec<(V3, V3)> = Vec::with_capacity(nf);
        for (l, left, right) in faces {
            p.fv.extend_from_slice(l);
            p.fv_off.push(p.fv.len() as u32);
            p.left.push(*left);
            p.right.push(*right);
            // `core.rs` `derive`, operation for operation
            let n = l.len();
            let mut s = [0.0; 3];
            let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
            for &v in l {
                let q = p.pos[v as usize];
                s = add(s, q);
                for k in 0..3 {
                    lo[k] = lo[k].min(q[k]);
                    hi[k] = hi[k].max(q[k]);
                }
            }
            let apex = scale(s, 1.0 / n as f64);
            let mut a = [0.0; 3];
            for i in 0..n {
                let (q, r) = (p.pos[l[i] as usize], p.pos[l[(i + 1) % n] as usize]);
                a = add(a, scale(cross(sub(q, apex), sub(r, apex)), 0.5));
            }
            let len = norm(a);
            let nrm = scale(a, 1.0 / len);
            let d = dot(nrm, apex);
            let diam = norm(sub(hi, lo));
            let dev = l.iter().map(|&v| (dot(nrm, p.pos[v as usize]) - d).abs()).fold(0.0, f64::max);
            let planar = n == 3 || dev <= PLANARITY_TOL * diam;
            p.apex.push(apex);
            p.nrm.push(nrm);
            p.planar.push(planar);
            p.any_nonplanar |= !planar;
            let pad = 2.0 * TOL;
            boxes.push((sub(lo, [pad; 3]), add(hi, [pad; 3])));
        }
        for c in cells {
            p.c_face.extend_from_slice(c);
            p.c_off.push(p.c_face.len() as u32);
        }
        let all: Vec<u32> = (0..nf as u32).collect();
        let bnd: Vec<u32> = (0..nf as u32).filter(|&f| p.right[f as usize] == NONE).collect();
        (p.tree, p.order) = build_tree(&boxes, all);
        (p.btree, p.border) = build_tree(&boxes, bnd);
        p
    }

    pub fn n_cells(&self) -> usize {
        self.c_off.len() - 1
    }
    fn verts(&self, f: u32) -> &[u32] {
        &self.fv[self.fv_off[f as usize] as usize..self.fv_off[f as usize + 1] as usize]
    }
    fn cell_faces(&self, c: u32) -> &[u32] {
        &self.c_face[self.c_off[c as usize] as usize..self.c_off[c as usize + 1] as usize]
    }
    /// Ids and corners of fan triangle `j` of face `f` (`core.rs` `tri`).
    fn tri(&self, f: u32, j: u32) -> ([usize; 3], [V3; 3]) {
        let l = self.verts(f);
        let n = l.len();
        if n == 3 {
            let ids = [l[0] as usize, l[1] as usize, l[2] as usize];
            return (ids, ids.map(|v| self.pos[v]));
        }
        let (a, b) = (l[j as usize] as usize, l[(j as usize + 1) % n] as usize);
        ([a, b, self.pos.len() + f as usize], [self.pos[a], self.pos[b], self.apex[f as usize]])
    }

    // ---- exact edge signs ------------------------------------------------------------------------------------------

    /// Sign of `dex . ((a - o) x (b - o))` (the Python `es`), antisymmetric in (a, b); an exact zero is resolved by the
    /// perturbation of the two vertices.
    #[inline]
    fn es(&self, line: &Line, ia: usize, pa: V3, ib: usize, pb: V3, sc: &mut Scratch) -> Result<i32, Lost> {
        sc.count.edge += 1;
        let (lo, hi, flip) = if ia < ib { ((ia, pa), (ib, pb), 1) } else { ((ib, pb), (ia, pa), -1) };
        // orient3d(o, o2, a, b) = -dex.((a-o) x (b-o)) (core.rs: `along` is `ring < 0`)
        let s = -sgn(orient3d(p3(line.o), p3(line.o2), p3(lo.1), p3(hi.1)));
        if s != 0 {
            return Ok(s * flip);
        }
        sc.count.edge_zero += 1;
        let d = line.dex();
        let x: [Expansion; 3] = core::array::from_fn(|k| Expansion::from_diff(lo.1[k], line.o[k]));
        let y: [Expansion; 3] = core::array::from_fn(|k| Expansion::from_diff(hi.1[k], line.o[k]));
        let wa: [Expansion; 3] = core::array::from_fn(|k| Expansion::from_f64(self.pert[lo.0][k]));
        let wb: [Expansion; 3] = core::array::from_fn(|k| Expansion::from_f64(self.pert[hi.0][k]));
        let v1 = edet(&d, &wa, &y).add(&edet(&d, &x, &wb));
        let mut v = sgn(v1.sign());
        if v == 0 {
            v = sgn(edet(&d, &wa, &wb).sign());
        }
        if v == 0 {
            return Err(Lost::Perturbation);
        }
        Ok(v * flip)
    }

    // ---- crossing parameters ---------------------------------------------------------------------------------------

    /// `s` of the plane intersection as `(N, D)` polynomials on the PERTURBED triangle (the Python `tri_s_eps`); the
    /// parameter is 0 where `D` vanishes identically.
    fn param_eps(&self, line: &Line, f: u32, j: u32) -> (Poly, Poly) {
        let (ids, pts) = self.tri(f, j);
        let w = ids.map(|i| self.pert[i]);
        // edges B - A, C - A, and A - o
        let e1: [Poly; 3] = core::array::from_fn(|k| Poly::lin(Expansion::from_diff(pts[1][k], pts[0][k]), w[1][k] - w[0][k]));
        let e2: [Poly; 3] = core::array::from_fn(|k| Poly::lin(Expansion::from_diff(pts[2][k], pts[0][k]), w[2][k] - w[0][k]));
        let ao: [Poly; 3] = core::array::from_fn(|k| Poly::lin(Expansion::from_diff(pts[0][k], line.o[k]), w[0][k]));
        let dex: [Poly; 3] = line.dex().map(Poly::constant);
        let pdet = |x: &[Poly; 3]| det3(x, &e1, &e2, |a, b| a.mul(b), |a, b| a.add(b), |a, b| a.sub(b));
        let num = pdet(&ao);
        let den = pdet(&dex);
        if den.lead().is_none() {
            return (Poly::default(), Poly::constant(Expansion::from_f64(1.0)));
        }
        (num, den)
    }

    /// The exact parameter of an event as `(N, D)`.
    fn param_exact(&self, line: &Line, e: &Ev) -> (Poly, Poly) {
        match e.kind {
            Kind::Eps => self.param_eps(line, e.f, e.j),
            Kind::Plane => {
                let (_, p) = self.tri(e.f, e.j);
                let e1: [Expansion; 3] = core::array::from_fn(|k| Expansion::from_diff(p[1][k], p[0][k]));
                let e2: [Expansion; 3] = core::array::from_fn(|k| Expansion::from_diff(p[2][k], p[0][k]));
                let ao: [Expansion; 3] = core::array::from_fn(|k| Expansion::from_diff(p[0][k], line.o[k]));
                (Poly::constant(edet(&ao, &e1, &e2)), Poly::constant(edet(&line.dex(), &e1, &e2)))
            }
            Kind::Centroid => {
                let (_, p) = self.tri(e.f, e.j);
                let d = line.dex();
                let mut num = Expansion::zero();
                let mut den = Expansion::zero();
                for k in 0..3 {
                    let c = Expansion::from_diff(p[0][k], line.o[k])
                        .add(&Expansion::from_diff(p[1][k], line.o[k]))
                        .add(&Expansion::from_diff(p[2][k], line.o[k]));
                    num = num.add(&c.mul(&d[k]));
                    den = den.add(&d[k].mul(&d[k]));
                }
                (Poly::constant(num), Poly::constant(den.scale(3.0)))
            }
        }
    }

    /// Filtered parameter of a crossed triangle. `sos`: the rule orders a triangle the line lies IN by its perturbed
    /// crossing.
    #[inline]
    fn param(&self, line: &Line, f: u32, j: u32, out: bool, sc: &mut Scratch) -> Ev {
        sc.count.param += 1;
        let (_, p) = self.tri(f, j);
        let e1: [Dd; 3] = core::array::from_fn(|k| Dd::diff(p[1][k], p[0][k]));
        let e2: [Dd; 3] = core::array::from_fn(|k| Dd::diff(p[2][k], p[0][k]));
        let mut num = Dd { hi: 0.0, lo: 0.0 };
        let mut den = Dd { hi: 0.0, lo: 0.0 };
        let (mut pn, mut pd) = (0.0f64, 0.0f64);
        for k in 0..3 {
            let (a, b) = ((k + 1) % 3, (k + 2) % 3);
            let (x, y) = (e1[a].mul(e2[b]), e1[b].mul(e2[a]));
            let n = x.sub(y);
            let an = x.hi.abs() + y.hi.abs();
            let ao = Dd::diff(p[0][k], line.o[k]);
            let dex = Dd::diff(line.o2[k], line.o[k]);
            num = num.add(n.mul(ao));
            den = den.add(n.mul(dex));
            pn += an * ao.hi.abs();
            pd += an * dex.hi.abs();
        }
        let (en, ed) = (DD_ERR * pn, DD_ERR * pd);
        if den.hi.abs() > 4.0 * ed && den.hi.abs() > 1e-200 {
            let q1 = num.hi / den.hi;
            let r = num.sub(den.mul(Dd { hi: q1, lo: 0.0 }));
            let (hi, lo) = two_sum(q1, r.hi / den.hi);
            let err = (en + hi.abs() * ed) / (den.hi.abs() - ed) * 1.5 + hi.abs() * DD_ERR;
            return Ev { hi, lo, err, kind: Kind::Plane, f, j, out };
        }
        // parallel, or too close to it for the filter
        sc.count.degenerate_param += 1;
        let mut e = Ev { hi: 0.0, lo: 0.0, err: f64::INFINITY, kind: Kind::Plane, f, j, out };
        let (num, den) = self.param_exact(line, &e);
        if den.lead().is_none() {
            // n.dex == 0: the line lies in the triangle's plane (n.(A - o) == 0) or is parallel to it
            e.kind = if num.lead().is_none() { Kind::Eps } else { Kind::Centroid };
        }
        e
    }

    /// Sign of `s` (s of the primary key).
    fn sign_s(&self, line: &Line, e: &Ev, sc: &mut Scratch) -> i32 {
        if e.hi.abs() > e.err {
            return if e.hi > 0.0 { 1 } else { -1 };
        }
        sc.count.exact_cmp += 1;
        let (n, d) = self.param_exact(line, e);
        n.sign() * d.sign()
    }

    /// Behind the origin of the line (on the perturbed surface when `s` is exactly 0).
    fn behind(&self, line: &Line, e: &Ev, sc: &mut Scratch) -> bool {
        match self.sign_s(line, e, sc) {
            -1 => true,
            1 => false,
            _ => {
                let (n, d) = self.param_eps(line, e.f, e.j);
                n.sign() * d.sign() < 0
            }
        }
    }

    /// The total order: by `s`, equal `s` by the parameter on the perturbed surface.
    fn order(&self, line: &Line, a: &Ev, b: &Ev, sc: &mut Scratch) -> Ordering {
        let gap = (a.hi - b.hi) + (a.lo - b.lo);
        if gap.abs() > (a.err + b.err) * 2.0 + (a.hi.abs() + b.hi.abs()) * DD_ERR {
            return if gap < 0.0 { Ordering::Less } else { Ordering::Greater };
        }
        sc.count.exact_cmp += 1;
        let cmp = |x: (Poly, Poly), y: (Poly, Poly)| -> Ordering {
            let s = x.0.mul(&y.1).sub(&y.0.mul(&x.1)).sign() * x.1.sign() * y.1.sign();
            s.cmp(&0)
        };
        cmp(self.param_exact(line, a), self.param_exact(line, b))
            .then_with(|| cmp(self.param_eps(line, a.f, a.j), self.param_eps(line, b.f, b.j)))
    }

    /// `fl(s)`: correctly rounded (ties to even), as `float(Fraction)`.
    fn round(&self, line: &Line, e: &Ev, sc: &mut Scratch) -> f64 {
        if e.hi != 0.0 && e.err.is_finite() {
            // half the distance to the nearer neighbour
            let half = 0.5 * (e.hi.abs() - e.hi.abs().next_down());
            if e.lo.abs() + e.err < half {
                return e.hi;
            }
        }
        sc.count.exact_round += 1;
        let (num, den) = self.param_exact(line, e);
        let (Some((kn, _)), Some((kd, sd))) = (num.lead(), den.lead()) else { return 0.0 };
        if kn > kd {
            return 0.0; // infinitesimal
        }
        if kn < kd {
            return f64::INFINITY * f64::from(num.sign() * sd); // never seen: a parameter of order 1/eps
        }
        round_quotient(&num.0[kn], &den.0[kd])
    }

    // ---- crossings and events --------------------------------------------------------------------------------------

    /// Crossings of the fan of face `f` (`core.rs` `face_crossings`, with this module's edge signs): `(tri, along)`.
    fn crossings(&self, line: &Line, f: u32, sc: &mut Scratch, mut cb: impl FnMut(&mut Scratch, u32, bool)) -> Result<(), Lost> {
        let n = self.verts(f).len();
        if n == 3 {
            let (ids, p) = self.tri(f, 0);
            let s0 = self.es(line, ids[0], p[0], ids[1], p[1], sc)?;
            let s1 = self.es(line, ids[1], p[1], ids[2], p[2], sc)?;
            if s0 == s1 && self.es(line, ids[2], p[2], ids[0], p[0], sc)? == s1 {
                cb(sc, 0, s0 > 0);
            }
            return Ok(());
        }
        let apex = self.apex[f as usize];
        let ia = self.pos.len() + f as usize;
        let spoke = |i: usize, sc: &mut Scratch| {
            let v = self.verts(f)[i] as usize;
            self.es(line, v, self.pos[v], ia, apex, sc)
        };
        let sp0 = spoke(0, sc)?;
        let mut sp_i = sp0;
        for i in 0..n {
            let j = (i + 1) % n;
            let sp_j = if j == 0 { sp0 } else { spoke(j, sc)? };
            if sp_j == -sp_i {
                let (a, b) = (self.verts(f)[i] as usize, self.verts(f)[j] as usize);
                let ring = self.es(line, a, self.pos[a], b, self.pos[b], sc)?;
                if ring == sp_j {
                    cb(sc, i as u32, ring > 0);
                }
            }
            sp_i = sp_j;
        }
        Ok(())
    }

    fn face_events(&self, line: &Line, f: u32, left_side: bool, ev: &mut Vec<Ev>, sc: &mut Scratch) -> Result<(), Lost> {
        self.crossings(line, f, sc, |sc, j, along| {
            let e = self.param(line, f, j, along == left_side, sc);
            ev.push(e);
        })
    }

    /// Stable insertion sort in the total order.
    fn sort(&self, line: &Line, ev: &mut [Ev], sc: &mut Scratch) {
        for i in 1..ev.len() {
            let mut k = i;
            while k > 0 && self.order(line, &ev[k], &ev[k - 1], sc) == Ordering::Less {
                ev.swap(k, k - 1);
                k -= 1;
            }
        }
    }

    /// All crossings of the faces of cell `c`, in the total order.
    fn events_of(&self, line: &Line, c: u32, ev: &mut Vec<Ev>, sc: &mut Scratch) -> Result<(), Lost> {
        ev.clear();
        for &f in self.cell_faces(c) {
            self.face_events(line, f, self.left[f as usize] == c, ev, sc)?;
        }
        self.sort(line, ev, sc);
        Ok(())
    }

    /// Entering minus leaving events behind the origin, and the number behind.
    fn net_behind(&self, line: &Line, ev: &[Ev], sc: &mut Scratch) -> (i32, usize) {
        let (mut net, mut nb) = (0, 0);
        for e in ev {
            if self.behind(line, e, sc) {
                net += if e.out { -1 } else { 1 };
                nb += 1;
            }
        }
        (net, nb)
    }

    fn inside(&self, line: &Line, c: u32, sc: &mut Scratch) -> Result<bool, Lost> {
        let mut ev = std::mem::take(&mut sc.ev2);
        let r = self.events_of(line, c, &mut ev, sc).map(|()| self.net_behind(line, &ev, sc).0 == 1);
        sc.ev2 = ev;
        r
    }

    // ---- point and line queries ------------------------------------------------------------------------------------

    /// Faces (of the tree) whose padded box holds `p`.
    fn faces_near(&self, boundary: bool, p: V3, out: &mut Vec<u32>, stack: &mut Vec<u32>) {
        let (tree, order) = if boundary { (&self.btree, &self.border) } else { (&self.tree, &self.order) };
        out.clear();
        stack.clear();
        if tree.is_empty() {
            return;
        }
        stack.push(0);
        while let Some(n) = stack.pop() {
            let n = &tree[n as usize];
            if (0..3).any(|k| p[k] < n.lo[k] || p[k] > n.hi[k]) {
                continue;
            }
            if n.n == 0 {
                stack.push(n.start);
                stack.push(n.start + 1);
            } else {
                out.extend_from_slice(&order[n.start as usize..(n.start + n.n) as usize]);
            }
        }
        out.sort_unstable();
    }

    fn face_within(&self, f: u32, p: V3) -> bool {
        (0..self.n_tris(f)).any(|j| {
            let (_, t) = self.tri(f, j);
            norm(sub(p, closest_on_triangle(p, t[0], t[1], t[2]))) <= TOL
        })
    }

    pub fn n_tris(&self, f: u32) -> u32 {
        let n = self.verts(f).len() as u32;
        if n == 3 { 1 } else { n }
    }

    /// Cells with a face within `tol` of `p`, ascending: the cells a `locate` may return (into `sc.cells`).
    pub fn near_cells(&self, p: V3, sc: &mut Scratch) {
        let mut faces = std::mem::take(&mut sc.faces);
        self.faces_near(false, p, &mut faces, &mut sc.stack);
        sc.cells.clear();
        for &f in &faces {
            if self.face_within(f, p) {
                sc.cells.push(self.left[f as usize]);
                if self.right[f as usize] != NONE {
                    sc.cells.push(self.right[f as usize]);
                }
            }
        }
        sc.faces = faces;
        sc.cells.sort_unstable();
        sc.cells.dedup();
    }

    /// The crossings of the boundary faces on the whole line, in the total order (`out` = leaves the mesh).
    fn boundary_events(&self, line: &Line, ev: &mut Vec<Ev>, sc: &mut Scratch) -> Result<(), Lost> {
        ev.clear();
        let mut faces = std::mem::take(&mut sc.faces);
        faces.clear();
        sc.stack.clear();
        if !self.btree.is_empty() {
            sc.stack.push(0);
        }
        while let Some(n) = sc.stack.pop() {
            let n = &self.btree[n as usize];
            // the line (both ways) against the padded box
            let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
            let mut miss = false;
            for k in 0..3 {
                if line.uf[k] == 0.0 {
                    miss |= line.o[k] < n.lo[k] || line.o[k] > n.hi[k];
                } else {
                    let (a, b) = ((n.lo[k] - line.o[k]) / line.uf[k], (n.hi[k] - line.o[k]) / line.uf[k]);
                    t0 = t0.max(a.min(b));
                    t1 = t1.min(a.max(b));
                }
            }
            if miss || t0 > t1 {
                continue;
            }
            if n.n == 0 {
                sc.stack.push(n.start);
                sc.stack.push(n.start + 1);
            } else {
                faces.extend_from_slice(&self.border[n.start as usize..(n.start + n.n) as usize]);
            }
        }
        faces.sort_unstable();
        let mut r = Ok(());
        for &f in &faces {
            r = r.and_then(|()| self.face_events(line, f, true, ev, sc));
        }
        sc.faces = faces;
        r?;
        self.sort(line, ev, sc);
        Ok(())
    }

    /// The face a ray with no length in the mesh leaves through at its origin (`w616-bound.md` section 2 d2).
    fn leaving_face(&self, line: &Line, last: u32, sc: &mut Scratch) -> u32 {
        let mut faces = std::mem::take(&mut sc.faces);
        self.faces_near(true, line.o, &mut faces, &mut sc.stack);
        faces.retain(|&f| self.face_within(f, line.o));
        let dn = |f: u32| dot(self.nrm[f as usize], line.d);
        let r = if faces.contains(&last) && dn(last) > 0.0 {
            last
        } else {
            let mut best: Option<(f64, u32)> = None;
            for &f in &faces {
                let v = dn(f);
                if v > 0.0 && best.is_none_or(|b| -v < b.0) {
                    best = Some((-v, f));
                }
            }
            best.map_or(NONE, |b| b.1)
        };
        sc.faces = faces;
        r
    }

    // ---- the step --------------------------------------------------------------------------------------------------

    /// One step (the Python `step_flight` with `flight2x_forced`). A caller must not use it on a mesh with only planar
    /// faces unless it means to force the rule there (stage 4 does).
    pub fn step(&self, st: &mut State, max_dist: f64, sc: &mut Scratch) -> Result<(f64, End), Lost> {
        let mut ev = std::mem::take(&mut sc.ev);
        let r = self.step_inner(st, max_dist, &mut ev, sc);
        sc.ev = ev;
        r
    }

    fn step_inner(&self, st: &mut State, max_dist: f64, ev: &mut Vec<Ev>, sc: &mut Scratch) -> Result<(f64, End), Lost> {
        sc.count.steps += 1;
        let c = st.cell;
        // validity: an equality
        let mut line = Line::new(st.fo, st.fdir);
        let mut held = st.fv
            && st.fo.iter().chain(&st.fdir).all(|x| x.is_finite())
            && st.ft.is_finite()
            && st.dir == st.fdir
            && (st.entry == NONE || (c != NONE && self.cell_faces(c).contains(&st.entry)))
            && st.pos == line.pos_at(st.ft);
        if held && c != NONE {
            // the held line must be usable in the cell the state names
            self.events_of(&line, c, ev, sc)?;
            held = match st.etri {
                None => self.net_behind(&line, ev, sc).0 == 1,
                Some((f, j)) => f == st.entry && ev.iter().any(|e| (e.f, e.j) == (f, j) && !e.out),
            };
        }
        let fresh = !held;
        if fresh {
            sc.count.fresh += 1;
            st.fv = false;
            line = Line::new(st.pos, st.dir);
            st.ft = 0.0;
            st.etri = None;
        }
        // decide: the exit event of cell `c`, or the start outside
        let exit: Option<usize> = if !fresh {
            if c == NONE {
                None
            } else {
                let pos_i = match st.etri {
                    None => self.net_behind(&line, ev, sc).1,
                    Some(t) => ev.iter().position(|e| (e.f, e.j) == t).ok_or(Lost::EntryEventMissing)? + 1,
                };
                Some(pos_i)
            }
        } else {
            let mut found = None;
            if c != NONE {
                self.events_of(&line, c, ev, sc)?;
                let (net, nb) = self.net_behind(&line, ev, sc);
                if net == 1 {
                    found = Some(nb);
                } else if net != 0 {
                    return Err(Lost::Parity);
                }
            }
            if found.is_none() {
                self.near_cells(line.o, sc);
                let cells = std::mem::take(&mut sc.cells);
                let mut reloc = None;
                for &n2 in &cells {
                    if n2 != c && self.inside(&line, n2, sc)? {
                        reloc = Some(n2);
                        break;
                    }
                }
                sc.cells = cells;
                if let Some(n2) = reloc {
                    // a zero-length step into the cell of the line; the next step decides afresh there
                    sc.count.relocate += 1;
                    st.cell = n2;
                    st.entry = NONE;
                    st.fv = false;
                    st.pos = line.pos_at(0.0);
                    return Ok((0.0, End::Face));
                }
            }
            found
        };
        let Some(pos_i) = exit else {
            return self.enter_ahead(st, &line, max_dist, ev, sc);
        };
        let e = *ev.get(pos_i).ok_or(Lost::NoExit)?;
        if !e.out {
            return Err(Lost::Sense);
        }
        let s = self.round(&line, &e, sc);
        let t_exit = s.max(st.ft);
        let length = (t_exit - st.ft) * line.un;
        if length > max_dist {
            let tp = st.ft + max_dist / line.un;
            st.pos = line.pos_at(tp);
            st.ft = tp;
            (st.fv, st.fo, st.fdir) = (true, line.o, st.dir);
            if fresh {
                st.etri = None;
            }
            return Ok((max_dist, End::Limit));
        }
        let f = e.f;
        let other = if self.left[f as usize] == c { self.right[f as usize] } else { self.left[f as usize] };
        st.pos = line.pos_at(t_exit);
        st.entry = f;
        st.cell = other;
        if other == NONE {
            st.fv = false;
            return Ok((length, End::Boundary));
        }
        self.set_flight(st, &line, t_exit, f, e.j);
        Ok((length, End::Face))
    }

    fn set_flight(&self, st: &mut State, line: &Line, t: f64, f: u32, j: u32) {
        (st.fv, st.fo, st.fdir, st.ft) = (true, line.o, st.dir, t);
        st.etri = Some((f, j));
        st.pos = line.pos_at(t);
    }

    /// The line is in no candidate cell at its origin: it is outside.
    fn enter_ahead(&self, st: &mut State, line: &Line, max_dist: f64, ev: &mut Vec<Ev>, sc: &mut Scratch) -> Result<(f64, End), Lost> {
        self.boundary_events(line, ev, sc)?;
        let mut net = 0;
        let mut last = NONE;
        let mut ahead = None;
        for e in ev.iter() {
            if self.behind(line, e, sc) {
                net += if e.out { -1 } else { 1 };
                if e.out {
                    last = e.f;
                }
            } else if ahead.is_none() {
                ahead = Some(*e);
            }
        }
        if net != 0 {
            return Err(Lost::Candidates);
        }
        let Some(e) = ahead else {
            // nothing of the mesh ahead: a boundary step of length 0
            sc.count.miss += 1;
            st.entry = if st.cell == NONE { NONE } else { self.leaving_face(line, last, sc) };
            st.etri = None;
            st.fv = false;
            return Ok((0.0, End::Boundary));
        };
        if e.out {
            return Err(Lost::Sense);
        }
        sc.count.enter += 1;
        let t = self.round(line, &e, sc).max(st.ft);
        let length = (t - st.ft) * line.un;
        if length > max_dist {
            st.ft += max_dist / line.un;
            st.pos = line.pos_at(st.ft);
            (st.fv, st.fo, st.fdir) = (true, line.o, st.dir);
            (st.cell, st.entry, st.etri) = (NONE, NONE, None);
            return Ok((max_dist, End::LimitOut));
        }
        (st.cell, st.entry) = (self.left[e.f as usize], e.f);
        self.set_flight(st, line, t, e.f, e.j);
        Ok((length, End::Enter))
    }
}

/// The correctly rounded quotient of two exact numbers (`d != 0`), ties to even.
fn round_quotient(n: &Expansion, d: &Expansion) -> f64 {
    let (n, d) = (n.compress(), d.compress());
    if n.is_zero() {
        return 0.0;
    }
    let sd = sgn(d.sign());
    let mut q = n.estimate() / d.estimate();
    for _ in 0..64 {
        // side of the true quotient relative to q
        let r = n.sub(&d.scale(q));
        let side = sgn(r.sign()) * sd;
        if side == 0 {
            return q;
        }
        let qn = if side > 0 { q.next_up() } else { q.next_down() };
        // side relative to the midpoint of q and qn: sign of (2n - d q - d qn) / d
        let m = r.add(&n.sub(&d.scale(qn)));
        let past = sgn(m.sign()) * sd;
        if past == side {
            q = qn;
        } else if past == 0 {
            return if q.to_bits() & 1 == 0 { q } else { qn };
        } else {
            return q;
        }
    }
    q
}

fn build_tree(boxes: &[(V3, V3)], mut ids: Vec<u32>) -> (Vec<Node>, Vec<u32>) {
    let mut nodes: Vec<Node> = Vec::new();
    if ids.is_empty() {
        return (nodes, ids);
    }
    let fit = |s: &[u32]| {
        s.iter().fold(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]), |(mut lo, mut hi), &f| {
            for k in 0..3 {
                lo[k] = lo[k].min(boxes[f as usize].0[k]);
                hi[k] = hi[k].max(boxes[f as usize].1[k]);
            }
            (lo, hi)
        })
    };
    let (lo, hi) = fit(&ids);
    nodes.push(Node { lo, hi, start: 0, n: ids.len() as u32 });
    let mut todo = vec![0usize];
    while let Some(k) = todo.pop() {
        let (start, n) = (nodes[k].start as usize, nodes[k].n as usize);
        if n <= 8 {
            continue;
        }
        let ext = sub(nodes[k].hi, nodes[k].lo);
        let axis = if ext[0] >= ext[1] && ext[0] >= ext[2] { 0 } else if ext[1] >= ext[2] { 1 } else { 2 };
        ids[start..start + n].sort_by(|&a, &b| {
            let c = |f: u32| boxes[f as usize].0[axis] + boxes[f as usize].1[axis];
            c(a).total_cmp(&c(b)).then(a.cmp(&b))
        });
        let child = nodes.len();
        for (s, m) in [(start, n / 2), (start + n / 2, n - n / 2)] {
            let (lo, hi) = fit(&ids[s..s + m]);
            nodes.push(Node { lo, hi, start: s as u32, n: m as u32 });
            todo.push(nodes.len() - 1);
        }
        nodes[k].start = child as u32;
        nodes[k].n = 0;
    }
    (nodes, ids)
}

/// Ericson, as the Python harness (and `walk.rs`).
fn closest_on_triangle(p: V3, a: V3, b: V3, c: V3) -> V3 {
    let madd = |a: V3, b: V3, s: f64| [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s];
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return madd(a, ab, d1 / (d1 - d3));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return madd(a, ac, d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return madd(b, sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let den = 1.0 / (va + vb + vc);
    add(a, add(scale(ab, vb * den), scale(ac, vc * den)))
}
