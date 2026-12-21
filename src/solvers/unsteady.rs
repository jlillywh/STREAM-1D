//! Unsteady flow in rivers: the one-dimensional equations of HEC-RAS on the same cross sections
//! and structures as the steady solver.
//!
//! Every section has a flow and a level. Continuity and momentum between neighbouring sections
//! (four-point implicit scheme), the boundaries, junctions, structures and storage areas are solved
//! together by Newton's method at each time step. See `docs/reference/equations.md` §4.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::solvers::junction::part;
use crate::solvers::crossing::InlineRating;
use crate::solvers::lateral::{place, Segment};
use crate::solvers::steady::{solve_steady, SteadyInputs, SteadyResult};
use crate::utils::{UnitSystem, CFS_TO_CMS, FT_TO_M, G_METRIC};

/// A flow or a water level that changes with time, in the units of the sections.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Hydrograph {
    /// 0 = flow, 1 = water level.
    pub kind: i32,
    /// Seconds from the start, increasing. The first and last values hold before and after.
    pub times: Vec<f64>,
    pub values: Vec<f64>,
}

impl Hydrograph {
    fn at(&self, t: f64) -> f64 {
        let n = self.times.len();
        let k = self.times.partition_point(|&x| x <= t);
        if k == 0 {
            return self.values[0];
        }
        if k == n {
            return self.values[n - 1];
        }
        let (a, b) = (self.times[k - 1], self.times[k]);
        self.values[k - 1] + (t - a) / (b - a) * (self.values[k] - self.values[k - 1])
    }

    fn scaled(&self, factor: f64) -> Self {
        Self { values: self.values.iter().map(|v| v * factor).collect(), ..self.clone() }
    }
}

/// Flow that enters between sections; negative values take water out.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct LateralInflow {
    /// 0 = the main river, 1 = the first reach that joins it and so on, as in `upstream`.
    pub reach: usize,
    /// Enters just below the section at this station.
    pub station: f64,
    /// Spread evenly from `station` down to this one, if given.
    pub downstream_station: Option<f64>,
    pub times: Vec<f64>,
    pub flows: Vec<f64>,
}

/// A pond with one level, filled and drained through lateral structures.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct StorageArea {
    pub initial_wsel: f64,
    /// Volume (cubic feet or cubic metres) at increasing elevations.
    pub elevations: Vec<f64>,
    pub volumes: Vec<f64>,
    /// Lateral structures with this area on their other side, as (reach, index in its
    /// `lateral_structures`).
    pub lateral_structures: Vec<(usize, usize)>,
    /// Flow straight into the area.
    pub inflow: Option<Hydrograph>,
}

/// Inputs of an unsteady simulation.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct UnsteadyInputs {
    /// The river with its structures and the reaches that join it. Its steady profile is the
    /// initial state: for `flow_rate` or `flow_rates`, or for the hydrographs at time zero if
    /// `flow_rate` is 0. The downstream boundary applies throughout, unless `downstream` is given.
    pub reach: SteadyInputs,
    /// Computation interval, duration and output interval (default: every step) in seconds.
    pub time_step: f64,
    pub duration: f64,
    #[serde(default)]
    pub output_interval: Option<f64>,
    /// What enters at the upstream end of the main river, then of every reach in `tributaries`,
    /// each followed by its own tributaries.
    pub upstream: Vec<Hydrograph>,
    /// Level or flow at the downstream end.
    #[serde(default)]
    pub downstream: Option<Hydrograph>,
    #[serde(default)]
    pub lateral_inflows: Vec<LateralInflow>,
    #[serde(default)]
    pub storage_areas: Vec<StorageArea>,
    /// Weight of the new time level, 0.5 to 1 (default 1).
    #[serde(default)]
    pub theta: Option<f64>,
    /// Reduce the inertia terms near critical flow, for rivers that are partly supercritical.
    #[serde(default)]
    pub mixed_flow: bool,
    /// Friction slope between sections: 0 = average conveyance, 1 = average friction slope (default),
    /// 2 = geometric mean, 3 = harmonic mean. Structures use that of `reach`.
    #[serde(default)]
    pub friction_slope_method: Option<u8>,
    /// Height between the rows of the section property tables. Default: 250 rows per section,
    /// closest near the bed.
    #[serde(default)]
    pub table_increment: Option<f64>,
}

/// Results of one reach. Rows are the output times, columns the sections as given.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct UnsteadyReach {
    pub wsel: Vec<Vec<f64>>,
    pub flow: Vec<Vec<f64>>,
    /// Highest level and flow over all computation steps, and when they occur (s).
    pub max_wsel: Vec<f64>,
    pub max_wsel_time: Vec<f64>,
    pub max_flow: Vec<f64>,
    pub max_flow_time: Vec<f64>,
    /// Mean velocity at the output times.
    pub velocity: Vec<Vec<f64>>,
    /// Flow out of the river through each lateral structure at the output times.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lateral_flow: Vec<Vec<f64>>,
}

/// Results of an unsteady simulation.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct UnsteadyResult {
    /// Output times (s).
    pub times: Vec<f64>,
    /// The main river, then the reaches that join it, in the order of `upstream`.
    pub reaches: Vec<UnsteadyReach>,
    /// Level of each storage area at the output times.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub storage_area_wsel: Vec<Vec<f64>>,
    /// Water that entered and left, the change of storage, and what does not add up, in percent of
    /// the larger of the inflow and the water held at the start.
    pub volume_in: f64,
    pub volume_out: f64,
    pub volume_stored: f64,
    pub volume_error_percent: f64,
    /// False if the simulation had to stop early; the results then end there.
    pub completed: bool,
    #[serde(default)]
    pub warnings: Vec<String>,
}

const TABLE_ROWS: usize = 250;
/// Shallower water than this (m) is given the shape of a thin film, so that a section never
/// becomes quite dry.
const FILM: f64 = 0.005;
/// Below this Froude number to the power of this, the inertia terms count less (HEC-RAS "LPI").
const FROUDE_POWER: i32 = 10;
const ITERATIONS: usize = 40;
/// Froude number above which the result may hold false waves without the mixed flow option.
const NEAR_CRITICAL: f64 = 0.9;
/// Changes of level (m) and, relative to the largest, flow that count as solved: at first, and after
/// `PATIENCE` iterations.
const SOLVED: f64 = 1e-5;
const GOOD_ENOUGH: f64 = 1e-3;
const PATIENCE: usize = 20;
/// Largest error (m) of a step that is accepted without convergence, after all divisions.
const LAST_RESORT: f64 = 0.03;
/// Changes of a level (m) to find a solution on the other side of a jump.
const NUDGES: [f64; 4] = [0.1, -0.1, 0.3, -0.3];
/// A step that does not converge is halved up to this many times.
const MAX_HALVINGS: u32 = 7;

/// Properties of a section at one level: left overbank, channel, right overbank.
#[derive(Debug, Clone, Copy, Default)]
struct Row {
    /// Areas with and without the water that stands still.
    stored: [f64; 3],
    active: [f64; 3],
    conveyance: [f64; 3],
    top_width: f64,
}

impl Row {
    fn mix(&self, other: &Row, t: f64) -> Row {
        let f = |a: f64, b: f64| a + t * (b - a);
        let z = |a: [f64; 3], b: [f64; 3]| [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])];
        Row {
            stored: z(self.stored, other.stored),
            active: z(self.active, other.active),
            conveyance: z(self.conveyance, other.conveyance),
            top_width: f(self.top_width, other.top_width),
        }
    }

    fn area(&self) -> f64 {
        self.active.iter().sum()
    }

    fn k(&self) -> f64 {
        self.conveyance.iter().sum()
    }

    /// Momentum flux per Q²: beta / A.
    fn momentum_factor(&self) -> f64 {
        let k = self.k();
        self.active
            .iter()
            .zip(&self.conveyance)
            .filter(|(a, _)| **a > 1e-12)
            .map(|(a, c)| (c / k).powi(2) / a)
            .sum()
    }

    /// 1D cross-section Froude number `|V| / sqrt(g * D)` (`D = A / T`), as used by HEC-RAS UNET
    /// local partial inertia (LPI) Froude reduction.
    fn froude(&self, q: f64) -> f64 {
        let a = self.area();
        (q * q * self.top_width / (G_METRIC * a * a * a)).sqrt()
    }

    /// Velocity head per Q².
    fn head_factor(&self) -> f64 {
        let k = self.k();
        let sum: f64 = self
            .active
            .iter()
            .zip(&self.conveyance)
            .filter(|(a, _)| **a > 1e-12)
            .map(|(a, c)| (c / k).powi(3) / a.powi(2))
            .sum();
        sum / (2.0 * G_METRIC)
    }
}

