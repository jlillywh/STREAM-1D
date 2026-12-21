//! Weirs and gates along the side of a river, and the flow they take from it.
//!
//! As the HEC-RAS split flow optimization: the profile is solved, the flow over the side is
//! computed from its levels and taken out of the river, until both agree.

use crate::solvers::gates::{Crest, GateGroup};
use crate::solvers::junction::{has_junction, own_flow, solve_steady_junction, Node};
use crate::solvers::steady::{solve_steady_single_reach, SteadyInputs, SteadyResult};
use crate::utils::{UnitSystem, CFS_TO_CMS, FT_TO_M};

/// A weir, gates or both along the side of a river. Lengths are in the units of the sections.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct LateralStructure {
    /// Station of the cross section just upstream of the structure.
    pub upstream_station: f64,
    /// Distance from that section to the start of the structure.
    pub distance: f64,
    /// Reach lengths along which the structure lies: 0 = left overbank, 1 = channel,
    /// 2 = right overbank.
    pub side: i32,
    /// Crest as positions (upstream to downstream, any origin) and elevations. Without gates it is
    /// required; a structure with gates can leave it empty.
    pub weir_stations: Vec<f64>,
    pub weir_elevations: Vec<f64>,
    /// Default 2.0 (US units) or 1.1 (metric).
    pub weir_coeff: Option<f64>,
    /// 0 = broad-crested, 1 = ogee, 2 = sharp-crested.
    pub weir_shape: i32,
    /// Ogee crest: the head for which `weir_coeff` holds.
    pub design_head: f64,
    /// Use the energy level of the river instead of its water level.
    pub use_energy: bool,
    /// Gates at their `station` along the crest.
    pub gates: Vec<GateGroup>,
    /// Water level on the other side, such as that of a storage area. None = it falls freely.
    /// Water flows into the river where this is higher than the river.
    pub tailwater: Option<f64>,
}

impl Default for LateralStructure {
    fn default() -> Self {
        Self {
            upstream_station: 0.0,
            distance: 0.0,
            side: 1,
            weir_stations: Vec::new(),
            weir_elevations: Vec::new(),
            weir_coeff: None,
            weir_shape: 0,
            design_head: 0.0,
            use_energy: false,
            gates: Vec::new(),
            tailwater: None,
        }
    }
}

impl LateralStructure {
    /// Length along the river.
    pub(crate) fn length(&self) -> f64 {
        match (self.weir_stations.first(), self.weir_stations.last()) {
            (Some(a), Some(b)) => b - a,
            _ => self.gates.iter().map(|g| g.station).fold(0.0, f64::max),
        }
    }
}

/// Flow out of the river through one lateral structure; negative where water enters.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct LateralFlow {
    pub q_weir: f64,
    pub q_gates: f64,
    /// Flow between every two sections that the structure passes, from upstream to downstream.
    pub q_segments: Vec<f64>,
    /// Water level of the river at both ends.
    pub wsel_upstream: f64,
    pub wsel_downstream: f64,
}

/// Distance of every section from the upstream end along one side, as (section, distance) from
/// upstream to downstream.
pub(crate) fn distances(inputs: &SteadyInputs, side: i32) -> Vec<(usize, f64)> {
    let sections = &inputs.cross_sections;
    let mut order: Vec<usize> = (0..sections.len()).collect();
    order.sort_by(|&a, &b| sections[b].station.total_cmp(&sections[a].station));
    let lengths = match side {
        0 => &inputs.reach_lengths_left,
        2 => &inputs.reach_lengths_right,
        _ => &None,
    };
    let mut at = 0.0;
    let mut out = Vec::with_capacity(order.len());
    for (k, &i) in order.iter().enumerate() {
        out.push((i, at));
        if let Some(&next) = order.get(k + 1) {
            let given = lengths.as_ref().and_then(|v| v.get(i)).copied().filter(|&l| l > 0.0);
            at += given.unwrap_or(sections[i].station - sections[next].station);
        }
    }
    out
}

