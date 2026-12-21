//! Culverts and inline weirs between two cross sections of a steady reach.
//!
//! A crossing sets the energy level on one side from the level on the other side. The water level
//! follows from that energy and the section's own velocity head.

use crate::geometry::{CrossSection, GeometryTable};
use crate::solvers::culvert::{
    culvert_energy_level, culvert_group_energy_level, free_outflow, normalize_culvert_params,
    profile_weir_flow, CulvertSolveParams, CulvertSolveResult,
};
use crate::solvers::gates::{Crest, GateGroup};
use crate::solvers::steady::{culvert_face_row, full_section_face_row, SteadyInputs};
use crate::utils::{UnitSystem, CFS_TO_CMS, FT_TO_M, G_METRIC};

/// Highest velocity (m/s) used for the velocity head below a culvert.
const MAX_EXIT_VELOCITY: f64 = 9.144;

/// Cross section beside a crossing. Everything is metric.
#[derive(Clone, Copy)]
pub(crate) struct Face<'a> {
    pub table: &'a GeometryTable,
    pub xs: Option<&'a CrossSection>,
    pub bed: f64,
    pub critical: f64,
    pub full_section: bool,
}

impl Face<'_> {
    fn velocity(&self, level: f64, q: f64) -> f64 {
        let row = if self.full_section {
            full_section_face_row(self.table, self.xs, level)
        } else {
            culvert_face_row(self.table, self.xs, level)
        };
        let area = row.channel_area;
        if area > 1e-9 { q / area } else { 0.0 }
    }

    fn velocity_head(&self, level: f64, q: f64) -> f64 {
        self.velocity(level, q).powi(2) / (2.0 * G_METRIC)
    }

    /// Slow, deep water level with energy `energy`. Where the flow needs more energy than that,
    /// the level with the least energy; never below critical depth.
    fn level_for_energy(&self, energy: f64, q: f64) -> f64 {
        if energy <= self.critical {
            return self.critical;
        }
        let excess = |level: f64| level + self.velocity_head(level, q) - energy;
        let (mut high, mut best) = (energy, (energy, excess(energy)));
        let steps = 40;
        for k in 1..=steps {
            let level = energy - (energy - self.critical) * k as f64 / steps as f64;
            let value = excess(level);
            if value < best.1 {
                best = (level, value);
            }
            if value <= 0.0 {
                let mut low = level;
                for _ in 0..50 {
                    let mid = 0.5 * (low + high);
                    if excess(mid) > 0.0 { high = mid } else { low = mid }
                }
                return 0.5 * (low + high);
            }
            high = level;
        }
        best.0
    }

    /// Fast, shallow water level where `energy_at(level)` has fallen to `energy`, or critical
    /// depth where that is already more than there is.
    fn shallow_level(&self, energy: f64, energy_at: impl Fn(f64) -> f64) -> f64 {
        let (mut low, mut high) = (self.bed, self.critical);
        if energy_at(high) < energy {
            for _ in 0..50 {
                let mid = 0.5 * (low + high);
                if mid > self.bed + 1e-3 && energy_at(mid) < energy { high = mid } else { low = mid }
            }
        }
        high
    }

    /// Energy level of flow `q` at `level`.
    pub fn energy(&self, level: f64, q: f64) -> f64 {
        level + self.velocity_head(level, q)
    }

    /// Fast, shallow water level with energy `energy`, at most critical depth.
    pub fn fast_level_for_energy(&self, energy: f64, q: f64) -> f64 {
        self.shallow_level(energy, |level| self.energy(level, q))
    }
}

struct Units(UnitSystem);

impl Units {
    fn length(&self, metric: f64) -> f64 {
        if self.0 == UnitSystem::USCustomary { metric / FT_TO_M } else { metric }
    }
    fn to_metric(&self, user: f64) -> f64 {
        if self.0 == UnitSystem::USCustomary { user * FT_TO_M } else { user }
    }
    fn flow(&self, metric: f64) -> f64 {
        if self.0 == UnitSystem::USCustomary { metric / CFS_TO_CMS } else { metric }
    }
}

fn pick<T: Clone>(values: &Option<Vec<T>>, i: usize) -> Option<T> {
    values.as_ref().and_then(|v| v.get(i)).cloned()
}

