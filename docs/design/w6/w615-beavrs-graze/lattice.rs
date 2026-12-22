// W6-16 LATT: structured (lattice) lines on the mini BEAVRS mesh, the tracker unchanged (ruling F29 item 1e). Appended by
// `run-lattice.sh` to a copy of `beavrs_graze.rs` (IN THE CLOUD CHECKOUT ONLY), so that `build`, `fan`, `face_geo`, the
// Moller-Trumbore `mt` and the `Bnd` of that harness are reused. Rows `W616|...`. Env: `W616_MODE` = `survey` | `run`,
// `W616_SETS` = any of `a,b,c,d,e,f,g,h,i`
// (e to i were added after the review of the first four; `j` and `el,fl,hl,il` (e, f, h, i on every warped axial plane) after
// the second review; `dp,kp,km,pr,ap` after the third). The sets, seeds, classes and thresholds are those of `docs/design/w6/w616-lattice.md`.
//
// Reference: the meshed region is the deck's box (checked: every boundary face vertex lies on a box plane), so the reference
// chord of a line is its analytic clip with that box. No tracker quantity enters it. It is cross-checked against the fan-triangle
// crossings of the boundary faces (`Bnd::hits`) on seeded random lines.

mod lattice {
    use super::*;
    use sm_mesh_api::{
        CellShape, ClassSet, Classification, Coords, EdgeTable, FaceCurve, FaceKind, HighOrderCell, MeshDim, MeshSet, SignedFace,
        TagColumn, TopologyColumns, VertexIx, cell_volume,
    };
    use std::collections::{BTreeMap, BTreeSet};

    const PIN: f64 = 1.25984;
    /// A grid position is kept when `|c| < half width - MARGIN` (no line on or beside the box faces).
    const MARGIN: f64 = 0.01;
    const OFFS9: [f64; 9] = [0.0, 1e-12, -1e-12, 1e-9, -1e-9, 1e-6, -1e-6, 1e-3, -1e-3];
    const SEED: u64 = 0x6160_0000_0000_0001;
    /// Harness resolution of the position classes (not a tracker tolerance); decade histograms are printed beside.
    const NEAR: f64 = 1e-6;

    // ---- the control mesh: the same connectivity, every column made exactly vertical ------------------------------------

