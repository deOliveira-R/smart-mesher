//! W6-16 RUST: one `trace` for today's tracker and for the prototype rule, so that both go through the same judges.
//! The `today` arm is the loop of `w615-cut/cut.rs` `trace` (and `lost_replay`) unchanged in what it counts.
use crate::w616flight::{self as fl, End, NONE, Proto, State, V3};
use sm_core::{Point3, Vector3};
use sm_rt::MeshTracker;
use sm_rt_api::{CellId, FaceAction, StepEnd, Tracker};

/// Scratch of both walkers.
#[derive(Default)]
pub struct Scratch {
    pub api: sm_rt_api::Scratch,
    pub fl: fl::Scratch,
}

impl Scratch {
    pub fn new() -> Scratch {
        Scratch::default()
    }
}

#[derive(Clone, Copy)]
pub struct Walker<'a> {
    pub t: &'a MeshTracker,
    /// `None`: today's tracker. `Some`: the flight-line rule (the start cell is today's `locate`'s).
    pub proto: Option<&'a Proto>,
}

#[derive(Default)]
pub struct Traced {
    /// `(cell, length)` per step inside the mesh.
    pub steps: Vec<(u32, f64)>,
    pub lost: bool,
    pub sum: f64,
    /// Why, and the position after the last face crossing.
    pub cause: String,
    pub last: V3,
    /// `(face, distance from the start)` of every cell-face crossing.
    pub crossed: Vec<(u32, f64)>,
    /// The start cell `locate` gave was not a cell (the rule then starts outside).
    pub no_cell: bool,
}

const MAX_STEPS: usize = 100_000;

impl Walker<'_> {
    pub fn start(&self, p0: V3, d: V3, sc: &mut Scratch) -> Option<u32> {
        let st = self.t.init_state(Point3::new(p0[0], p0[1], p0[2]), Vector3::new(d[0], d[1], d[2]), None, &mut sc.api).ok()?;
        let p = self.proto?;
        Some(if st.cell.is_none() || st.cell == CellId::COMPLEMENT || st.cell.get() >= p.n_cells() { NONE } else { st.cell.0 })
    }

    pub fn trace(&self, p0: V3, d: V3, sc: &mut Scratch) -> Traced {
        let mut r = Traced { last: p0, ..Traced::default() };
        match self.proto {
            None => {
                let Ok(mut st) = self.t.init_state(Point3::new(p0[0], p0[1], p0[2]), Vector3::new(d[0], d[1], d[2]), None, &mut sc.api) else {
                    (r.lost, r.cause) = (true, "init_state failed".into());
                    return r;
                };
                if st.cell.is_none() {
                    (r.lost, r.no_cell, r.cause) = (true, true, "no cell at the start".into());
                    return r;
                }
                for _ in 0..MAX_STEPS {
                    let Ok(s) = self.t.step(&mut st, f64::INFINITY, &mut sc.api) else {
                        (r.lost, r.cause) = (true, "step error".into());
                        return r;
                    };
                    r.sum += s.dist;
                    r.steps.push((s.cell.0, s.dist));
                    match s.end {
                        StepEnd::Lost(i) => {
                            (r.lost, r.cause) = (true, format!("{:?}", i.cause));
                            return r;
                        }
                        StepEnd::CellFace { face, .. } => {
                            r.last = [st.pos.x, st.pos.y, st.pos.z];
                            r.crossed.push((face.0, r.sum));
                        }
                        StepEnd::RegionBoundary { face, .. } => {
                            r.crossed.push((face.0, r.sum));
                            if st.cell.is_none() {
                                return r;
                            }
                        }
                        StepEnd::Boundary { action: FaceAction::Reflect | FaceAction::Wrap { .. }, .. } => {}
                        StepEnd::Boundary { .. } => return r,
                        _ => {}
                    }
                }
            }
            Some(p) => {
                let Some(cell) = self.start(p0, d, sc) else {
                    (r.lost, r.cause) = (true, "init_state failed".into());
                    return r;
                };
                r.no_cell = cell == NONE;
                let mut st = State::new(cell, p0, d);
                for _ in 0..MAX_STEPS {
                    let c = st.cell;
                    match p.step(&mut st, f64::INFINITY, &mut sc.fl) {
                        Err(e) => {
                            (r.lost, r.cause) = (true, format!("{e:?}"));
                            return r;
                        }
                        // travel outside the mesh is not track length
                        Ok((_, End::Enter | End::LimitOut)) => {}
                        Ok((len, end)) => {
                            if c != NONE {
                                r.sum += len;
                                r.steps.push((c, len));
                            }
                            match end {
                                End::Boundary => return r,
                                End::Face => {
                                    r.last = st.pos;
                                    if st.entry != NONE {
                                        r.crossed.push((st.entry, r.sum));
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        (r.lost, r.cause) = (true, "step cap (100,000 steps)".into());
        r
    }
}
