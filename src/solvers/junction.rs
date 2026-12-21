//! Rivers with tributaries: steady, subcritical reaches that meet at junctions.

use crate::geometry::processor::{flow_area_for_row, geometry_row_at_elevation};
use crate::geometry::{CrossSection, GeometryTable};
use crate::solvers::bridge::four_section::{section_force, ReachSection};
use crate::solvers::steady::{
    solve_critical_depth, solve_steady, solve_steady_single_reach, SteadyInputs, SteadyResult, Tributary,
};
use crate::utils::{UnitSystem, CFS_TO_CMS, FT_TO_M, G_METRIC};

const STATION_TOL: f64 = 1e-4;

/// Junction methods, as in `SteadyInputs::junction_method`.
const ENERGY: i32 = 1;
const MOMENTUM: i32 = 2;

pub fn has_tributary_junction(inputs: &SteadyInputs) -> bool {
    inputs.tributary_cross_sections.as_ref().is_some_and(|xs| !xs.is_empty())
        && inputs.tributary_flow_rate.is_some()
        && inputs.junction_main_station.is_some()
}

pub(crate) fn has_junction(inputs: &SteadyInputs) -> bool {
    has_tributary_junction(inputs) || inputs.tributaries.as_ref().is_some_and(|t| !t.is_empty())
}

/// The reach of `inputs` alone.
pub(crate) fn without_junctions(inputs: &SteadyInputs) -> SteadyInputs {
    SteadyInputs {
        tributaries: None,
        tributary_cross_sections: None,
        tributary_flow_rate: None,
        junction_main_station: None,
        junction_method: None,
        junction_tributary_length: None,
        junction_tributary_angle: None,
        junction_main_angle: None,
        ..inputs.clone()
    }
}

/// The reach given by the single `tributary_*` inputs, which has no structures of its own.
fn single_tributary(inputs: &SteadyInputs) -> Tributary {
    let reach = SteadyInputs {
        cross_sections: inputs.tributary_cross_sections.clone().unwrap_or_default(),
        flow_rate: inputs.tributary_flow_rate.unwrap_or(0.0),
        flow_rates: None,
        levee_left_stations: None,
        levee_left_elevations: None,
        levee_right_stations: None,
        levee_right_elevations: None,
        reach_lengths_left: None,
        reach_lengths_right: None,
        upstream_wsel: None,
        upstream_bc_type: None,
        culvert_stations: None,
        bridge_stations: None,
        inline_structure_stations: None,
        ..without_junctions(inputs)
    };
    Tributary {
        reach: Box::new(reach),
        junction_station: inputs.junction_main_station.unwrap_or(0.0),
        junction_method: inputs.junction_method.unwrap_or(0),
        junction_length: inputs.junction_tributary_length.unwrap_or(0.0),
        angle: inputs.junction_tributary_angle.unwrap_or(0.0),
        main_angle: inputs.junction_main_angle.unwrap_or(0.0),
    }
}

pub(crate) fn own_flow(inputs: &SteadyInputs, i: usize) -> f64 {
    inputs.flow_rates.as_ref().and_then(|q| q.get(i)).copied().unwrap_or(inputs.flow_rate)
}

pub(crate) fn lowest_section(sections: &[CrossSection]) -> usize {
    (0..sections.len()).min_by(|&a, &b| sections[a].station.total_cmp(&sections[b].station)).unwrap_or(0)
}

/// Flow that leaves a reach at its mouth, with everything that joins it.
pub(crate) fn outflow(reach: &SteadyInputs) -> f64 {
    let own = own_flow(reach, lowest_section(&reach.cross_sections));
    let joined: f64 = reach.tributaries.iter().flatten().map(|t| outflow(&t.reach)).sum();
    let single = if has_tributary_junction(reach) { reach.tributary_flow_rate.unwrap_or(0.0) } else { 0.0 };
    own + joined + single
}

/// Sections `keep` of `inputs`, with the values that belong to them.
pub(crate) fn part(inputs: &SteadyInputs, keep: &[usize], extra_flow: f64) -> SteadyInputs {
    let pick = |v: &Option<Vec<f64>>| {
        v.as_ref().map(|v| keep.iter().map(|&i| v.get(i).copied().unwrap_or(0.0)).collect())
    };
    SteadyInputs {
        cross_sections: keep.iter().map(|&i| inputs.cross_sections[i].clone()).collect(),
        flow_rate: inputs.flow_rate + extra_flow,
        flow_rates: Some(keep.iter().map(|&i| own_flow(inputs, i) + extra_flow).collect()),
        levee_left_stations: pick(&inputs.levee_left_stations),
        levee_left_elevations: pick(&inputs.levee_left_elevations),
        levee_right_stations: pick(&inputs.levee_right_stations),
        levee_right_elevations: pick(&inputs.levee_right_elevations),
        reach_lengths_left: pick(&inputs.reach_lengths_left),
        reach_lengths_right: pick(&inputs.reach_lengths_right),
        regime: 0,
        ..without_junctions(inputs)
    }
}

fn set_mouth_level(reach: &mut SteadyInputs, level: f64) {
    reach.regime = 0;
    reach.downstream_wsel = Some(level);
    reach.downstream_bc_type = Some(0);
}

/// Section `i` of a reach in metric units, with its levees and flow.
pub(crate) struct Node {
    xs: CrossSection,
    table: GeometryTable,
    bed: f64,
    critical: f64,
    q: f64,
}

impl Node {
    pub(crate) fn new(inputs: &SteadyInputs, i: usize, flow: f64) -> Self {
        let us = inputs.cross_sections[i].unit_system == UnitSystem::USCustomary;
        let (length, rate) = if us { (FT_TO_M, CFS_TO_CMS) } else { (1.0, 1.0) };
        let levee = |stations: &Option<Vec<f64>>, tops: &Option<Vec<f64>>| {
            let at = |v: &Option<Vec<f64>>| v.as_ref().and_then(|v| v.get(i)).copied().unwrap_or(0.0);
            let (station, top) = (at(stations), at(tops));
            (station != 0.0 || top != 0.0).then(|| (station * length, (top != 0.0).then_some(top * length)))
        };
        let xs = inputs.cross_sections[i].to_metric();
        let table = xs.generate_lookup_table_with_levees(
            inputs.num_slices.unwrap_or(100).max(2),
            levee(&inputs.levee_left_stations, &inputs.levee_left_elevations),
            levee(&inputs.levee_right_stations, &inputs.levee_right_elevations),
        );
        let bed = xs.y.iter().copied().fold(f64::INFINITY, f64::min);
        let q = flow * rate;
        let critical = bed + solve_critical_depth(&xs, &table, q);
        Self { xs, table, bed, critical, q }
    }