/// Properties of a section against depth.
#[derive(Debug, Clone)]
struct Table {
    bed: f64,
    depth: f64,
    /// Rows at `depth * (k / n)^power`.
    power: f64,
    rows: Vec<Row>,
}

impl Table {
    fn of_section(inputs: &SteadyInputs, i: usize, increment: Option<f64>) -> Self {
        let xs = inputs.cross_sections[i].to_metric();
        let scale = if inputs.cross_sections[i].unit_system == UnitSystem::USCustomary { FT_TO_M } else { 1.0 };
        let levee = |stations: &Option<Vec<f64>>, tops: &Option<Vec<f64>>| {
            let at = |v: &Option<Vec<f64>>| v.as_ref().and_then(|v| v.get(i)).copied().unwrap_or(0.0);
            let (station, top) = (at(stations), at(tops));
            (station != 0.0 || top != 0.0).then(|| (station * scale, (top != 0.0).then_some(top * scale)))
        };
        let left = levee(&inputs.levee_left_stations, &inputs.levee_left_elevations);
        let right = levee(&inputs.levee_right_stations, &inputs.levee_right_elevations);
        let bed = xs.y.iter().copied().fold(f64::INFINITY, f64::min);
        let top = xs.y.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let depth = (top - bed) * 1.2 + 2.0;
        let (n, power) = match increment {
            Some(step) => (((depth / step).ceil() as usize).clamp(2, 5000), 1.0),
            None => (TABLE_ROWS, 1.5),
        };
        let depth = increment.map_or(depth, |step| step * n as f64);
        let rows = (0..=n)
            .map(|k| {
                let d = depth * (k as f64 / n as f64).powf(power);
                let (row, zones) = xs.properties_and_zones(
                    bed + d,
                    xs.ineffective_flow_areas.as_ref(),
                    xs.blocked_obstructions.as_deref(),
                    xs.guide_banks.as_ref(),
                    left,
                    right,
                );
                Row {
                    stored: zones.storage,
                    active: zones.active,
                    conveyance: zones.conveyance,
                    top_width: row.top_width,
                }
            })
            .collect();
        Self { bed, depth, power, rows }
    }

    /// A section between two others, `t` of the way from `a` to `b`.
    fn between(a: &Table, b: &Table, t: f64) -> Self {
        let depth = a.depth.max(b.depth);
        let n = a.rows.len().max(b.rows.len()) - 1;
        let rows = (0..=n)
            .map(|k| {
                let d = depth * (k as f64 / n as f64).powf(a.power);
                a.row(a.bed + d).mix(&b.row(b.bed + d), t)
            })
            .collect();
        Self { bed: a.bed + t * (b.bed - a.bed), depth, power: a.power, rows }
    }

    fn row(&self, z: f64) -> Row {
        let d = z - self.bed;
        if d < FILM {
            let film = self.lookup(FILM);
            let shrink = ((d - FILM) / FILM).max(-200.0).exp();
            return Row::default().mix(&film, shrink);
        }
        self.lookup(d)
    }

    fn lookup(&self, d: f64) -> Row {
        let n = self.rows.len() - 1;
        let k = ((d / self.depth).powf(1.0 / self.power) * n as f64) as usize;
        let k = k.min(n - 1);
        let at = |k: usize| self.depth * (k as f64 / n as f64).powf(self.power);
        let (a, b) = (at(k), at(k + 1));
        self.rows[k].mix(&self.rows[k + 1], (d - a) / (b - a))
    }
}

/// Headwater of the structures between two sections for any flow and tailwater, interpolated
/// between steady solutions that are computed when they are first needed.
struct Crossing {
    inputs: SteadyInputs,
    us: bool,
    /// True when the gap contains a bridge (HEC-RAS UNET adds the convective momentum flux
    /// across bounding sections for bridges, but not for culverts).
    is_bridge: bool,
    /// Highest bridge low-chord elevation (m), if this crossing is a bridge.
    low_chord: Option<f64>,
    beds: [f64; 2],
    /// Flow unit of the grid (m³/s): nodes at `unit * k²`.
    unit: f64,
    highest: RefCell<HashMap<(bool, i64, i64), f64>>,
    /// Free-flow headwater at minimal tailwater for each flow grid point `k`.
    free_flow: RefCell<HashMap<(bool, i64), f64>>,
}

const TAILWATER_STEP: f64 = 0.05;

impl Crossing {
    /// Level, and whether the bridge is in pressure or weir flow or drowned.
    fn solve(&self, reverse: bool, k: i64, j: i64) -> (f64, bool) {
        let q = self.unit * (k as f64).powi(2).max(1e-3);
        let low = self.beds[if reverse { 0 } else { 1 }];
        let tail = (j as f64 * TAILWATER_STEP).max(low + FILM);
        let (length, rate) = if self.us { (FT_TO_M, CFS_TO_CMS) } else { (1.0, 1.0) };
        let mut inputs = self.inputs.clone();
        let flow = if reverse { -q } else { q } / rate;
        inputs.flow_rate = flow;
        inputs.flow_rates = None;
        if reverse {
            inputs.upstream_wsel = Some(tail / length);
            inputs.upstream_bc_type = Some(0);
        } else {
            inputs.downstream_wsel = Some(tail / length);
            inputs.downstream_bc_type = Some(0);
        }
        let result = solve_steady(&inputs);
        let head = result.wsel[if reverse { 1 } else { 0 }] * length;
        let four_sections = |t: &String| !t.is_empty() && !t.starts_with("low");
        let chords = inputs.bridge_low_chords.iter().flatten();
        let high = result.bridge_flow_types.iter().flatten().any(four_sections)
            || chords.enumerate().any(|(b, &low)| {
                !crate::solvers::steady::bridge_uses_four_sections(&inputs, b) && head >= low * length
            });
        (if head.is_finite() { head } else { tail }, high)
    }

    /// Free-flow headwater at minimal tailwater (HEC-RAS UNET's `FF` curve).
    fn free_flow(&self, reverse: bool, k: i64) -> f64 {
        if let Some(&head) = self.free_flow.borrow().get(&(reverse, k)) {
            return head;
        }
        let low = self.beds[if reverse { 0 } else { 1 }];
        let j_min = ((low + FILM) / TAILWATER_STEP).floor() as i64;
        let head = self.solve(reverse, k, j_min).0;
        self.free_flow.borrow_mut().insert((reverse, k), head);
        head
    }

    /// Where the method changes, as from low to pressure flow, the steady level of a bridge can fall
    /// with more flow or a higher tailwater. A simulation would jump back and forth there, so the
    /// highest level so far holds. For non-bridge structures (e.g. culverts), HEC-RAS UNET clamps
    /// submerged curves at the free-flow curve `max(HW_ff(Q), HW_tw(Q))`.
    fn rising(&self, reverse: bool, k: i64, j: i64) -> f64 {
        if let Some(&head) = self.highest.borrow().get(&(reverse, k, j)) {
            return head;
        }
        let (mut head, high) = self.solve(reverse, k, j);
        if high {
            if self.is_bridge && k > 0 {
                if let Some(lc) = self.low_chord {
                    if (j as f64) * TAILWATER_STEP < lc {
                        let j_sub = (lc / TAILWATER_STEP).ceil() as i64 + 1;
                        let cap = self.free_flow(reverse, k).max(self.solve(reverse, k, j_sub).0);
                        head = head.min(cap);
                    }
                }
            }
            let low = self.beds[if reverse { 0 } else { 1 }];
            if k > 0 {
                head = head.max(self.rising(reverse, k - 1, j));
            }
            if j as f64 * TAILWATER_STEP > low {
                head = head.max(self.rising(reverse, k, j - 1));
            }
        } else if !self.is_bridge && k > 0 {
            head = head.max(self.free_flow(reverse, k));
        }
        self.highest.borrow_mut().insert((reverse, k, j), head);
        head
    }