/// Culvert `i` of the inputs, without flow, tailwater or velocities. Beds are in user units.
fn culvert_params(inputs: &SteadyInputs, i: usize, units: UnitSystem, bed_up: f64, bed_down: f64) -> CulvertSolveParams {
    let roughness_n = pick(&inputs.culvert_roughness_ns, i).unwrap_or(0.013);
    let mut params = CulvertSolveParams {
        shape_type: pick(&inputs.culvert_shape_types, i).unwrap_or(0),
        inlet_type: pick(&inputs.culvert_inlet_types, i).unwrap_or(0),
        span: pick(&inputs.culvert_spans, i).unwrap_or(4.0),
        rise: pick(&inputs.culvert_rises, i).unwrap_or(4.0),
        roughness_n,
        length: pick(&inputs.culvert_lengths, i).unwrap_or(100.0),
        entrance_loss_coeff: pick(&inputs.culvert_entrance_loss_coeffs, i).unwrap_or(0.5),
        exit_loss_coeff: pick(&inputs.culvert_exit_loss_coeffs, i).unwrap_or(1.0),
        z_down: pick(&inputs.culvert_z_downs, i).unwrap_or(bed_down),
        z_up: pick(&inputs.culvert_z_ups, i).unwrap_or(bed_up),
        units,
        manning_n_bottom: pick(&inputs.culvert_roughness_n_bottoms, i).unwrap_or(roughness_n),
        depth_bottom_n: pick(&inputs.culvert_depth_bottom_ns, i).unwrap_or(0.0),
        depth_blocked: pick(&inputs.culvert_depth_blockeds, i).unwrap_or(0.0),
        crest_elev: pick(&inputs.culvert_crest_elevs, i),
        weir_coeff: pick(&inputs.culvert_weir_coeffs, i).unwrap_or(0.0),
        weir_length: pick(&inputs.culvert_weir_lengths, i).unwrap_or(0.0),
        num_barrels: pick(&inputs.culvert_barrels, i).unwrap_or(1).max(1),
        active_barrels: pick(&inputs.culvert_active_barrels, i).unwrap_or(0),
        skew_deg: pick(&inputs.culvert_skew_angles, i).unwrap_or(0.0),
        barrel_spans: pick(&inputs.culvert_barrel_spans, i),
        barrel_rises: pick(&inputs.culvert_barrel_rises, i),
        custom_shape_tbl_y: pick(&inputs.culvert_custom_shape_tbl_ys, i),
        custom_shape_tbl_area: pick(&inputs.culvert_custom_shape_tbl_areas, i),
        custom_shape_tbl_perimeter: pick(&inputs.culvert_custom_shape_tbl_perimeters, i),
        custom_shape_tbl_top_width: pick(&inputs.culvert_custom_shape_tbl_top_widths, i),
        roadway_stations: pick(&inputs.culvert_roadway_stations, i),
        roadway_elevations: pick(&inputs.culvert_roadway_elevations, i),
        chart_number: pick(&inputs.culvert_chart_numbers, i),
        scale_number: pick(&inputs.culvert_scale_numbers, i),
        tapered_type: pick(&inputs.culvert_tapered_types, i).unwrap_or(0),
        tapered_face_span: pick(&inputs.culvert_tapered_face_spans, i),
        tapered_face_rise: pick(&inputs.culvert_tapered_face_rises, i),
        tapered_fall: pick(&inputs.culvert_tapered_falls, i).unwrap_or(0.0),
        tapered_crest_weir_length: pick(&inputs.culvert_tapered_crest_weir_lengths, i),
        tapered_crest_weir_coeff: pick(&inputs.culvert_tapered_crest_weir_coeffs, i),
        tapered_face_chart_number: pick(&inputs.culvert_tapered_face_chart_numbers, i),
        tapered_face_scale_number: pick(&inputs.culvert_tapered_face_scale_numbers, i),
        tapered_throat_chart_number: pick(&inputs.culvert_tapered_throat_chart_numbers, i),
        tapered_throat_scale_number: pick(&inputs.culvert_tapered_throat_scale_numbers, i),
        ..Default::default()
    };
    normalize_culvert_params(&mut params);
    params
}