/// Flow (cfs) over a straight piece of crest of `length`, with the crest, the river level and the
/// other side's level at both ends, in feet. Positive out of the river.
fn piece_flow(coeff: f64, crest: Crest, length: f64, z: [f64; 2], river: [f64; 2], outside: f64) -> f64 {
    // Where the levels cross, the flow turns.
    let (a, b) = (river[0] - outside, river[1] - outside);
    if a * b < 0.0 {
        let t = a / (a - b);
        let zm = z[0] + t * (z[1] - z[0]);
        return piece_flow(coeff, crest, t * length, [z[0], zm], [river[0], outside], outside)
            + piece_flow(coeff, crest, (1.0 - t) * length, [zm, z[1]], [outside, river[1]], outside);
    }
    if a + b < 0.0 {
        return -one_way(coeff, crest, length, z, [outside; 2], river);
    }
    one_way(coeff, crest, length, z, river, [outside; 2])
}

/// Flow (cfs) over a straight piece of crest under HEC-RAS UNET's segment-averaged submergence
/// convention: flow direction follows `0.5 * (river[0] + river[1]) - outside` and submergence is
/// evaluated from the wetted-midpoint headwater/tailwater ratio across the segment.
fn piece_flow_unsteady(
    coeff: f64,
    crest: Crest,
    length: f64,
    z: [f64; 2],
    river: [f64; 2],
    outside: f64,
) -> f64 {
    let river_avg = 0.5 * (river[0] + river[1]);
    if river_avg < outside {
        -one_way_segment_submergence(coeff, crest, length, z, [outside; 2], river)
    } else {
        one_way_segment_submergence(coeff, crest, length, z, river, [outside; 2])
    }
}

/// Flow from `high` to `low` over a straight piece of crest.
fn one_way(coeff: f64, crest: Crest, length: f64, z: [f64; 2], high: [f64; 2], low: [f64; 2]) -> f64 {
    let mix = |v: [f64; 2], t: f64| v[0] + t * (v[1] - v[0]);
    let head = |t: f64| mix(high, t) - mix(z, t);
    let (h0, h1) = (head(0.0), head(1.0));
    if h0.max(h1) <= 0.0 {
        return 0.0;
    }
    // Dry ends are cut off.
    let cut = |dry: f64, wet: f64| if dry < 0.0 { dry / (dry - wet) } else { 0.0 };
    let (start, end) = (cut(h0, h1), 1.0 - cut(h1, h0));
    let drowned = low[0].max(low[1]) > z[0].min(z[1]);
    let parts = if drowned || crest.shape == 1 { 8 } else { 1 };
    let mut q = 0.0;
    for k in 0..parts {
        let at = |k: usize| start + (end - start) * k as f64 / parts as f64;
        let (t0, t1) = (at(k), at(k + 1));
        let (h0, h1) = (head(t0).max(0.0), head(t1).max(0.0));
        let power = if (h1 - h0).abs() > 1e-6 {
            0.4 * (h1.powf(2.5) - h0.powf(2.5)) / (h1 - h0)
        } else {
            (0.5 * (h0 + h1)).powf(1.5)
        };
        let t = 0.5 * (t0 + t1);
        let mean = 0.5 * (h0 + h1);
        let submergence = if mean > 1e-9 { (mix(low, t) - mix(z, t)) / mean } else { 0.0 };
        q += coeff * (t1 - t0) * length * power * crest.factor(mean, submergence);
    }
    q
}