    /// Level on the side the water comes from.
    fn headwater(&self, reverse: bool, q: f64, tail: f64) -> f64 {
        let q = q.max(0.0);
        let k = (q / self.unit).sqrt().floor();
        let (qa, qb) = (self.unit * k * k, self.unit * (k + 1.0).powi(2));
        let t = (q - qa) / (qb - qa);
        let j = (tail / TAILWATER_STEP).floor();
        let s = tail / TAILWATER_STEP - j;
        let at = |k: f64, j: f64| self.rising(reverse, k as i64, j as i64);
        let along = |j: f64| if t == 0.0 { at(k, j) } else { at(k, j) + t * (at(k + 1.0, j) - at(k, j)) };
        along(j) + s * (along(j + 1.0) - along(j))
    }
}

/// What lies between two neighbouring nodes of a reach.
enum Gap {
    River {
        /// Distances along the left overbank, channel and right overbank.
        lengths: [f64; 3],
        /// Share of each lateral inflow that enters here.
        inflows: Vec<(usize, f64)>,
        /// Lateral structures, with the storage area beyond them or a fixed level (ft).
        sides: Vec<Side>,
    },
    Structure(Crossing),
    /// Inline weir/gate structure evaluated directly with UNET `V_total^2 / (2g)` approach head.
    Inline(InlineRating),
    /// The reaches with these last nodes join here.
    Junction(Vec<usize>),
}

struct Side {
    /// Position in the list of all lateral structures.
    index: usize,
    segment: Segment,
    use_energy: bool,
    storage: Option<usize>,
    outside: f64,
}

struct Reach {
    first: usize,
    gaps: Vec<Gap>,
    /// Last nodes of reaches that join at the first section.
    joins: Vec<usize>,
    /// Node of each section, in the order of the inputs.
    sections: Vec<usize>,
    upstream: Hydrograph,
    /// Lateral structures: position of the first in the list of all, and how many.
    laterals: (usize, usize),
}

enum Downstream {
    Series(Hydrograph),
    Rating(Vec<f64>, Vec<f64>),
    Normal(f64),
    Critical,
}

struct Pond {
    elevations: Vec<f64>,
    volumes: Vec<f64>,
    inflow: Option<Hydrograph>,
}