/// All culverts between two sections, with the side the water comes from as `inlet`.
pub(crate) struct CulvertCrossing<'a> {
    inlet: Face<'a>,
    outlet: Face<'a>,
    culverts: Vec<CulvertSolveParams>,
    q: f64,
    units: Units,
}

impl<'a> CulvertCrossing<'a> {
    /// `upstream` and `downstream` follow the stationing. With `reversed` the water runs from
    /// `downstream` to `upstream`, and the culvert ends swap roles. `q` is a metric magnitude.
    pub fn new(
        inputs: &SteadyInputs,
        indices: &[usize],
        units: UnitSystem,
        upstream: Face<'a>,
        downstream: Face<'a>,
        q: f64,
        reversed: bool,
    ) -> Self {
        let u = Units(units);
        let (inlet, outlet) = if reversed { (downstream, upstream) } else { (upstream, downstream) };
        let culverts = indices
            .iter()
            .map(|&i| {
                let mut p =
                    culvert_params(inputs, i, units, u.length(upstream.bed), u.length(downstream.bed));
                p.q = u.flow(q);
                if reversed {
                    std::mem::swap(&mut p.z_up, &mut p.z_down);
                    // A tapered inlet is only at the normal upstream end.
                    p.tapered_type = 0;
                }
                // Clip roadway crest against the approach cross-section ground (matching
                // HEC-RAS culvert weir and bridge/inline weir behavior).
                if let (Some(xs), Some(sts), Some(els)) = (
                    inlet.xs,
                    p.roadway_stations.as_ref(),
                    p.roadway_elevations.as_ref(),
                ) {
                    if sts.len() >= 2 && sts.len() == els.len() {
                        let to_ft = |v: f64| if units == UnitSystem::Metric { v / FT_TO_M } else { v };
                        let from_ft = |v: f64| if units == UnitSystem::Metric { v * FT_TO_M } else { v };
                        let s_ft: Vec<f64> = sts.iter().copied().map(to_ft).collect();
                        let e_ft: Vec<f64> = els.iter().copied().map(to_ft).collect();
                        let (cs_ft, ce_ft) = crest_above_ground(&s_ft, &e_ft, xs);
                        if cs_ft.len() >= 2 {
                            let cs: Vec<f64> = cs_ft.into_iter().map(from_ft).collect();
                            let ce: Vec<f64> = ce_ft.into_iter().map(from_ft).collect();
                            let min_crest = ce.iter().copied().fold(f64::INFINITY, f64::min);
                            if min_crest.is_finite() {
                                p.crest_elev = Some(min_crest);
                            }
                            p.roadway_stations = Some(cs);
                            p.roadway_elevations = Some(ce);
                        }
                    }
                }
                p
            })
            .collect();
        Self { inlet, outlet, culverts, q, units: u }
    }

    /// Energy level (metric) the inlet side needs for tailwater `tailwater` (metric).
    fn energy(&self, tailwater: f64) -> (f64, Vec<CulvertSolveResult>) {
        let exit_velocity = self.outlet.velocity(tailwater, self.q).min(MAX_EXIT_VELOCITY);
        let mut culverts = self.culverts.clone();
        for p in &mut culverts {
            p.tw_wsel = self.units.length(tailwater);
            p.ds_velocity = self.units.length(exit_velocity);
        }
        let (energy, results) = match culverts.as_slice() {
            [single] => culvert_energy_level(single),
            group => culvert_group_energy_level(group, self.units.flow(self.q)),
        };
        (self.units.to_metric(energy), results)
    }

    /// Water level at the inlet side for a known level at the outlet side (metric).
    pub fn solve_inlet(&self, tailwater: f64) -> (f64, Vec<CulvertSolveResult>) {
        let (energy, results) = self.energy(tailwater);
        // The equations for a road deep under water can need less energy than there is below it.
        let energy = energy.max(self.outlet.energy(tailwater, self.q));
        let level = self.inlet.level_for_energy(energy, self.q);
        (level, self.at_water_level(results, energy - level))
    }

