//! W6-16 RUST stage 1: the compiled rule against the Python `flight2x` (`dump.py`), step by step and bit for bit.
//! Env `W616_DUMP`: the dump file. Copied into `crates/sm-rt/tests/it/` in a checkout only.
use crate::w616flight::{End, Lost, NONE, Proto, State, V3, Scratch, Counters};
use rayon::prelude::*;
use std::collections::BTreeMap;

fn f(s: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(s, 16).expect("bits"))
}
fn v3(t: &[&str]) -> V3 {
    [f(t[0]), f(t[1]), f(t[2])]
}
fn cell(s: &str) -> u32 {
    let v: i64 = s.parse().expect("int");
    if v < 0 { NONE } else { v as u32 }
}
fn bits(a: V3) -> [u64; 3] {
    a.map(f64::to_bits)
}
fn end_name(e: End) -> &'static str {
    match e {
        End::Limit => "limit",
        End::LimitOut => "limit_out",
        End::Face => "face",
        End::Boundary => "boundary",
        End::Enter => "enter",
    }
}
fn lost_name(l: Lost) -> String {
    format!("{l:?}")
}

struct MeshBlock<'a> {
    name: &'a str,
    text: Vec<&'a str>,
    lines: Vec<(&'a str, Vec<&'a str>)>,
}

fn parse_mesh(b: &MeshBlock) -> Proto {
    let mut pos: Vec<V3> = Vec::new();
    let mut faces = Vec::new();
    let mut apex: Vec<Option<V3>> = Vec::new();
    let mut pert: Vec<V3> = Vec::new();
    let mut nc = 0;
    for l in &b.text {
        let t: Vec<&str> = l.split(' ').collect();
        match t[0] {
            "M" => nc = t[4].parse().expect("nc"),
            "V" => pos.push(v3(&t[1..])),
            "F" => {
                let n: usize = t[3].parse().expect("n");
                let ring: Vec<u32> = t[4..4 + n].iter().map(|x| x.parse().expect("v")).collect();
                apex.push((t[4 + n] != "-").then(|| v3(&t[4 + n..])));
                faces.push((ring, cell(t[1]), cell(t[2])));
            }
            "P" => pert.push([1, 2, 3].map(|k| t[k].parse::<i64>().expect("pert") as f64)),
            other => panic!("mesh record {other}"),
        }
    }
    let mut cells: Vec<Vec<u32>> = vec![Vec::new(); nc];
    for (i, (_, l, r)) in faces.iter().enumerate() {
        cells[*l as usize].push(i as u32);
        if *r != NONE {
            cells[*r as usize].push(i as u32);
        }
    }
    let p = Proto::from_tables(pos, &faces, &cells, pert);
    for (i, a) in apex.iter().enumerate() {
        if let Some(a) = a {
            assert_eq!(bits(*a), bits(p.apex[i]), "apex of face {i} of {}: not the Python's bits", b.name);
        }
    }
    p
}

#[derive(Default)]
struct Tally {
    lines: u64,
    walks: u64,
    steps: u64,
    lost_python: u64,
    differ: u64,
    first: Option<String>,
}