impl Pond {
    fn volume(&self, z: f64) -> f64 {
        let n = self.elevations.len();
        if z < self.elevations[0] {
            // Nearly no room below the lowest level.
            let first = (self.volumes[1] - self.volumes[0]) / (self.elevations[1] - self.elevations[0]);
            return self.volumes[0] + 1e-3 * first.max(1e-3) * (z - self.elevations[0]);
        }
        let k = self.elevations.partition_point(|&e| e <= z).clamp(1, n - 1);
        let (a, b) = (self.elevations[k - 1], self.elevations[k]);
        self.volumes[k - 1] + (z - a) / (b - a) * (self.volumes[k] - self.volumes[k - 1])
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Friction {
    Slope,
    Conveyance,
    Geometric,
    Harmonic,
}

/// Everything that stays the same during the simulation. Unknown `2 i` is the flow and `2 i + 1` the
/// level of node `i`; the levels of the storage areas come last.
struct Model {
    tables: Vec<Table>,
    /// In the order in which their nodes are numbered; the main river is the last.
    reaches: Vec<Reach>,
    downstream: Downstream,
    inflows: Vec<Hydrograph>,
    ponds: Vec<Pond>,
    laterals: usize,
    theta: f64,
    friction: Friction,
}

/// The known state at the start of a step and the settings of the step.
struct Step<'a> {
    old: &'a [f64],
    rows: &'a [Row],
    time: f64,
    dt: f64,
    damped: bool,
    /// Finding the first state: the storage areas keep their levels.
    starting: bool,
}

/// Error (m) and state of the best iteration, and the level that was still changing most.
type Attempt = (f64, Vec<f64>, usize);

/// Equations that share their unknowns.
enum Block<'a> {
    Upstream(&'a Reach),
    Gap(&'a Gap, usize),
    Downstream(usize),
    Pond(usize),
}

fn friction_slope(method: Friction, q: [f64; 2], k: [f64; 2]) -> f64 {
    let signed = |q: f64, k2: f64| q * q.abs() / k2;
    let mean = 0.5 * (q[0] + q[1]);
    let each = [signed(q[0], k[0] * k[0]), signed(q[1], k[1] * k[1])];
    match method {
        Friction::Slope => 0.5 * (each[0] + each[1]),
        Friction::Conveyance => signed(mean, (0.5 * (k[0] + k[1])).powi(2)),
        Friction::Geometric => signed(mean, k[0] * k[1]),
        // 2 S1 S2 / (S1 + S2), with the mean flow in both.
        Friction::Harmonic => signed(mean, 0.5 * (k[0] * k[0] + k[1] * k[1])),
    }
}

impl Model {
    fn nodes(&self) -> usize {
        self.tables.len()
    }

    fn row(&self, x: &[f64], i: usize) -> Row {
        self.tables[i].row(x[2 * i + 1])
    }

    fn blocks(&self) -> Vec<Block<'_>> {
        let mut out = Vec::new();
        for reach in &self.reaches {
            out.push(Block::Upstream(reach));
            for (k, gap) in reach.gaps.iter().enumerate() {
                out.push(Block::Gap(gap, reach.first + k));
            }
        }
        out.push(Block::Downstream(self.nodes() - 1));
        out.extend((0..self.ponds.len()).map(Block::Pond));
        out
    }

    /// Unknowns that the equations of a block depend on.
    fn columns(&self, block: &Block) -> Vec<usize> {
        let pond = |s: usize| 2 * self.nodes() + s;
        let mut out = match block {
            Block::Upstream(reach) => {
                let mut c = vec![2 * reach.first, 2 * reach.first + 1];
                c.extend(reach.joins.iter().flat_map(|j| [2 * j, 2 * j + 1]));
                c
            }
            Block::Gap(gap, i) => {
                let mut c: Vec<usize> = (2 * i..2 * i + 4).collect();
                match gap {
                    Gap::River { sides, .. } => c.extend(sides.iter().filter_map(|s| s.storage.map(pond))),
                    Gap::Structure(_) | Gap::Inline(_) => {}
                    Gap::Junction(mouths) => c.extend(mouths.iter().flat_map(|j| [2 * j, 2 * j + 1])),
                }
                c
            }
            Block::Downstream(i) => vec![2 * i, 2 * i + 1],
            Block::Pond(s) => {
                let mut c = vec![pond(*s)];
                for (gap, i) in self.gaps() {
                    if let Gap::River { sides, .. } = gap {
                        if sides.iter().any(|side| side.storage == Some(*s)) {
                            c.extend(2 * i..2 * i + 4);
                        }
                    }
                }
                c
            }
        };
        out.sort_unstable();
        out.dedup();
        out
    }

    fn gaps(&self) -> impl Iterator<Item = (&Gap, usize)> {
        self.reaches.iter().flat_map(|r| r.gaps.iter().enumerate().map(|(k, g)| (g, r.first + k)))
    }

    /// Flow (m³/s) out of the river through one piece of a lateral structure.
    fn side_flow(&self, side: &Side, x: &[f64], i: usize) -> f64 {
        let level = [x[2 * i + 1], x[2 * i + 3]];
        let driving = if side.use_energy {
            [0, 1].map(|k| level[k] + self.row(x, i + k).head_factor() * x[2 * (i + k)].powi(2))
        } else {
            level
        };
        let outside = side.storage.map_or(side.outside, |s| x[2 * self.nodes() + s] / FT_TO_M);
        let feet = |v: [f64; 2]| v.map(|z| z / FT_TO_M);
        let (weir, gates) = side.segment.unsteady_flow(feet(level), feet(driving), outside);
        (weir + gates) * CFS_TO_CMS
    }

    fn inflow(&self, shares: &[(usize, f64)], t: f64) -> f64 {
        shares.iter().map(|&(s, share)| share * self.inflows[s].at(t)).sum()
    }

    fn residuals(&self, block: &Block, x: &[f64], step: &Step, out: &mut Vec<f64>) {
        out.clear();
        match block {
            Block::Upstream(reach) => {
                let i = reach.first;
                let value = reach.upstream.at(step.time);
                if reach.upstream.kind == 1 {
                    out.push(x[2 * i + 1] - value);
                } else {
                    out.push(x[2 * i] - value - reach.joins.iter().map(|j| x[2 * j]).sum::<f64>());
                }
                out.extend(reach.joins.iter().map(|j| x[2 * j + 1] - x[2 * i + 1]));
            }
            Block::Gap(Gap::River { lengths, inflows, sides }, i) => {
                self.river(*i, lengths, inflows, sides, x, step, out)
            }
            Block::Gap(Gap::Structure(crossing), i) => {
                let (q, up, down) = (x[2 * i], x[2 * i + 1], x[2 * i + 3]);
                out.push(x[2 * i + 2] - q);
                let mom = if crossing.is_bridge && !step.starting {
                    let rows = [step.rows[*i], step.rows[*i + 1]];
                    let area = 0.5 * (rows[0].area() + rows[1].area());
                    let inertia = if step.damped { self.inertia(&rows, [q, q]) } else { 1.0 };
                    inertia * (rows[1].momentum_factor() - rows[0].momentum_factor()) * q * q
                        / (G_METRIC * area.max(1e-12))
                } else {
                    0.0
                };
                // The flow is zero while neither side reaches the level that it needs to flow.
                let forward = crossing.headwater(false, q, down) + mom - up;
                let backward = down - (crossing.headwater(true, -q, up) - mom);
                out.push(q.min(forward).max(backward - q.max(0.0)));
            }
            Block::Gap(Gap::Inline(rating), i) => {
                let (q, up, down) = (x[2 * i], x[2 * i + 1], x[2 * i + 3]);
                out.push(x[2 * i + 2] - q);
                let q_calc = if up >= down {
                    let a = self.row(x, *i).area().max(1e-6);
                    let eg = up + q * q / (2.0 * G_METRIC * a * a);
                    rating.flow(eg / FT_TO_M, up / FT_TO_M, down / FT_TO_M) * CFS_TO_CMS
                } else {
                    let a = self.row(x, *i + 1).area().max(1e-6);
                    let eg = down + q * q / (2.0 * G_METRIC * a * a);
                    -rating.flow(eg / FT_TO_M, down / FT_TO_M, up / FT_TO_M) * CFS_TO_CMS
                };
                out.push(q - q_calc);
            }
            Block::Gap(Gap::Junction(mouths), i) => {
                out.push(x[2 * i + 2] - x[2 * i] - mouths.iter().map(|j| x[2 * j]).sum::<f64>());
                out.push(x[2 * i + 1] - x[2 * i + 3]);
                out.extend(mouths.iter().map(|j| x[2 * j + 1] - x[2 * i + 3]));
            }
            Block::Downstream(i) => {
                let (q, z) = (x[2 * i], x[2 * i + 1]);
                let row = self.row(x, *i);
                let critical_flow = || {
                    let width = (self.tables[*i].row(z + 0.01).area() - row.area()) / 0.01;
                    (G_METRIC * row.area().powi(2) / (row.momentum_factor() * width.max(1e-6))).sqrt()
                };
                // Water that falls to a lower level passes the last section at critical depth.
                let level = |known: f64| {
                    let speed = (G_METRIC * row.area() * row.top_width).sqrt().max(1e-6);
                    (z - known).min((critical_flow() - q) / speed)
                };
                out.push(match &self.downstream {
                    Downstream::Series(h) if h.kind == 0 => q - h.at(step.time),
                    Downstream::Series(h) => level(h.at(step.time)),
                    Downstream::Rating(flows, levels) => level(interpolate(flows, levels, q)),
                    Downstream::Normal(slope) => q - row.k() * slope.sqrt(),
                    Downstream::Critical => q - critical_flow(),
                });
            }
            Block::Pond(s) => {
                let at = 2 * self.nodes() + s;
                if step.starting {
                    out.push(x[at] - step.old[at]);
                    return;
                }
                let pond = &self.ponds[*s];
                let mut flow = pond.inflow.as_ref().map_or(0.0, |h| h.at(step.time));
                for (gap, i) in self.gaps() {
                    if let Gap::River { sides, .. } = gap {
                        for side in sides.iter().filter(|side| side.storage == Some(*s)) {
                            flow += self.side_flow(side, x, i);
                        }
                    }
                }
                out.push((pond.volume(x[at]) - pond.volume(step.old[at])) / step.dt - flow);
            }
        }
    }

    /// Continuity and momentum between two sections.
    #[allow(clippy::too_many_arguments)]
    fn river(
        &self,
        i: usize,
        lengths: &[f64; 3],
        inflows: &[(usize, f64)],
        sides: &[Side],
        x: &[f64],
        step: &Step,
        out: &mut Vec<f64>,
    ) {
        let theta = if step.starting { 1.0 } else { self.theta };
        let old = [step.rows[i], step.rows[i + 1]];
        let new = [self.row(x, i), self.row(x, i + 1)];
        let q = [x[2 * i], x[2 * i + 2]];
        let z = [x[2 * i + 1], x[2 * i + 3]];
        let q_old = [step.old[2 * i], step.old[2 * i + 2]];
        let z_old = [step.old[2 * i + 1], step.old[2 * i + 3]];

        let gained: f64 = (0..3)
            .map(|k| 0.5 * lengths[k] * (new[0].stored[k] + new[1].stored[k] - old[0].stored[k] - old[1].stored[k]))
            .sum();
        let taken: f64 = sides.iter().map(|side| self.side_flow(side, x, i)).sum();
        out.push(
            theta * (q[1] - q[0]) + (1.0 - theta) * (q_old[1] - q_old[0]) + gained / step.dt
                - self.inflow(inflows, step.time)
                + taken,
        );

        // HEC-RAS UNET collapses the left and right overbanks into one floodplain of length
        // `0.5 * (L_lob + L_rob)` in the momentum friction term (Barkau 1992), weighted by active
        // area against the main channel.
        let flood = 0.5 * (lengths[0] + lengths[2]);
        let momentum_lengths = [flood, lengths[1], flood];
        let weighted = |rows: &[Row; 2], ls: [f64; 3], part: fn(&Row) -> [f64; 3]| {
            let (a, b) = (part(&rows[0]), part(&rows[1]));
            let total: f64 = a.iter().chain(&b).sum();
            (0..3).map(|k| ls[k] * (a[k] + b[k])).sum::<f64>() / total.max(1e-300)
        };
        let forces = |rows: &[Row; 2], q: [f64; 2], z: [f64; 2]| {
            let area = 0.5 * (rows[0].area() + rows[1].area());
            let length = weighted(rows, momentum_lengths, |r| r.active);
            let slope = friction_slope(self.friction, q, [rows[0].k(), rows[1].k()]);
            let flux = rows[1].momentum_factor() * q[1] * q[1] - rows[0].momentum_factor() * q[0] * q[0];
            (flux, G_METRIC * area * (z[1] - z[0] + length * slope))
        };
        let (flux, push) = forces(&new, q, z);
        let (flux_old, push_old) = if theta < 1.0 { forces(&old, q_old, z_old) } else { (0.0, 0.0) };
        let storage = weighted(&new, momentum_lengths, |r| r.conveyance) * 0.5 * (q[0] + q[1] - q_old[0] - q_old[1]) / step.dt;
        let inertia = if step.damped { self.inertia(&new, q) } else { 1.0 };
        let inertia_old = if step.damped && theta < 1.0 { self.inertia(&old, q_old) } else { inertia };
        out.push(
            inertia * storage
                + theta * (inertia * flux + push)
                + (1.0 - theta) * (inertia_old * flux_old + push_old),
        );
    }

    /// Share of the inertia terms that counts, which falls to nothing at critical flow.
    fn inertia(&self, rows: &[Row; 2], q: [f64; 2]) -> f64 {
        let froude = rows[0].froude(q[0]).max(rows[1].froude(q[1]));
        (1.0 - froude.powi(FROUDE_POWER)).max(0.0)
    }

    /// Solves one step from `step.old`, starting at `x`. If it does not converge, the best attempt
    /// and its error (m) are the error.
    fn solve(&self, blocks: &[(Block, Vec<usize>)], step: &Step, mut x: Vec<f64>) -> Result<Vec<f64>, Attempt> {
        let mut best: Attempt = (f64::INFINITY, Vec::new(), 1);
        let n = x.len();
        let levels = |i: usize| i % 2 == 1 || i >= 2 * self.nodes();
        let flow_scale = x.iter().step_by(2).take(self.nodes()).fold(1.0, |a: f64, q| a.max(q.abs()));
        let (mut base, mut moved) = (Vec::new(), Vec::new());
        for k in 0..ITERATIONS {
            let mut rows = Vec::with_capacity(n);
            for (block, columns) in blocks {
                self.residuals(block, &x, step, &mut base);
                let mut own: Vec<Vec<(usize, f64)>> = vec![Vec::with_capacity(columns.len() + 1); base.len()];
                for &c in columns {
                    let h = if levels(c) { 1e-6 } else { 1e-6 * flow_scale };
                    let kept = x[c];
                    x[c] = kept + h;
                    self.residuals(block, &x, step, &mut moved);
                    x[c] = kept;
                    for (row, (a, b)) in own.iter_mut().zip(moved.iter().zip(&base)) {
                        if a != b {
                            row.push((c, (a - b) / h));
                        }
                    }
                }
                rows.extend(own.into_iter().zip(&base).map(|(row, b)| (row, -b)));
            }
            let Some(dx) = solve_sparse(rows, n) else { return Err(best) };
            let largest = |level: bool| {
                (0..n).filter(|&i| levels(i) == level).fold(0.0, |a: f64, i| a.max(dx[i].abs()))
            };
            let (dz, dq) = (largest(true), largest(false));
            if !dz.is_finite() || !dq.is_finite() {
                return Err(best);
            }
            let error = dz.max(dq / flow_scale);
            if error < best.0 {
                let worst = (0..n).filter(|&i| levels(i)).max_by(|&a, &b| dx[a].abs().total_cmp(&dx[b].abs()));
                best = (error, x.clone(), worst.unwrap_or(1));
            }
            // Smaller steps when it goes back and forth around a kink, such as a full culvert.
            let scale = (1.0 / dz).min(1.0) * if k < 8 { 1.0 } else if k < PATIENCE { 0.5 } else { 0.25 };
            for (v, d) in x.iter_mut().zip(&dx) {
                *v += scale * d;
            }
            let limit = if k < PATIENCE { SOLVED } else { GOOD_ENOUGH };
            if dz < limit && dq < limit * flow_scale {
                return Ok(x);
            }
        }
        Err(best)
    }

    /// Water held by the rivers and storage areas.
    fn volume(&self, x: &[f64]) -> f64 {
        let rivers: f64 = self
            .gaps()
            .map(|(gap, i)| match gap {
                Gap::River { lengths, .. } => {
                    let (a, b) = (self.row(x, i), self.row(x, i + 1));
                    (0..3).map(|k| 0.5 * lengths[k] * (a.stored[k] + b.stored[k])).sum()
                }
                _ => 0.0,
            })
            .sum();
        let at = 2 * self.nodes();
        rivers + self.ponds.iter().enumerate().map(|(s, p)| p.volume(x[at + s])).sum::<f64>()
    }

    /// Flow (m³/s) through every lateral structure.
    fn lateral_flows(&self, x: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.laterals];
        for (gap, i) in self.gaps() {
            if let Gap::River { sides, .. } = gap {
                for side in sides {
                    out[side.index] += self.side_flow(side, x, i);
                }
            }
        }
        out
    }