    /// Fast, shallow water level below the culverts (metric), and their results for a known level
    /// at the inlet side. A result whose `wsel` is above that level needs a deeper inlet.
    pub fn solve_outlet(&self, headwater: f64) -> (f64, Vec<CulvertSolveResult>) {
        let (_, results) = self.energy(self.outlet.critical);
        let total: f64 = results.iter().map(|r| r.q_barrel).sum();
        let (mut level, mut head, mut loss) = (0.0, 0.0, 0.0);
        for (p, r) in self.culverts.iter().zip(&results) {
            let share = if total > 0.0 { r.q_barrel / total } else { 1.0 / results.len() as f64 };
            let (out, velocity) = free_outflow(p, r.q_barrel);
            level += share * self.units.to_metric(out);
            head += share * self.units.to_metric(velocity).powi(2) / (2.0 * G_METRIC);
            loss += share * p.exit_loss_coeff;
        }
        let high = self.outlet.shallow_level(level + head, |w| {
            let own = self.outlet.velocity_head(w, self.q);
            w + own + loss * (head - own).max(0.0)
        });
        let available = headwater + self.inlet.velocity_head(headwater, self.q);
        let (_, results) = self.energy(high);
        (high, self.at_water_level(results, available - headwater))
    }

    /// Results hold energy levels; report water levels, as for the cross sections.
    fn at_water_level(&self, mut results: Vec<CulvertSolveResult>, head: f64) -> Vec<CulvertSolveResult> {
        let head = self.units.length(head);
        for r in &mut results {
            r.wsel -= head;
            r.wsel_inlet -= head;
            r.wsel_outlet -= head;
        }
        results
    }
}

/// The higher of a crest and the ground, both in feet along the same line, within the section.
fn crest_above_ground(stations: &[f64], crest: &[f64], xs: &CrossSection) -> (Vec<f64>, Vec<f64>) {
    let ground: Vec<(f64, f64)> =
        xs.x.iter().zip(&xs.y).map(|(x, y)| (x / FT_TO_M, y / FT_TO_M)).collect();
    let crest: Vec<(f64, f64)> = stations.iter().copied().zip(crest.iter().copied()).collect();
    let (left, right) = (ground[0].0.max(crest[0].0), ground[ground.len() - 1].0.min(crest[crest.len() - 1].0));
    let at = |line: &[(f64, f64)], a: f64, b: f64, x: f64| {
        // The piece that spans a to b, so that a step in the line is not smoothed.
        let w = line.windows(2).find(|w| w[0].0 <= a + 1e-9 && w[1].0 >= b - 1e-9 && w[1].0 > w[0].0);
        w.map_or(f64::INFINITY, |w| w[0].1 + (x - w[0].0) / (w[1].0 - w[0].0) * (w[1].1 - w[0].1))
    };
    let mut breaks: Vec<f64> = ground.iter().chain(&crest).map(|p| p.0).collect();
    breaks.extend([left, right]);
    breaks.retain(|x| (left..=right).contains(x));
    breaks.sort_by(f64::total_cmp);
    breaks.dedup_by(|b, a| *b - *a < 1e-9);
    let (mut s, mut e) = (Vec::new(), Vec::new());
    for w in breaks.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (ca, cb) = (at(&crest, a, b, a), at(&crest, a, b, b));
        let (ga, gb) = (at(&ground, a, b, a), at(&ground, a, b, b));
        s.push(a);
        e.push(ca.max(ga));
        let (da, db) = (ca - ga, cb - gb);
        if da * db < 0.0 {
            let t = da / (da - db);
            s.push(a + t * (b - a));
            e.push(ca + t * (cb - ca));
        }
        s.push(b);
        e.push(cb.max(gb));
    }
    // Deduplicate identical consecutive points and merge collinear segments so ground stations
    // strictly below a straight roadway slope do not artificially split B_WEIR segments.
    let mut ms: Vec<f64> = Vec::with_capacity(s.len());
    let mut me: Vec<f64> = Vec::with_capacity(e.len());
    for (x, y) in s.into_iter().zip(e) {
        if let (Some(&lx), Some(&ly)) = (ms.last(), me.last()) {
            if (x - lx).abs() < 1e-9 && (y - ly).abs() < 1e-9 {
                continue;
            }
        }
        while ms.len() >= 2 {
            let n = ms.len();
            let (x0, y0) = (ms[n - 2], me[n - 2]);
            let (x1, y1) = (ms[n - 1], me[n - 1]);
            let dx0 = x1 - x0;
            let dx1 = x - x1;
            if dx0 > 1e-9 && dx1 > 1e-9 {
                let slope0 = (y1 - y0) / dx0;
                let slope1 = (y - y1) / dx1;
                if (slope0 - slope1).abs() < 1e-6 {
                    ms.pop();
                    me.pop();
                    continue;
                }
            }
            break;
        }
        ms.push(x);
        me.push(y);
    }
    (ms, me)
}