    /// Main-channel active area (equals total active area when flow is in-bank).
    fn channel_area(&self, level: f64) -> f64 {
        let row = geometry_row_at_elevation(&self.table, Some(&self.xs), level, None, None);
        row.active_channel_area
    }

    /// Mean bed elevation used by HEC-RAS 7.0.2 `J_M_3` in the junction weight term (`W_x`):
    /// `level - A_ch / T_tot` (main-channel active area divided by total wetted top width).
    /// Equals `level - A_tot / T_tot` when in-bank; verified to ±0.1–1.5 ft³ across 30
    /// overbank/flat-shelf/rectangle/trapezoid sensitivity runs in HEC-RAS 7.0.2.
    fn mean_bed(&self, level: f64) -> f64 {
        let row = geometry_row_at_elevation(&self.table, Some(&self.xs), level, None, None);
        if row.top_width > 0.0 {
            level - row.active_channel_area / row.top_width
        } else {
            self.bed
        }
    }

    /// Energy level at a water level, both metric.
    pub(crate) fn energy(&self, level: f64) -> f64 {
        let row = geometry_row_at_elevation(&self.table, Some(&self.xs), level, None, None);
        let area = flow_area_for_row(&row);
        if area < 1e-6 { level } else { level + row.alpha * (self.q / area).powi(2) / (2.0 * G_METRIC) }
    }

    /// Subcritical water level >= `lower` (metric) whose energy equals `target`.
    fn level_for_energy(&self, target: f64, lower: f64) -> f64 {
        let (mut low, mut high) = (lower.max(self.critical), target);
        if high <= low {
            return low;
        }
        for _ in 0..50 {
            let mid = 0.5 * (low + high);
            if self.energy(mid) >= target { high = mid } else { low = mid }
        }
        0.5 * (low + high)
    }

    fn section(&self) -> ReachSection<'_> {
        ReachSection { table: &self.table, xs: &self.xs }
    }
}

/// The water levels (metric) in all reaches above a junction at which the forces along the
/// direction of the flow below it balance (HEC-RAS 7.0.2 momentum method).
/// `above` holds each reach's last section, its angle in degrees and its distance (m).
/// `None` when the flow below cannot hold the water above critical depth.
fn momentum_levels(below: &Node, level: f64, above: &[(Node, f64, f64)]) -> Option<Vec<f64>> {
    momentum_levels_with_options(below, level, above, true, true)
}

fn momentum_levels_with_options(
    below: &Node,
    level: f64,
    above: &[(Node, f64, f64)],
    add_weight: bool,
    add_friction: bool,
) -> Option<Vec<f64>> {
    let down = section_force(&below.section(), level)?;
    let down_bed = below.mean_bed(level);
    let down_ch_area = below.channel_area(level);
    let down_eg = below.energy(level);
    let force = |f: &crate::solvers::bridge::four_section::SectionForce, q: f64| {
        f.beta * q * q / (G_METRIC * f.area) + f.moment
    };
    let down_force = force(&down, below.q);
    let start = above.iter().map(|(node, ..)| node.critical).fold(f64::NEG_INFINITY, f64::max);

    let solve_common = |use_weight: bool| -> Option<f64> {
        // Force from above minus the force below.
        let excess = |w: f64| -> Option<f64> {
            let mut sum = -down_force;
            for (node, angle, length) in above {
                let up = section_force(&node.section(), w)?;
                let along = angle.to_radians().cos();
                let share = if below.q.abs() > 0.0 { node.q / below.q } else { 0.0 };
                // HEC-RAS 7.0.2 weights the upstream half-segment area by 0.25 (not 0.50 as
                // printed in the manual) in both W_x and F_f; F_f uses total flow area while
                // W_x uses main-channel area (verified on w_tr_inb, w_inb_ang60, w_inb_up1,
                // w_inb_tr1, w_inb_eqQ, f_Lu160..f_Lt400_eqQ, and 30 E02 overbank probes).
                let vol_friction = length * (0.25 * up.area * along + 0.5 * down.area * share);
                let vol_weight = length * (0.25 * node.channel_area(w) * along + 0.5 * down_ch_area * share);
                // HEC-RAS 7.0.2 always uses ((Q_i + Q_3) / (0.5 * K_i + K_3))^2 in momentum
                // junctions regardless of the plan's friction slope method; verified on
                // fsm2_nup, fsm3_nup, n_up_05, n_up_10, n_dn_05 and f_Lu400_eqQ.
                let friction = if add_friction {
                    ((node.q + below.q) / (0.5 * up.conveyance + down.conveyance)).powi(2)
                } else {
                    0.0
                };
                let slope = if use_weight && *length > 0.0 {
                    (node.mean_bed(w) - down_bed) / length
                } else {
                    0.0
                };
                sum += force(&up, node.q) * along + slope * vol_weight - friction * vol_friction;
            }
            Some(sum)
        };
        const STEP: f64 = 0.02;
        let mut low = start;
        if excess(low)? >= 0.0 {
            return None;
        }
        for _ in 0..5000 {
            let mut high = low + STEP;
            if excess(high)? >= 0.0 {
                for _ in 0..50 {
                    let mid = 0.5 * (low + high);
                    if excess(mid)? >= 0.0 { high = mid } else { low = mid }
                }
                return Some(0.5 * (low + high));
            }
            low = high;
        }
        None
    };

    // HEC-RAS 7.0.2 drops W_x if adding weight would make any branch drop below downstream energy
    // (EG_i < EG_3; verified at theta = 30, 35, 40 deg vs retained at 42 deg in w_ang42), and
    // clamps any branch still below EG_3 to EG_i = EG_3 (verified at theta = 0, 15 deg). If no
    // subcritical root exists above critical depth with weight included (revQ, revQb), return None
    // so the caller falls back to the energy method rather than silently dropping W_x.
    let common = if add_weight {
        match solve_common(true) {
            Some(w) if above.iter().all(|(node, ..)| node.energy(w) >= down_eg) => Some(w),
            Some(w) => solve_common(false).or(Some(w)),
            None => None,
        }
    } else {
        solve_common(false)
    }?;

    let levels = above
        .iter()
        .map(|(node, ..)| {
            if node.energy(common) < down_eg {
                node.level_for_energy(down_eg, common)
            } else {
                common
            }
        })
        .collect();
    Some(levels)
}