    /// Flow into and out of the model in the step that ended with `x`.
    fn exchange(&self, old: &[f64], x: &[f64], t: f64) -> (f64, f64) {
        let (mut into, mut away) = (0.0, 0.0);
        let mut add = |q: f64| if q > 0.0 { into += q } else { away -= q };
        let mean = |i: usize| self.theta * x[2 * i] + (1.0 - self.theta) * old[2 * i];
        for r in &self.reaches {
            add(mean(r.first) - r.joins.iter().map(|&j| mean(j)).sum::<f64>());
        }
        add(-mean(self.nodes() - 1));
        for (gap, i) in self.gaps() {
            if let Gap::River { inflows, sides, .. } = gap {
                add(self.inflow(inflows, t));
                for side in sides.iter().filter(|s| s.storage.is_none()) {
                    add(-self.side_flow(side, x, i));
                }
            }
        }
        for h in self.ponds.iter().filter_map(|p| p.inflow.as_ref()) {
            add(h.at(t));
        }
        (into, away)
    }
}

/// Linear interpolation, going on beyond both ends.
fn interpolate(xs: &[f64], ys: &[f64], x: f64) -> f64 {
    let k = xs.partition_point(|&v| v <= x).clamp(1, xs.len() - 1);
    ys[k - 1] + (x - xs[k - 1]) / (xs[k] - xs[k - 1]) * (ys[k] - ys[k - 1])
}

/// Solves a sparse system by elimination with row pivoting. Rows hold (column, value) in order of
/// the columns, and the right-hand side.
fn solve_sparse(rows: Vec<(Vec<(usize, f64)>, f64)>, n: usize) -> Option<Vec<f64>> {
    let mut waiting: Vec<Vec<(Vec<(usize, f64)>, f64)>> = (0..n).map(|_| Vec::new()).collect();
    for (mut row, mut b) in rows {
        let scale = row.iter().fold(0.0, |a: f64, v| a.max(v.1.abs()));
        if scale <= 0.0 {
            return None;
        }
        row.iter_mut().for_each(|v| v.1 /= scale);
        b /= scale;
        waiting[row[0].0].push((row, b));
    }
    let mut pivots: Vec<(Vec<(usize, f64)>, f64)> = Vec::with_capacity(n);
    for c in 0..n {
        let mut group = std::mem::take(&mut waiting[c]);
        let best = (0..group.len()).max_by(|&a, &b| group[a].0[0].1.abs().total_cmp(&group[b].0[0].1.abs()))?;
        let pivot = group.swap_remove(best);
        for (row, b) in group {
            let f = row[0].1 / pivot.0[0].1;
            let mut left = Vec::with_capacity(row.len() + pivot.0.len());
            let (mut i, mut j) = (1, 1);
            while i < row.len() || j < pivot.0.len() {
                let a = row.get(i).map_or(usize::MAX, |v| v.0);
                let p = pivot.0.get(j).map_or(usize::MAX, |v| v.0);
                let value = match a.cmp(&p) {
                    std::cmp::Ordering::Less => row[i].1,
                    std::cmp::Ordering::Greater => -f * pivot.0[j].1,
                    std::cmp::Ordering::Equal => row[i].1 - f * pivot.0[j].1,
                };
                i += usize::from(a <= p);
                j += usize::from(p <= a);
                if value != 0.0 {
                    left.push((a.min(p), value));
                }
            }
            let first = left.first()?.0;
            waiting[first].push((left, b - f * pivot.1));
        }
        pivots.push(pivot);
    }
    let mut x = vec![0.0; n];
    for (row, b) in pivots.iter().rev() {
        let known: f64 = row[1..].iter().map(|&(c, v)| v * x[c]).sum();
        x[row[0].0] = (b - known) / row[0].1;
    }
    Some(x)
}

/// Puts the model together, reach by reach.
struct Builder<'a> {
    inputs: &'a UnsteadyInputs,
    us: bool,
    model: Model,
    /// Initial flow and level of every node.
    initial: Vec<f64>,
    /// Highest inflow, which sets the steps of the structure curves.
    largest_flow: f64,
    /// Place of each reach of the inputs in `model.reaches`.
    order: Vec<usize>,
}