/// Crest and gate discharge curve of an inline structure (US customary units).
pub(crate) struct InlineRating {
    coeff: f64,
    length: f64,
    crest: f64,
    profile: Option<(Vec<f64>, Vec<f64>)>,
    shape: Crest,
    gates: Vec<GateGroup>,
}

impl InlineRating {
    pub fn from_inputs(
        inputs: &SteadyInputs,
        i: usize,
        units: UnitSystem,
        inlet_xs: Option<&CrossSection>,
    ) -> Self {
        let feet = |v: f64| if units == UnitSystem::Metric { v / FT_TO_M } else { v };
        let coeff = pick(&inputs.inline_structure_weir_coeffs, i);
        let coeff = match units {
            UnitSystem::Metric => coeff.unwrap_or(1.44) / FT_TO_M.sqrt(),
            UnitSystem::USCustomary => coeff.unwrap_or(2.6),
        };
        let length = feet(pick(&inputs.inline_structure_weir_lengths, i).unwrap_or(0.0));
        let in_feet = |v: Vec<f64>| v.into_iter().map(feet).collect::<Vec<f64>>();
        let mut profile = pick(&inputs.inline_structure_roadway_stations, i)
            .zip(pick(&inputs.inline_structure_roadway_elevations, i))
            .filter(|(s, e)| s.len() >= 2 && s.len() == e.len())
            .map(|(s, e)| (in_feet(s), in_feet(e)));
        if pick(&inputs.inline_structure_crest_on_section, i) == Some(true) {
            if let (Some((s, e)), Some(xs)) = (&profile, inlet_xs) {
                profile = Some(crest_above_ground(s, e, xs));
            }
        }
        let metric = units == UnitSystem::Metric;
        let gates: Vec<GateGroup> = pick(&inputs.inline_structure_gates, i)
            .unwrap_or_default()
            .iter()
            .map(|g| g.in_feet(metric))
            .collect();
        let shape = Crest {
            shape: pick(&inputs.inline_structure_weir_shapes, i).unwrap_or(0),
            design_head: feet(pick(&inputs.inline_structure_design_heads, i).unwrap_or(0.0)),
        };
        let crest = match &profile {
            Some((_, e)) => e.iter().copied().fold(f64::INFINITY, f64::min),
            None => feet(pick(&inputs.inline_structure_crest_elevs, i).unwrap_or(0.0)),
        };
        let length = if length < 1e-9 && gates.is_empty() { 10.0 } else { length };
        Self { coeff, length, crest, profile, shape, gates }
    }

    /// Flow (cfs) over the crest for an energy level and a tailwater in feet.
    pub fn weir_flow(&self, energy: f64, tailwater: f64) -> f64 {
        match &self.profile {
            Some((s, e)) => profile_weir_flow(self.coeff, energy, tailwater, s, e, 0.0, self.shape),
            None => {
                let head = energy - self.crest;
                if head < 1e-9 {
                    return 0.0;
                }
                let submergence = (tailwater - self.crest) / head;
                self.coeff * self.length * head.powf(1.5) * self.shape.factor(head, submergence)
            }
        }
    }

    /// Flow (cfs) through all open gates for upstream energy, upstream water level, and tailwater (ft).
    pub fn gate_flow(&self, energy: f64, level: f64, tailwater: f64) -> f64 {
        self.gates.iter().map(|g| g.flow(energy, level, tailwater)).sum()
    }

    /// Total flow (cfs) over the crest and through the gates for upstream energy, water level, and tailwater (ft).
    pub fn flow(&self, energy: f64, level: f64, tailwater: f64) -> f64 {
        self.weir_flow(energy, tailwater) + self.gate_flow(energy, level, tailwater)
    }