/// A river and everything that joins it, solved from its mouth upstream.
///
/// `flow_rate` and `flow_rates` are the river's own flow; below every junction the outflow of the
/// reaches that join there is added.
pub fn solve_steady_junction(inputs: &SteadyInputs) -> SteadyResult {
    let mut tributaries: Vec<Tributary> = Vec::new();
    let single = has_tributary_junction(inputs);
    if single {
        tributaries.push(single_tributary(inputs));
    }
    tributaries.extend(inputs.tributaries.iter().flatten().cloned());

    let mut solved: Vec<Option<SteadyResult>> = vec![None; tributaries.len()];
    let refs: Vec<(usize, &Tributary)> = tributaries.iter().enumerate().collect();
    let mut result = solve_river(inputs, &refs, &mut solved);
    let mut solved: Vec<SteadyResult> = solved.into_iter().flatten().collect();
    for (i, reach) in solved.iter().enumerate() {
        let name = if solved.len() > 1 { format!("Tributary {}", i + 1) } else { "Tributary".to_string() };
        result.warnings.extend(reach.warnings.iter().map(|w| format!("{name}: {w}")));
    }
    if inputs.regime != 0 {
        result.warnings.push("Rivers with tributaries are solved as subcritical flow.".to_string());
    }
    if single {
        let first = solved.remove(0);
        result.tributary_wsel = Some(first.wsel);
        result.tributary_velocity = Some(first.velocity);
        result.tributary_froude = Some(first.froude);
    }
    if inputs.tributaries.is_some() {
        result.tributaries = Some(solved);
    }
    result
}

/// Solves the river up to its lowest junction, then each reach above that junction.
fn solve_river(
    inputs: &SteadyInputs,
    tributaries: &[(usize, &Tributary)],
    solved: &mut [Option<SteadyResult>],
) -> SteadyResult {
    let Some(at) = tributaries.iter().map(|(_, t)| t.junction_station).min_by(f64::total_cmp) else {
        return solve_steady_single_reach(&SteadyInputs { regime: 0, ..without_junctions(inputs) });
    };
    let sections = &inputs.cross_sections;
    let junction = (0..sections.len())
        .min_by(|&a, &b| (sections[a].station - at).abs().total_cmp(&(sections[b].station - at).abs()))
        .expect("a river has cross sections");
    let (here, above): (Vec<_>, Vec<_>) =
        tributaries.iter().copied().partition(|(_, t)| t.junction_station <= at + STATION_TOL);
    let joining: f64 = here.iter().map(|(_, t)| outflow(&t.reach)).sum();
    let from_above: f64 = above.iter().map(|(_, t)| outflow(&t.reach)).sum();

    let is_below = |i: &usize| sections[*i].station <= at + STATION_TOL;
    let (below, mut upper): (Vec<usize>, Vec<usize>) = (0..sections.len()).partition(is_below);
    let mut down_inputs = part(inputs, &below, joining + from_above);
    (down_inputs.upstream_wsel, down_inputs.upstream_bc_type) = (None, None);
    let down = solve_steady_single_reach(&down_inputs);
    let junction_below = below.iter().position(|&i| i == junction).expect("the junction section is below");
    let level = down.wsel[junction_below];
    let below_flow = own_flow(inputs, junction) + joining + from_above;

    let (mut method, main_angle) = (here[0].1.junction_method, here[0].1.main_angle);
    let mut warnings = Vec::new();
    let mut upper_level = level;
    let mut trib_levels = vec![level; here.len()];
    if method == MOMENTUM {
        let scale = if sections[junction].unit_system == UnitSystem::USCustomary { FT_TO_M } else { 1.0 };
        let mut nodes: Vec<(Node, f64, f64)> = here
            .iter()
            .map(|(_, t)| {
                let mouth = lowest_section(&t.reach.cross_sections);
                (Node::new(&t.reach, mouth, outflow(&t.reach)), t.angle, t.junction_length.max(0.0) * scale)
            })
            .collect();
        let has_upper = if let Some(&last) = upper.iter().min_by(|&&a, &&b| sections[a].station.total_cmp(&sections[b].station)) {
            let length = (sections[last].station - sections[junction].station) * scale;
            nodes.push((Node::new(inputs, last, own_flow(inputs, last) + from_above), main_angle, length));
            true
        } else {
            false
        };
        match momentum_levels(&Node::new(inputs, junction, below_flow), level * scale, &nodes) {
            Some(levels) => {
                for (dst, &w) in trib_levels.iter_mut().zip(&levels) {
                    *dst = w / scale;
                }
                if has_upper {
                    upper_level = levels[here.len()] / scale;
                }
            }
            None => {
                // HEC-RAS 7.0.2 falls back to the energy method when the momentum equation has no
                // subcritical balance above critical depth (verified on chk_revQ and chk_revQb).
                method = ENERGY;
                warnings.push(format!(
                    "Momentum could not be balanced at the junction at station {at:.2}; the energy method was used."
                ));
            }
        }
    }

    // The energy method starts every upper reach at the junction section with the combined flow,
    // so the step across the junction has losses. With one level it starts there with its own flow.
    if method != MOMENTUM {
        upper.push(junction);
    }
    let up = (!upper.is_empty()).then(|| {
        let mut up_inputs = part(inputs, &upper, 0.0);
        if method == ENERGY {
            if let Some(last) = up_inputs.flow_rates.as_mut().and_then(|q| q.last_mut()) {
                *last += joining;
            }
        }
        set_mouth_level(&mut up_inputs, upper_level);
        solve_river(&up_inputs, &above, solved)
    });

    for ((slot, tributary), &trib_level) in here.iter().zip(&trib_levels) {
        let mut reach = (*tributary.reach).clone();
        let own_sections = reach.cross_sections.len();
        if method == ENERGY {
            add_junction_section(&mut reach, inputs, junction, tributary.junction_length, below_flow);
        }
        set_mouth_level(&mut reach, if method == MOMENTUM { trib_level } else { level });
        let mut result = solve_steady(&reach);
        for values in section_values(&mut result) {
            values.truncate(own_sections);
        }
        solved[*slot] = Some(result);
    }

    let mut result = merge(inputs, &below, down, &upper, up, at);
    result.warnings.extend(warnings);
    result
}