impl Builder<'_> {
    fn length(&self) -> f64 {
        if self.us { FT_TO_M } else { 1.0 }
    }

    fn rate(&self) -> f64 {
        if self.us { CFS_TO_CMS } else { 1.0 }
    }

    /// Adds a reach after those that join it. `number` counts reaches as in `upstream`; returns the
    /// next free number.
    fn reach(&mut self, inputs: &SteadyInputs, solved: &SteadyResult, flows: &[Vec<f64>], number: usize) -> usize {
        let (length, rate) = (self.length(), self.rate());
        // Reaches that join: their last nodes by junction station.
        let mut next = number + 1;
        let mut mouths: Vec<(f64, usize)> = Vec::new();
        for (t, r) in inputs.tributaries.iter().flatten().zip(solved.tributaries.iter().flatten()) {
            next = self.reach(&t.reach, r, flows, next);
            mouths.push((t.junction_station, self.model.tables.len() - 1));
        }

        let sections = &inputs.cross_sections;
        let mut order: Vec<usize> = (0..sections.len()).collect();
        order.sort_by(|&a, &b| sections[b].station.total_cmp(&sections[a].station));
        let first = self.model.tables.len();
        let first_lateral = self.model.laterals;
        let mut gaps: Vec<Gap> = Vec::new();
        let mut nodes = vec![0; sections.len()];

        // The pieces of the lateral structures, by the section above them.
        let mut sides: HashMap<usize, Vec<Side>> = HashMap::new();
        for (k, s) in inputs.lateral_structures.iter().flatten().enumerate() {
            let storage = self.inputs.storage_areas.iter().position(|a| a.lateral_structures.contains(&(number, k)));
            let placed = place(inputs, s);
            for (segment, &at) in placed.segments.into_iter().zip(&placed.sections) {
                sides.entry(at).or_default().push(Side {
                    index: first_lateral + k,
                    segment,
                    use_energy: s.use_energy,
                    storage,
                    outside: s.tailwater.map_or(-1e9, |t| t * length / FT_TO_M),
                });
            }
        }
        self.model.laterals += inputs.lateral_structures.as_ref().map_or(0, |s| s.len());

        let node = |builder: &mut Self, i: usize| {
            builder.model.tables.push(Table::of_section(
                inputs,
                i,
                builder.inputs.table_increment.map(|v| v * length),
            ));
            builder.initial.extend([flows[number][i] * rate, solved.wsel[i] * length]);
            builder.model.tables.len() - 1
        };
        nodes[order[0]] = node(self, order[0]);
        for pair in order.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let (above, below) = (sections[a].station, sections[b].station);
            let joining: Vec<usize> =
                mouths.iter().filter(|(s, _)| (s - below).abs() < 1e-4).map(|(_, n)| *n).collect();
            let crossed = [&inputs.bridge_stations, &inputs.culvert_stations, &inputs.inline_structure_stations]
                .iter()
                .any(|v| v.iter().flatten().any(|&s| s < above && s > below));
            if !joining.is_empty() {
                gaps.push(Gap::Junction(joining));
            } else if crossed {
                let both = part(inputs, &[a, b], 0.0);
                let is_bridge = !both.bridge_stations.as_ref().is_none_or(Vec::is_empty);
                let is_culvert = !both.culvert_stations.as_ref().is_none_or(Vec::is_empty);
                let is_inline = !both.inline_structure_stations.as_ref().is_none_or(Vec::is_empty);
                if is_inline && !is_bridge && !is_culvert {
                    let units = if self.us { UnitSystem::USCustomary } else { UnitSystem::Metric };
                    let inlet_metric = both.cross_sections.first().map(|xs| {
                        let mut m = xs.clone();
                        for v in &mut m.x {
                            *v *= length;
                        }
                        for v in &mut m.y {
                            *v *= length;
                        }
                        m
                    });
                    gaps.push(Gap::Inline(InlineRating::from_inputs(
                        &both,
                        0,
                        units,
                        inlet_metric.as_ref(),
                    )));
                } else {
                    let low_chord = is_bridge.then(|| {
                        let from_deck = both
                            .bridge_deck_low_elevations
                            .iter()
                            .flatten()
                            .flatten()
                            .copied()
                            .fold(f64::NEG_INFINITY, f64::max);
                        let from_simple = both
                            .bridge_low_chords
                            .iter()
                            .flatten()
                            .copied()
                            .fold(f64::NEG_INFINITY, f64::max);
                        from_deck.max(from_simple)
                    }).filter(|v| v.is_finite()).map(|v| v * length);
                    let bed = |i: usize| sections[i].y.iter().copied().fold(f64::INFINITY, f64::min) * length;
                    gaps.push(Gap::Structure(Crossing {
                        inputs: SteadyInputs { lateral_structures: None, tributaries: None, max_spacing: None, structure_memory: Some(Default::default()), ..both },
                        us: self.us,
                        is_bridge,
                        low_chord,
                        beds: [bed(a), bed(b)],
                        unit: (self.largest_flow / 6400.0).max(1e-6),
                        highest: RefCell::default(),
                        free_flow: RefCell::default(),
                    }));
                }
            } else {
                let channel = above - below;
                let side = |v: &Option<Vec<f64>>| {
                    v.as_ref().and_then(|v| v.get(a)).copied().filter(|&l| l > 0.0).unwrap_or(channel) * length
                };
                let lengths = [side(&inputs.reach_lengths_left), channel * length, side(&inputs.reach_lengths_right)];
                let inflows: Vec<(usize, f64)> = self
                    .inputs
                    .lateral_inflows
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| l.reach == number)
                    .filter_map(|(k, l)| share(l, above, below, sections[order[order.len() - 1]].station).map(|s| (k, s)))
                    .collect();
                let sides = sides.remove(&a).unwrap_or_default();
                let pieces = match inputs.max_spacing {
                    Some(limit) if limit > 0.0 && sides.is_empty() => (channel / limit).ceil().max(1.0) as usize,
                    _ => 1,
                };
                let start = self.model.tables.len() - 1;
                let lower = Table::of_section(inputs, b, self.inputs.table_increment.map(|v| v * length));
                let gap = |sides: Vec<Side>| Gap::River {
                    lengths: lengths.map(|l| l / pieces as f64),
                    inflows: inflows.iter().map(|&(k, s)| (k, s / pieces as f64)).collect(),
                    sides,
                };
                for p in 1..pieces {
                    let t = p as f64 / pieces as f64;
                    self.model.tables.push(Table::between(&self.model.tables[start], &lower, t));
                    let z = solved.wsel[a] + t * (solved.wsel[b] - solved.wsel[a]);
                    self.initial.extend([flows[number][a] * rate, z * length]);
                    gaps.push(gap(Vec::new()));
                }
                gaps.push(gap(sides));
                self.model.tables.push(lower);
                self.initial.extend([flows[number][b] * rate, solved.wsel[b] * length]);
                nodes[b] = self.model.tables.len() - 1;
                continue;
            }
            nodes[b] = node(self, b);
        }

        let top = sections[order[0]].station;
        let upstream = &self.inputs.upstream[number];
        self.order[number] = self.model.reaches.len();
        self.model.reaches.push(Reach {
            first,
            gaps,
            joins: mouths.iter().filter(|(s, _)| (s - top).abs() < 1e-4).map(|(_, n)| *n).collect(),
            sections: nodes,
            upstream: upstream.scaled(if upstream.kind == 1 { length } else { rate }),
            laterals: (first_lateral, self.model.laterals - first_lateral),
        });
        next
    }
}

/// Part of a lateral inflow that enters between two sections.
fn share(l: &LateralInflow, above: f64, below: f64, last: f64) -> Option<f64> {
    if let Some(end) = l.downstream_station {
        let common = above.min(l.station) - below.max(end);
        return (common > 1e-9).then(|| common / (l.station - end));
    }
    let here = l.station <= above + 1e-4 && l.station > below + 1e-4;
    // At the last section it enters above it.
    let at_end = (below - last).abs() < 1e-4 && l.station <= below + 1e-4;
    (here || at_end).then_some(1.0)
}

/// Number of reaches, with all that join.
fn count_reaches(inputs: &SteadyInputs) -> usize {
    1 + inputs.tributaries.iter().flatten().map(|t| count_reaches(&t.reach)).sum::<usize>()
}

/// Gives every reach the flows at time zero and returns them, joined flows included, for each
/// section.
fn set_initial_flows(reach: &mut SteadyInputs, inputs: &UnsteadyInputs, number: usize, flows: &mut [Vec<f64>]) -> usize {
    let mut next = number + 1;
    for t in reach.tributaries.iter_mut().flatten() {
        next = set_initial_flows(&mut t.reach, inputs, next, flows);
    }
    reach.lateral_structures = None;
    if reach.flow_rate == 0.0 && reach.flow_rates.is_none() {
        let start = &inputs.upstream[number];
        reach.flow_rate = if start.kind == 0 { start.at_start() } else { 0.0 };
        let last = reach.cross_sections.iter().map(|xs| xs.station).fold(f64::INFINITY, f64::min);
        let added = |station: f64| -> f64 {
            inputs
                .lateral_inflows
                .iter()
                .filter(|l| l.reach == number)
                .map(|l| {
                    let q = l.flows.first().copied().unwrap_or(0.0);
                    match l.downstream_station {
                        Some(end) if l.station > end => q * ((l.station - station) / (l.station - end)).clamp(0.0, 1.0),
                        _ => if station < l.station - 1e-4 || (station - last).abs() < 1e-4 { q } else { 0.0 },
                    }
                })
                .sum()
        };
        if inputs.lateral_inflows.iter().any(|l| l.reach == number) {
            reach.flow_rates =
                Some(reach.cross_sections.iter().map(|xs| reach.flow_rate + added(xs.station)).collect());
        }
    }
    flows[number] = crate::solvers::lateral::section_flows(reach);
    next
}

impl Hydrograph {
    fn at_start(&self) -> f64 {
        if self.times.is_empty() || self.values.is_empty() { 0.0 } else { self.at(0.0) }
    }
}

