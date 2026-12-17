//! Random reaches checked against things that must hold for any input: no crash, finite levels,
//! energy never rising downstream, and the same answer in any datum, unit system or input order.
//!
//! `ROBUSTNESS_CASES` sets the number of reaches (default 300), `ROBUSTNESS_SEED` the first seed
//! and `ROBUSTNESS_REPORT=1` lists every failure by kind instead of stopping at the first kind.

use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};

use stream1d::geometry::{BlockedObstruction, CrossSection, IneffectiveBlock, IneffectiveFlowAreas};
use stream1d::solvers::gates::GateGroup;
use stream1d::solvers::{solve_steady, SteadyInputs, SteadyResult};
use stream1d::utils::UnitSystem;

const FT: f64 = 0.3048;
const G_FT: f64 = 9.80665 / FT;

struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.unit()
    }
    fn log_range(&mut self, a: f64, b: f64) -> f64 {
        self.range(a.ln(), b.ln()).exp()
    }
    fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }
    fn pick(&mut self, n: usize) -> usize {
        ((self.unit() * n as f64) as usize).min(n - 1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Structure {
    None,
    Weir,
    Culvert,
    OpeningBridge,
    FourSectionBridge,
}

/// How the same river is written down. None of these may change the answer.
#[derive(Clone, Copy)]
struct Frame {
    dz: f64,
    dx: f64,
    dstation: f64,
    metric: bool,
    mirror: bool,
    reverse_order: bool,
    /// Stations counted the other way, so the same water runs against them.
    backwards: bool,
}

const PLAIN: Frame =
    Frame { dz: 0.0, dx: 0.0, dstation: 0.0, metric: false, mirror: false, reverse_order: false, backwards: false };

impl Frame {
    fn len(&self, v: f64) -> f64 {
        if self.metric { v * FT } else { v }
    }
    fn z(&self, v: f64) -> f64 {
        self.len(v + self.dz)
    }
    fn x(&self, v: f64) -> f64 {
        self.len(if self.mirror { WIDTH - v } else { v } + self.dx)
    }
    fn sta(&self, v: f64) -> f64 {
        self.len(if self.backwards { -v } else { v } + self.dstation)
    }
    fn flow(&self, v: f64) -> f64 {
        let v = if self.backwards { -v } else { v };
        if self.metric { v * FT.powi(3) } else { v }
    }
    fn weir(&self, v: f64) -> f64 {
        if self.metric { v * FT.sqrt() } else { v }
    }
}

/// Lateral coordinate every section is mirrored about.
const WIDTH: f64 = 1000.0;

#[derive(Clone)]
struct Case {
    inputs: SteadyInputs,
    structure: Structure,
    features: Vec<&'static str>,
}

fn build(seed: u64, f: Frame) -> Case {
    let mut r = Rng(seed);
    let mut features = Vec::new();
    let bottom = r.log_range(3.0, 200.0);
    let side = r.range(0.0, 3.0);
    let depth = r.range(4.0, 20.0);
    let n_channel = r.range(0.02, 0.06);
    let n_bank = r.range(0.04, 0.15);
    let overbank = r.chance(0.7);
    let (bank_l, bank_r) = (r.range(10.0, 250.0), r.range(10.0, 250.0));
    let slope = r.log_range(1e-5, 0.03);
    let sections = 2 + r.pick(9);
    let spacing = r.log_range(30.0, 2000.0);
    let irregular = r.range(0.0, 0.3);
    let a_full = bottom * depth + side * depth * depth;
    let flow = a_full * r.log_range(0.02, 12.0) * if overbank { 1.5 } else { 1.0 };

    let structure = match r.pick(8) {
        0 | 1 | 2 => Structure::None,
        3 => Structure::Weir,
        4 | 5 => Structure::Culvert,
        6 => Structure::OpeningBridge,
        _ => Structure::FourSectionBridge,
    };
    let at = r.pick(sections - 1);
    let ineffective = r.chance(0.3);
    let blocked = r.chance(0.2);
    let levees = r.chance(0.2);
    let lengths = r.chance(0.3);
    if ineffective { features.push("ineffective"); }
    if blocked { features.push("blocked"); }
    if levees { features.push("levees"); }
    if lengths { features.push("lengths"); }
    if overbank { features.push("overbanks"); }

    let mut cross_sections = Vec::new();
    let (mut lev_ls, mut lev_le, mut lev_rs, mut lev_re) = (vec![], vec![], vec![], vec![]);
    let (mut len_l, mut len_r) = (vec![], vec![]);
    let mut stations = Vec::new();
    let mut beds = Vec::new();
    let mut station = 0.0;
    let mut bed = 100.0;
    let mut face = (bottom, depth);
    // Built from downstream to upstream, listed upstream first.
    for i in 0..sections {
        if i > 0 {
            let dx = if structure != Structure::None && i - 1 == at {
                r.range(40.0, 150.0)
            } else {
                spacing * r.range(0.5, 1.5)
            };
            station += dx;
            bed += dx * slope * r.range(1.0 - irregular * 3.0, 1.0 + irregular * 3.0);
        }
        stations.push(station);
        beds.push(bed);
        let mut w = bottom * r.range(1.0 - irregular, 1.0 + irregular);
        let mut d = depth * r.range(1.0 - 0.5 * irregular, 1.0 + 0.5 * irregular);
        // The two faces of a bridge are alike.
        if matches!(structure, Structure::OpeningBridge | Structure::FourSectionBridge) && i == at + 1 {
            (w, d) = face;
        }
        face = (w, d);
        let mid = 0.5 * WIDTH + r.range(-5.0, 5.0);
        let toe = (mid - 0.5 * w, mid + 0.5 * w);
        let top = (toe.0 - side * d, toe.1 + side * d);
        let mut pts: Vec<(f64, f64, bool)> = Vec::new();
        if overbank {
            pts.push((top.0 - bank_l, bed + d + 10.0, true));
            pts.push((top.0 - bank_l + 2.0, bed + d + r.range(0.3, 3.0), true));
            pts.push((top.0 - 0.4 * bank_l, bed + d + r.range(0.0, 2.0), true));
        }
        pts.push((top.0, bed + d, false));
        pts.push((toe.0, bed, false));
        pts.push((toe.1, bed + r.range(0.0, 0.5), false));
        pts.push((top.1, bed + d * r.range(0.8, 1.1), false));
        if overbank {
            pts.push((top.1 + 0.5 * bank_r, bed + d + r.range(0.0, 2.0), true));
            pts.push((top.1 + bank_r - 2.0, bed + d + r.range(0.3, 3.0), true));
            pts.push((top.1 + bank_r, bed + d + 10.0, true));
        }
        let mut zones = vec![(f64::NEG_INFINITY, n_bank), (top.0, n_channel), (top.1, n_bank)];
        if !overbank {
            zones = vec![(f64::NEG_INFINITY, n_channel)];
        }
        let ineff_at = (top.0 - bank_l * 0.3, top.1 + bank_r * 0.3, bed + d + r.range(0.5, 4.0));
        let levee_at = (top.0 - bank_l * 0.2, top.1 + bank_r * 0.2, bed + d + r.range(1.0, 5.0));
        let block_at = (top.0 - bank_l * 0.5, top.0 - bank_l * 0.25, bed + d + r.range(1.0, 6.0));

        // Manning's n applies from its station to the next one on the right.
        let n_rows: Vec<(f64, f64)> = if f.mirror {
            let mut rows: Vec<(f64, f64)> = Vec::new();
            for k in (0..zones.len()).rev() {
                let start = zones.get(k + 1).map_or(f64::INFINITY, |z| z.0);
                rows.push((start, zones[k].1));
            }
            rows
        } else {
            zones
        };
        let first_x = if f.mirror { pts.last().unwrap().0 } else { pts[0].0 };
        let n_stations =
            n_rows.iter().map(|z| f.x(if z.0.is_finite() { z.0 } else { first_x })).collect();
        let n_values = n_rows.iter().map(|z| z.1).collect();
        if f.mirror {
            pts.reverse();
        }
        let ineffective_flow_areas = (ineffective && overbank).then(|| {
            let (l, rt) = if f.mirror { (ineff_at.1, ineff_at.0) } else { (ineff_at.0, ineff_at.1) };
            IneffectiveFlowAreas::from_block_pairs(
                &[f.x(l)], &[f.z(ineff_at.2)], &[f.x(rt)], &[f.z(ineff_at.2)],
            )
        }).flatten();
        let blocked_obstructions = (blocked && overbank).then(|| {
            let (a, b) = if f.mirror { (block_at.1, block_at.0) } else { (block_at.0, block_at.1) };
            vec![BlockedObstruction {
                stations: vec![f.x(a), f.x(b)],
                elevations: vec![f.z(block_at.2); 2],
            }]
        });
        let (ll, lr) = if f.mirror { (levee_at.1, levee_at.0) } else { (levee_at.0, levee_at.1) };
        lev_ls.push(f.x(ll));
        lev_le.push(f.z(levee_at.2));
        lev_rs.push(f.x(lr));
        lev_re.push(f.z(levee_at.2));
        let (a, b) = (r.range(0.7, 1.5), r.range(0.7, 1.5));
        len_l.push(if f.mirror { b } else { a });
        len_r.push(if f.mirror { a } else { b });

        cross_sections.push(CrossSection {
            station: f.sta(station),
            x: pts.iter().map(|p| f.x(p.0)).collect(),
            y: pts.iter().map(|p| f.z(p.1)).collect(),
            n_stations,
            n_values,
            unit_system: if f.metric { UnitSystem::Metric } else { UnitSystem::USCustomary },
            is_overbank: overbank.then(|| pts.iter().map(|p| p.2).collect()),
            ineffective_flow_areas,
            blocked_obstructions,
            ..Default::default()
        });
    }
    for i in 0..sections {
        let reach = if i == 0 { 0.0 } else { stations[i] - stations[i - 1] };
        len_l[i] = f.len(len_l[i] * reach);
        len_r[i] = f.len(len_r[i] * reach);
    }
    let reorder = |v: &mut Vec<f64>| if !f.reverse_order { v.reverse() };
    if !f.reverse_order {
        cross_sections.reverse();
    }
    for v in [&mut lev_ls, &mut lev_le, &mut lev_rs, &mut lev_re, &mut len_l, &mut len_r] {
        reorder(v);
    }

    let mut inputs = SteadyInputs::default();
    inputs.cross_sections = cross_sections;
    inputs.flow_rate = f.flow(flow);
    inputs.max_spacing = r.chance(0.5).then(|| f.len(r.range(50.0, 500.0)));
    inputs.downstream_wsel = Some(f.z(beds[0] + depth * r.range(0.2, 1.3)));
    inputs.downstream_bc_type = Some(0);
    if r.chance(0.5) {
        inputs.downstream_bc_type = Some(2);
        inputs.downstream_bc_slope = Some(slope.max(1e-4));
    }
    inputs.regime = match r.pick(6) {
        0 => 1,
        1 | 2 => 2,
        _ => 0,
    };
    if inputs.regime > 0 {
        inputs.upstream_bc_type = Some(2);
        inputs.upstream_bc_slope = Some(slope.max(1e-4));
    }
    if f.backwards {
        std::mem::swap(&mut inputs.downstream_wsel, &mut inputs.upstream_wsel);
        std::mem::swap(&mut inputs.downstream_bc_type, &mut inputs.upstream_bc_type);
        std::mem::swap(&mut inputs.downstream_bc_slope, &mut inputs.upstream_bc_slope);
    }
    if levees && overbank {
        inputs.levee_left_stations = Some(lev_ls);
        inputs.levee_left_elevations = Some(lev_le);
        inputs.levee_right_stations = Some(lev_rs);
        inputs.levee_right_elevations = Some(lev_re);
    }
    if lengths && !f.backwards {
        inputs.reach_lengths_left = Some(len_l);
        inputs.reach_lengths_right = Some(len_r);
    }
    let centre = 0.5 * (stations[at] + stations[at + 1]);
    let (z_dn, z_up) = (beds[at], beds[at + 1]);
    let gap = stations[at + 1] - stations[at];
    match structure {
        Structure::None => {}
        Structure::Weir => {
            inputs.inline_structure_stations = Some(vec![f.sta(centre)]);
            inputs.inline_structure_lengths = Some(vec![f.len(gap * 0.3)]);
            inputs.inline_structure_crest_elevs = Some(vec![f.z(z_up.max(z_dn) + depth * r.range(0.1, 0.8))]);
            inputs.inline_structure_weir_coeffs = Some(vec![f.weir(r.range(2.5, 3.3))]);
            inputs.inline_structure_weir_lengths = Some(vec![f.len(bottom * r.range(0.6, 1.4))]);
            // Gates get their own numbers, so that the other cases stay as they are.
            let mut g = Rng(seed ^ 0x6A7E);
            if g.chance(0.5) {
                inputs.inline_structure_weir_shapes = Some(vec![g.pick(3) as i32]);
                inputs.inline_structure_design_heads = Some(vec![f.len(depth * g.range(0.1, 0.6))]);
                let groups = 1 + g.pick(2);
                inputs.inline_structure_gates = Some(vec![(0..groups)
                    .map(|_| {
                        let radial = g.chance(0.4);
                        GateGroup {
                            gate_type: if radial { 1 } else if g.chance(0.2) { 2 } else { 0 },
                            width: f.len(bottom * g.range(0.05, 0.3)),
                            invert: f.z(z_up.max(z_dn) + depth * g.range(0.0, 0.1)),
                            opening: f.len(depth * g.range(0.0, 0.6)),
                            count: g.pick(4) as i32,
                            discharge_coeff: if radial { 0.8 } else { 0.6 },
                            trunnion_height: if radial { f.len(depth) } else { 0.0 },
                            weir_coeff: Some(f.weir(g.range(2.6, 3.9))),
                            weir_shape: g.pick(3) as i32,
                            design_head: f.len(depth * 0.4),
                            ..Default::default()
                        }
                    })
                    .collect()]);
            }
        }
        Structure::Culvert => {
            let shape = r.pick(7) as i32;
            let span = r.range(2.0, 12.0);
            let rise = if shape == 0 { span } else { span * r.range(0.4, 0.9) };
            inputs.culvert_stations = Some(vec![f.sta(centre)]);
            inputs.culvert_shape_types = Some(vec![shape]);
            inputs.culvert_spans = Some(vec![f.len(span)]);
            inputs.culvert_rises = Some(vec![f.len(rise)]);
            inputs.culvert_roughness_ns = Some(vec![r.range(0.011, 0.03)]);
            inputs.culvert_lengths = Some(vec![f.len(gap * r.range(0.5, 0.95))]);
            inputs.culvert_entrance_loss_coeffs = Some(vec![r.range(0.2, 0.9)]);
            inputs.culvert_exit_loss_coeffs = Some(vec![1.0]);
            let barrels = 1 + r.pick(4);
            inputs.culvert_barrels = Some(vec![barrels as i32]);
            let overtops = r.chance(0.7);
            if !overtops {
                // Nowhere else for the water to go, so keep the barrels within reason.
                let most = barrels as f64 * span * rise * 15.0;
                inputs.flow_rate = f.flow(flow.min(most));
            }
            if overtops {
                inputs.culvert_crest_elevs = Some(vec![f.z(z_up.max(z_dn) + rise + r.range(1.0, 8.0))]);
                inputs.culvert_weir_coeffs = Some(vec![f.weir(2.6)]);
                inputs.culvert_weir_lengths = Some(vec![f.len(r.range(20.0, 300.0))]);
            }
        }
        Structure::OpeningBridge | Structure::FourSectionBridge => {
            let low = z_up.max(z_dn) + depth * r.range(0.5, 1.2);
            let high = low + r.range(1.5, 6.0);
            inputs.bridge_stations = Some(vec![f.sta(centre)]);
            inputs.bridge_low_chords = Some(vec![f.z(low)]);
            inputs.bridge_high_chords = Some(vec![f.z(high)]);
            inputs.bridge_lengths = Some(vec![f.len(gap * r.range(0.3, 0.8))]);
            inputs.bridge_weir_coeffs = Some(vec![f.weir(2.6)]);
            inputs.bridge_orifice_coeffs = Some(vec![0.8]);
            let piers = r.pick(4);
            let width = r.range(1.0, 4.0).min(0.1 * bottom);
            inputs.bridge_num_piers = Some(vec![piers as i32]);
            inputs.bridge_pier_widths = Some(vec![f.len(width)]);
            inputs.bridge_pier_shapes = Some(vec![r.pick(4) as i32]);
            let four = structure == Structure::FourSectionBridge;
            if four {
                inputs.bridge_computation_methods = Some(vec![1]);
                let mut at: Vec<f64> = (0..piers)
                    .map(|p| f.x(0.5 * WIDTH + bottom * ((p as f64 + 1.0) / (piers as f64 + 1.0) - 0.5)))
                    .collect();
                at.sort_by(f64::total_cmp);
                inputs.bridge_pier_stations = Some(vec![at]);
            }
            let methods: &[i32] = if four { &[0, 1, 2, 5, 6, 7] } else { &[0, 1, 2, 3] };
            inputs.bridge_low_flow_methods = Some(vec![methods[r.pick(methods.len())]]);
            inputs.bridge_high_flow_methods = Some(vec![r.pick(2) as i32]);
        }
    }
    if seed >= EXTRAS_FROM {
        let mut add = |name| features.push(name);
        if r.chance(0.3) {
            add("flows");
            let mut q: Vec<f64> = Vec::new();
            let mut now = inputs.flow_rate;
            for i in (0..sections).rev() {
                // Tributaries come in away from the structure.
                if i + 1 < sections && i != at {
                    now *= r.range(1.0, 1.3);
                }
                q.push(now);
            }
            if f.reverse_order {
                q.reverse();
            }
            inputs.flow_rates = Some(q);
        }
        match structure {
            Structure::Culvert => {
                let span = inputs.culvert_spans.as_ref().unwrap()[0];
                let rise = inputs.culvert_rises.as_ref().unwrap()[0];
                if r.chance(0.3) {
                    add("silted");
                    inputs.culvert_depth_blockeds = Some(vec![rise * r.range(0.05, 0.4)]);
                }
                if r.chance(0.3) {
                    add("bottom n");
                    inputs.culvert_roughness_n_bottoms = Some(vec![r.range(0.02, 0.05)]);
                    inputs.culvert_depth_bottom_ns = Some(vec![rise * r.range(0.05, 0.5)]);
                }
                if r.chance(0.3) {
                    add("skew");
                    inputs.culvert_skew_angles = Some(vec![r.range(0.0, 45.0)]);
                }
                if r.chance(0.4) {
                    add("inverts");
                    inputs.culvert_z_ups = Some(vec![f.z(z_up + r.range(0.0, 2.0))]);
                    inputs.culvert_z_downs = Some(vec![f.z(z_dn + r.range(-1.0, 1.0))]);
                    if f.backwards {
                        // The upstream end is the one at the higher station.
                        std::mem::swap(&mut inputs.culvert_z_ups, &mut inputs.culvert_z_downs);
                    }
                }
                if r.chance(0.3) {
                    add("inlet type");
                    inputs.culvert_inlet_types = Some(vec![r.pick(4) as i32]);
                }
                if r.chance(0.3) {
                    add("two culverts");
                    let twice = |v: &mut Option<Vec<f64>>| if let Some(v) = v { v.push(v[0]) };
                    for v in [
                        &mut inputs.culvert_stations, &mut inputs.culvert_roughness_ns, &mut inputs.culvert_lengths,
                        &mut inputs.culvert_entrance_loss_coeffs, &mut inputs.culvert_exit_loss_coeffs,
                        &mut inputs.culvert_crest_elevs, &mut inputs.culvert_weir_coeffs, &mut inputs.culvert_weir_lengths,
                        &mut inputs.culvert_depth_blockeds, &mut inputs.culvert_roughness_n_bottoms,
                        &mut inputs.culvert_depth_bottom_ns, &mut inputs.culvert_skew_angles,
                        &mut inputs.culvert_z_ups, &mut inputs.culvert_z_downs,
                    ] {
                        twice(v);
                    }
                    inputs.culvert_spans = Some(vec![span, span * r.range(0.6, 1.0)]);
                    inputs.culvert_rises = Some(vec![rise, rise * r.range(0.6, 1.0)]);
                    inputs.culvert_shape_types = Some(vec![r.pick(2) as i32; 2]);
                    inputs.culvert_barrels.as_mut().unwrap().push(1);
                    if let Some(t) = &mut inputs.culvert_inlet_types {
                        t.push(0);
                    }
                }
            }
            Structure::OpeningBridge | Structure::FourSectionBridge => {
                let low = z_up.max(z_dn) + depth * r.range(0.6, 1.2);
                let thick = r.range(1.5, 5.0);
                if r.chance(0.6) {
                    add("deck");
                    // A deck that rises to the middle, or a road that dips on both sides.
                    let camber = r.range(-2.0, 3.0);
                    inputs.bridge_deck_stations = Some(vec![[0.0, 0.5 * WIDTH, WIDTH].map(|x| f.x(if f.mirror { WIDTH - x } else { x })).to_vec()]);
                    let profile = |z: f64| vec![vec![f.z(z), f.z(z + camber), f.z(z)]];
                    inputs.bridge_deck_low_elevations = Some(profile(low));
                    inputs.bridge_deck_high_elevations = Some(profile(low + thick));
                    inputs.bridge_low_chords = Some(vec![f.z(low)]);
                    inputs.bridge_high_chords = Some(vec![f.z(low + thick)]);
                }
                if r.chance(0.3) {
                    add("skew");
                    inputs.bridge_skew_angles = Some(vec![r.range(0.0, 30.0)]);
                }
            }
            _ => {}
        }
    }
    Case { inputs, structure, features }
}

/// Seeds from here on also vary the details of structures and the flow along the river.
const EXTRAS_FROM: u64 = 1_000_000;

fn run(inputs: &SteadyInputs) -> Result<SteadyResult, String> {
    catch_unwind(AssertUnwindSafe(|| solve_steady(inputs))).map_err(|e| {
        e.downcast_ref::<String>()
            .cloned()
            .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default()
    })
}

/// Largest difference in level between two solutions of the same river, in feet.
fn level_gap(a: &SteadyResult, fa: Frame, b: &SteadyResult, fb: Frame) -> f64 {
    let level = |v: f64, f: Frame| if f.metric { v / FT } else { v } - f.dz;
    let n = a.wsel.len();
    (0..n)
        .map(|i| {
            let j = if fa.reverse_order != fb.reverse_order { n - 1 - i } else { i };
            (level(a.wsel[i], fa) - level(b.wsel[j], fb)).abs()
        })
        .fold(0.0, f64::max)
}

#[test]
fn random_reaches_obey_physics() {
    let env = |name: &str, default: u64| {
        std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
    };
    let (cases, first) = (env("ROBUSTNESS_CASES", 80), env("ROBUSTNESS_SEED", 1));
    let report = env("ROBUSTNESS_REPORT", 0) == 1;
    std::panic::set_hook(Box::new(|_| {}));
    let mut failures: BTreeMap<String, Vec<(u64, f64, String)>> = BTreeMap::new();

    // Half of a default run has the extras.
    let extras = if cases > 1 && first < EXTRAS_FROM { EXTRAS_FROM..EXTRAS_FROM + cases } else { 0..0 };
    for seed in (first..first + cases).chain(extras) {
        let case = build(seed, PLAIN);
        let detail = format!("{:?}", case.features);
        let mut fail = |kind: &str, size: f64, note: String| {
            failures
                .entry(format!("{kind} [{:?}, regime {}]", case.structure, case.inputs.regime))
                .or_default()
                .push((seed, size, format!("{note} {detail}")));
        };
        let started = std::time::Instant::now();
        let base = match run(&case.inputs) {
            Ok(result) => result,
            Err(e) => {
                fail("crash", 1.0, e);
                continue;
            }
        };
        let took = started.elapsed().as_secs_f64();
        if took > 2.0 {
            fail("slow", took, String::new());
        }
        let n = base.wsel.len();
        if report && cases == 1 {
            println!("{:?} {:?} {:?}", case.structure, case.features, base.warnings);
            for i in 0..n {
                let xs = &case.inputs.cross_sections[i];
                let bed = xs.y.iter().copied().fold(f64::INFINITY, f64::min);
                println!(
                    "{:9.1} bed {bed:8.3} depth {:7.3} crit {:7.3} v {:7.3} fr {:6.3} top {:7.1} left {:7.2} right {:7.2}",
                    xs.station, base.wsel[i] - bed, base.critical_wsel[i] - bed, base.velocity[i],
                    base.froude[i], base.top_width[i], xs.y[0] - bed, xs.y[xs.y.len() - 1] - bed,
                );
            }
        }
        if report && cases == 1 && case.inputs.bridge_stations.is_some() {
            let b = &case.inputs;
            println!("bridge at {:?} low {:?} high {:?} len {:?} piers {:?} x {:?} low method {:?} high method {:?} Q {}",
                b.bridge_stations, b.bridge_low_chords, b.bridge_high_chords, b.bridge_lengths, b.bridge_num_piers,
                b.bridge_pier_widths, b.bridge_low_flow_methods, b.bridge_high_flow_methods, b.flow_rate);
            println!("  {:?} road {:?}", base.bridge_flow_types, base.bridge_q_weirs);
            for (name, f) in [("datum", Frame { dz: -300.0, ..PLAIN }), ("mirror", Frame { mirror: true, ..PLAIN })] {
                println!("  {name} {:.3?}", run(&build(seed, f).inputs).unwrap().wsel);
            }
            for (name, dq, dw) in [("more flow", 1.001, 0.0), ("higher tailwater", 1.0, 0.5)] {
                let mut i = case.inputs.clone();
                i.flow_rate *= dq;
                i.downstream_wsel = i.downstream_wsel.map(|w| w + dw);
                let r = run(&i).unwrap();
                println!("  {name} {:.3?} {:?}", r.wsel, r.bridge_flow_types);
            }
        }
        if report && cases == 1 && case.structure == Structure::Culvert {
            for backwards in [false, true] {
                let i = build(seed, Frame { backwards, ..PLAIN }).inputs;
                for regime in 0..3 {
                    let mut i = i.clone();
                    i.regime = regime;
                    println!("{regime} {:.3?}", run(&i).unwrap().wsel);
                }
                let r = run(&i).unwrap();
                println!("shape {:?} span {:?} rise {:?} barrels {:?} len {:?} crest {:?} Ke {:?} n {:?} Lw {:?} Q {}", i.culvert_shape_types, i.culvert_spans,
                    i.culvert_rises, i.culvert_barrels, i.culvert_lengths, i.culvert_crest_elevs, i.culvert_entrance_loss_coeffs, i.culvert_roughness_ns, i.culvert_weir_lengths, i.flow_rate);
                println!("  {:?} inlet {:?} outlet {:?} barrels {:?} road {:?} depth {:?}", r.culvert_control_types, r.culvert_wsel_inlet,
                    r.culvert_wsel_outlet, r.culvert_q_barrels, r.culvert_q_weirs, r.culvert_barrel_depths);
            }
        }
        let fields = [&base.wsel, &base.critical_wsel, &base.velocity, &base.area, &base.froude,
            &base.top_width, &base.eg_slope];
        if let Some(v) = fields.iter().find_map(|v| v.iter().find(|x| !x.is_finite())) {
            fail("not finite", 1.0, format!("{v}"));
            continue;
        }
        for i in 0..n {
            let bed = case.inputs.cross_sections[i].y.iter().copied().fold(f64::INFINITY, f64::min);
            if base.wsel[i] <= bed {
                fail("dry", bed - base.wsel[i], format!("section {i}"));
            }
            if case.inputs.regime == 0 && base.wsel[i] < base.critical_wsel[i] - 0.01 {
                fail("below critical", base.critical_wsel[i] - base.wsel[i], format!("section {i}"));
            }
        }
        // Total energy with alpha = 1 understates the velocity head, so allow for that.
        let head = |i: usize| base.wsel[i] + base.velocity[i].powi(2) / (2.0 * G_FT);
        for i in 0..n - 1 {
            let slack = 0.02 + 0.6 * (base.velocity[i].powi(2) + base.velocity[i + 1].powi(2)) / (2.0 * G_FT)
                * if case.features.contains(&"overbanks") { 1.0 } else { 0.0 };
            if head(i) < head(i + 1) - slack && !base.warnings.iter().any(|w| w.contains("critical")) {
                fail("energy rises downstream", head(i + 1) - head(i), format!("section {i} of {n}"));
            }
        }

        // Where a section has two critical depths, rounding can pick the other one.
        let at_critical = |r: &SteadyResult| r.warnings.iter().any(|w| w.contains("critical"));

        // A level right at the top of a levee can be found with and without the land behind it.
        let at_levee = [&case.inputs.levee_left_elevations, &case.inputs.levee_right_elevations]
            .into_iter()
            .flatten()
            .any(|tops| tops.iter().zip(&base.wsel).any(|(top, w)| (top - w).abs() < 1e-6));

        // The same river written down differently.
        let frames = [
            ("datum", Frame { dz: -300.0, ..PLAIN }),
            ("lateral origin", Frame { dx: -700.0, ..PLAIN }),
            ("station origin", Frame { dstation: 5000.0, ..PLAIN }),
            ("units", Frame { metric: true, ..PLAIN }),
            ("mirror", Frame { mirror: true, ..PLAIN }),
            ("section order", Frame { reverse_order: true, ..PLAIN }),
            ("flow against stations", Frame { backwards: true, ..PLAIN }),
        ];
        for (name, frame) in frames {
            if frame.backwards && case.features.contains(&"lengths") {
                continue;
            }
            match run(&build(seed, frame).inputs) {
                Ok(other) => {
                    let gap = level_gap(&base, PLAIN, &other, frame);
                    let switched = gap < 2.0 && (at_levee || at_critical(&base) && at_critical(&other));
                    if !(gap < 0.02) && !switched {
                        fail(&format!("changes with {name}"), gap, format!("{:?}", base.warnings.len()));
                    }
                }
                Err(e) => fail(&format!("crash with {name}"), 1.0, e),
            }
        }

        // A little more flow or tailwater must not make a jump, nor lower the profile.
        let mut more = case.inputs.clone();
        more.flow_rate *= 1.001;
        if let Ok(other) = run(&more) {
            let gap = level_gap(&base, PLAIN, &other, PLAIN);
            // Culvert and bridge flow can change type here, which HEC-RAS also shows as a small step.
            let step = if case.structure == Structure::None { 0.3 } else { 1.0 };
            if gap > step && !at_critical(&other) {
                fail("jump for 0.1% more flow", gap, String::new());
            }
        }
        if case.inputs.downstream_bc_type == Some(0) {
            // On a coarse grid the averaged friction slope alone can turn this round.
            let mut fine = case.inputs.clone();
            fine.max_spacing = Some(15.0);
            let Ok(base) = run(&fine) else { continue };
            let mut higher = fine.clone();
            higher.downstream_wsel = higher.downstream_wsel.map(|w| w + 0.5);
            if let Ok(other) = run(&higher) {
                let drop = (0..n).map(|i| base.wsel[i] - other.wsel[i]).fold(0.0, f64::max);
                if drop > 0.1 {
                    fail("higher tailwater lowers level", drop, String::new());
                }
            }
        }
    }
    let _ = std::panic::take_hook();

    if report {
        for (kind, list) in &mut failures {
            list.sort_by(|a, b| b.1.total_cmp(&a.1));
            println!("{:5}  {kind}", list.len());
            for (seed, size, note) in list.iter().take(4) {
                println!("         seed {seed}: {size:.3} {}", note.chars().take(170).collect::<String>());
            }
        }
        return;
    }
    let summary: Vec<String> = failures
        .iter()
        .map(|(kind, list)| format!("{kind}: {} cases, first seed {}", list.len(), list[0].0))
        .collect();
    assert!(summary.is_empty(), "{}", summary.join("\n"));
}