    pub fn sill(&self) -> f64 {
        self.gates.iter().map(|g| g.invert).fold(self.crest, f64::min)
    }
}

/// Inline weir between two sections, with the side the water comes from as `inlet`.
pub(crate) struct WeirCrossing<'a> {
    inlet: Face<'a>,
    outlet: Face<'a>,
    /// Metric magnitude.
    q: f64,
    rating: InlineRating,
}

/// Levels in user units and flow over one inline weir.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WeirResult {
    pub inlet: f64,
    pub outlet: f64,
    /// Flow over the crest, without the gates.
    pub q: f64,
    pub q_gates: f64,
    /// Upstream water level the weir needs to pass the flow.
    pub needed: f64,
}

impl<'a> WeirCrossing<'a> {
    pub fn new(
        inputs: &SteadyInputs,
        i: usize,
        units: UnitSystem,
        mut inlet: Face<'a>,
        mut outlet: Face<'a>,
        q: f64,
    ) -> Self {
        inlet.full_section = true;
        outlet.full_section = true;
        let rating = InlineRating::from_inputs(inputs, i, units, inlet.xs);
        Self { inlet, outlet, q, rating }
    }

    /// Flow (cfs) over the crest for an energy level and a tailwater in feet.
    fn weir_flow(&self, energy: f64, tailwater: f64) -> f64 {
        self.rating.weir_flow(energy, tailwater)
    }

    fn gate_flow(&self, energy: f64, tailwater: f64) -> f64 {
        if self.rating.gates.is_empty() {
            return 0.0;
        }
        let level = self.inlet.level_for_energy(energy * FT_TO_M, self.q) / FT_TO_M;
        self.rating.gate_flow(energy, level, tailwater)
    }

    /// Flow (cfs) over the crest and through the gates.
    fn flow(&self, energy: f64, tailwater: f64) -> f64 {
        self.weir_flow(energy, tailwater) + self.gate_flow(energy, tailwater)
    }

    /// `energy` is the level for which the gates are evaluated. All are metric.
    fn result(&self, units: UnitSystem, inlet: f64, outlet: f64, needed: f64, energy: f64) -> WeirResult {
        let u = Units(units);
        let (energy, tail) = (energy / FT_TO_M, outlet / FT_TO_M);
        let (gates, weir) = (self.gate_flow(energy, tail), self.weir_flow(energy, tail));
        let share = if gates <= 0.0 { 0.0 } else { gates / (gates + weir) };
        WeirResult {
            inlet: u.length(inlet),
            outlet: u.length(outlet),
            q: u.flow(self.q * (1.0 - share)),
            q_gates: u.flow(self.q * share),
            needed: u.length(needed),
        }
    }

    /// Energy level (metric) that passes the flow for a tailwater (metric).
    fn energy_needed(&self, tailwater: f64) -> f64 {
        let (q, tail) = (self.q / CFS_TO_CMS, tailwater / FT_TO_M);
        let sill = self.rating.sill();
        let mut low = sill.max(tail);
        let mut rise = 1.0;
        while self.flow(low + rise, tail) < q && rise < 1e4 {
            rise *= 2.0;
        }
        let mut high = low + rise;
        for _ in 0..50 {
            let mid = 0.5 * (low + high);
            if self.flow(mid, tail) < q { low = mid } else { high = mid }
        }
        0.5 * (low + high) * FT_TO_M
    }

    /// Water level at the inlet side for a known level at the outlet side (metric).
    pub fn solve_inlet(&self, tailwater: f64, units: UnitSystem) -> (f64, WeirResult) {
        let energy = self.energy_needed(tailwater).max(self.outlet.energy(tailwater, self.q));
        let level = self.inlet.level_for_energy(energy, self.q);
        (level, self.result(units, level, tailwater, level, energy))
    }

    /// Fast, shallow water level below the weir (metric): water that falls from the energy level
    /// the weir needs.
    pub fn solve_outlet(&self, headwater: f64, units: UnitSystem) -> (f64, WeirResult) {
        let needed = self.energy_needed(self.outlet.critical);
        let level = self.outlet.fast_level_for_energy(needed, self.q);
        (level, self.result(units, headwater, level, self.inlet.level_for_energy(needed, self.q), needed))
    }
}