/// Checks the inputs and runs the simulation, or says what is wrong with them.
pub fn try_solve_unsteady(inputs: &UnsteadyInputs) -> Result<UnsteadyResult, String> {
    let mut steady = inputs.reach.clone();
    let mut flows = vec![Vec::new(); count_reaches(&steady)];
    check(inputs, flows.len()).map_err(|errors| errors.join("\n"))?;
    set_initial_flows(&mut steady, inputs, 0, &mut flows);
    steady.regime = 0;
    steady.max_spacing = None;
    if let Some(h) = inputs.downstream.as_ref().filter(|h| h.kind == 1) {
        steady.downstream_bc_type = Some(0);
        steady.downstream_wsel = Some(h.at(0.0));
    }
    crate::solvers::input_check::check_steady_inputs(&steady).map_err(|errors| errors.join("\n"))?;
    // The flows could not be given before: the lateral structures were taken out there.
    let with_sides = SteadyInputs { lateral_structures: inputs.reach.lateral_structures.clone(), ..steady.clone() };
    crate::solvers::input_check::check_steady_inputs(&with_sides).map_err(|errors| errors.join("\n"))?;
    Ok(simulate(inputs, &steady, &flows))
}

fn simulate(inputs: &UnsteadyInputs, steady: &SteadyInputs, flows: &[Vec<f64>]) -> UnsteadyResult {
    let us = inputs.reach.cross_sections[0].unit_system == UnitSystem::USCustomary;
    let (length, rate) = if us { (FT_TO_M, CFS_TO_CMS) } else { (1.0, 1.0) };
    let solved = solve_steady(steady);
    let scaled = |v: &Option<Vec<f64>>, f: f64| v.iter().flatten().map(|x| x * f).collect::<Vec<_>>();
    let downstream = match (&inputs.downstream, inputs.reach.downstream_bc_type.unwrap_or(0)) {
        (Some(h), _) => Downstream::Series(h.scaled(if h.kind == 1 { length } else { rate })),
        (None, 1) => Downstream::Critical,
        (None, 2) => Downstream::Normal(inputs.reach.downstream_bc_slope.unwrap_or(0.01)),
        (None, 3) => {
            let mut points: Vec<(f64, f64)> = scaled(&inputs.reach.downstream_bc_rating_q, rate)
                .into_iter()
                .zip(scaled(&inputs.reach.downstream_bc_rating_wsel, length))
                .collect();
            points.sort_by(|a, b| a.0.total_cmp(&b.0));
            points.dedup_by(|a, b| a.0 - b.0 < 1e-9);
            let (q, z) = points.into_iter().unzip();
            Downstream::Rating(q, z)
        }
        (None, _) => match inputs.reach.downstream_wsel {
            Some(z) => Downstream::Series(Hydrograph { kind: 1, times: vec![0.0], values: vec![z * length] }),
            None => Downstream::Critical,
        },
    };
    let ponds = inputs.storage_areas.iter().map(|a| Pond {
        elevations: a.elevations.iter().map(|z| z * length).collect(),
        volumes: a.volumes.iter().map(|v| v * length.powi(3)).collect(),
        inflow: a.inflow.as_ref().map(|h| h.scaled(rate)),
    });
    let highest = |h: &Hydrograph| h.values.iter().fold(0.0, |a: f64, v| a.max(v.abs()));
    let most = inputs.upstream.iter().filter(|h| h.kind == 0).map(highest).sum::<f64>()
        + inputs.lateral_inflows.iter().map(|l| l.flows.iter().fold(0.0, |a: f64, v| a.max(v.abs()))).sum::<f64>();
    let most = flows.iter().flatten().fold(most, |a, q| a.max(q.abs()));
    let mut builder = Builder {
        inputs,
        us,
        model: Model {
            tables: Vec::new(),
            reaches: Vec::new(),
            downstream,
            inflows: inputs
                .lateral_inflows
                .iter()
                .map(|l| Hydrograph { kind: 0, times: l.times.clone(), values: l.flows.iter().map(|q| q * rate).collect() })
                .collect(),
            ponds: ponds.collect(),
            laterals: 0,
            theta: inputs.theta.unwrap_or(1.0),
            friction: match inputs.friction_slope_method {
                Some(0) => Friction::Conveyance,
                Some(2) => Friction::Geometric,
                Some(3) => Friction::Harmonic,
                _ => Friction::Slope,
            },
        },
        initial: Vec::new(),
        largest_flow: most * rate,
        order: vec![0; flows.len()],
    };
    builder.reach(&inputs.reach, &solved, flows, 0);
    let Builder { model, mut initial, order, .. } = builder;
    initial.extend(inputs.storage_areas.iter().map(|a| a.initial_wsel * length));
    run(inputs, &model, initial, &order, solved.warnings)
}