/// Puts the junction section, with the flow below the junction, at the mouth of `reach`.
fn add_junction_section(reach: &mut SteadyInputs, main: &SteadyInputs, junction: usize, length: f64, flow: f64) {
    let n = reach.cross_sections.len();
    let mouth = lowest_section(&reach.cross_sections);
    let mut section = main.cross_sections[junction].clone();
    section.station = reach.cross_sections[mouth].station - length.max(0.01);
    // What joins the reach itself is added later.
    let joined = outflow(reach) - own_flow(reach, mouth);
    let mut flows: Vec<f64> = (0..n).map(|i| own_flow(reach, i)).collect();
    flows.push(flow - joined);
    reach.flow_rates = Some(flows);
    for (own, from) in [
        (&mut reach.levee_left_stations, &main.levee_left_stations),
        (&mut reach.levee_left_elevations, &main.levee_left_elevations),
        (&mut reach.levee_right_stations, &main.levee_right_stations),
        (&mut reach.levee_right_elevations, &main.levee_right_elevations),
    ] {
        let value = from.as_ref().and_then(|v| v.get(junction)).copied().unwrap_or(0.0);
        if own.is_some() || value != 0.0 {
            let values = own.get_or_insert_with(Vec::new);
            values.resize(n, 0.0);
            values.push(value);
        }
    }
    for lengths in [&mut reach.reach_lengths_left, &mut reach.reach_lengths_right].into_iter().flatten() {
        lengths.resize(n, 0.0);
        lengths[mouth] = length.max(0.01);
        lengths.push(0.0);
    }
    reach.cross_sections.push(section);
}

/// The values a result has for every cross section.
fn section_values(r: &mut SteadyResult) -> [&mut Vec<f64>; 7] {
    [
        &mut r.wsel,
        &mut r.critical_wsel,
        &mut r.velocity,
        &mut r.area,
        &mut r.froude,
        &mut r.top_width,
        &mut r.eg_slope,
    ]
}