/// Flow from `high` to `low` over a straight piece of crest with a single wetted-midpoint
/// submergence ratio (matching HEC-RAS UNET lateral-weir submergence).
fn one_way_segment_submergence(
    coeff: f64,
    crest: Crest,
    length: f64,
    z: [f64; 2],
    high: [f64; 2],
    low: [f64; 2],
) -> f64 {
    let mix = |v: [f64; 2], t: f64| v[0] + t * (v[1] - v[0]);
    let head = |t: f64| mix(high, t) - mix(z, t);
    let (h0, h1) = (head(0.0), head(1.0));
    if h0.max(h1) <= 0.0 {
        return 0.0;
    }
    let cut = |dry: f64, wet: f64| if dry < 0.0 { dry / (dry - wet) } else { 0.0 };
    let (start, end) = (cut(h0, h1), 1.0 - cut(h1, h0));
    let parts = if crest.shape == 1 { 8 } else { 1 };
    let t_mid = 0.5 * (start + end);
    let h_mid = head(t_mid).max(0.0);
    let submergence = if h_mid > 1e-9 {
        ((mix(low, t_mid) - mix(z, t_mid)) / h_mid).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut q = 0.0;
    for k in 0..parts {
        let at = |k: usize| start + (end - start) * k as f64 / parts as f64;
        let (t0, t1) = (at(k), at(k + 1));
        let (ha, hb) = (head(t0).max(0.0), head(t1).max(0.0));
        let power = if (hb - ha).abs() > 1e-6 {
            0.4 * (hb.powf(2.5) - ha.powf(2.5)) / (hb - ha)
        } else {
            (0.5 * (ha + hb)).powf(1.5)
        };
        let mean = 0.5 * (ha + hb);
        q += coeff * (t1 - t0) * length * power * crest.factor(mean, submergence);
    }
    q
}

/// The part of a lateral structure between two neighbouring cross sections.
pub(crate) struct Segment {
    coeff: f64,
    crest: Crest,
    /// Straight pieces of crest: position of both ends (0 to 1 between the sections), length (ft)
    /// and elevations (ft).
    pieces: Vec<([f64; 2], f64, [f64; 2])>,
    /// Gates and their position, in US units.
    gates: Vec<(f64, GateGroup)>,
}

impl Segment {
    /// Weir and gate flow (cfs) out of the river. `level` and `driving` are the water level and
    /// the level that drives the flow at both sections, `outside` is the level beyond (ft).
    pub(crate) fn flow(&self, level: [f64; 2], driving: [f64; 2], outside: f64) -> (f64, f64) {
        self.flow_with(level, driving, outside, piece_flow)
    }

    /// Same as `flow`, using HEC-RAS UNET's segment-averaged submergence convention for unsteady
    /// lateral exchange with storage areas.
    pub(crate) fn unsteady_flow(&self, level: [f64; 2], driving: [f64; 2], outside: f64) -> (f64, f64) {
        self.flow_with(level, driving, outside, piece_flow_unsteady)
    }

    fn flow_with(
        &self,
        level: [f64; 2],
        driving: [f64; 2],
        outside: f64,
        weir_fn: fn(f64, Crest, f64, [f64; 2], [f64; 2], f64) -> f64,
    ) -> (f64, f64) {
        let mix = |v: [f64; 2], t: f64| v[0] + t * (v[1] - v[0]);
        let weir = self
            .pieces
            .iter()
            .map(|(t, length, z)| {
                let river = [mix(driving, t[0]), mix(driving, t[1])];
                weir_fn(self.coeff, self.crest, *length, *z, river, outside)
            })
            .sum();
        let gates = self
            .gates
            .iter()
            .map(|(t, gate)| {
                let (river, energy) = (mix(level, *t), mix(driving, *t));
                if outside > energy {
                    -gate.flow(outside, outside, river)
                } else {
                    gate.flow(energy, river.max(outside), outside)
                }
            })
            .sum();
        (weir, gates)
    }
}

/// A lateral structure cut at the cross sections it passes.
pub(crate) struct Placed {
    /// The sections (as in the inputs) from the one above its start to the one below its end.
    pub sections: Vec<usize>,
    /// One per gap between them.
    pub segments: Vec<Segment>,
    /// Gap and position in it of the start and the end.
    ends: [(usize, f64); 2],
}

pub(crate) fn place(inputs: &SteadyInputs, s: &LateralStructure) -> Placed {
    let metric = inputs.cross_sections.first().is_some_and(|xs| xs.unit_system == UnitSystem::Metric);
    let foot = if metric { FT_TO_M } else { 1.0 };
    let line = distances(inputs, s.side);
    let first = line
        .iter()
        .position(|(i, _)| (inputs.cross_sections[*i].station - s.upstream_station).abs() < 1e-4)
        .unwrap_or(0);
    let start = line[first].1 + s.distance;
    let end = start + s.length();
    let last = line.iter().position(|(_, d)| *d >= end - 1e-6 * end.abs().max(1.0)).unwrap_or(line.len() - 1);
    let last = last.max((first + 1).min(line.len() - 1));
    let reach = &line[first..=last];

    let gap = |d: f64| (1..reach.len()).find(|&k| d <= reach[k].1).unwrap_or(reach.len() - 1) - 1;
    let within = |k: usize, d: f64| {
        let (a, b) = (reach[k].1, reach[k + 1].1);
        if b > a { ((d - a) / (b - a)).clamp(0.0, 1.0) } else { 0.0 }
    };
    let coeff = s.weir_coeff.unwrap_or(if metric { 1.1 } else { 2.0 }) / if metric { FT_TO_M.sqrt() } else { 1.0 };
    let crest = Crest { shape: s.weir_shape, design_head: s.design_head / foot };
    let mut segments: Vec<Segment> =
        (1..reach.len()).map(|_| Segment { coeff, crest, pieces: Vec::new(), gates: Vec::new() }).collect();
    let origin = s.weir_stations.first().copied().unwrap_or(0.0);
    for (x, z) in s.weir_stations.windows(2).zip(s.weir_elevations.windows(2)) {
        let (a, b) = (start + x[0] - origin, start + x[1] - origin);
        if b - a < 1e-9 {
            continue;
        }
        let mut cuts = vec![a];
        cuts.extend(reach.iter().map(|(_, d)| *d).filter(|d| (a + 1e-9..b - 1e-9).contains(d)));
        cuts.push(b);
        let top = |d: f64| (z[0] + (d - a) / (b - a) * (z[1] - z[0])) / foot;
        for c in cuts.windows(2) {
            let k = gap(0.5 * (c[0] + c[1]));
            let ends = [within(k, c[0]), within(k, c[1])];
            segments[k].pieces.push((ends, (c[1] - c[0]) / foot, [top(c[0]), top(c[1])]));
        }
    }
    for gate in &s.gates {
        let at = start + gate.station - origin;
        let k = gap(at);
        segments[k].gates.push((within(k, at), gate.in_feet(metric)));
    }
    Placed {
        sections: reach.iter().map(|(i, _)| *i).collect(),
        segments,
        ends: [start, end].map(|d| (gap(d), within(gap(d), d))),
    }
}

/// Flow through all lateral structures of one reach for the levels of a solved profile.
fn lateral_flows(inputs: &SteadyInputs, result: &SteadyResult, flows: &[f64]) -> Vec<(LateralFlow, Vec<(usize, f64)>)> {
    let metric = inputs.cross_sections.first().is_some_and(|xs| xs.unit_system == UnitSystem::Metric);
    let (foot, cfs) = if metric { (FT_TO_M, CFS_TO_CMS) } else { (1.0, 1.0) };
    let mut out = Vec::new();
    for s in inputs.lateral_structures.iter().flatten() {
        let placed = place(inputs, s);
        let level: Vec<f64> = placed.sections.iter().map(|&i| result.wsel[i] / foot).collect();
        let driving: Vec<f64> = if s.use_energy {
            let to_m = if metric { 1.0 } else { FT_TO_M };
            placed
                .sections
                .iter()
                .map(|&i| Node::new(inputs, i, flows[i]).energy(result.wsel[i] * to_m) / FT_TO_M)
                .collect()
        } else {
            level.clone()
        };
        let outside = s.tailwater.map_or(-1e9, |t| t / foot);
        let found: Vec<(f64, f64)> = placed
            .segments
            .iter()
            .enumerate()
            .map(|(k, g)| g.flow([level[k], level[k + 1]], [driving[k], driving[k + 1]], outside))
            .collect();
        let q_segments: Vec<f64> = found.iter().map(|(w, g)| (w + g) * cfs).collect();
        let [from, to] = placed.ends.map(|(k, t)| (level[k] + t * (level[k + 1] - level[k])) * foot);
        // The first section below each piece is the first one without its flow.
        let losses = q_segments.iter().enumerate().map(|(k, q)| (placed.sections[k + 1], *q)).collect();
        out.push((
            LateralFlow {
                q_weir: found.iter().map(|f| f.0).sum::<f64>() * cfs,
                q_gates: found.iter().map(|f| f.1).sum::<f64>() * cfs,
                q_segments,
                wsel_upstream: from,
                wsel_downstream: to,
            },
            losses,
        ));
    }
    out
}

pub(crate) fn has_lateral(inputs: &SteadyInputs) -> bool {
    inputs.lateral_structures.as_ref().is_some_and(|s| !s.is_empty())
        || inputs.tributaries.iter().flatten().any(|t| has_lateral(&t.reach))
}

/// Flow at every section of a river, with everything that joins it.
pub(crate) fn section_flows(inputs: &SteadyInputs) -> Vec<f64> {
    let sections = &inputs.cross_sections;
    let mut flows: Vec<f64> = (0..sections.len()).map(|i| own_flow(inputs, i)).collect();
    let mut join = |station: f64, q: f64| {
        for (flow, xs) in flows.iter_mut().zip(sections) {
            if xs.station <= station + 1e-4 {
                *flow += q;
            }
        }
    };
    for t in inputs.tributaries.iter().flatten() {
        join(t.junction_station, crate::solvers::junction::outflow(&t.reach));
    }
    if let (Some(q), Some(at)) = (inputs.tributary_flow_rate, inputs.junction_main_station) {
        if inputs.tributary_cross_sections.as_ref().is_some_and(|xs| !xs.is_empty()) {
            join(at, q);
        }
    }
    flows
}

/// Takes `losses` (one value per section, reach after reach) out of the rivers. Every section keeps
/// at least a hundredth of its flow.
fn without_losses(inputs: &SteadyInputs, losses: &mut std::slice::Iter<f64>, capped: &mut bool) -> SteadyInputs {
    let mut out = SteadyInputs { lateral_structures: None, ..inputs.clone() };
    for t in out.tributaries.iter_mut().flatten() {
        *t.reach = without_losses(&t.reach, losses, capped);
    }
    let own: Vec<f64> = losses.by_ref().take(inputs.cross_sections.len()).copied().collect();
    if own.iter().all(|&q| q == 0.0) {
        return out;
    }
    let before = section_flows(inputs);
    let joined = section_flows(&out);
    out.flow_rates = Some(
        (0..own.len())
            .map(|i| {
                let least = 0.01 * before[i];
                let total = joined[i] - own[i];
                *capped |= total < least;
                own_flow(inputs, i) - own[i] + (least - total).max(0.0)
            })
            .collect(),
    );
    out
}

/// Lateral flows of all reaches, and the loss at every section in the order of `without_losses`.
fn evaluate(inputs: &SteadyInputs, solved: &SteadyInputs, result: &mut SteadyResult, losses: &mut Vec<f64>) {
    for ((t, s), r) in inputs
        .tributaries
        .iter()
        .flatten()
        .zip(solved.tributaries.iter().flatten())
        .zip(result.tributaries.iter_mut().flatten())
    {
        evaluate(&t.reach, &s.reach, r, losses);
    }
    let sections = &inputs.cross_sections;
    let flows = section_flows(solved);
    let mut own = vec![0.0; sections.len()];
    if inputs.lateral_structures.is_some() {
        let found = lateral_flows(inputs, result, &flows);
        for (_, parts) in &found {
            for &(from, q) in parts {
                for (loss, xs) in own.iter_mut().zip(sections) {
                    if xs.station <= sections[from].station {
                        *loss += q;
                    }
                }
            }
        }
        result.lateral_structures = Some(found.into_iter().map(|(flow, _)| flow).collect());
        result.section_flow_rates = Some(flows);
    }
    losses.extend(own);
}

fn solve_rivers(inputs: &SteadyInputs) -> SteadyResult {
    if has_junction(inputs) { solve_steady_junction(inputs) } else { solve_steady_single_reach(inputs) }
}

/// Solves rivers with lateral structures.
pub(crate) fn solve_with_lateral_structures(inputs: &SteadyInputs) -> SteadyResult {
    const ITERATIONS: usize = 60;
    let take = inputs.lateral_flow_removed.unwrap_or(true);
    let scale = section_flows(inputs).iter().copied().fold(1e-9, f64::max);
    let run = |taken: &[f64]| {
        let mut capped = false;
        let rivers = without_losses(inputs, &mut taken.iter(), &mut capped);
        let mut result = solve_rivers(&rivers);
        let mut losses = Vec::new();
        evaluate(inputs, &rivers, &mut result, &mut losses);
        (result, losses, capped)
    };
    let sections = {
        fn count(i: &SteadyInputs) -> usize {
            i.cross_sections.len() + i.tributaries.iter().flatten().map(|t| count(&t.reach)).sum::<usize>()
        }
        count(inputs)
    };
    let mut taken = vec![0.0; sections];
    let (mut result, mut losses, mut capped) = run(&taken);
    if !take {
        return result;
    }
    // Aitken relaxation: less flow in the river lowers it, which lowers the flow over the side.
    let size = |v: &[f64]| v.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    let mut relax = 0.5;
    let mut miss: Vec<f64> = losses.iter().zip(&taken).map(|(a, b)| a - b).collect();
    let mut best = (size(&miss), result.clone(), capped);
    let mut best_at = (taken.clone(), miss.clone());
    for step in 0..3 * ITERATIONS {
        if size(&miss) <= 1e-5 * scale {
            break;
        }
        // Small steps of a fixed size where the quick way does not settle.
        let slow = step >= ITERATIONS;
        if step == ITERATIONS {
            (taken, miss) = best_at.clone();
        }
        if slow {
            relax = if step < 2 * ITERATIONS { 0.1 } else { 0.03 };
        }
        for (t, m) in taken.iter_mut().zip(&miss) {
            *t += relax * m;
        }
        (result, losses, capped) = run(&taken);
        let next: Vec<f64> = losses.iter().zip(&taken).map(|(a, b)| a - b).collect();
        let (mut top, mut bottom) = (0.0, 0.0);
        for (n, m) in next.iter().zip(&miss) {
            top += m * (n - m);
            bottom += (n - m) * (n - m);
        }
        if bottom > 0.0 {
            relax = (-relax * top / bottom).clamp(0.02, 1.0);
        }
        miss = next;
        if size(&miss) < best.0 {
            best = (size(&miss), result.clone(), capped);
            best_at = (taken.clone(), miss.clone());
        }
    }
    let (off, mut result, capped) = best;
    if capped {
        result.warnings.push(
            "The lateral structures can take more than the whole river; 1% of its flow was kept in it.".to_string(),
        );
    } else if off > 0.005 * scale {
        result.warnings.push(format!(
            "The flow over the lateral structures did not settle; it is off by up to {off:.2}."
        ));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sloping_water_over_a_sloping_crest_is_integrated() {
        let broad = Crest::default();
        let exact = piece_flow(2.0, broad, 100.0, [10.0, 9.0], [10.5, 10.0], -1e9);
        let steps = 20_000;
        let sum: f64 = (0..steps)
            .map(|i| {
                let t = (i as f64 + 0.5) / steps as f64;
                2.0 * (100.0 / steps as f64) * (0.5 + 0.5 * t).powf(1.5)
            })
            .sum();
        assert!((exact / sum - 1.0).abs() < 1e-6, "{exact} {sum}");
        // Half of this crest is dry.
        let half = piece_flow(2.0, broad, 100.0, [10.0, 10.0], [9.0, 11.0], -1e9);
        assert!((half - 2.0 * 50.0 * 0.4).abs() < 1e-9, "{half}");
    }

    #[test]
    fn flow_turns_where_the_other_side_is_higher() {
        let broad = Crest::default();
        let out = piece_flow(2.0, broad, 100.0, [10.0; 2], [12.0; 2], 11.0);
        let back = piece_flow(2.0, broad, 100.0, [10.0; 2], [11.0; 2], 12.0);
        assert!(out > 0.0 && (out + back).abs() < 1e-9);
        let both = piece_flow(2.0, broad, 100.0, [10.0; 2], [11.0, 13.0], 12.0);
        let halves = piece_flow(2.0, broad, 50.0, [10.0; 2], [11.0, 12.0], 12.0)
            + piece_flow(2.0, broad, 50.0, [10.0; 2], [12.0, 13.0], 12.0);
        assert!((both - halves).abs() < 1e-9 && both > 0.0 && both < out, "{both} {halves}");
    }
}