fn run(inputs: &UnsteadyInputs, model: &Model, initial: Vec<f64>, order: &[usize], warnings: Vec<String>) -> UnsteadyResult {
    let us = inputs.reach.cross_sections[0].unit_system == UnitSystem::USCustomary;
    let (length, rate) = if us { (FT_TO_M, CFS_TO_CMS) } else { (1.0, 1.0) };
    let blocks: Vec<(Block, Vec<usize>)> = model.blocks().into_iter().map(|b| { let c = model.columns(&b); (b, c) }).collect();
    let rows_at = |x: &[f64]| -> Vec<Row> { (0..model.nodes()).map(|i| model.row(x, i)).collect() };

    let mut out = UnsteadyResult { completed: true, warnings, ..Default::default() };
    out.reaches = order
        .iter()
        .map(|&r| {
            let n = model.reaches[r].sections.len();
            UnsteadyReach {
                max_wsel: vec![f64::NEG_INFINITY; n],
                max_wsel_time: vec![0.0; n],
                max_flow: vec![f64::NEG_INFINITY; n],
                max_flow_time: vec![0.0; n],
                lateral_flow: Vec::new(),
                ..Default::default()
            }
        })
        .collect();

    // The steady profile uses energy, the simulation momentum: let the levels settle first.
    let mut x = {
        let rows = rows_at(&initial);
        let attempt = |damped: bool| {
            let step = Step { old: &initial, rows: &rows, time: 0.0, dt: 1e12, damped, starting: true };
            model.solve(&blocks, &step, initial.clone())
        };
        let kept = inputs.reach.flow_rate != 0.0 || inputs.reach.flow_rates.is_some();
        // Initial flows that were given differ from the hydrographs, so nothing can settle there.
        if kept { None } else { attempt(inputs.mixed_flow).or_else(|_| attempt(true)).ok() }.unwrap_or(initial)
    };

    let record = |x: &[f64], t: f64, output: bool, out: &mut UnsteadyResult| {
        if output {
            out.times.push(t);
            if !model.ponds.is_empty() {
                out.storage_area_wsel.push(x[2 * model.nodes()..].iter().map(|z| z / length).collect());
            }
        }
        let laterals = if output && model.laterals > 0 { model.lateral_flows(x) } else { Vec::new() };
        for (reach, &r) in out.reaches.iter_mut().zip(order) {
            let source = &model.reaches[r];
            let z: Vec<f64> = source.sections.iter().map(|i| x[2 * i + 1] / length).collect();
            let q: Vec<f64> = source.sections.iter().map(|i| x[2 * i] / rate).collect();
            for i in 0..z.len() {
                if z[i] > reach.max_wsel[i] + 1e-9 {
                    (reach.max_wsel[i], reach.max_wsel_time[i]) = (z[i], t);
                }
                if q[i] > reach.max_flow[i] {
                    (reach.max_flow[i], reach.max_flow_time[i]) = (q[i], t);
                }
            }
            if output {
                let speed = |&i: &usize| x[2 * i] / model.row(x, i).area() / length;
                reach.velocity.push(source.sections.iter().map(speed).collect());
                reach.wsel.push(z);
                reach.flow.push(q);
                let (first, count) = source.laterals;
                if count > 0 {
                    reach.lateral_flow.push(laterals[first..first + count].iter().map(|q| q / rate).collect());
                }
            }
        }
    };
    record(&x, 0.0, true, &mut out);
    // Highest Froude number of the run and its time.
    let mut fastest = (0.0, 0.0);

    let steps = (inputs.duration / inputs.time_step).round().max(1.0) as usize;
    let dt = inputs.duration / steps as f64;
    let every = inputs.output_interval.map_or(1, |v| (v / dt).round().max(1.0) as usize);
    let start = model.volume(&x);
    let (mut into, mut away) = (0.0, 0.0);
    let (mut halved, mut damped_steps) = (0usize, 0usize);
    let mut accepted = (0usize, 0.0f64);
    'steps: for s in 0..steps {
        let t0 = s as f64 * dt;
        // Position in the step and size of the next part, in units of dt / 2^MAX_HALVINGS.
        let whole = 1u32 << MAX_HALVINGS;
        let (mut at, mut size) = (0u32, whole);
        while at < whole {
            let part = dt * f64::from(size) / f64::from(whole);
            let t = t0 + dt * f64::from(at + size) / f64::from(whole);
            let rows = rows_at(&x);
            let attempt = |damped: bool, from: Vec<f64>| {
                let step = Step { old: &x, rows: &rows, time: t, dt: part, damped, starting: false };
                model.solve(&blocks, &step, from)
            };
            let mut solved = attempt(inputs.mixed_flow, x.clone());
            // Where an ineffective area starts to carry flow, a level can have to pass from one side
            // of the jump to the other.
            if size == whole / 4 || size == 1 {
                if let Err((error, state, level)) = &solved {
                    let found = NUDGES.iter().filter(|_| error.is_finite()).find_map(|nudge| {
                        let mut from = state.clone();
                        from[*level] += nudge;
                        attempt(inputs.mixed_flow, from).ok()
                    });
                    if let Some(state) = found {
                        solved = Ok(state);
                    }
                }
            }
            // Small steps that still fail are mostly close to critical flow.
            if solved.is_err() && !inputs.mixed_flow && size <= whole / 8 {
                let damped = attempt(true, x.clone());
                if damped.is_ok() {
                    damped_steps += 1;
                    solved = damped;
                }
            }
            // Where the curve of a structure jumps there may be no exact solution.
            let allowed = if size == 1 { LAST_RESORT } else { 0.0 };
            let solved = match solved {
                Err((error, state, _)) if error < allowed => {
                    accepted = (accepted.0 + 1, accepted.1.max(error));
                    Some(state)
                }
                other => other.ok(),
            };
            match solved {
                Some(new) => {
                    let (a, b) = model.exchange(&x, &new, t);
                    into += a * part;
                    away += b * part;
                    x = new;
                    at += size;
                    // Back to larger steps where they end on the grid.
                    if at % (2 * size) == 0 && size < whole {
                        size *= 2;
                    }
                }
                None if size > 1 => {
                    size /= 2;
                    halved += 1;
                }
                None => {
                    out.completed = false;
                    out.warnings.push(format!(
                        "The simulation stopped at {:.2} h: no solution was found there, even with a step of {:.2} s. Try a shorter time step, more cross sections, or the mixed flow option.",
                        t / 3600.0,
                        part
                    ));
                    break 'steps;
                }
            }
        }
        let t = t0 + dt;
        record(&x, t, (s + 1) % every == 0 || s + 1 == steps, &mut out);
        for i in 0..model.nodes() {
            let froude = model.row(&x, i).froude(x[2 * i]);
            if froude > fastest.0 {
                fastest = (froude, t);
            }
        }
    }

    if halved > 0 {
        out.warnings.push(format!("{halved} time steps were divided to find a solution."));
    }
    if fastest.0 > NEAR_CRITICAL && !inputs.mixed_flow {
        out.warnings.push(format!(
            "The flow came close to critical (Froude number {:.2} at {:.2} h), where false waves can form. Turn on the mixed flow option.",
            fastest.0,
            fastest.1 / 3600.0
        ));
    }
    if accepted.0 > 0 {
        out.warnings.push(format!(
            "{} steps ended at the best of {ITERATIONS} iterations, within {:.3} {}, mostly where the curve of a bridge or culvert jumps.",
            accepted.0,
            accepted.1 / length,
            if us { "ft" } else { "m" }
        ));
    }
    if damped_steps > 0 {
        out.warnings.push(format!(
            "In {damped_steps} time steps the inertia of the water was reduced near critical flow, as the mixed flow option does."
        ));
    }
    let end = model.volume(&x);
    let cube = length.powi(3);
    out.volume_in = into / cube;
    out.volume_out = away / cube;
    out.volume_stored = (end - start) / cube;
    out.volume_error_percent = 100.0 * (into - away - (end - start)) / into.max(start).max(1e-9);
    out
}

fn check(inputs: &UnsteadyInputs, reaches: usize) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    let mut require = |ok: bool, message: String| {
        if !ok {
            errors.push(message);
        }
    };
    let positive = |v: f64| v.is_finite() && v > 0.0;
    require(positive(inputs.time_step), "The time step must be above zero.".into());
    require(positive(inputs.duration), "The duration must be above zero.".into());
    require(inputs.output_interval.is_none_or(positive), "The output interval must be above zero.".into());
    if positive(inputs.time_step) && positive(inputs.duration) {
        let steps = inputs.duration / inputs.time_step;
        require(steps <= 5e6, format!("{steps:.0} time steps are too many; use a longer time step."));
        let outputs = steps.min(inputs.duration / inputs.output_interval.unwrap_or(inputs.time_step));
        let sections = inputs.reach.cross_sections.len() as f64;
        require(outputs * sections <= 5e7, "The output interval is too short for a simulation of this size.".into());
    }
    require(inputs.theta.is_none_or(|t| (0.5..=1.0).contains(&t)), "Theta must be between 0.5 and 1.".into());
    require(inputs.table_increment.is_none_or(positive), "The table increment must be above zero.".into());
    let series = |times: &[f64], values: &[f64]| {
        !times.is_empty()
            && times.len() == values.len()
            && times.iter().chain(values).all(|v| v.is_finite())
            && times.windows(2).all(|w| w[1] > w[0])
    };
    let shape = "needs one value per time, with increasing times";
    require(
        inputs.upstream.len() == reaches,
        format!("{} upstream hydrographs were given for {reaches} reaches.", inputs.upstream.len()),
    );
    for (k, h) in inputs.upstream.iter().enumerate() {
        require(series(&h.times, &h.values), format!("Upstream hydrograph {} {shape}.", k + 1));
        require((0..=1).contains(&h.kind), format!("Upstream hydrograph {}: kind {} is not known; use 0 (flow) or 1 (level).", k + 1, h.kind));
    }
    if let Some(h) = &inputs.downstream {
        require(series(&h.times, &h.values), format!("The downstream hydrograph {shape}."));
        require((0..=1).contains(&h.kind), format!("The downstream hydrograph: kind {} is not known; use 0 (flow) or 1 (level).", h.kind));
    }
    for (k, l) in inputs.lateral_inflows.iter().enumerate() {
        let name = format!("Lateral inflow {}", k + 1);
        require(series(&l.times, &l.flows), format!("{name} {shape}."));
        require(l.reach < reaches, format!("{name}: there is no reach {}.", l.reach));
        require(l.station.is_finite(), format!("{name}: its station is not a number."));
        require(l.downstream_station.is_none_or(|end| end < l.station), format!("{name} must end below its station."));
    }
    let mut used = Vec::new();
    for (k, a) in inputs.storage_areas.iter().enumerate() {
        let name = format!("Storage area {}", k + 1);
        let curve = a.elevations.len() >= 2
            && series(&a.elevations, &a.volumes)
            && a.volumes.windows(2).all(|w| w[1] > w[0]);
        require(curve, format!("{name} needs two or more increasing elevations with increasing volumes."));
        require(a.initial_wsel.is_finite(), format!("{name}: its initial level is not a number."));
        if let Some(h) = &a.inflow {
            require(series(&h.times, &h.values), format!("{name}: its inflow {shape}."));
        }
        for &(reach, index) in &a.lateral_structures {
            let mut list = Vec::new();
            count_laterals(&inputs.reach, &mut list);
            require(list.get(reach).is_some_and(|&n| index < n), format!("{name}: reach {reach} has no lateral structure {index}."));
            require(!used.contains(&(reach, index)), format!("{name}: lateral structure {index} of reach {reach} is already connected."));
            used.push((reach, index));
        }
    }
    require(
        !crate::solvers::junction::has_tributary_junction(&inputs.reach),
        "Use `tributaries` instead of the single `tributary_*` reach for unsteady flow.".into(),
    );
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

fn count_laterals(reach: &SteadyInputs, out: &mut Vec<usize>) {
    out.push(reach.lateral_structures.as_ref().map_or(0, |s| s.len()));
    for t in reach.tributaries.iter().flatten() {
        count_laterals(&t.reach, out);
    }
}
