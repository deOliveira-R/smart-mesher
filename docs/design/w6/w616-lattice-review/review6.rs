    // ==== REVIEW 4 (third review round) ====
    /// Outward planes (n, c) of every face of a cell: n.p - c > 0 is outside. Newell normal, vertex mean, oriented away
    /// from the mean of the cell's face centres. An independent, tighter cell check than the vertex box.
    fn cell_planes(m: &dyn MeshRead) -> (Vec<usize>, Vec<[f64; 4]>) {
        let nc = m.count(MeshEntityKind::Cell);
        let per: Vec<Vec<[f64; 4]>> = (0..nc).into_par_iter().map(|c| {
            let fs: Vec<(V3, V3)> = m.cell_faces(CellIx::new(c)).iter().map(|s| {
                let q = loop_pts(m, s.face());
                let c = centre(&q);
                let mut n = [0.0; 3];
                for i in 0..q.len() { n = add(n, cross(sub(q[i], c), sub(q[(i + 1) % q.len()], c)), 1.0); }
                (c, unit(n))
            }).collect();
            let mid = centre(&fs.iter().map(|f| f.0).collect::<Vec<_>>());
            fs.iter().map(|&(c, n)| { let n = if dot(n, sub(c, mid)) < 0.0 { neg(n) } else { n }; [n[0], n[1], n[2], dot(n, c)] }).collect()
        }).collect();
        let mut off = vec![0usize];
        let mut v = Vec::new();
        for p in per { v.extend(p); off.push(v.len()); }
        (off, v)
    }
    /// Length of [t0, t1] outside the cell, every face plane moved out by `g`.
    fn out_planes(pl: &[[f64; 4]], p0: V3, d: V3, t0: f64, t1: f64, g: f64) -> f64 {
        let (mut a, mut c) = (t0, t1);
        for p in pl {
            let n = [p[0], p[1], p[2]];
            let (h, s) = (p[3] + g - dot(n, p0), dot(n, d));
            if s.abs() < 1e-14 { if h < 0.0 { return t1 - t0; } }
            else if s > 0.0 { c = c.min(h / s); } else { a = a.max(h / s); }
        }
        ((t1 - t0) - (c - a).max(0.0)).max(0.0)
    }
    fn out_box(b: &(V3, V3), p0: V3, d: V3, t0: f64, t1: f64, g: f64) -> f64 {
        let (mut a, mut c) = (t0, t1);
        for k in 0..3 {
            let (lo, hi) = (b.0[k] - g, b.1[k] + g);
            if d[k].abs() < 1e-14 { if p0[k] < lo || p0[k] > hi { return t1 - t0; } }
            else { let (x, y) = ((lo - p0[k]) / d[k], (hi - p0[k]) / d[k]); a = a.max(x.min(y)); c = c.min(x.max(y)); }
        }
        (t1 - t0) - (c - a).max(0.0)
    }
    struct R4 { lost: Option<String>, sum: f64, steps: usize, zp: usize, box1: f64, box2: f64, pl4: f64, pl3: f64, dump: Vec<String> }
    fn trace4(cx: &Mesh16, cp: &(Vec<usize>, Vec<[f64; 4]>), p0: V3, d: V3, keep: bool, sc: &mut Scratch) -> R4 {
        let mut r = R4 { lost: None, sum: 0.0, steps: 0, zp: 0, box1: 0.0, box2: 0.0, pl4: 0.0, pl3: 0.0, dump: Vec::new() };
        let mut st = match cx.t.init_state(Point3::new(p0[0], p0[1], p0[2]), Vector3::new(d[0], d[1], d[2]), None, sc) { Ok(s) if !s.cell.is_none() => s, _ => { r.lost = Some("start".into()); return r } };
        let mut pz = false;
        for _ in 0..100_000 {
            let Ok(s) = cx.t.step(&mut st, f64::INFINITY, sc) else { r.lost = Some("step error".into()); return r };
            let (t0, t1) = (r.sum, r.sum + s.dist);
            let c = s.cell.0 as usize;
            let mut w = [0.0; 4];
            if let Some(b) = cx.cell_box.get(c) { if s.dist > 1e-5 {
                let q = &cp.1[cp.0[c]..cp.0[c + 1]];
                w = [out_box(b, p0, d, t0, t1, 1e-6), out_box(b, p0, d, t0, t1, 2e-5), out_planes(q, p0, d, t0, t1, 1e-4), out_planes(q, p0, d, t0, t1, 1e-3)];
            } }
            for (x, y) in [&mut r.box1, &mut r.box2, &mut r.pl4, &mut r.pl3].into_iter().zip(w) { if y > 1e-5 { *x += y; } }
            if keep && (w[0] > 1e-5 || w[2] > 1e-5) { r.dump.push(format!("#{} cell {c} {t0:.6}..{t1:.6} box {:?} outbox {:.3e} outplanes {:.3e} {}", r.steps, cx.cell_box[c], w[0], w[2], end_name(&s.end))); }
            r.sum = t1;
            r.steps += 1;
            let z = s.dist == 0.0;
            r.zp += usize::from(z && pz);
            pz = z;
            match s.end {
                StepEnd::Lost(l) => { r.lost = Some(format!("{:?}", l.cause)); return r; }
                StepEnd::RegionBoundary { .. } if st.cell.is_none() => return r,
                StepEnd::Boundary { action: FaceAction::Reflect | FaceAction::Wrap { .. }, .. } => {}
                StepEnd::Boundary { .. } => return r,
                _ => {}
            }
        }
        r.lost = Some("cap".into());
        r
    }
    fn rays4(cx: &Mesh16, l: &Line) -> Vec<(V3, V3, f64)> {
        let Some((a, b)) = clip(cx.lo, cx.hi, l.o, l.d) else { return Vec::new() };
        if l.inside { return vec![(l.o, l.d, b)]; }
        let mut e = [add(l.o, l.d, a), add(l.o, l.d, b)];
        for (j, p) in e.iter_mut().enumerate() { let t = if j == 0 { a } else { b }; for k in 0..3 { if l.d[k] != 0.0 {
            if t == (cx.lo[k] - l.o[k]) / l.d[k] { p[k] = cx.lo[k]; } else if t == (cx.hi[k] - l.o[k]) / l.d[k] { p[k] = cx.hi[k]; }
        } } }
        vec![(e[0], l.d, b - a), (e[1], neg(l.d), b - a)]
    }
    #[derive(Default)]
    struct C4 { n: [u64; 16], hist: BTreeMap<String, u64>, first: BTreeMap<&'static str, (V3, V3, f64)>, max: [(f64, Option<(V3, V3, f64)>); 2] }
    /// n: rays, lost, zero, sum, [box1 any, >1cm, >1e-3 chord], [box2 ..], [pl4 ..], [pl3 ..]
    fn run4(cx: &Mesh16, cp: &(Vec<usize>, Vec<[f64; 4]>), mesh: &str, name: &str, set: &Set) {
        let parts: Vec<BTreeMap<u32, C4>> = set.lines.par_chunks(64).map_init(Scratch::new, |sc, ch| {
            let mut m: BTreeMap<u32, C4> = BTreeMap::new();
            for l in ch { let e = m.entry(l.key).or_default(); for ray @ (p0, d, chord) in rays4(cx, l) {
                let r = trace4(cx, cp, p0, d, false, sc);
                e.n[0] += 1;
                e.n[2] += u64::from(r.zp > 0);
                if let Some(c) = r.lost {
                    e.n[1] += 1;
                    let (dist, _) = near(cx, add(p0, d, r.sum));
                    *e.hist.entry(format!("{c} / {}{}", class_of(dist), if class_of(dist) == "warped face" { if dist[1] > 1e-3 { " (no edge within 1e-3)" } else { " (edge near)" } } else { "" })).or_default() += 1;
                    e.first.entry("lost").or_insert(ray);
                    *e.hist.entry(if r.sum == 0.0 { "at: first step, nothing walked" } else if (r.sum - chord).abs() < 1e-6 { "at: far side" } else { "at: in flight" }.to_owned()).or_default() += 1;
                    continue;
                }
                if (r.sum - chord).abs() > 256.0 * (r.steps as f64 + 1.0) * EPS * cx.big { e.n[3] += 1; e.first.entry("sum").or_insert(ray); }
                for (i, w) in [r.box1, r.box2, r.pl4, r.pl3].into_iter().enumerate() {
                    e.n[4 + 3 * i] += u64::from(w > 0.0);
                    e.n[5 + 3 * i] += u64::from(w > 1.0);
                    e.n[6 + 3 * i] += u64::from(w > 1e-3 * chord);
                }
                if r.pl4 > 0.0 && r.box1 == 0.0 { e.first.entry("planes only").or_insert(ray); }
                for (i, w) in [r.box1, r.pl4].into_iter().enumerate() { if w > e.max[i].0 { e.max[i] = (w, Some(ray)); } }
            } }
            m
        }).collect();
        let mut rows: BTreeMap<u32, C4> = BTreeMap::new();
        for p in parts { for (k, o) in p {
            let r = rows.entry(k).or_default();
            for i in 0..16 { r.n[i] += o.n[i]; }
            for (h, v) in o.hist { *r.hist.entry(h).or_default() += v; }
            for (h, v) in o.first { r.first.entry(h).or_insert(v); }
            for i in 0..2 { if o.max[i].0 > r.max[i].0 { r.max[i] = o.max[i]; } }
        } }
        let mut sc = Scratch::new();
        for (k, r) in &rows {
            let key = &set.keys[*k as usize];
            println!("REV4|{mesh}|{name}|{key}|{:?}|largest box {:.4e} planes {:.4e}|{:?}", r.n, r.max[0].0, r.max[1].0, r.hist);
            let mut show = |what: &str, (p0, d, chord): (V3, V3, f64)| {
                let t = trace4(cx, cp, p0, d, true, &mut sc);
                let (dist, w) = near(cx, add(p0, d, t.sum));
                println!("REV4X|{mesh}|{name}|{key}|{what}|start {p0:?} dir {d:?} chord {chord:?} sum {:?} steps {} lost {:?} box {:.4e} planes {:.4e} end near v,e,wf,ff {dist:?} warp {w:.2e}|{}", t.sum, t.steps, t.lost, t.box1, t.pl4, t.dump.iter().take(6).cloned().collect::<Vec<_>>().join(" ;; "));
            };
            for (h, x) in &r.first { show(h, *x); }
            for (h, x) in [("max box", r.max[0].1), ("max planes", r.max[1].1)] { if let Some(x) = x { show(h, x); } }
        }
    }
    fn own6(pl: &[f64], wz: &[f64], lo: V3, hi: V3) -> Vec<(&'static str, Set)> {
        let mids: Vec<f64> = pl.windows(2).map(|w| 0.5 * (w[0] + w[1])).filter(|z| *z > 40.0 && *z < 403.0).collect();
        let zone = |z: f64| if z < 99.0 { "z 40 to 99" } else if z > 364.0 { "z 364 to 403" } else { "z between" };
        let zs: Vec<f64> = (0..726).map(|i| 40.0 + 0.5 * f64::from(i)).collect();
        let r2 = std::f64::consts::FRAC_1_SQRT_2;
        let mut out = Vec::new();
        // N1 xy plot: pixel-CENTRED rows, 200 and 378 pixels over the box, in each warped plane and at the mid heights
        let mut s = Set::new();
        for n in [200usize, 378] { for (zn, list) in [("plane", wz.to_vec()), ("mid", mids.clone())] { for &z in &list {
            let k = s.key(if zn == "plane" { format!("N1 {n} px z {z:.4}") } else { format!("N1 {n} px mid heights") });
            for i in 0..n { let c = lo[0] + (i as f64 + 0.5) * (hi[0] - lo[0]) / n as f64; if c.abs() >= hi[0] - MARGIN { continue; }
                s.lines.push(Line { key: k, o: [lo[0], c, z], d: [1.0, 0.0, 0.0], inside: false });
                s.lines.push(Line { key: k, o: [c, lo[1], z], d: [0.0, 1.0, 0.0], inside: false });
            } } } }
        out.push(("N1", s));
        // N2 horizontal lattice diagonals through pin centres and pin corners, every 0.5 in z and in the warped planes
        let mut s = Set::new();
        let dirs: [(&str, V3); 6] = [("1,1", [r2, r2, 0.0]), ("1,-1", [r2, -r2, 0.0]), ("2,1", unit([2.0, 1.0, 0.0])), ("1,2", unit([1.0, 2.0, 0.0])), ("3,1", unit([3.0, 1.0, 0.0])), ("1,3", unit([1.0, 3.0, 0.0]))];
        for (dn, d) in dirs { for i in -2..=2i32 { for j in -2..=2i32 { if (i + j) % 2 != 0 || (i % 2 != 0) != (j % 2 != 0) { continue; }
            let o = [f64::from(i) * PIN / 2.0, f64::from(j) * PIN / 2.0];
            for &z in &zs { let k = s.key(format!("N2 dir {dn} through {} {}", if i % 2 == 0 { "pin centre" } else { "pin corner" }, zone(z))); s.lines.push(Line { key: k, o: [o[0], o[1], z], d, inside: false }); }
            for &z in wz { let k = s.key(format!("N2 dir {dn} in plane {}", if z < 41.0 { "40.52" } else { "other warped" })); s.lines.push(Line { key: k, o: [o[0], o[1], z], d, inside: false }); }
        } } }
        out.push(("N2", s));
        // N3 tilted lines lying in the vertical lattice planes x = c or y = c (rz characteristics, oblique plot rows)
        let mut s = Set::new();
        for c in [-PIN, -PIN / 2.0, 0.0, PIN / 2.0, PIN] { for st in [0.932954f64, 0.537707, 0.166648] { for up in [1.0, -1.0] { let ct = up * (1.0 - st * st).sqrt(); for &z in &zs {
            let k = s.key(format!("N3 in x = {c:.5}, sin {st}, {}", zone(z))); s.lines.push(Line { key: k, o: [c, 0.0, z], d: [0.0, st, ct], inside: false });
            let k = s.key(format!("N3 in y = {c:.5}, sin {st}, {}", zone(z))); s.lines.push(Line { key: k, o: [0.0, c, z], d: [st, 0.0, ct], inside: false });
        } } } }
        out.push(("N3", s));
        // N4 vertical r-theta tally lines about every pin centre, and a pixel-centred vertical raster
        let mut s = Set::new();
        for i in -1..=1 { for j in -1..=1 { for (rn, r) in [("pellet 0.39218", 0.39218), ("clad in 0.40005", 0.40005), ("clad out 0.4572", 0.4572), ("GT in 0.56134", 0.56134), ("GT out 0.60198", 0.60198), ("mid pellet 0.19609", 0.19609)] { for a in 0..64 {
            let t = f64::from(a) * std::f64::consts::PI / 32.0; let k = s.key(format!("N4 r-theta {rn}"));
            s.lines.push(Line { key: k, o: [f64::from(i) * PIN + r * t.cos(), f64::from(j) * PIN + r * t.sin(), lo[2]], d: [0.0, 0.0, 1.0], inside: false });
        } } } }
        for n in [51usize, 200] { let k = s.key(format!("N4 vertical raster {n} px")); for i in 0..n { for j in 0..n { let f = |i: usize| lo[0] + (i as f64 + 0.5) * (hi[0] - lo[0]) / n as f64; let (x, y) = (f(i), f(j));
            if x.abs() < hi[0] - MARGIN && y.abs() < hi[1] - MARGIN { s.lines.push(Line { key: k, o: [x, y, lo[2]], d: [0.0, 0.0, 1.0], inside: false }); } } } }
        out.push(("N4", s));
        // N5 starts at seeded random interior points, random horizontal direction, in each warped plane; and +-z from them
        let mut s = Set::new(); let mut rng = SplitMix64(0x7e56_0006); let mut u = move || rng.unit() * 0.5 + 0.5;
        for &z in wz { let kh = s.key(format!("N5 inside, horizontal, z {z:.4}")); let ku = s.key(format!("N5 inside, +z, z {z:.4}")); let kd = s.key(format!("N5 inside, isotropic, z {z:.4}")); for _ in 0..2000 {
            let o = [(u() - 0.5) * 2.0 * (hi[0] - MARGIN), (u() - 0.5) * 2.0 * (hi[1] - MARGIN), z]; let a = u() * std::f64::consts::TAU; let c = 2.0 * u() - 1.0; let q = (1.0 - c * c).sqrt();
            s.lines.push(Line { key: kh, o, d: [a.cos(), a.sin(), 0.0], inside: true });
            s.lines.push(Line { key: ku, o, d: [0.0, 0.0, 1.0], inside: true });
            s.lines.push(Line { key: kd, o, d: [q * a.cos(), q * a.sin(), c], inside: true });
        } }
        out.push(("N5", s));
        // N6 rows tangent to the pin cylinders, every 0.5 in z
        let mut s = Set::new();
        for i in -1..=1 { for r in [0.39218, 0.40005, 0.4572, 0.56134, 0.60198] { for sg in [-1.0, 1.0] { let c = f64::from(i) * PIN + sg * r; for &z in &zs {
            let k = s.key(format!("N6 tangent r {r}, {}", zone(z)));
            s.lines.push(Line { key: k, o: [lo[0], c, z], d: [1.0, 0.0, 0.0], inside: false });
            s.lines.push(Line { key: k, o: [c, lo[1], z], d: [0.0, 1.0, 0.0], inside: false });
        } } } }
        out.push(("N6", s));
        out
    }
    /// Ten lost rays with the geometry around the point reached, for a check by hand.
    fn dump_lost(cx: &Mesh16, name: &str, set: &Set, every: usize, want: usize) {
        let mut sc = Scratch::new(); let mut n = 0;
        for l in set.lines.iter().step_by(every) { for (p0, d, chord) in rays4(cx, l) {
            if n >= want { return; }
            let r = run_trace(cx, p0, d, chord, &mut sc); let Some(c) = &r.lost else { continue }; n += 1;
            let p = add(p0, d, r.sum); let (dist, w) = near(cx, p);
            println!("DUMP|{name}|{}|start {p0:?}|dir {d:?}|chord {chord:?}|sum {:?}|steps {}|cause {c}|class {}|dist {dist:?}|warp {w:e}|cell {:?}", set.keys[l.key as usize], r.sum, r.steps, class_of(dist), r.last_cell);
            if let Some(c) = r.last_cell { for s in cx.m.cell_faces(CellIx::new(c)).iter() { println!("DUMPF|warp {:e}|{:?}", cx.warp[s.face().get()], loop_pts(cx.m, s.face())); } }
        } }
    }
    #[test]
    #[ignore]
    fn w616_review6() {
        let t0 = Instant::now();
        let body = format!("{SIZING}let au = mesh.auto(strategy: \"prism\")\n");
        let mut s = imported(&mini());
        let v = script(&mut s, &format!("{body}let pl = mesh.plan(targets: all volumes)\nlet m = mesh.run(targets: all volumes)\nprint \"mesh\", m.mesh[0]\n{CYL}for f in cyl {{\n  print \"cyl\", f\n}}\n"));
        let out = v["output"].as_str().unwrap_or_default().to_owned();
        let id: EntityId = lines(&out, "mesh").next().unwrap_or("").parse().unwrap_or_else(|_| panic!("mesh id"));
        let cyl: Vec<String> = lines(&out, "cyl").map(str::to_owned).collect();
        s.call(Request::Apply { op: "mesh.preserve_volume".into(), params: serde_json::json!({"mesh": id.to_string(), "surfaces": cyl}), version: None }).unwrap_or_else(|e| panic!("preserve: {e}"));
        let st = s.workspace().state();
        let m = st.layer::<MeshLayer>().expect("meshes").get(id).expect("mesh").mesh();
        let lv = levels(m);
        let (lw, per) = warped_layer(m, &lv, &warps(m));
        let cx = prepare(m, "mesh", t0);
        let straight = straighten(m, 1e-3);
        let c2 = prepare(&straight, "straight", t0);
        let pl = planes(m, &lv);
        let wp: Vec<usize> = pl.iter().map(|z| level_of(&lv, *z)).filter(|&l| per[l] > 0).collect();
        let wz: Vec<f64> = wp.iter().map(|&l| lv[l]).collect();
        for (n, set, e, w) in [("a", set_a(cx.lo, cx.hi), 1, 2), ("b", set_b(cx.lo, cx.hi), 1, 1), ("c", set_c(m, &lv, [("bottom", 0), ("warped", lw)], cx.lo, cx.hi), 7, 2), ("d", set_d(&pl, cx.lo, cx.hi), 13, 2), ("pr", set_pr(cx.lo, cx.hi), 11, 2), ("f", set_f(m, &lv, lw, cx.hi), 17, 1), ("j", set_j(m, &cx.warp, cx.hi), 1, 2)] { dump_lost(&cx, n, &set, e, w); }
        // start points against the deck's pitch
        for l in set_a(cx.lo, cx.hi).lines.iter().take(5) { println!("REV4|start a {:?} over P/2 {:?} {:?}", l.o, l.o[0] / (PIN / 2.0), l.o[1] / (PIN / 2.0)); }
        for (nm, q) in faces_on(m, &lv, lw).iter().filter(|(q, _)| q.iter().any(|p| p[0] == 0.0 && p[1] == 0.39218) || q.iter().any(|p| p[0] == PIN / 2.0 && p[1] == PIN / 2.0)).take(6).map(|(q, cap)| (*cap, q.clone())).collect::<Vec<_>>() { println!("REV4|face cap {nm} {q:?} centre {:?}", centre(&q)); }
        for (mesh, c, mm) in [("mesh", &cx, m), ("straight", &c2, &straight as &dyn MeshRead)] {
            let cp = cell_planes(mm);
            for (n, set) in own6(&pl, &wz, cx.lo, cx.hi) { run4(c, &cp, mesh, n, &set); stamp(&format!("{mesh} {n}"), t0); }
        }
    }
}