/// One result for the river from the parts below and above a junction at station `at`.
/// The junction section itself belongs to the part below.
fn merge(
    inputs: &SteadyInputs,
    below: &[usize],
    mut down: SteadyResult,
    upper: &[usize],
    up: Option<SteadyResult>,
    at: f64,
) -> SteadyResult {
    let mut out = down.clone();
    let n = inputs.cross_sections.len();
    for (values, from) in section_values(&mut out).into_iter().zip(section_values(&mut down)) {
        *values = vec![0.0; n];
        for (&i, v) in below.iter().zip(from.iter()) {
            values[i] = *v;
        }
    }
    let Some(mut up) = up else { return out };
    for (values, from) in section_values(&mut out).into_iter().zip(section_values(&mut up)) {
        for (&i, v) in upper.iter().zip(from.iter()).filter(|(i, _)| !below.contains(i)) {
            values[i] = *v;
        }
    }
    out.warnings.extend(up.warnings);

    /// Values per structure, from the part that holds the structure.
    fn pick<T: Clone>(out: &mut Option<Vec<T>>, up: Option<Vec<T>>, stations: &Option<Vec<f64>>, at: f64) {
        let Some(up) = up else { return };
        let values = out.get_or_insert_with(|| up.clone());
        for (i, _) in stations.iter().flatten().enumerate().filter(|(_, &s)| s > at) {
            if let (Some(v), Some(u)) = (values.get_mut(i), up.get(i)) {
                *v = u.clone();
            }
        }
    }
    let (bridges, culverts, weirs) =
        (&inputs.bridge_stations, &inputs.culvert_stations, &inputs.inline_structure_stations);
    pick(&mut out.bridge_flow_types, up.bridge_flow_types, bridges, at);
    pick(&mut out.bridge_q_weirs, up.bridge_q_weirs, bridges, at);
    pick(&mut out.culvert_control_types, up.culvert_control_types, culverts, at);
    pick(&mut out.culvert_wsel_inlet, up.culvert_wsel_inlet, culverts, at);
    pick(&mut out.culvert_wsel_outlet, up.culvert_wsel_outlet, culverts, at);
    pick(&mut out.culvert_q_barrels, up.culvert_q_barrels, culverts, at);
    pick(&mut out.culvert_q_weirs, up.culvert_q_weirs, culverts, at);
    pick(&mut out.culvert_barrel_depths, up.culvert_barrel_depths, culverts, at);
    pick(&mut out.culvert_barrel_velocities, up.culvert_barrel_velocities, culverts, at);
    pick(&mut out.culvert_barrel_froude, up.culvert_barrel_froude, culverts, at);
    pick(&mut out.inline_structure_wsel_inlet, up.inline_structure_wsel_inlet, weirs, at);
    pick(&mut out.inline_structure_wsel_outlet, up.inline_structure_wsel_outlet, weirs, at);
    pick(&mut out.inline_structure_q_weirs, up.inline_structure_q_weirs, weirs, at);
    pick(&mut out.inline_structure_q_gates, up.inline_structure_q_gates, weirs, at);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::UnitSystem;

    fn rect(station: f64, bed: f64, n: f64) -> CrossSection {
        CrossSection {
            station,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![bed + 5.0, bed, bed, bed + 5.0],
            n_stations: vec![0.0],
            n_values: vec![n],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
            ..Default::default()
        }
    }

    #[test]
    fn energy_method_adds_losses_across_the_junction() {
        let mut inputs: SteadyInputs = serde_json::from_value(serde_json::json!({
            "cross_sections": [], "flow_rate": 20.0, "num_slices": 100, "regime": 0,
            "tributary_flow_rate": 10.0, "junction_main_station": 100.0, "downstream_wsel": 2.0,
        }))
        .unwrap();
        inputs.cross_sections = vec![rect(200.0, 0.2, 0.03), rect(100.0, 0.1, 0.03), rect(0.0, 0.0, 0.03)];
        inputs.tributary_cross_sections = Some(vec![rect(100.0, 0.2, 0.03), rect(0.0, 0.1, 0.03)]);
        let level = solve_steady_junction(&inputs);
        inputs.junction_method = Some(1);
        inputs.junction_tributary_length = Some(50.0);
        let energy = solve_steady_junction(&inputs);

        assert_eq!(level.wsel[1], energy.wsel[1]);
        let tributary = energy.tributary_wsel.unwrap();
        assert_eq!(tributary.len(), 2);
        // Slower water upstream stands higher than at the junction.
        assert!(tributary[1] > level.tributary_wsel.unwrap()[1] + 0.01);
        assert!(energy.wsel[0] > level.wsel[0]);
    }

    fn us_rect(station: f64, bed: f64, n: f64) -> CrossSection {
        CrossSection {
            station,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![bed + 5.0, bed, bed, bed + 5.0],
            n_stations: vec![0.0],
            n_values: vec![n],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
            ..Default::default()
        }
    }

    #[test]
    fn junction_flow_rates_follow_sections_and_add_tributary() {
        // Sections deliberately out of station order.
        let inputs = SteadyInputs {
            cross_sections: vec![
                rect(0.0, 0.0, 0.02),
                rect(300.0, 0.3, 0.02),
                rect(100.0, 0.1, 0.02),
                rect(200.0, 0.2, 0.02),
            ],
            flow_rate: 8.0,
            flow_rates: Some(vec![12.0, 6.0, 10.0, 8.0]),
            downstream_wsel: Some(2.0),
            tributary_cross_sections: Some(vec![rect(100.0, 0.3, 0.02), rect(0.0, 0.1, 0.02)]),
            tributary_flow_rate: Some(5.0),
            junction_main_station: Some(100.0),
            ..Default::default()
        };
        let result = solve_steady_junction(&inputs);
        for (i, q) in [17.0, 6.0, 15.0, 8.0].into_iter().enumerate() {
            let got = result.velocity[i] * result.area[i];
            assert!((got - q).abs() < 1e-9, "section {i}: discharge {got}, expected {q}");
        }
    }

    #[test]
    fn test_junction_culvert_control_types() {
        let main = vec![
            us_rect(1000.0, 2.0, 0.02),
            us_rect(500.0, 1.0, 0.02),
            us_rect(100.0, 1.0, 0.02),
            us_rect(0.0, 0.0, 0.02),
        ];
        let trib = vec![us_rect(800.0, 1.5, 0.03), us_rect(400.0, 1.0, 0.03)];

        let inputs = SteadyInputs {
            cross_sections: main,
            flow_rate: 10.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(1.5),
            downstream_bc_type: Some(0),
            tributary_cross_sections: Some(trib),
            tributary_flow_rate: Some(5.0),
            junction_main_station: Some(500.0),
            culvert_stations: Some(vec![50.0]),
            culvert_shape_types: Some(vec![0]),
            culvert_spans: Some(vec![5.0]),
            culvert_rises: Some(vec![5.0]),
            culvert_roughness_ns: Some(vec![0.012]),
            culvert_lengths: Some(vec![100.0]),
            culvert_entrance_loss_coeffs: Some(vec![0.5]),
            culvert_exit_loss_coeffs: Some(vec![1.0]),
            culvert_inlet_types: Some(vec![1]),
            ..Default::default()
        };

        let result = solve_steady_junction(&inputs);
        let controls = result
            .culvert_control_types
            .as_ref()
            .expect("culvert_control_types on junction run");
        assert_eq!(controls.len(), 1);
        // Under HEC-RAS 7.0.2 steep-barrel C_OUTLET, 15 cms in a 5 m steep pipe (low HW/D)
        // is outlet-controlled at critical depth + entrance loss (old HDS-5 Eq. 26: "inlet").
        assert_eq!(controls[0], "outlet");
    }

    #[test]
    fn test_tributary_junction_adds_downstream_flow() {
        // Main: 1000 -> 500 (junction) -> 0, Q_main = 10 cms above junction
        // Trib: 800 -> 600 -> 400 (mouth), Q_trib = 5 cms
        let main = vec![rect(1000.0, 0.2, 0.025), rect(500.0, 0.1, 0.025), rect(0.0, 0.0, 0.025)];
        let trib = vec![rect(800.0, 0.15, 0.030), rect(600.0, 0.12, 0.030), rect(400.0, 0.10, 0.030)];

        let inputs = SteadyInputs {
            cross_sections: main,
            flow_rate: 10.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(1.5),
            downstream_bc_type: Some(0),
            tributary_cross_sections: Some(trib),
            tributary_flow_rate: Some(5.0),
            junction_main_station: Some(500.0),
            ..Default::default()
        };

        let result = solve_steady_junction(&inputs);

        // Junction WSEL shared between main and trib mouth solve
        let j_idx = 1;
        let trib_mouth_idx = 2; // station 400 is downstream end of trib
        assert!(
            (result.wsel[j_idx] - result.tributary_wsel.as_ref().unwrap()[trib_mouth_idx]).abs()
                < 1e-3,
            "Junction WSEL should match tributary mouth WSEL"
        );

        // Downstream of junction should reflect combined discharge (higher velocity than upstream at same depth trend)
        let ds_idx = 2;
        let us_idx = j_idx;
        assert!(
            result.velocity[ds_idx] > result.velocity[us_idx],
            "Downstream main velocity should exceed upstream main velocity with added trib flow"
        );

        for &fr in result.tributary_froude.as_ref().unwrap() {
            assert!(fr < 1.0, "Tributary should remain subcritical, got Fr={fr}");
        }
    }

    /// A river with two sections above, at and below station 100, and `tributaries`.
    fn river(tributaries: Vec<Tributary>) -> SteadyInputs {
        SteadyInputs {
            cross_sections: vec![rect(300.0, 0.3, 0.03), rect(200.0, 0.2, 0.03), rect(100.0, 0.1, 0.03), rect(0.0, 0.0, 0.03)],
            flow_rate: 20.0,
            num_slices: Some(100),
            downstream_wsel: Some(2.5),
            tributaries: Some(tributaries),
            ..Default::default()
        }
    }

    fn tributary(flow_rate: f64, junction_station: f64, junction_method: i32) -> Tributary {
        Tributary {
            reach: Box::new(SteadyInputs {
                cross_sections: vec![rect(100.0, 0.4, 0.03), rect(0.0, 0.3, 0.03)],
                flow_rate,
                num_slices: Some(100),
                ..Default::default()
            }),
            junction_station,
            junction_method,
            junction_length: 50.0,
            ..Default::default()
        }
    }

    #[test]
    fn single_tributary_inputs_equal_one_listed_reach() {
        for method in 0..=2 {
            let listed = solve_steady(&river(vec![tributary(8.0, 100.0, method)]));
            let mut inputs = river(vec![]);
            inputs.tributaries = None;
            inputs.tributary_cross_sections = Some(tributary(8.0, 100.0, 0).reach.cross_sections);
            inputs.tributary_flow_rate = Some(8.0);
            inputs.junction_main_station = Some(100.0);
            inputs.junction_method = Some(method);
            inputs.junction_tributary_length = Some(50.0);
            let single = solve_steady(&inputs);
            assert_eq!(single.wsel, listed.wsel);
            assert_eq!(single.tributary_wsel.unwrap(), listed.tributaries.unwrap()[0].wsel);
        }
    }

    #[test]
    fn flows_add_up_over_two_junctions_and_a_nested_reach() {
        for method in 0..=2 {
            let mut creek = tributary(4.0, 200.0, method);
            creek.reach.cross_sections.insert(0, rect(200.0, 0.5, 0.03));
            creek.reach.tributaries = Some(vec![tributary(3.0, 100.0, method)]);
            let result = solve_steady(&river(vec![creek, tributary(5.0, 100.0, method)]));
            assert!(result.warnings.is_empty(), "{:?}", result.warnings);
            let flow = |r: &SteadyResult, i: usize| r.velocity[i] * r.area[i];
            for (i, q) in [20.0, 27.0, 32.0, 32.0].into_iter().enumerate() {
                assert!((flow(&result, i) - q).abs() < 1e-6, "method {method} section {i}: {}", flow(&result, i));
            }
            let reaches = result.tributaries.as_ref().unwrap();
            for (i, q) in [4.0, 7.0, 7.0].into_iter().enumerate() {
                assert!((flow(&reaches[0], i) - q).abs() < 1e-6);
            }
            assert_eq!(reaches[0].tributaries.as_ref().unwrap()[0].wsel.len(), 2);
            // Momentum balances the width of all channels, so only these two keep the levels close.
            assert!(method == MOMENTUM || (0.0..0.2).contains(&(reaches[1].wsel[1] - result.wsel[2])));
        }
    }

    fn rect_wide(station: f64, bed: f64, width: f64, n: f64) -> CrossSection {
        CrossSection {
            station,
            x: vec![0.0, 0.0, width, width],
            y: vec![bed + 5.0, bed, bed, bed + 5.0],
            n_stations: vec![0.0],
            n_values: vec![n],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
            ..Default::default()
        }
    }

    #[test]
    fn momentum_raises_the_level_more_for_a_tributary_at_an_angle() {
        // Downstream reach is 20 m wide to match the two 10 m upstream channels so both
        // branches remain above downstream energy across all angles.
        let level = |angle: f64| {
            let mut t = tributary(15.0, 100.0, MOMENTUM);
            t.angle = angle;
            let mut inputs = river(vec![t]);
            inputs.cross_sections = vec![
                rect(300.0, 0.3, 0.03),
                rect(200.0, 0.2, 0.03),
                rect_wide(100.0, 0.1, 20.0, 0.03),
                rect_wide(0.0, 0.0, 20.0, 0.03),
            ];
            solve_steady(&inputs).wsel[1]
        };
        assert!(level(90.0) > level(45.0) + 1e-3 && level(45.0) > level(0.0) + 1e-3);
    }

    #[test]
    fn momentum_junction_matches_between_us_and_metric() {
        // Compound cross section with shallow overbanks so total hydraulic depth differs from
        // main-channel depth, testing mean_bed, 0.25/0.50 volume, 0.5*K_i+K_3 friction, and
        // the energy-gain guardrail in both US and Metric units.
        let make_xs = |station: f64, bed: f64, bank: f64, width: f64, us: bool| {
            let s = if us { 1.0 / FT_TO_M } else { 1.0 };
            let ob = 10.0;
            CrossSection {
                station: station * s,
                x: vec![0.0, ob, ob + 2.0, ob + width - 2.0, ob + width, 2.0 * ob + width]
                    .into_iter()
                    .map(|v| v * s)
                    .collect(),
                y: vec![bank + 2.0, bank, bed, bed, bank, bank + 2.0]
                    .into_iter()
                    .map(|v| v * s)
                    .collect(),
                n_stations: vec![0.0, ob * s, (ob + width) * s],
                n_values: vec![0.06, 0.03, 0.06],
                unit_system: if us { UnitSystem::USCustomary } else { UnitSystem::Metric },
                is_overbank: Some(vec![true, false, false, false, false, true]),
                ..Default::default()
            }
        };
        let build = |us: bool, angle: f64| {
            let s = if us { 1.0 / FT_TO_M } else { 1.0 };
            let qs = if us { 1.0 / CFS_TO_CMS } else { 1.0 };
            SteadyInputs {
                cross_sections: vec![
                    make_xs(160.0, 20.5, 23.0, 14.0, us),
                    make_xs(80.0, 20.3, 22.8, 14.0, us),
                    make_xs(40.0, 20.0, 23.0, 20.0, us),
                    make_xs(0.0, 19.9, 22.9, 20.0, us),
                ],
                flow_rate: 80.0 * qs,
                num_slices: Some(100),
                regime: 0,
                downstream_wsel: Some(22.9 * s),
                downstream_bc_type: Some(0),
                tributary_cross_sections: Some(vec![
                    make_xs(40.0, 20.6, 22.7, 8.0, us),
                    make_xs(0.0, 20.4, 22.6, 8.0, us),
                ]),
                tributary_flow_rate: Some(30.0 * qs),
                junction_main_station: Some(40.0 * s),
                junction_method: Some(MOMENTUM),
                junction_tributary_length: Some(25.0 * s),
                junction_tributary_angle: Some(angle),
                junction_main_angle: Some(0.0),
                ..Default::default()
            }
        };

        for angle in [45.0, 0.0] {
            let m = solve_steady(&build(false, angle));
            let u = solve_steady(&build(true, angle));
            for (i, (&wm, &wu)) in m.wsel.iter().zip(&u.wsel).enumerate() {
                assert!(
                    (wm - wu * FT_TO_M).abs() < 1e-6,
                    "angle {angle} main xs {i}: metric {wm} vs us*FT_TO_M {}",
                    wu * FT_TO_M
                );
            }
            let tm = m.tributary_wsel.unwrap();
            let tu = u.tributary_wsel.unwrap();
            for (i, (&wm, &wu)) in tm.iter().zip(&tu).enumerate() {
                assert!(
                    (wm - wu * FT_TO_M).abs() < 1e-6,
                    "angle {angle} trib xs {i}: metric {wm} vs us*FT_TO_M {}",
                    wu * FT_TO_M
                );
            }
        }
    }

    #[test]
    fn momentum_junction_matches_hecras_sensitivity_runs() {
        // Load Example 10 momentum junction geometry from the fixture and test the isolated
        // junction against the HEC-RAS 7.0.2 sensitivity runs in junction_findings.md.
        #[derive(serde::Deserialize)]
        struct Case {
            name: String,
            payload: SteadyInputs,
        }
        #[derive(serde::Deserialize)]
        struct Fixture {
            cases: Vec<Case>,
        }
        let fixture: Fixture =
            serde_json::from_str(include_str!("../../verification/fixtures/hecras_examples.json"))
                .expect("fixture");
        let base = fixture
            .cases
            .into_iter()
            .find(|c| c.name == "stream_junction_momentum")
            .expect("stream_junction_momentum")
            .payload;

        let xs_up_base = base.cross_sections[6].clone(); // Spring Upper 10.106
        let xs_dn_base = base.cross_sections[7].clone(); // Spring Lower 10.091
        let xs_tr_base = base.tributary_cross_sections.as_ref().unwrap()[5].clone(); // Spruce 0.013

        let make_node = |xs: CrossSection, q_cfs: f64| {
            let inp = SteadyInputs { cross_sections: vec![xs], num_slices: Some(100), ..Default::default() };
            Node::new(&inp, 0, q_cfs)
        };
        let ws_dn_ft = 75.037758;
        let ws_dn_m = ws_dn_ft * FT_TO_M;

        // 1. Example 10 p02 (W=1, F=1): HEC-RAS 75.5038 ft; exact root ~75.5087 ft.
        let solve_case = |xs_up: CrossSection,
                          xs_tr: CrossSection,
                          xs_dn: CrossSection,
                          q_up: f64,
                          q_tr: f64,
                          l_up_ft: f64,
                          l_tr_ft: f64,
                          ang_tr: f64,
                          add_w: bool,
                          add_f: bool|
         -> (f64, f64) {
            let below = make_node(xs_dn, q_up + q_tr);
            let above = vec![
                (make_node(xs_tr, q_tr), ang_tr, l_tr_ft * FT_TO_M),
                (make_node(xs_up, q_up), 0.0, l_up_ft * FT_TO_M),
            ];
            let res = momentum_levels_with_options(&below, ws_dn_m, &above, add_w, add_f).expect("root");
            (res[1] / FT_TO_M, res[0] / FT_TO_M)
        };

        let (wu_p02, wt_p02) = solve_case(
            xs_up_base.clone(),
            xs_tr_base.clone(),
            xs_dn_base.clone(),
            3000.0,
            1100.0,
            80.0,
            70.0,
            45.0,
            true,
            true,
        );
        assert!((wu_p02 - 75.5038).abs() < 0.006, "p02 upper {wu_p02}");
        assert!((wt_p02 - wu_p02).abs() < 1e-12);

        // 2. Plan friction_slope_method does not affect momentum junction (fsm2_nup, fsm3_nup).
        let mut p_fsm0 = base.clone();
        p_fsm0.friction_slope_method = Some(0);
        let mut p_fsm2 = base.clone();
        p_fsm2.friction_slope_method = Some(2);
        // Isolate the junction by using fixed downstream WSEL right below 10.091.
        let r0 = solve_steady(&p_fsm0);
        let r2 = solve_steady(&p_fsm2);
        // Lower reach differs slightly under friction_slope_method, so check isolated jump directly:
        assert!((r0.wsel[6] - r0.wsel[7] - (r2.wsel[6] - r2.wsel[7])).abs() < 0.005);

        // 3. Pure weight runs (junction_findings.md Table 5.2B):
        //    t_wonly_45 (75.4303), w_Lu160 (bit-identical length cancellation),
        //    w_tr_inb (75.6390, +0.2086 ft jump when Spruce banks raised 75 -> 78 ft),
        //    w_ang42 (75.366, weight retained).
        let (w_only_45, _) = solve_case(
            xs_up_base.clone(),
            xs_tr_base.clone(),
            xs_dn_base.clone(),
            3000.0,
            1100.0,
            80.0,
            70.0,
            45.0,
            true,
            false,
        );
        let (w_lu160, _) = solve_case(
            xs_up_base.clone(),
            xs_tr_base.clone(),
            xs_dn_base.clone(),
            3000.0,
            1100.0,
            160.0,
            70.0,
            45.0,
            true,
            false,
        );
        assert!((w_only_45 - 75.4303).abs() < 0.006, "t_wonly_45 {w_only_45}");
        assert!((w_lu160 - w_only_45).abs() < 1e-12, "w_Lu160 length cancellation");

        let mut xs_tr_inb = xs_tr_base.clone();
        for (y, &ob) in xs_tr_inb.y.iter_mut().zip(xs_tr_inb.is_overbank.as_ref().unwrap()) {
            if !ob && (*y - 75.0).abs() < 1e-6 {
                *y = 78.0;
            }
        }
        let (w_inb, _) = solve_case(
            xs_up_base.clone(),
            xs_tr_inb,
            xs_dn_base.clone(),
            3000.0,
            1100.0,
            80.0,
            70.0,
            45.0,
            true,
            false,
        );
        assert!((w_inb - 75.6390).abs() < 0.006, "w_tr_inb {w_inb}");

        let (w_ang42, _) = solve_case(
            xs_up_base.clone(),
            xs_tr_base.clone(),
            xs_dn_base.clone(),
            3000.0,
            1100.0,
            80.0,
            70.0,
            42.0,
            true,
            false,
        );
        assert!((w_ang42 - 75.366).abs() < 0.006, "w_ang42 {w_ang42}");

        // 4. Energy-gain guardrail (junction_findings.md 5.2B.4):
        //    theta = 30, 35, 40 deg drop W_x and match W=0 (75.5097, 75.6241, 75.7674);
        //    theta = 0, 15 deg clamp Spruce to 75.3426 (EG_tr = EG_dn) while Upper stays at
        //    75.174 / 75.260.
        for (ang, expected) in [(30.0, 75.5097), (35.0, 75.6241), (40.0, 75.7674)] {
            let (wu, wt) = solve_case(
                xs_up_base.clone(),
                xs_tr_base.clone(),
                xs_dn_base.clone(),
                3000.0,
                1100.0,
                80.0,
                70.0,
                ang,
                true,
                false,
            );
            assert!((wu - expected).abs() < 0.008, "ang {ang} drop W_x: got {wu}, HEC-RAS {expected}");
            assert!((wt - wu).abs() < 1e-12);
        }
        for (ang, exp_up) in [(0.0, 75.174), (15.0, 75.260)] {
            let (wu, wt) = solve_case(
                xs_up_base.clone(),
                xs_tr_base.clone(),
                xs_dn_base.clone(),
                3000.0,
                1100.0,
                80.0,
                70.0,
                ang,
                true,
                false,
            );
            assert!((wu - exp_up).abs() < 0.007, "ang {ang} upper: got {wu}, HEC-RAS {exp_up}");
            assert!((wt - 75.3426).abs() < 0.002, "ang {ang} clamped trib: got {wt}, expected 75.3426");
        }

        // 5. Pure friction runs (junction_findings.md Table 5.2C): verify reconstructed F_f matches
        //    HEC-RAS Obs F_f across roughness, reach length, angle and flow split variations.
        let with_n = |xs: &CrossSection, n_ch: f64| {
            let mut out = xs.clone();
            for v in &mut out.n_values {
                *v = n_ch;
            }
            out
        };
        let sf_val = |xs: &CrossSection, q_cfs: f64, ws_ft: f64| -> f64 {
            let node = make_node(xs.clone(), q_cfs);
            let f = section_force(&node.section(), ws_ft * FT_TO_M).unwrap();
            let sf_m3 = f.beta * node.q * node.q / (G_METRIC * f.area) + f.moment;
            sf_m3 / FT_TO_M.powi(3)
        };
        let friction_cases = [
            ("f_80_0_45", xs_up_base.clone(), xs_dn_base.clone(), 3000.0, 1100.0, 80.0, 0.0, 45.0, 40.51),
            ("n_up_05", with_n(&xs_up_base, 0.05), xs_dn_base.clone(), 3000.0, 1100.0, 80.0, 0.0, 45.0, 53.64),
            ("n_up_10", with_n(&xs_up_base, 0.10), xs_dn_base.clone(), 3000.0, 1100.0, 80.0, 0.0, 45.0, 62.90),
            ("n_dn_05", xs_up_base.clone(), with_n(&xs_dn_base, 0.05), 3000.0, 1100.0, 80.0, 0.0, 45.0, 97.57),
            ("f_Lu160", xs_up_base.clone(), xs_dn_base.clone(), 3000.0, 1100.0, 160.0, 70.0, 45.0, 90.35),
            ("t_fonly_45", xs_up_base.clone(), xs_dn_base.clone(), 3000.0, 1100.0, 80.0, 70.0, 45.0, 49.22),
            ("f_Lt700_45", xs_up_base.clone(), xs_dn_base.clone(), 3000.0, 1100.0, 0.0, 700.0, 45.0, 96.71),
            ("f_Lt700_60", xs_up_base.clone(), xs_dn_base.clone(), 3000.0, 1100.0, 0.0, 700.0, 60.0, 83.58),
            ("f_Lu400_eqQ", xs_up_base.clone(), xs_dn_base.clone(), 2050.0, 2050.0, 400.0, 0.0, 45.0, 117.23),
            ("f_Lt400_eqQ", xs_up_base.clone(), xs_dn_base.clone(), 2050.0, 2050.0, 0.0, 400.0, 45.0, 121.62),
        ];
        for (name, xu, xd, qu, qt, lu, lt, ang, obs_ff) in friction_cases {
            let (ws, _) = solve_case(xu.clone(), xs_tr_base.clone(), xd.clone(), qu, qt, lu, lt, ang, false, true);
            // At the balanced root with W=0, F_f = SF_u + SF_t*cos(ang) - SF_d.
            let got_ff = sf_val(&xu, qu, ws)
                + sf_val(&xs_tr_base, qt, ws) * ang.to_radians().cos()
                - sf_val(&xd, qu + qt, ws_dn_ft);
            assert!(
                (got_ff - obs_ff).abs() < 4.0,
                "{name}: got F_f={got_ff:.2} ft^3 vs HEC-RAS {obs_ff:.2} ft^3"
            );
        }

        // 6. Tributary-dominated runs (chk_revQ, chk_revQb): with weight enabled, the momentum
        //    equation has no subcritical root above critical depth, so momentum_levels returns
        //    None rather than dropping W_x, and solve_steady_junction falls back to energy.
        for (name, qu, qt, lu, lt, ang) in [
            ("revQ", 1100.0, 3000.0, 300.0, 200.0, 50.0),
            ("revQb", 1500.0, 2600.0, 80.0, 70.0, 30.0),
        ] {
            let below = make_node(xs_dn_base.clone(), qu + qt);
            let above = vec![
                (make_node(xs_tr_base.clone(), qt), ang, lt * FT_TO_M),
                (make_node(xs_up_base.clone(), qu), 0.0, lu * FT_TO_M),
            ];
            assert!(
                momentum_levels_with_options(&below, ws_dn_m, &above, true, true).is_none(),
                "{name}: expected no subcritical momentum root with weight enabled"
            );
        }
    }

    #[test]
    fn momentum_weight_uses_channel_area_for_overbank_sections() {
        // Verify HEC-RAS 7.0.2 J_M_3 overbank weight force (mean_bed = WS - A_ch / T_tot and
        // vol_weight = L * (0.25 * A_ch_up * cos + 0.5 * A_ch_dn * share)) on a flat-bottom
        // rectangle (width 70 ft, banks at 50..80 -> 30 ft channel + 20 ft each overbank)
        // joining an in-bank 50 ft trapezoid at 60 deg: moving bank stations to 50..80 flips
        // W_x from negative to +394 ft^3 at P1 (WS=15.43) and +2156 ft^3 at P5 (WS=22.35).
        let make_rect = |z: f64, overbanks: bool| CrossSection {
            station: 1300.0,
            x: vec![30.0, 30.0, 50.0, 80.0, 100.0, 100.0],
            y: vec![z + 30.0, z, z, z, z, z + 30.0],
            n_stations: vec![30.0, 50.0, 80.0],
            n_values: vec![0.03, 0.03, 0.03],
            unit_system: UnitSystem::USCustomary,
            is_overbank: if overbanks {
                Some(vec![true, true, false, false, true, true])
            } else {
                None
            },
            ..Default::default()
        };
        let dn_xs = CrossSection {
            station: 1200.0,
            x: vec![0.0, 70.0, 120.0, 190.0],
            y: vec![45.72, 10.72, 10.72, 45.72],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            ..Default::default()
        };
        let make_node = |xs: CrossSection, q_cfs: f64| {
            let inp = SteadyInputs { cross_sections: vec![xs], num_slices: Some(100), ..Default::default() };
            Node::new(&inp, 0, q_cfs)
        };
        let below = make_node(dn_xs, 800.0);
        let ws_dn_m = 15.2775 * FT_TO_M;
        let ws_try_m = 15.43 * FT_TO_M;
        let up_inb = make_node(make_rect(10.78, false), 400.0);
        let up_ob = make_node(make_rect(10.78, true), 400.0);
        // In-bank flat rectangle: mean_bed == 10.78 ft, channel_area == total_area.
        assert!((up_inb.mean_bed(ws_try_m) / FT_TO_M - 10.78).abs() < 1e-4);
        // Overbank flat rectangle: mean_bed = 15.43 - (30/70)*(15.43-10.78) = 13.4371 ft.
        assert!((up_ob.mean_bed(ws_try_m) / FT_TO_M - 13.4371).abs() < 1e-3);
        let wx_ob_ft3 = (up_ob.mean_bed(ws_try_m) - below.mean_bed(ws_dn_m))
            * (0.25 * up_ob.channel_area(ws_try_m) * 1.5 + 0.5 * below.channel_area(ws_dn_m))
            / FT_TO_M.powi(3);
        assert!((wx_ob_ft3 - 394.3).abs() < 1.0, "expected HEC-RAS W_x ~394.3 ft^3, got {wx_ob_ft3:.2}");
    }
}