fn run_line(p: &Proto, name: &str, recs: &[&str], sc: &mut Scratch, t: &mut Tally) {
    t.lines += 1;
    let mut st = State::new(NONE, [0.0; 3], [0.0; 3]);
    let mut dead = false;
    let mut differs = false;
    for (k, l) in recs.iter().enumerate() {
        let x: Vec<&str> = l.split(' ').collect();
        match x[0] {
            "W" => {
                st = State::new(cell(x[1]), v3(&x[2..5]), v3(&x[5..8]));
                t.walks += 1;
                dead = false;
            }
            "C" => {
                st.cell = cell(x[1]);
                st.entry = cell(x[2]);
                st.dir = v3(&x[3..6]);
            }
            "S" => {
                if dead {
                    continue;
                }
                t.steps += 1;
                let got = p.step(&mut st, f(x[1]), sc);
                let (ok, what) = if x[2] == "LOST" {
                    t.lost_python += 1;
                    dead = true;
                    match got {
                        Err(e) => (lost_name(e) == x[3], format!("lost {e:?}")),
                        Ok((len, e)) => (false, format!("len {len:e} {}", end_name(e))),
                    }
                } else {
                    match got {
                        Err(e) => (false, format!("lost {e:?}")),
                        Ok((len, e)) => {
                            let etri = st.etri.map_or((NONE, NONE), |x| x);
                            let ok = len.to_bits() == f(x[2]).to_bits()
                                && end_name(e) == x[3]
                                && st.cell == cell(x[4])
                                && st.entry == cell(x[5])
                                && etri == (cell(x[6]), cell(x[7]))
                                && bits(st.pos) == bits(v3(&x[8..11]))
                                && st.fv == (x[11] == "1")
                                && st.ft.to_bits() == f(x[12]).to_bits();
                            (ok, format!("len {len:e} {} cell {} entry {} etri {etri:?} pos {:?} fv {} ft {:e}", end_name(e), st.cell, st.entry, st.pos, st.fv, st.ft))
                        }
                    }
                };
                if !ok {
                    differs = true;
                    dead = true;
                    if t.first.is_none() {
                        t.first = Some(format!("{name} record {k}: python `{l}` | rust {what}"));
                    }
                }
            }
            other => panic!("record {other}"),
        }
    }
    t.differ += u64::from(differs);
}

#[test]
#[ignore = "W6-16 RUST stage 1: needs a dump (W616_DUMP)"]
fn w616_python_cross_check() {
    let path = std::env::var("W616_DUMP").expect("W616_DUMP");
    let text = std::fs::read_to_string(path).expect("dump");
    let mut blocks: Vec<MeshBlock> = Vec::new();
    for l in text.lines().filter(|l| !l.is_empty()) {
        match l.as_bytes()[0] {
            b'M' => blocks.push(MeshBlock { name: l, text: vec![l], lines: Vec::new() }),
            b'V' | b'F' | b'P' => blocks.last_mut().expect("mesh").text.push(l),
            b'L' => blocks.last_mut().expect("mesh").lines.push((&l[2..], Vec::new())),
            _ => blocks.last_mut().expect("mesh").lines.last_mut().expect("line").1.push(l),
        }
    }
    let res: Vec<(BTreeMap<String, Tally>, Counters)> = blocks
        .par_iter()
        .map(|b| {
            let p = parse_mesh(b);
            let mut sc = Scratch::default();
            let mut m: BTreeMap<String, Tally> = BTreeMap::new();
            for (name, recs) in &b.lines {
                let kind = name.split(' ').next().unwrap_or("").to_owned();
                run_line(&p, name, recs, &mut sc, m.entry(kind).or_default());
            }
            (m, sc.count)
        })
        .collect();
    let mut all: BTreeMap<String, Tally> = BTreeMap::new();
    let mut count = Counters::default();
    for (m, c) in res {
        count.merge(&c);
        for (k, v) in m {
            let t = all.entry(k).or_default();
            t.lines += v.lines;
            t.walks += v.walks;
            t.steps += v.steps;
            t.lost_python += v.lost_python;
            t.differ += v.differ;
            if t.first.is_none() {
                t.first = v.first;
            }
        }
    }
    let mut tot = Tally::default();
    for (k, v) in &all {
        println!("W616|s1|{k}|lines {}|walks {}|steps {}|walks lost in Python {}|lines that differ {}", v.lines, v.walks, v.steps, v.lost_python, v.differ);
        if let Some(f) = &v.first {
            println!("W616|s1|first difference|{f}");
        }
        tot.lines += v.lines;
        tot.walks += v.walks;
        tot.steps += v.steps;
        tot.lost_python += v.lost_python;
        tot.differ += v.differ;
    }
    println!("W616|s1|TOTAL|meshes {}|lines {}|walks {}|steps {}|walks lost in Python {}|lines that differ {}", blocks.len(), tot.lines, tot.walks, tot.steps, tot.lost_python, tot.differ);
    println!("W616|s1|counters|{count:?}");
    assert_eq!(tot.differ, 0, "the compiled rule is not the modelled rule");
}