    struct Straight<'a> {
        inner: &'a dyn MeshRead,
        x: Vec<f64>,
        y: Vec<f64>,
        z: Vec<f64>,
    }

    impl MeshRead for Straight<'_> {
        fn mesh_id(&self) -> EntityId {
            self.inner.mesh_id()
        }
        fn dim(&self) -> MeshDim {
            self.inner.dim()
        }
        fn count(&self, k: MeshEntityKind) -> usize {
            self.inner.count(k)
        }
        fn id(&self, k: MeshEntityKind, ix: u32) -> EntityId {
            self.inner.id(k, ix)
        }
        fn index_of(&self, id: EntityId) -> Option<u32> {
            self.inner.index_of(id)
        }
        fn coords(&self) -> Coords<'_> {
            Coords::new(&self.x, &self.y, &self.z)
        }
        fn columns(&self) -> TopologyColumns<'_> {
            self.inner.columns()
        }
        fn face_vertices(&self, f: FaceIx) -> &[VertexIx] {
            self.inner.face_vertices(f)
        }
        fn face_left(&self, f: FaceIx) -> CellIx {
            self.inner.face_left(f)
        }
        fn face_right(&self, f: FaceIx) -> Option<CellIx> {
            self.inner.face_right(f)
        }
        fn face_kind(&self, f: FaceIx) -> FaceKind {
            self.inner.face_kind(f)
        }
        fn cell_faces(&self, c: CellIx) -> &[SignedFace] {
            self.inner.cell_faces(c)
        }
        fn cell_shape(&self, c: CellIx) -> CellShape {
            self.inner.cell_shape(c)
        }
        fn cell_corners(&self, c: CellIx) -> Option<&[VertexIx]> {
            self.inner.cell_corners(c)
        }
        fn high_order_cell(&self, c: CellIx) -> Option<&HighOrderCell> {
            self.inner.high_order_cell(c)
        }
        fn face_curve(&self, f: FaceIx) -> Option<FaceCurve<'_>> {
            self.inner.face_curve(f)
        }
        fn cell_parent(&self, c: CellIx) -> Option<CellIx> {
            self.inner.cell_parent(c)
        }
        fn cell_active(&self, c: CellIx) -> bool {
            self.inner.cell_active(c)
        }
        fn classification(&self, k: MeshEntityKind, ix: u32) -> Classification {
            self.inner.classification(k, ix)
        }
        fn classified_on(&self, model: EntityId) -> Option<&ClassSet> {
            self.inner.classified_on(model)
        }
        fn classified_entities(&self) -> &[EntityId] {
            self.inner.classified_entities()
        }
        fn edges(&self) -> Option<&EdgeTable> {
            self.inner.edges()
        }
        fn sets(&self) -> &[MeshSet] {
            self.inner.sets()
        }
        fn tags(&self) -> &[TagColumn] {
            self.inner.tags()
        }
    }

    fn pt(m: &dyn MeshRead, v: usize) -> V3 {
        let co = m.coords();
        [co.x[v], co.y[v], co.z[v]]
    }

    fn find(p: &mut [u32], mut i: u32) -> u32 {
        while p[i as usize] != i {
            p[i as usize] = p[p[i as usize] as usize];
            i = p[i as usize];
        }
        i
    }

    /// Join the two ends of every face edge that changes z and runs less than `limit` horizontally (a column edge); every
    /// vertex of a column takes the x, y of the column's lowest vertex (ties: smallest index). The survey says whether the
    /// result is a flat, positive mesh of the same box.
    fn straighten(m: &dyn MeshRead, limit: f64) -> Straight<'_> {
        let nv = m.count(MeshEntityKind::Vertex);
        let mut par: Vec<u32> = (0..nv as u32).collect();
        let (mut joined, mut longest) = (0u64, 0.0f64);
        for f in 0..m.count(MeshEntityKind::Face) {
            let l = m.face_vertices(FaceIx::new(f));
            for i in 0..l.len() {
                let (a, b) = (l[i].get(), l[(i + 1) % l.len()].get());
                let (p, q) = (pt(m, a), pt(m, b));
                if (p[2] - q[2]).abs() > 1e-9 && (p[0] - q[0]).hypot(p[1] - q[1]) < limit {
                    joined += 1;
                    longest = longest.max((p[0] - q[0]).hypot(p[1] - q[1]));
                    let (ra, rb) = (find(&mut par, a as u32), find(&mut par, b as u32));
                    if ra != rb {
                        par[ra.max(rb) as usize] = ra.min(rb);
                    }
                }
            }
        }
        let mut base: Vec<u32> = (0..nv as u32).collect();
        for v in 0..nv as u32 {
            let r = find(&mut par, v) as usize;
            let z = pt(m, v as usize)[2];
            let bz = pt(m, base[r] as usize)[2];
            if z < bz || (z == bz && v < base[r]) {
                base[r] = v;
            }
        }
        let co = m.coords();
        let mut s = Straight { inner: m, x: co.x.to_vec(), y: co.y.to_vec(), z: co.z.to_vec() };
        let (mut moved, mut far) = (0u64, 0.0f64);
        for v in 0..nv {
            let b = base[find(&mut par, v as u32) as usize] as usize;
            let d = (co.x[v] - co.x[b]).hypot(co.y[v] - co.y[b]);
            moved += u64::from(d > 0.0);
            far = far.max(d);
            s.x[v] = co.x[b];
            s.y[v] = co.y[b];
        }
        println!("W616|control|limit {limit:e}|column edge uses joined {joined}|longest horizontal run of a column edge {longest:.3e}|vertices moved {moved}|largest move {far:.3e}");
        s
    }

    // ---- levels, warped faces --------------------------------------------------------------------------------------------

    /// Distinct vertex z, ascending; values closer than 1e-9 are one level.
    fn levels(m: &dyn MeshRead) -> Vec<f64> {
        let mut z = m.coords().z.to_vec();
        z.sort_by(f64::total_cmp);
        z.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        z
    }

    fn level_of(lv: &[f64], z: f64) -> usize {
        let i = lv.partition_point(|l| *l < z - 1e-9);
        i.min(lv.len() - 1)
    }

    /// Warp of every face by the tracker's own measure; 0 for a face it treats as planar.
    fn warps(m: &dyn MeshRead) -> Vec<f64> {
        (0..m.count(MeshEntityKind::Face))
            .into_par_iter()
            .map(|f| face_geo(m, FaceIx::new(f)).filter(nonplanar).map_or(0.0, |g| g.warp))
            .collect()
    }

    fn face_box(m: &dyn MeshRead, f: usize) -> (V3, V3) {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for v in m.face_vertices(FaceIx::new(f)) {
            let p = pt(m, v.get());
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (lo, hi)
    }

    // ---- a uniform grid over boxes, queried by a box -----------------------------------------------------------------------

    const NG: [usize; 3] = [64, 64, 92];

    struct Grid {
        lo: V3,
        inv: V3,
        off: Vec<usize>,
        items: Vec<u32>,
    }

    impl Grid {
        fn range(&self, k: usize, a: f64, b: f64) -> (usize, usize) {
            let f = |x: f64| (((x - self.lo[k]) * self.inv[k]).floor().max(0.0) as usize).min(NG[k] - 1);
            (f(a), f(b))
        }

        fn cells(&self, lo: V3, hi: V3, f: &mut impl FnMut(usize)) {
            let (x, y, z) = (self.range(0, lo[0], hi[0]), self.range(1, lo[1], hi[1]), self.range(2, lo[2], hi[2]));
            for i in x.0..=x.1 {
                for j in y.0..=y.1 {
                    for k in z.0..=z.1 {
                        f((i * NG[1] + j) * NG[2] + k);
                    }
                }
            }
        }

        fn new(lo: V3, hi: V3, boxes: &[(u32, V3, V3)]) -> Self {
            let inv = [0, 1, 2].map(|k| NG[k] as f64 / (hi[k] - lo[k]));
            let mut g = Grid { lo, inv, off: vec![0; NG[0] * NG[1] * NG[2] + 1], items: Vec::new() };
            let mut count = vec![0usize; g.off.len()];
            for (_, a, b) in boxes {
                g.cells(*a, *b, &mut |c| count[c + 1] += 1);
            }
            for i in 1..count.len() {
                count[i] += count[i - 1];
            }
            g.off = count.clone();
            let mut items = vec![0u32; *count.last().unwrap_or(&0)];
            for (id, a, b) in boxes {
                g.cells(*a, *b, &mut |c| {
                    items[count[c]] = *id;
                    count[c] += 1;
                });
            }
            g.items = items;
            g
        }

        fn at(&self, c: usize) -> &[u32] {
            &self.items[self.off[c]..self.off[c + 1]]
        }
    }

    /// Does the segment `o + t d`, `t` in `[t0, t1]`, meet the box of a cell that has a non-planar face? Slab tests over the
    /// boxes of the grid bins the segment passes (marched in slices of one bin along its largest component). No tracker.
    struct Warped {
        grid: Grid,
        boxes: Vec<(V3, V3)>,
    }

    impl Warped {
        fn new(m: &dyn MeshRead, warp: &[f64], lo: V3, hi: V3) -> Self {
            let mut boxes: Vec<(u32, V3, V3)> = Vec::new();
            for c in 0..m.count(MeshEntityKind::Cell) {
                let faces = m.cell_faces(CellIx::new(c));
                if !faces.iter().any(|s| warp[s.face().get()] > 0.0) {
                    continue;
                }
                let (mut a, mut b) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
                for s in faces.iter() {
                    let (p, q) = face_box(m, s.face().get());
                    for k in 0..3 {
                        a[k] = a[k].min(p[k] - 1e-9);
                        b[k] = b[k].max(q[k] + 1e-9);
                    }
                }
                boxes.push((boxes.len() as u32, a, b));
            }
            println!("W616|warped cells|{} of {}", boxes.len(), m.count(MeshEntityKind::Cell));
            let grid = Grid::new(lo, hi, &boxes);
            Warped { grid, boxes: boxes.into_iter().map(|(_, a, b)| (a, b)).collect() }
        }

        fn meets(&self, o: V3, d: V3, t0: f64, t1: f64) -> bool {
            let k = (0..3).max_by(|&a, &b| d[a].abs().total_cmp(&d[b].abs())).unwrap_or(0);
            let width = 1.0 / self.grid.inv[k];
            let n = (((t1 - t0) * d[k].abs() / width).ceil() as usize).max(1);
            let dt = (t1 - t0) / n as f64;
            let mut hit = false;
            for s in 0..n {
                let (a, b) = (add(o, d, t0 + dt * s as f64), add(o, d, t0 + dt * (s + 1) as f64));
                let lo = [0, 1, 2].map(|j| a[j].min(b[j]));
                let hi = [0, 1, 2].map(|j| a[j].max(b[j]));
                self.grid.cells(lo, hi, &mut |c| {
                    if !hit {
                        hit = self.grid.at(c).iter().any(|&i| slab(self.boxes[i as usize], o, d, t0, t1));
                    }
                });
                if hit {
                    return true;
                }
            }
            false
        }
    }

    fn slab((lo, hi): (V3, V3), o: V3, d: V3, mut t0: f64, mut t1: f64) -> bool {
        for k in 0..3 {
            if d[k] == 0.0 {
                if o[k] < lo[k] || o[k] > hi[k] {
                    return false;
                }
            } else {
                let (a, b) = ((lo[k] - o[k]) / d[k], (hi[k] - o[k]) / d[k]);
                t0 = t0.max(a.min(b));
                t1 = t1.min(a.max(b));
            }
        }
        t0 <= t1
    }

    /// Analytic clip of the line with the box.
    fn clip(lo: V3, hi: V3, o: V3, d: V3) -> Option<(f64, f64)> {
        let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
        for k in 0..3 {
            if d[k] == 0.0 {
                if o[k] <= lo[k] || o[k] >= hi[k] {
                    return None;
                }
            } else {
                let (a, b) = ((lo[k] - o[k]) / d[k], (hi[k] - o[k]) / d[k]);
                t0 = t0.max(a.min(b));
                t1 = t1.min(a.max(b));
            }
        }
        (t1 - t0 > 1e-9).then_some((t0, t1))
    }

    // ---- tracing ----------------------------------------------------------------------------------------------------------

    struct Out {
        sum: f64,
        steps: usize,
        zero_pairs: usize,
        /// `None`: the trace ran to the boundary.
        lost: Option<String>,
        /// Lost before the first step (the start was not located).
        at_start: bool,
        last_cell: Option<usize>,
        /// Longest single step, its index and how it ended.
        longest: f64,
        longest_at: (usize, &'static str),
        /// The first step that takes the running sum more than `PAST` beyond the chord: index, length, how it ended.
        carry: Option<(usize, f64, &'static str)>,
        /// Length of the step that ended `Lost`.
        lost_dist: Option<f64>,
        /// Length of the steps (those with more than `WRONG_STEP` of it) outside the box of the cell the step names.
        wrong: f64,
        /// The first such step: index, cell, from, to (distances along the ray), length outside, how it ended.
        first_wrong: Option<(usize, usize, f64, f64, f64, &'static str)>,
    }

    /// The box of a cell is grown by this before the part of a step outside it is measured, and a step counts only when more
    /// than `WRONG_STEP` of it is outside (cm). Harness reporting thresholds, not tracker tolerances.
    const BOX_GROW: f64 = 1e-6;
    const WRONG_STEP: f64 = 1e-5;

    /// Length of the part `[t0, t1]` of the line `p0 + t d` that lies outside the box `b` grown by `BOX_GROW`.
    fn outside_len(b: &(V3, V3), p0: V3, d: V3, t0: f64, t1: f64) -> f64 {
        let (mut a, mut c) = (t0, t1);
        for k in 0..3 {
            let (lo, hi) = (b.0[k] - BOX_GROW, b.1[k] + BOX_GROW);
            if d[k].abs() < 1e-14 {
                if p0[k] < lo || p0[k] > hi {
                    return t1 - t0;
                }
            } else {
                let (x, y) = ((lo - p0[k]) / d[k], (hi - p0[k]) / d[k]);
                a = a.max(x.min(y));
                c = c.min(x.max(y));
            }
        }
        (t1 - t0) - (c - a).max(0.0)
    }

    /// A ray is "past its chord" when the length walked exceeds the reference chord by more than this (cm). A harness
    /// reporting threshold, not a tracker tolerance.
    const PAST: f64 = 1.0;

    fn end_name(e: &StepEnd) -> &'static str {
        match e {
            StepEnd::CellFace { .. } => "CellFace",
            StepEnd::RegionBoundary { .. } => "RegionBoundary",
            StepEnd::Boundary { .. } => "Boundary",
            StepEnd::Lost(_) => "Lost",
            _ => "other",
        }
    }

    /// As `trace` of the grazing harness (same end rules, same cap of 100,000 steps), keeping why and where a ray was lost.
    fn run_trace(cx: &Mesh16, p0: V3, d: V3, chord: f64, sc: &mut Scratch) -> Out {
        let t = &cx.t;
        let mut r = Out { sum: 0.0, steps: 0, zero_pairs: 0, lost: None, at_start: false, last_cell: None, longest: 0.0, longest_at: (0, "none"), carry: None, lost_dist: None, wrong: 0.0, first_wrong: None };
        let st = t.init_state(Point3::new(p0[0], p0[1], p0[2]), Vector3::new(d[0], d[1], d[2]), None, sc);
        let mut st = match st {
            Ok(st) if !st.cell.is_none() => st,
            Ok(_) => {
                r.lost = Some("start: no cell".into());
                r.at_start = true;
                return r;
            }
            Err(e) => {
                let s = format!("start: {e:?}");
                r.lost = Some(s.split([' ', '(', '{']).take(2).collect::<Vec<_>>().join(" "));
                r.at_start = true;
                return r;
            }
        };
        let mut prev_zero = false;
        for _ in 0..100_000 {
            let s = match t.step(&mut st, f64::INFINITY, sc) {
                Ok(s) => s,
                Err(_) => {
                    r.lost = Some("step error".into());
                    return r;
                }
            };
            r.last_cell = Some(s.cell.0 as usize);
            if let Some(b) = cx.cell_box.get(s.cell.0 as usize) {
                let w = outside_len(b, p0, d, r.sum, r.sum + s.dist);
                if w > WRONG_STEP {
                    r.wrong += w;
                    r.first_wrong.get_or_insert((r.steps, s.cell.0 as usize, r.sum, r.sum + s.dist, w, end_name(&s.end)));
                }
            }
            r.sum += s.dist;
            if s.dist > r.longest {
                r.longest = s.dist;
                r.longest_at = (r.steps, end_name(&s.end));
            }
            if r.carry.is_none() && r.sum > chord + PAST {
                r.carry = Some((r.steps, s.dist, end_name(&s.end)));
            }
            if matches!(s.end, StepEnd::Lost(_)) {
                r.lost_dist = Some(s.dist);
            }
            r.steps += 1;
            let z = s.dist == 0.0;
            r.zero_pairs += usize::from(z && prev_zero);
            prev_zero = z;
            match s.end {
                StepEnd::Lost(l) => {
                    r.lost = Some(format!("{:?}", l.cause));
                    return r;
                }
                StepEnd::RegionBoundary { .. } if st.cell.is_none() => return r,
                StepEnd::Boundary { action: FaceAction::Reflect | FaceAction::Wrap { .. }, .. } => {}
                StepEnd::Boundary { .. } => return r,
                _ => {}
            }
        }
        r.lost = Some("step cap 100000".into());
        r
    }

    // ---- where a ray was lost --------------------------------------------------------------------------------------------

    fn dist_seg(p: V3, a: V3, b: V3) -> f64 {
        let ab = sub(b, a);
        let t = (dot(sub(p, a), ab) / dot(ab, ab)).clamp(0.0, 1.0);
        let e = sub(p, add(a, ab, t));
        dot(e, e).sqrt()
    }

    struct Mesh16<'a> {
        m: &'a dyn MeshRead,
        t: MeshTracker,
        warp: Vec<f64>,
        faces: Grid,
        lo: V3,
        hi: V3,
        big: f64,
        /// Box of the vertices of every cell.
        cell_box: Vec<(V3, V3)>,
    }

    /// Nearest vertex, edge, non-planar face and planar face within `R` of `p` (infinite when none), and the warp of the
    /// nearest non-planar face.
    fn near(cx: &Mesh16, p: V3) -> ([f64; 4], f64) {
        const R: f64 = 1e-3;
        let mut ids: Vec<u32> = Vec::new();
        cx.faces.cells(p.map(|x| x - R), p.map(|x| x + R), &mut |c| ids.extend_from_slice(cx.faces.at(c)));
        ids.sort_unstable();
        ids.dedup();
        let mut d = [f64::INFINITY; 4];
        let mut w = 0.0;
        for f in ids {
            let (lo, hi) = face_box(cx.m, f as usize);
            if (0..3).any(|k| p[k] < lo[k] - R || p[k] > hi[k] + R) {
                continue;
            }
            let l = loop_pts(cx.m, FaceIx::new(f as usize));
            for i in 0..l.len() {
                let e = sub(p, l[i]);
                d[0] = d[0].min(dot(e, e).sqrt());
                d[1] = d[1].min(dist_seg(p, l[i], l[(i + 1) % l.len()]));
            }
            let df = fan(&l).iter().map(|t| dist_tri(p, t)).fold(f64::INFINITY, f64::min);
            if cx.warp[f as usize] > 0.0 {
                if df < d[2] {
                    d[2] = df;
                    w = cx.warp[f as usize];
                }
            } else {
                d[3] = d[3].min(df);
            }
        }
        for x in &mut d {
            if *x > R {
                *x = f64::INFINITY;
            }
        }
        (d, w)
    }

    fn class_of(d: [f64; 4]) -> &'static str {
        if d[0] <= NEAR {
            "vertex"
        } else if d[1] <= NEAR {
            "edge"
        } else if d[2] <= NEAR {
            "warped face"
        } else if d[3] <= NEAR {
            "flat face"
        } else {
            "off all faces"
        }
    }

    fn dec(x: f64) -> String {
        if x == 0.0 {
            "0".into()
        } else if x.is_finite() {
            format!("1e{}", x.log10().floor() as i32)
        } else {
            "far".into()
        }
    }

    // ---- counters ---------------------------------------------------------------------------------------------------------

    /// Counters of one (set, offset). `flat_*`: the same counts for the lines that meet no box of a cell with a non-planar face.
    #[derive(Default)]
    struct Row {
        rays: u64,
        lost: u64,
        at_start: u64,
        zero: u64,
        sum: u64,
        flat_rays: u64,
        flat_lost: u64,
        flat_zero: u64,
        flat_sum: u64,
        /// Not lost, with a wrong length (`Out::wrong`); of them more than 1 cm; more than 1e-3 of the chord; in the flat part.
        wrong: u64,
        wrong_cm: u64,
        wrong_rel: u64,
        flat_wrong: u64,
        /// Lost, with a wrong length before the loss.
        lost_wrong: u64,
        max_wrong: Option<(f64, String)>,
        /// Histograms of the lost rays: key "what|value".
        hist: BTreeMap<String, u64>,
        first: BTreeMap<&'static str, String>,
        /// Rays past their chord: the first `LONG_KEPT` of them in line order, and the two largest values seen.
        long: Vec<String>,
        max_step: Option<(f64, String)>,
        max_walk: Option<(f64, String)>,
    }

    const LONG_KEPT: usize = 60;

    fn larger(a: &mut Option<(f64, String)>, b: Option<(f64, String)>) {
        if let Some((v, s)) = b {
            if a.as_ref().is_none_or(|x| v > x.0) {
                *a = Some((v, s));
            }
        }
    }

    impl Row {
        fn merge(&mut self, o: Row) {
            self.rays += o.rays;
            self.lost += o.lost;
            self.at_start += o.at_start;
            self.zero += o.zero;
            self.sum += o.sum;
            self.flat_rays += o.flat_rays;
            self.flat_lost += o.flat_lost;
            self.flat_zero += o.flat_zero;
            self.flat_sum += o.flat_sum;
            self.wrong += o.wrong;
            self.wrong_cm += o.wrong_cm;
            self.wrong_rel += o.wrong_rel;
            self.flat_wrong += o.flat_wrong;
            self.lost_wrong += o.lost_wrong;
            larger(&mut self.max_wrong, o.max_wrong);
            for (k, v) in o.hist {
                *self.hist.entry(k).or_default() += v;
            }
            for (k, v) in o.first {
                self.first.entry(k).or_insert(v);
            }
            let room = LONG_KEPT.saturating_sub(self.long.len());
            self.long.extend(o.long.into_iter().take(room));
            larger(&mut self.max_step, o.max_step);
            larger(&mut self.max_walk, o.max_walk);
        }
    }

    /// One line of a set: `o + t d`, the offset index and the row key.
    #[derive(Clone, Copy)]
    struct Line {
        key: u32,
        o: V3,
        d: V3,
        /// The ray starts at `o`, inside the box, and is traced along `d` only; otherwise `o + t d` is traced from both ends.
        inside: bool,
    }

    struct Set {
        keys: Vec<String>,
        lines: Vec<Line>,
    }

    impl Set {
        fn new() -> Self {
            Set { keys: Vec::new(), lines: Vec::new() }
        }
        fn key(&mut self, k: String) -> u32 {
            if let Some(i) = self.keys.iter().position(|x| *x == k) {
                return i as u32;
            }
            self.keys.push(k);
            (self.keys.len() - 1) as u32
        }
    }

    /// Both senses of one line: from the entry of the box along `d`, and from the exit along `-d`.
    fn one_line(cx: &Mesh16, warped: &Warped, l: &Line, row: &mut Row, sc: &mut Scratch) {
        let Some((a, b)) = clip(cx.lo, cx.hi, l.o, l.d) else {
            *row.hist.entry("excluded|no interval in the box".into()).or_default() += 1;
            return;
        };
        let flat = !warped.meets(l.o, l.d, a, b);
        let mut ends = [add(l.o, l.d, a), add(l.o, l.d, b)];
        for (e, p) in ends.iter_mut().enumerate() {
            // The entry and exit points lie exactly on the box plane they were clipped by.
            for k in 0..3 {
                if l.d[k] != 0.0 {
                    let t = if e == 0 { a } else { b };
                    if t == (cx.lo[k] - l.o[k]) / l.d[k] {
                        p[k] = cx.lo[k];
                    } else if t == (cx.hi[k] - l.o[k]) / l.d[k] {
                        p[k] = cx.hi[k];
                    }
                }
            }
        }
        // From inside: one ray from `o`, its reference the distance to the exit.
        let (b, a) = if l.inside { (b, 0.0) } else { (b, a) };
        let flat = if l.inside { !warped.meets(l.o, l.d, a, b) } else { flat };
        let rays = if l.inside { vec![(l.o, l.d)] } else { vec![(ends[0], l.d), (ends[1], neg(l.d))] };
        for (p0, d) in rays {
            let r = run_trace(cx, p0, d, b - a, sc);
            row.rays += 1;
            row.flat_rays += u64::from(flat);
            let what = |extra: String| format!("start {p0:?} dir {d:?} | reference chord {:.17e} | steps {} | {extra}", b - a, r.steps);
            if let Some((k, dist, end)) = r.carry {
                let lost = r.lost.as_deref().unwrap_or("not lost");
                let then = match r.lost_dist {
                    _ if end == "Lost" => "it is itself the Lost step".to_owned(),
                    Some(x) if k + 2 == r.steps && x == 0.0 => "ordinary step, the next step is Lost with dist 0".to_owned(),
                    Some(x) => format!("ordinary step, Lost later (that step's dist {})", if x == 0.0 { "0" } else { "not 0" }),
                    None if r.lost.is_some() => format!("ordinary step, later {lost}"),
                    None => "ordinary step, the ray was not lost".to_owned(),
                };
                let z = add(p0, d, r.sum);
                let text = what(format!(
                    "{lost} | walked {:.6e} | longest step {:.6e} (step {} of {}, ends {}) | step past the chord: {} of {}, {dist:.6e}, ends {end}; {then} | reached {z:?}",
                    r.sum, r.longest, r.longest_at.0, r.steps, r.longest_at.1, k, r.steps
                ));
                for h in [
                    format!("past the chord by more than 1 cm|{}", if r.lost.is_some() { "lost" } else { "not lost" }),
                    format!("past the chord: walked, decade|{}", dec(r.sum)),
                    format!("past the chord: longest step, decade|{}", dec(r.longest)),
                    format!("past the chord: longest step is|{}", if r.longest > (b - a) + PAST { "itself longer than the chord" } else { "not longer than the chord" }),
                    format!("past the chord: longest step ends|{}", r.longest_at.1),
                    format!("past the chord: the step past it ends|{end}"),
                    format!("past the chord: then|{then}"),
                ] {
                    *row.hist.entry(h).or_default() += 1;
                }
                larger(&mut row.max_step, Some((r.longest, text.clone())));
                larger(&mut row.max_walk, Some((r.sum, text.clone())));
                if row.long.len() < LONG_KEPT {
                    row.long.push(text);
                }
            }
            if let Some((i, c, from, to, w, end)) = r.first_wrong {
                if r.lost.is_some() {
                    row.lost_wrong += 1;
                } else {
                    row.wrong += 1;
                    row.flat_wrong += u64::from(flat);
                    row.wrong_cm += u64::from(r.wrong > 1.0);
                    row.wrong_rel += u64::from(r.wrong > 1e-3 * (b - a));
                    let text = what(format!(
                        "not lost, sum {:.17e} | wrong length {:.6e} | first wrong step {i}: cell {c} from {from:.6} to {to:.6}, box {:?}, {w:.6e} outside, ends {end}",
                        r.sum, r.wrong, cx.cell_box[c]
                    ));
                    *row.hist.entry(format!("wrong cell, not lost: length, decade|{}", dec(r.wrong))).or_default() += 1;
                    row.first.entry("wrong cell").or_insert_with(|| text.clone());
                    if r.wrong > 1.0 {
                        row.first.entry("wrong cell over 1 cm").or_insert_with(|| text.clone());
                    }
                    larger(&mut row.max_wrong, Some((r.wrong, text)));
                }
            }
            if r.zero_pairs > 0 {
                row.zero += 1;
                row.flat_zero += u64::from(flat);
                row.first.entry("zero").or_insert_with(|| what(format!("{} pairs of zero-length steps", r.zero_pairs)));
            }
            if let Some(cause) = &r.lost {
                row.lost += 1;
                row.flat_lost += u64::from(flat);
                row.at_start += u64::from(r.at_start);
                let p = add(p0, d, r.sum);
                let (dist, w) = near(cx, p);
                let class = class_of(dist);
                let cw = r.last_cell.map_or(0.0, |c| {
                    cx.m.cell_faces(CellIx::new(c)).iter().map(|s| cx.warp[s.face().get()]).fold(0.0, f64::max)
                });
                // Lost on arrival (the chord is complete within the sum bound) or short of the far side of the box.
                let short = (b - a) - r.sum;
                let arrived = short.abs() <= 256.0 * (r.steps as f64 + 1.0) * EPS * cx.big;
                let along = if arrived { "at the far side (chord complete within the sum bound)".to_owned() } else { format!("short of it by {}", dec(short.abs())) };
                let cellw = if r.last_cell.is_none() { "no cell".into() } else if cw == 0.0 { "flat cell".to_owned() } else { dec(cw) };
                for k in [
                    format!("class|{class}"),
                    format!("where along the chord|{along}"),
                    format!("first step|{}", if r.steps <= 1 && r.sum == 0.0 { "lost on the first step, nothing walked" } else { "later" }),
                    format!("signed difference|{}", if arrived { "within the sum bound" } else if short > 0.0 { "walked less than the chord" } else { "walked more than the chord" }),
                    format!("cause by difference|{cause} / {along}"),
                    format!("cause|{cause}"),
                    format!("cause by class|{cause} / {class}"),
                    format!("warp of the last cell|{cellw}"),
                    format!("distance to nearest edge|{}", dec(dist[1])),
                    format!("warp of the nearest warped face within 1e-3|{}", if w > 0.0 { dec(w) } else { "none".into() }),
                ] {
                    *row.hist.entry(k).or_default() += 1;
                }
                if class == "warped face" {
                    // The measured edge distance beside the class: how far beyond `NEAR` these points are from an edge.
                    *row.hist.entry(format!("warped face class: distance to nearest edge|{:.2e}", dist[1])).or_default() += 1;
                    row.first.entry("lost on a warped face").or_insert_with(|| {
                        what(format!("{cause} at {p:?} | distance to edge {:.17e} warped face {:.3e}", dist[1], dist[2]))
                    });
                }
                if r.sum > 2.0 * (b - a) {
                    row.first.entry("lost after more than twice the chord").or_insert_with(|| {
                        what(format!("{cause} after sum {:.17e}, longest single step {:.6e}, at {p:?} | class {class} | warp of the last cell {cw:.3e}", r.sum, r.longest))
                    });
                    *row.hist.entry(format!("walked more than twice the chord, by cause|{cause}")).or_default() += 1;
                }
                if !arrived {
                    row.first.entry("lost in flight").or_insert_with(|| {
                        what(format!("{cause} after sum {:.17e} at {p:?} | class {class} | warp of the last cell {cw:.3e}", r.sum))
                    });
                }
                if flat {
                    row.first.entry("lost in flat part").or_insert_with(|| {
                        what(format!("{cause} after sum {:.17e} at {p:?} | class {class} | warp of the last cell {cw:.3e}", r.sum))
                    });
                }
                row.first.entry("lost").or_insert_with(|| {
                    what(format!(
                        "{cause} after sum {:.17e} at {p:?} | class {class} | distance to vertex {:.3e} edge {:.3e} warped face {:.3e} (warp {w:.3e}) flat face {:.3e} | warp of the last cell {cw:.3e}",
                        r.sum, dist[0], dist[1], dist[2], dist[3]
                    ))
                });
                continue;
            }
            if (r.sum - (b - a)).abs() > 256.0 * (r.steps as f64 + 1.0) * EPS * cx.big {
                row.sum += 1;
                row.flat_sum += u64::from(flat);
                *row.hist.entry(format!("size of the chord sum error over the bound|{}", dec((r.sum - (b - a)).abs()))).or_default() += 1;
                row.first.entry("sum").or_insert_with(|| what(format!("sum {:.17e} error {:.3e}", r.sum, (r.sum - (b - a)).abs())));
            }
        }
    }

    fn run_lines(cx: &Mesh16, warped: &Warped, mesh: &str, name: &str, set: &Set, t0: Instant) {
        let parts: Vec<BTreeMap<u32, Row>> = set
            .lines
            .par_chunks(64)
            .map_init(Scratch::new, |sc, ch| {
                let mut rows: BTreeMap<u32, Row> = BTreeMap::new();
                for l in ch {
                    one_line(cx, warped, l, rows.entry(l.key).or_default(), sc);
                }
                rows
            })
            .collect();
        let mut rows: BTreeMap<u32, Row> = BTreeMap::new();
        for p in parts {
            for (k, v) in p {
                rows.entry(k).or_default().merge(v);
            }
        }
        for (k, r) in &rows {
            let key = &set.keys[*k as usize];
            println!(
                "W616|{mesh}|{name}|{key}|rays {}|lost {}|lost at start {}|zero {}|sum {}|flat part rays {}|flat lost {}|flat zero {}|flat sum {}|wrong {}|wrong over 1 cm {}|wrong over 1e-3 chord {}|flat wrong {}|lost with wrong {}",
                r.rays, r.lost, r.at_start, r.zero, r.sum, r.flat_rays, r.flat_lost, r.flat_zero, r.flat_sum, r.wrong, r.wrong_cm, r.wrong_rel, r.flat_wrong, r.lost_wrong
            );
            for (h, v) in &r.hist {
                println!("W616|{mesh}|{name}|{key}|hist|{h}|{v}");
            }
            for (h, v) in &r.first {
                println!("W616|{mesh}|{name}|{key}|first {h}|{v}");
            }
            for (h, m) in [("longest step", &r.max_step), ("longest walk", &r.max_walk), ("wrong length", &r.max_wrong)] {
                if let Some((v, t)) = m {
                    println!("W616|{mesh}|{name}|{key}|first max {h}|{v:.6e} | {t}");
                }
            }
            for (i, t) in r.long.iter().enumerate() {
                println!("W616|{mesh}|{name}|{key}|first past {i}|{t}");
            }
        }
        stamp(&format!("{mesh} {name}"), t0);
    }

    // ---- the sets ---------------------------------------------------------------------------------------------------------

    /// `j h` for every integer `j` with `|j h| < half - MARGIN`.
    fn grid(h: f64, half: f64) -> Vec<f64> {
        let n = (half / h).ceil() as i64 + 1;
        (-n..=n).map(|j| j as f64 * h).filter(|c| c.abs() < half - MARGIN).collect()
    }

    const PITCHES: [(&str, f64); 6] =
        [("P/2", PIN / 2.0), ("P/4", PIN / 4.0), ("P/8", PIN / 8.0), ("P/16", PIN / 16.0), ("P/64", PIN / 64.0), ("0.1", 0.1)];

    /// (a) lines parallel to each axis, from the lower face of the box.
    fn set_a(lo: V3, hi: V3) -> Set {
        let mut s = Set::new();
        let za: Vec<f64> = (1..64).map(|j| hi[2] * f64::from(j) / 64.0).collect();
        for axis in [2usize, 0, 1] {
            for (pn, h) in PITCHES {
                for off in OFFS9 {
                    let k = s.key(format!("axis {}|pitch {pn}|offset {off:+e}", ["x", "y", "z"][axis]));
                    let mut d = [0.0; 3];
                    d[axis] = 1.0;
                    let across = grid(h, hi[0]);
                    if axis == 2 {
                        for &x in &across {
                            for &y in &across {
                                s.lines.push(Line { key: k, o: [x + off, y + off, lo[2]], d, inside: false });
                            }
                        }
                    } else {
                        for &c in &across {
                            for &z in &za {
                                let mut o = [lo[0], lo[1], z + off];
                                o[1 - axis] = c + off;
                                s.lines.push(Line { key: k, o, d, inside: false });
                            }
                        }
                    }
                }
            }
        }
        s
    }

    /// The cyclic-tracking laydown of one azimuthal angle in the square of the box: start points and directions (both mirrors).
    fn cyclic(lo: V3, hi: V3, n: usize, spacing: f64) -> Vec<([f64; 2], [f64; 2])> {
        let w = hi[0] - lo[0];
        let mut out = Vec::new();
        for j in 0..2 * n {
            let phi = (j as f64 + 0.5) * std::f64::consts::PI / (4.0 * n as f64);
            let nx = (w / spacing * phi.sin()) as usize + 1;
            let ny = (w / spacing * phi.cos()) as usize + 1;
            let eff = (nx as f64 / ny as f64).atan();
            let (s, c) = eff.sin_cos();
            for mirror in [false, true] {
                let (dx, x0) = if mirror { (-c, hi[0]) } else { (c, lo[0]) };
                for i in 0..nx {
                    out.push(([lo[0] + (i as f64 + 0.5) * w / nx as f64, lo[1]], [dx, s]));
                }
                for i in 0..ny {
                    out.push(([x0, lo[1] + (i as f64 + 0.5) * w / ny as f64], [dx, s]));
                }
            }
        }
        out
    }

    /// (b) characteristic rays: n angles per octant, spacing 0.05, four polar angles, 16 seeded heights.
    fn set_b(lo: V3, hi: V3) -> Set {
        let mut s = Set::new();
        let mut rng = SplitMix64(SEED);
        let zs: Vec<f64> = (0..16).map(|_| 1.0 + (rng.unit() * 0.5 + 0.5) * (hi[2] - 2.0)).collect();
        println!("W616|set b|seeded heights|{zs:?}");
        let polar: [(&str, f64); 4] = [("horizontal", 1.0), ("sin 0.932954", 0.932954), ("sin 0.537707", 0.537707), ("sin 0.166648", 0.166648)];
        for n in [4usize, 8, 16, 32] {
            let tracks = cyclic(lo, hi, n, 0.05);
            for (pn, st) in polar {
                let k = s.key(format!("{n} angles per octant|polar {pn}"));
                let ct = if st == 1.0 { 0.0 } else { (1.0 - st * st).sqrt() };
                for &z in &zs {
                    for &(p, d) in &tracks {
                        s.lines.push(Line { key: k, o: [p[0], p[1], z], d: [d[0] * st, d[1] * st, ct], inside: false });
                    }
                }
            }
        }
        s
    }

    /// (c) exactly vertical lines through the vertices, cap face centres, edge midpoints and side face centres of one layer
    /// of THIS mesh.
    fn set_c(m: &dyn MeshRead, lv: &[f64], picks: [(&str, usize); 2], lo: V3, hi: V3) -> Set {
        let mut s = Set::new();
        for (ln, l) in picks {
            let mut sub_sets: [(&str, BTreeSet<[u64; 2]>); 4] =
                [("vertex", BTreeSet::new()), ("cap face centre", BTreeSet::new()), ("edge midpoint", BTreeSet::new()), ("side face centre", BTreeSet::new())];
            let bits = |p: V3| [p[0].to_bits(), p[1].to_bits()];
            for v in 0..m.count(MeshEntityKind::Vertex) {
                let p = pt(m, v);
                if level_of(lv, p[2]) == l {
                    sub_sets[0].1.insert(bits(p));
                }
            }
            for f in 0..m.count(MeshEntityKind::Face) {
                let q = loop_pts(m, FaceIx::new(f));
                let at: Vec<usize> = q.iter().map(|p| level_of(lv, p[2])).collect();
                let n = q.len() as f64;
                let c = q.iter().fold([0.0; 3], |a, p| add(a, *p, 1.0 / n));
                if at.iter().all(|&k| k == l) {
                    sub_sets[1].1.insert(bits(c));
                    for i in 0..q.len() {
                        let (a, b) = (q[i], q[(i + 1) % q.len()]);
                        // Order the ends, so that the midpoint of a shared edge is one bit pattern.
                        let (a, b) = if bits(a) <= bits(b) { (a, b) } else { (b, a) };
                        sub_sets[2].1.insert(bits([(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5, 0.0]));
                    }
                } else if at.iter().min() == Some(&l) {
                    sub_sets[3].1.insert(bits(c));
                }
            }
            for (sn, set) in &sub_sets {
                for off in OFFS9 {
                    let k = s.key(format!("layer {ln}|{sn}|offset {off:+e}"));
                    let mut out = 0u64;
                    for b in set {
                        let (x, y) = (f64::from_bits(b[0]), f64::from_bits(b[1]));
                        if x.abs() >= hi[0] - MARGIN || y.abs() >= hi[1] - MARGIN {
                            out += 1;
                            continue;
                        }
                        s.lines.push(Line { key: k, o: [x + off, y + off, lo[2]], d: [0.0, 0.0, 1.0], inside: false });
                    }
                    if off == 0.0 {
                        println!("W616|set c|layer {ln} (z {:.6})|{sn}|points {}|on or beside the box faces, not used {out}", lv[l], set.len());
                    }
                }
            }
        }
        s
    }

    /// The interior vertex levels that carry at least 1,000 vertices: the axial planes of the mesh.
    fn planes(m: &dyn MeshRead, lv: &[f64]) -> Vec<f64> {
        let mut n = vec![0usize; lv.len()];
        for z in m.coords().z {
            n[level_of(lv, *z)] += 1;
        }
        (1..lv.len() - 1).filter(|&k| n[k] >= 1000).map(|k| lv[k]).collect()
    }

    /// (d) lines lying in the axial planes of the mesh, and shifted off them.
    fn set_d(pl: &[f64], lo: V3, hi: V3) -> Set {
        let mut s = Set::new();
        let across = grid(PIN / 8.0, hi[0]);
        let tracks = cyclic(lo, hi, 4, 0.2);
        println!("W616|set d|interior planes {}|axis positions {}|cyclic tracks per plane {}", pl.len(), across.len(), tracks.len());
        for off in OFFS9 {
            let kx = s.key(format!("axis x and y|offset {off:+e}"));
            let kc = s.key(format!("4 angles per octant|offset {off:+e}"));
            for &z0 in pl {
                let z = z0 + off;
                for &c in &across {
                    s.lines.push(Line { key: kx, o: [lo[0], c, z], d: [1.0, 0.0, 0.0], inside: false });
                    s.lines.push(Line { key: kx, o: [c, lo[1], z], d: [0.0, 1.0, 0.0], inside: false });
                }
                for &(p, d) in &tracks {
                    s.lines.push(Line { key: kc, o: [p[0], p[1], z], d: [d[0], d[1], 0.0], inside: false });
                }
            }
        }
        s
    }

    // ---- the sets added after the review (their definitions are fixed here, before their first run) ----------------------

    type P3 = [u64; 3];
    fn bits3(p: V3) -> P3 {
        p.map(f64::to_bits)
    }
    fn of_bits(p: P3) -> V3 {
        p.map(f64::from_bits)
    }

    /// Not within `MARGIN` of an x or y box face.
    fn well_inside(p: V3, hi: V3) -> bool {
        p[0].abs() < hi[0] - MARGIN && p[1].abs() < hi[1] - MARGIN
    }

    fn centre(q: &[V3]) -> V3 {
        q.iter().fold([0.0; 3], |a, p| add(a, *p, 1.0 / q.len() as f64))
    }

    /// An edge as the pair of its ends, ordered by bit pattern.
    fn edge_key(a: V3, b: V3) -> (P3, P3) {
        let (a, b) = (bits3(a), bits3(b));
        if a <= b { (a, b) } else { (b, a) }
    }

    /// The faces whose lowest vertex is on level `l`: their loop and whether the whole face lies in the level (a cap face).
    fn faces_on(m: &dyn MeshRead, lv: &[f64], l: usize) -> Vec<(Vec<V3>, bool)> {
        (0..m.count(MeshEntityKind::Face))
            .filter(|&f| level_of(lv, face_box(m, f).0[2]) == l)
            .map(|f| {
                let q = loop_pts(m, FaceIx::new(f));
                let cap = q.iter().all(|p| level_of(lv, p[2]) == l);
                (q, cap)
            })
            .collect()
    }

    /// (e) rays that START INSIDE: at the vertices, cap face centres, side face centres and edge midpoints of the level, six
    /// directions, one sense.
    fn set_e(m: &dyn MeshRead, lv: &[f64], l: usize, hi: V3) -> Set {
        let mut pts: [BTreeSet<P3>; 4] = Default::default();
        for v in 0..m.count(MeshEntityKind::Vertex) {
            let p = pt(m, v);
            if level_of(lv, p[2]) == l {
                pts[0].insert(bits3(p));
            }
        }
        for (q, cap) in faces_on(m, lv, l) {
            pts[if cap { 1 } else { 2 }].insert(bits3(centre(&q)));
            for i in 0..q.len() {
                let (a, b) = edge_key(q[i], q[(i + 1) % q.len()]);
                let (a, b) = (of_bits(a), of_bits(b));
                pts[3].insert(bits3([0, 1, 2].map(|k| 0.5 * (a[k] + b[k]))));
            }
        }
        let r2 = std::f64::consts::FRAC_1_SQRT_2;
        let dirs: [(&str, V3); 6] = [
            ("+z", [0.0, 0.0, 1.0]),
            ("-z", [0.0, 0.0, -1.0]),
            ("+x", [1.0, 0.0, 0.0]),
            ("-y", [0.0, -1.0, 0.0]),
            ("45 degrees", [r2, r2, 0.0]),
            ("generic (0.3,-0.5,0.7)", unit([0.3, -0.5, 0.7])),
        ];
        let mut s = Set::new();
        for (name, set) in ["vertex", "cap face centre", "side face centre", "edge midpoint"].iter().zip(&pts) {
            for (dn, d) in dirs {
                let key = s.key(format!("{name}|direction {dn}"));
                for p in set.iter().map(|b| of_bits(*b)).filter(|p| well_inside(*p, hi)) {
                    s.lines.push(Line { key, o: p, d, inside: true });
                }
            }
        }
        s
    }

    /// (f) lines ALONG the edges of the level: each distinct cap edge, column edge (changes z, runs less than 1e-3
    /// horizontally, lower end on the level) and side face diagonal (both, of the quadrilaterals), both ends away from the
    /// x and y box faces.
    fn set_f(m: &dyn MeshRead, lv: &[f64], l: usize, hi: V3) -> Set {
        let mut edges: [BTreeSet<(P3, P3)>; 3] = Default::default();
        for f in 0..m.count(MeshEntityKind::Face) {
            let q = loop_pts(m, FaceIx::new(f));
            for i in 0..q.len() {
                let (a, b) = (q[i], q[(i + 1) % q.len()]);
                let low = if a[2] <= b[2] { a[2] } else { b[2] };
                if (a[2] - b[2]).abs() > 1e-9 && (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-3 && level_of(lv, low) == l {
                    edges[1].insert(edge_key(a, b));
                }
            }
        }
        for (q, cap) in faces_on(m, lv, l) {
            if cap {
                for i in 0..q.len() {
                    edges[0].insert(edge_key(q[i], q[(i + 1) % q.len()]));
                }
            } else if q.len() == 4 {
                edges[2].insert(edge_key(q[0], q[2]));
                edges[2].insert(edge_key(q[1], q[3]));
            }
        }
        let mut s = Set::new();
        for (name, set) in ["cap edge", "column edge", "side face diagonal"].iter().zip(&edges) {
            let key = s.key(format!("along a {name}"));
            for (a, b) in set {
                let (a, b) = (of_bits(*a), of_bits(*b));
                if well_inside(a, hi) && well_inside(b, hi) {
                    s.lines.push(Line { key, o: a, d: unit(sub(b, a)), inside: false });
                }
            }
        }
        s
    }

    /// (g) vertical lines in the grid wall planes x or y = +-0.61015 and their pin shifts, at P/64 along the plane.
    fn set_g(lo: V3, hi: V3) -> Set {
        let mut s = Set::new();
        let w = 0.61015;
        for c in [-w - PIN, -w, w, w - PIN, PIN - w, PIN + w] {
            if c.abs() >= hi[0] - MARGIN {
                continue;
            }
            let kx = s.key(format!("plane x = {c:+.5}"));
            let ky = s.key(format!("plane y = {c:+.5}"));
            for j in grid(PIN / 64.0, hi[0]) {
                s.lines.push(Line { key: kx, o: [c, j, lo[2]], d: [0.0, 0.0, 1.0], inside: false });
                s.lines.push(Line { key: ky, o: [j, c, lo[2]], d: [0.0, 0.0, 1.0], inside: false });
            }
        }
        s
    }

    /// (h) horizontal rows of side face centres of the level: in the plane of the face (along its longest horizontal edge),
    /// x-parallel and y-parallel, each through the centre.
    fn set_h(m: &dyn MeshRead, lv: &[f64], l: usize, hi: V3) -> Set {
        let mut s = Set::new();
        let kp = s.key("in the plane of the side face".into());
        let kx = s.key("x-parallel".into());
        let ky = s.key("y-parallel".into());
        for (q, cap) in faces_on(m, lv, l) {
            let c = centre(&q);
            if cap || !well_inside(c, hi) {
                continue;
            }
            let mut best: V3 = [0.0; 3];
            for i in 0..q.len() {
                let e = sub(q[(i + 1) % q.len()], q[i]);
                if e[0].hypot(e[1]) > best[0].hypot(best[1]) {
                    best = [e[0], e[1], 0.0];
                }
            }
            s.lines.push(Line { key: kp, o: c, d: unit(best), inside: false });
            s.lines.push(Line { key: kx, o: c, d: [1.0, 0.0, 0.0], inside: false });
            s.lines.push(Line { key: ky, o: c, d: [0.0, 1.0, 0.0], inside: false });
        }
        s
    }

    /// (i) vertical lines through the vertices of the level with INDEPENDENT offsets of x and y.
    fn set_i(m: &dyn MeshRead, lv: &[f64], l: usize, lo: V3, hi: V3) -> Set {
        let mut xy: BTreeSet<[u64; 2]> = BTreeSet::new();
        for v in 0..m.count(MeshEntityKind::Vertex) {
            let p = pt(m, v);
            if level_of(lv, p[2]) == l && well_inside(p, hi) {
                xy.insert([p[0].to_bits(), p[1].to_bits()]);
            }
        }
        let mut s = Set::new();
        for off in [1e-12, 1e-9, 1e-6, 1e-3] {
            for (name, dx, dy) in [("x only", off, 0.0), ("y only", 0.0, off), ("x and -y", off, -off), ("0.8,0.6", 0.8 * off, 0.6 * off)] {
                let key = s.key(format!("offset {off:e}|{name}"));
                for b in &xy {
                    let (x, y) = (f64::from_bits(b[0]), f64::from_bits(b[1]));
                    s.lines.push(Line { key, o: [x + dx, y + dy, lo[2]], d: [0.0, 0.0, 1.0], inside: false });
                }
            }
        }
        s
    }

    /// (j) lines in the tangent plane of a non-planar face through its centre (the kind of the red gate `graze_accept.rs`):
    /// 20,000 seeded draws over the non-planar faces of all levels, a random direction in the plane of the mean normal whose
    /// first axis points to vertex 0 (not projected, so out of that plane by no more than the warp). Both ends; a draw within
    /// `MARGIN` of an x or y box face is left out. Ported from the second review (its set `own`, N1), same seed, same lines.
    /// `warp` is that of the unmodified mesh, the coordinates are those of the mesh that is traced.
    fn set_j(m: &dyn MeshRead, warp: &[f64], hi: V3) -> Set {
        let mut s = Set::new();
        let mut rng = SplitMix64(0x5eed_0002);
        let mut u = move || rng.unit() * 0.5 + 0.5;
        let faces: Vec<usize> = (0..warp.len()).filter(|&f| warp[f] > 0.0).collect();
        let k = s.key("tangent at a warped face centre, any level".into());
        for _ in 0..20_000 {
            let f = faces[((u() * faces.len() as f64) as usize).min(faces.len() - 1)];
            let q = loop_pts(m, FaceIx::new(f));
            let c = centre(&q);
            let mut n = [0.0; 3];
            for i in 0..q.len() {
                n = add(n, cross(sub(q[i], c), sub(q[(i + 1) % q.len()], c)), 1.0);
            }
            let e1 = unit(sub(q[0], c));
            let e2 = cross(unit(n), e1);
            let a = u() * std::f64::consts::TAU;
            let d = unit(add([e1[0] * a.cos(), e1[1] * a.cos(), e1[2] * a.cos()], e2, a.sin()));
            if well_inside(c, hi) {
                s.lines.push(Line { key: k, o: c, d, inside: false });
            }
        }
        s
    }

    /// Prefix every row key of a set with a level.
    fn at_level(mut s: Set, z: f64) -> Set {
        for k in &mut s.keys {
            *k = format!("z {z:.6}|{k}");
        }
        s
    }

    // ---- the sets added after the third review (ported from its harness; fixed here before their first run here) ----------

    /// (dp) the lines of set d, one key per warped axial plane (the other planes together) and per offset. Same lines as d.
    fn set_dp(pl: &[f64], warped_z: &[f64], lo: V3, hi: V3) -> Set {
        let mut s = Set::new();
        for &z0 in pl {
            let name = if warped_z.contains(&z0) { format!("z {z0:.4}") } else { "other planes".to_owned() };
            let base = set_d(&[z0], lo, hi);
            for l in &base.lines {
                let key = s.key(format!("{name}|{}", base.keys[l.key as usize]));
                s.lines.push(Line { key, ..*l });
            }
        }
        s
    }

    /// (kp) set b's laydown (spacing 0.05, horizontal) lying IN each warped axial plane, 4, 8, 16 and 32 angles per octant.
    fn set_kp(warped_z: &[f64], lo: V3, hi: V3) -> Set {
        let mut s = Set::new();
        for n in [4usize, 8, 16, 32] {
            let tracks = cyclic(lo, hi, n, 0.05);
            for &z in warped_z {
                let key = s.key(format!("z {z:.4}|{n} angles"));
                for &(p, d) in &tracks {
                    s.lines.push(Line { key, o: [p[0], p[1], z], d: [d[0], d[1], 0.0], inside: false });
                }
            }
        }
        s
    }

    /// (km) laydowns at layer mid heights (between axial planes, 40 < z < 403): the box laydown (8 angles) at every second
    /// mid height, and the laydown cyclic in ONE PIN CELL at every fourth, repeated in the three pins of the row y = -P.
    fn set_km(pl: &[f64], lo: V3, hi: V3) -> Set {
        let mids: Vec<f64> = pl.windows(2).map(|w| 0.5 * (w[0] + w[1])).filter(|z| *z > 40.0 && *z < 403.0).collect();
        let mut s = Set::new();
        let tracks = cyclic(lo, hi, 8, 0.05);
        let key = s.key("box laydown, 8 angles".to_owned());
        for &(p, d) in &tracks {
            for &z in mids.iter().step_by(2) {
                s.lines.push(Line { key, o: [p[0], p[1], z], d: [d[0], d[1], 0.0], inside: false });
            }
        }
        for n in [4usize, 8, 16] {
            let tracks = cyclic([-PIN / 2.0, -PIN / 2.0, 0.0], [PIN / 2.0, PIN / 2.0, 0.0], n, 0.05);
            for st in [1.0f64, 0.798184, 0.166648] {
                let key = s.key(format!("pin laydown, {n} angles, sin {st}"));
                let ct = if st == 1.0 { 0.0 } else { (1.0 - st * st).sqrt() };
                for &z in mids.iter().step_by(4) {
                    for i in -1..=1 {
                        for &(p, d) in &tracks {
                            s.lines.push(Line { key, o: [p[0] + f64::from(i) * PIN, p[1] - PIN, z], d: [d[0] * st, d[1] * st, ct], inside: false });
                        }
                    }
                }
            }
        }
        s
    }

    /// (pr) the rows of a plot slice in a vertical plane: x- and y-parallel, z = 40 + 0.1 i up to 402.9, at seven positions.
    fn set_pr(lo: V3, hi: V3) -> Set {
        let mut s = Set::new();
        for i in 0..3630 {
            let z = 40.0 + 0.1 * f64::from(i);
            let zone = if z < 99.0 { "z 40 to 99" } else if z > 364.0 { "z 364 to 403" } else { "z between" };
            for c in [-PIN, 0.0, PIN, PIN / 2.0, -PIN / 2.0, -0.61015, 0.61015] {
                let key = s.key(format!("x-parallel at y = {c:.5}|{zone}"));
                s.lines.push(Line { key, o: [lo[0], c, z], d: [1.0, 0.0, 0.0], inside: false });
                let key = s.key(format!("y-parallel at x = {c:.5}|{zone}"));
                s.lines.push(Line { key, o: [c, lo[1], z], d: [0.0, 1.0, 0.0], inside: false });
            }
        }
        s
    }

    /// (ap) the x- and y-parallel lines of set a at offset 0 (grids P/64, which holds the coarser pitch grids, and 0.1),
    /// keyed by position and by z zone. Same lines as set a's.
    fn set_ap(lo: V3, hi: V3) -> Set {
        let mut s = Set::new();
        for axis in [0usize, 1] {
            for (pn, h) in [PITCHES[4], PITCHES[5]] {
                for &c in &grid(h, hi[0]) {
                    for j in 1..64 {
                        let z = hi[2] * f64::from(j) / 64.0;
                        let zone = match z {
                            z if z < 40.52 => "z below 40.52",
                            z if z < 99.0 => "z 40.52 to 99",
                            z if z < 364.0 => "z 99 to 364",
                            z if z < 402.51 => "z 364 to 402.51",
                            _ => "z above 402.51",
                        };
                        let key = s.key(format!("axis {}|grid {pn}|position {c:.5}|{zone}", ["x", "y"][axis]));
                        let mut d = [0.0; 3];
                        d[axis] = 1.0;
                        let mut o = [lo[0], lo[1], z];
                        o[1 - axis] = c;
                        s.lines.push(Line { key, o, d, inside: false });
                    }
                }
            }
        }
        s
    }

    // ---- the run ----------------------------------------------------------------------------------------------------------

    fn bbox(m: &dyn MeshRead) -> (V3, V3) {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for v in 0..m.count(MeshEntityKind::Vertex) {
            let p = pt(m, v);
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (lo, hi)
    }

    /// Box check, volumes, tracker build, face grid. The analytic reference is compared with the boundary fan triangles.
    fn prepare<'a>(m: &'a dyn MeshRead, name: &str, t0: Instant) -> Mesh16<'a> {
        let (lo, hi) = bbox(m);
        let big = (0..3).map(|k| lo[k].abs().max(hi[k].abs())).fold(0.0, f64::max);
        let nf = m.count(MeshEntityKind::Face);
        let mut bnd = Bnd { lo: Vec::new(), hi: Vec::new(), tris: Vec::new() };
        for f in 0..nf {
            if m.face_right(FaceIx::new(f)).is_none() {
                let l = loop_pts(m, FaceIx::new(f));
                let (a, b) = face_box(m, f);
                bnd.lo.push(a);
                bnd.hi.push(b);
                bnd.tris.push(fan(&l));
            }
        }
        let vols: Vec<f64> = (0..m.count(MeshEntityKind::Cell)).into_par_iter().map(|c| cell_volume(m, CellIx::new(c))).collect();
        let box_volume = (hi[0] - lo[0]) * (hi[1] - lo[1]) * (hi[2] - lo[2]);
        println!(
            "W616|{name}|box {lo:?} {hi:?}|boundary faces {}|boundary vertex off a box plane at most {:.3e}|cells with volume not positive {}|total volume over box volume minus 1 {:.3e}",
            bnd.lo.len(),
            off_box(m, lo, hi),
            vols.iter().filter(|v| **v <= 0.0).count(),
            vols.iter().sum::<f64>() / box_volume - 1.0
        );
        let mut rng = SplitMix64(SEED ^ 0xbeef);
        let mut lines = Vec::new();
        while lines.len() < 2000 {
            let o = [0, 1, 2].map(|k| lo[k] + (rng.unit() * 0.5 + 0.5) * (hi[k] - lo[k]));
            let d = unit([rng.unit(), rng.unit(), rng.unit()]);
            lines.push((o, d));
        }
        let worst = lines
            .par_iter()
            .map(|&(o, d)| {
                let h = bnd.hits(o, d);
                match (clip(lo, hi, o, d), h.len()) {
                    (Some((a, b)), 2) => (h[0] - a).abs().max((h[1] - b).abs()),
                    _ => f64::INFINITY,
                }
            })
            .reduce(|| 0.0, f64::max);
        println!("W616|{name}|analytic box reference against the boundary fan triangles, 2000 seeded lines|largest difference of a crossing {worst:.3e}");
        let t = build(m);
        println!("W616|{name}|tracker|cells {}|faceted (non-planar) faces {}|convex cells {}", t.info().cells, t.info().faceted_faces, t.info().convex_cells);
        let boxes: Vec<(u32, V3, V3)> = (0..nf)
            .map(|f| {
                let (a, b) = face_box(m, f);
                (f as u32, a, b)
            })
            .collect();
        let faces = Grid::new(lo, hi, &boxes);
        let warp = warps(m);
        stamp(&format!("prepare {name}"), t0);
        let cell_box: Vec<(V3, V3)> = (0..m.count(MeshEntityKind::Cell))
            .into_par_iter()
            .map(|c| {
                let (mut a, mut b) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
                for s in m.cell_faces(CellIx::new(c)) {
                    let (p, q) = face_box(m, s.face().get());
                    for k in 0..3 {
                        a[k] = a[k].min(p[k]);
                        b[k] = b[k].max(q[k]);
                    }
                }
                (a, b)
            })
            .collect();
        Mesh16 { m, t, warp, faces, lo, hi, big, cell_box }
    }

    /// The vertex level that is the lowest level of the most non-planar faces: the lowest such.
    fn warped_layer(m: &dyn MeshRead, lv: &[f64], warp: &[f64]) -> (usize, Vec<usize>) {
        let mut per = vec![0usize; lv.len()];
        for f in 0..m.count(MeshEntityKind::Face) {
            if warp[f] > 0.0 {
                per[level_of(lv, face_box(m, f).0[2])] += 1;
            }
        }
        let best = (0..per.len()).max_by(|&a, &b| per[a].cmp(&per[b]).then(b.cmp(&a))).unwrap_or(0);
        (best, per)
    }

    /// What the column straightening does at each limit: is the result flat, positive, the same box?
    fn survey_control(m: &dyn MeshRead) {
        let (lo, hi) = bbox(m);
        let mut runs: BTreeMap<String, u64> = BTreeMap::new();
        for f in 0..m.count(MeshEntityKind::Face) {
            let l = loop_pts(m, FaceIx::new(f));
            for i in 0..l.len() {
                let (p, q) = (l[i], l[(i + 1) % l.len()]);
                if (p[2] - q[2]).abs() > 1e-9 {
                    *runs.entry(dec((p[0] - q[0]).hypot(p[1] - q[1]))).or_default() += 1;
                }
            }
        }
        println!("W616|control|horizontal run of the edges that change z, by decade|{runs:?}");
        for limit in [1e-6, 1e-3, 1e-2, 0.06] {
            let s = straighten(m, limit);
            let np = warps(&s).iter().filter(|w| **w > 0.0).count();
            let vols: Vec<f64> = (0..s.count(MeshEntityKind::Cell)).into_par_iter().map(|c| cell_volume(&s, CellIx::new(c))).collect();
            println!(
                "W616|control|limit {limit:e}|non-planar faces {np}|cells with volume not positive {}|total volume over box volume minus 1 {:.3e}|boundary vertex off a box plane at most {:.3e}",
                vols.iter().filter(|v| **v <= 0.0).count(),
                vols.iter().sum::<f64>() / ((hi[0] - lo[0]) * (hi[1] - lo[1]) * (hi[2] - lo[2])) - 1.0,
                off_box(&s, lo, hi)
            );
        }
    }

    /// Largest distance of a boundary face's vertices from the one box plane they are nearest to (per face).
    fn off_box(m: &dyn MeshRead, lo: V3, hi: V3) -> f64 {
        let mut worst = 0.0f64;
        for f in 0..m.count(MeshEntityKind::Face) {
            if m.face_right(FaceIx::new(f)).is_none() {
                let (a, b) = face_box(m, f);
                let d = (0..3).map(|k| (b[k] - lo[k]).abs().min((hi[k] - a[k]).abs())).fold(f64::INFINITY, f64::min);
                worst = worst.max(d);
            }
        }
        worst
    }

    fn survey(m: &dyn MeshRead, lv: &[f64], per: &[usize]) {
        println!("W616|survey|vertex levels {}", lv.len());
        let mut n = vec![0usize; lv.len()];
        for z in m.coords().z {
            n[level_of(lv, *z)] += 1;
        }
        for k in 0..lv.len() {
            println!("W616|survey|level {k}|z {:.9}|vertices {}|non-planar faces whose lowest vertex is here {}", lv[k], n[k], per[k]);
        }
        let warp = warps(m);
        let mut pins: BTreeMap<(i32, i32), (usize, usize)> = BTreeMap::new();
        for f in 0..m.count(MeshEntityKind::Face) {
            let (a, b) = face_box(m, f);
            let pin = |k: usize| (((a[k] + b[k]) * 0.5) / PIN).round() as i32;
            let e = pins.entry((pin(0), pin(1))).or_default();
            e.0 += 1;
            e.1 += usize::from(warp[f] > 0.0);
        }
        for (p, (all, np)) in pins {
            println!("W616|survey|pin {p:?}|faces {all}|non-planar {np}");
        }
        // How exactly the deck's positions are met by vertex coordinates.
        for axis in [0usize, 1] {
            let mut c = if axis == 0 { m.coords().x.to_vec() } else { m.coords().y.to_vec() };
            c.sort_by(f64::total_cmp);
            c.dedup();
            let near = |v: f64| {
                let i = c.partition_point(|x| *x < v);
                [i.checked_sub(1), Some(i)].into_iter().flatten().filter_map(|i| c.get(i)).map(|x| (x - v).abs()).fold(f64::INFINITY, f64::min)
            };
            for (name, v) in [("pin centre 0", 0.0), ("pin centre P", PIN), ("pin boundary P/2", PIN / 2.0), ("pin boundary -P/2", -PIN / 2.0), ("grid wall 0.61015", 0.61015)] {
                println!("W616|survey|{}|{name}|distance to the nearest vertex coordinate {:.3e}", ["x", "y"][axis], near(v));
            }
        }
    }

    #[test]
    #[ignore]
    fn w616_lattice() {
        let t0 = Instant::now();
        let mode = std::env::var("W616_MODE").unwrap_or_else(|_| "survey".into());
        let sets = std::env::var("W616_SETS").unwrap_or_else(|_| "a,b,c,d,e,f,g,h,i,j,el,fl,hl,il,dp,kp,km,pr,ap".into());
        let has = |s: &str| sets.split(',').any(|x| x == s);
        let body = format!("{SIZING}let au = mesh.auto(strategy: \"prism\")\n");
        let mut s = imported(&mini());
        let v = script(
            &mut s,
            &format!("{body}let pl = mesh.plan(targets: all volumes)\nlet m = mesh.run(targets: all volumes)\nprint \"mesh\", m.mesh[0]\n{CYL}for f in cyl {{\n  print \"cyl\", f\n}}\n"),
        );
        let out = v["output"].as_str().unwrap_or_default().to_owned();
        let id: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().unwrap_or_else(|_| panic!("mesh id"));
        let cyl: Vec<String> = lines(&out, "cyl").map(str::to_owned).collect();
        stamp("mesh.run", t0);
        if mode == "survey" {
            let st = s.workspace().state();
            let m = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
            println!("W616|survey|before preserve_volume|faceted faces {}", build(m).info().faceted_faces);
        }
        s.call(Request::Apply { op: "mesh.preserve_volume".into(), params: serde_json::json!({"mesh": id.to_string(), "surfaces": cyl}), version: None })
            .unwrap_or_else(|e| panic!("preserve: {e} {}", e.data));
        stamp("preserve_volume", t0);
        let st = s.workspace().state();
        let m = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
        let lv = levels(m);
        let warped_faces = warps(m);
        let (lw, per) = warped_layer(m, &lv, &warped_faces);
        println!("W616|layers|bottom level 0 (z {:.6})|most warped layer {lw} (z {:.6} to {:.6}) with {} non-planar faces", lv[0], lv[lw], lv[(lw + 1).min(lv.len() - 1)], per[lw]);
        if mode == "survey" {
            survey(m, &lv, &per);
            survey_control(m);
        }
        let cx = prepare(m, "mesh", t0);
        let warped = Warped::new(m, &cx.warp, cx.lo, cx.hi);
        let pl = planes(m, &lv);
        // The warped axial planes: at least 1,000 vertices and the lowest level of at least one non-planar face.
        let wp: Vec<usize> = pl.iter().map(|z| level_of(&lv, *z)).filter(|&l| per[l] > 0).collect();
        println!("W616|warped axial planes|{}|{:?}", wp.len(), wp.iter().map(|&l| (lv[l], per[l])).collect::<Vec<_>>());
        let picks = [("bottom", 0), ("warped", lw)];
        if mode == "survey" {
            // How many lines of each set stay in the flat part (no tracing).
            for (name, set) in [("a", set_a(cx.lo, cx.hi)), ("b", set_b(cx.lo, cx.hi)), ("c", set_c(m, &lv, picks, cx.lo, cx.hi)), ("d", set_d(&pl, cx.lo, cx.hi))] {
                let flat = set
                    .lines
                    .par_iter()
                    .filter(|l| clip(cx.lo, cx.hi, l.o, l.d).is_some_and(|(a, b)| !warped.meets(l.o, l.d, a, b)))
                    .count();
                println!("W616|survey|set {name}|lines {}|in the flat part {flat}", set.lines.len());
                stamp(&format!("survey set {name}"), t0);
            }
            return;
        }
        let wz: Vec<f64> = wp.iter().map(|&l| lv[l]).collect();
        // The control: the same connectivity with every column made vertical (limit 1e-3: the survey's flat, positive one).
        let straight = straighten(m, 1e-3);
        let control = prepare(&straight, "straight", t0);
        let meshes: [(&str, &Mesh16, &dyn MeshRead); 2] = [("mesh", &cx, m), ("straight", &control, &straight)];
        for (mesh, c, mm) in meshes {
            // The "flat part" split uses the warped cells of the unmodified mesh for both, so the two see the same lines.
            if has("a") {
                run_lines(c, &warped, mesh, "a", &set_a(cx.lo, cx.hi), t0);
            }
            if has("b") {
                run_lines(c, &warped, mesh, "b", &set_b(cx.lo, cx.hi), t0);
            }
            if has("c") {
                run_lines(c, &warped, mesh, "c", &set_c(mm, &lv, picks, cx.lo, cx.hi), t0);
            }
            if has("d") {
                run_lines(c, &warped, mesh, "d", &set_d(&pl, cx.lo, cx.hi), t0);
            }
            if has("e") {
                run_lines(c, &warped, mesh, "e", &set_e(mm, &lv, lw, cx.hi), t0);
            }
            if has("f") {
                run_lines(c, &warped, mesh, "f", &set_f(mm, &lv, lw, cx.hi), t0);
            }
            if has("g") {
                run_lines(c, &warped, mesh, "g", &set_g(cx.lo, cx.hi), t0);
            }
            if has("h") {
                run_lines(c, &warped, mesh, "h", &set_h(mm, &lv, lw, cx.hi), t0);
            }
            if has("i") {
                run_lines(c, &warped, mesh, "i", &set_i(mm, &lv, lw, cx.lo, cx.hi), t0);
            }
            if has("j") {
                run_lines(c, &warped, mesh, "j", &set_j(mm, &cx.warp, cx.hi), t0);
            }
            if has("dp") {
                run_lines(c, &warped, mesh, "dp", &set_dp(&pl, &wz, cx.lo, cx.hi), t0);
            }
            if has("kp") {
                run_lines(c, &warped, mesh, "kp", &set_kp(&wz, cx.lo, cx.hi), t0);
            }
            if has("km") {
                run_lines(c, &warped, mesh, "km", &set_km(&pl, cx.lo, cx.hi), t0);
            }
            if has("pr") {
                run_lines(c, &warped, mesh, "pr", &set_pr(cx.lo, cx.hi), t0);
            }
            if has("ap") {
                run_lines(c, &warped, mesh, "ap", &set_ap(cx.lo, cx.hi), t0);
            }
            for &l in &wp {
                if has("el") {
                    run_lines(c, &warped, mesh, "el", &at_level(set_e(mm, &lv, l, cx.hi), lv[l]), t0);
                }
                if has("fl") {
                    run_lines(c, &warped, mesh, "fl", &at_level(set_f(mm, &lv, l, cx.hi), lv[l]), t0);
                }
                if has("hl") {
                    run_lines(c, &warped, mesh, "hl", &at_level(set_h(mm, &lv, l, cx.hi), lv[l]), t0);
                }
                if has("il") {
                    run_lines(c, &warped, mesh, "il", &at_level(set_i(mm, &lv, l, cx.lo, cx.hi), lv[l]), t0);
                }
            }
        }
    }
}
