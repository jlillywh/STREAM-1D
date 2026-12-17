//! Flow through gates and over spillway crests, with the HEC-RAS equations. Lengths are in feet
//! and flows in cfs unless stated otherwise.

use super::bridge::bradley_weir_submergence_factor;

const SQRT_2G: f64 = 8.0222;

/// A group of equal gates in a structure, all open by the same height. Lengths are in the units of
/// the cross sections.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct GateGroup {
    /// 0 = sluice (vertical lift), 1 = radial (tainter), 2 = overflow gate, open at the top.
    pub gate_type: i32,
    /// Lateral structures: position along the crest.
    pub station: f64,
    /// Width of one gate.
    pub width: f64,
    /// Sill elevation. For an overflow gate, the top of the gate as it is set.
    pub invert: f64,
    /// Opening height; 0 is closed. An overflow gate does not use it.
    pub opening: f64,
    /// Number of gates that are open.
    pub count: i32,
    /// Discharge coefficient of free flow under the gate.
    pub discharge_coeff: f64,
    /// Coefficient of submerged flow under the gate.
    pub orifice_coeff: f64,
    /// Radial gates: height of the trunnion above the sill, and the exponents of the trunnion
    /// height, the opening and the head.
    pub trunnion_height: f64,
    pub trunnion_exponent: f64,
    pub opening_exponent: f64,
    pub head_exponent: f64,
    /// Weir coefficient of the sill while the water does not touch the gate.
    pub weir_coeff: Option<f64>,
    /// Shape of the sill: 0 = broad-crested, 1 = ogee, 2 = sharp-crested.
    pub weir_shape: i32,
    /// Ogee sill: the head for which `weir_coeff` holds.
    pub design_head: f64,
}

impl Default for GateGroup {
    fn default() -> Self {
        Self {
            gate_type: 0,
            station: 0.0,
            width: 0.0,
            invert: 0.0,
            opening: 0.0,
            count: 1,
            discharge_coeff: 0.6,
            orifice_coeff: 0.8,
            trunnion_height: 0.0,
            trunnion_exponent: 0.0,
            opening_exponent: 1.0,
            head_exponent: 0.5,
            weir_coeff: None,
            weir_shape: 0,
            design_head: 0.0,
        }
    }
}

/// Shape of a crest and, for an ogee, the head its coefficient was made for.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Crest {
    pub shape: i32,
    pub design_head: f64,
}

/// Coefficient of an ogee crest at other heads than the design head (Bureau of Reclamation, 1977;
/// HEC-RAS figure "Coefficient for other than design head").
const OGEE_HEAD: [(f64, f64); 12] = [
    (0.05, 0.80),
    (0.10, 0.822),
    (0.20, 0.852),
    (0.30, 0.878),
    (0.40, 0.898),
    (0.50, 0.918),
    (0.60, 0.939),
    (0.80, 0.971),
    (1.00, 1.000),
    (1.20, 1.024),
    (1.40, 1.047),
    (1.60, 1.064),
];

impl Crest {
    /// Share of `C L H^1.5` that flows with `head` over the crest at `submergence` (tailwater
    /// depth over head).
    pub fn factor(&self, head: f64, submergence: f64) -> f64 {
        let s = submergence.clamp(0.0, 1.0);
        match self.shape {
            1 => {
                let ratio = if self.design_head > 1e-9 {
                    let r = (head / self.design_head).clamp(OGEE_HEAD[0].0, OGEE_HEAD[11].0);
                    OGEE_HEAD
                        .windows(2)
                        .find(|w| r <= w[1].0)
                        .map_or(1.0, |w| w[0].1 + (r - w[0].0) / (w[1].0 - w[0].0) * (w[1].1 - w[0].1))
                } else {
                    1.0
                };
                // HEC-RAS reads this from a chart (EM 1110-2-1603, plate 3-5). This is the
                // Villemonte form, fitted to the submerged flows of its Example 12.
                ratio * (1.0 - s.powf(4.15)).powf(0.385)
            }
            2 => (1.0 - s.powf(1.5)).powf(0.385),
            _ => bradley_weir_submergence_factor(s),
        }
    }
}

impl GateGroup {
    /// The same gates with lengths times `length` and the weir coefficient in US units.
    pub(crate) fn in_feet(&self, metric: bool) -> Self {
        let length = if metric { 1.0 / crate::utils::FT_TO_M } else { 1.0 };
        // The free-flow equation only has the same coefficient in both systems when its exponents
        // add up to 1.5.
        let sum = self.trunnion_exponent + self.opening_exponent + self.head_exponent;
        let free = if metric && self.gate_type == 1 { length.powf(1.5 - sum) } else { 1.0 };
        let weir = self.weir_coeff.unwrap_or(if metric { 1.44 } else { 2.6 });
        Self {
            station: self.station * length,
            width: self.width * length,
            invert: self.invert * length,
            opening: self.opening * length,
            discharge_coeff: self.discharge_coeff * free,
            trunnion_height: self.trunnion_height * length,
            weir_coeff: Some(if metric { weir * length.sqrt() } else { weir }),
            design_head: self.design_head * length,
            ..self.clone()
        }
    }

    /// Flow through all open gates of the group for the energy and water levels upstream and the
    /// tailwater level. Submerged flow follows the difference in water level: that is what gives
    /// the flows HEC-RAS lists for its Example 12.
    pub(crate) fn flow(&self, energy: f64, level: f64, tailwater: f64) -> f64 {
        let head = energy - self.invert;
        if head <= 0.0 || self.count <= 0 || (self.gate_type != 2 && self.opening <= 0.0) {
            return 0.0;
        }
        let submergence = ((tailwater - self.invert) / head).clamp(0.0, 1.0);
        let weir = || {
            let crest = Crest { shape: self.weir_shape, design_head: self.design_head };
            self.weir_coeff.unwrap_or(2.6) * self.width * head.powf(1.5) * crest.factor(head, submergence)
        };
        let ratio = if self.gate_type == 2 { 0.0 } else { head / self.opening };
        let one = if ratio <= 1.0 {
            weir()
        } else if ratio >= 1.25 {
            self.under_gate(head, level - tailwater, submergence)
        } else {
            let t = (ratio - 1.0) / 0.25;
            (1.0 - t) * weir() + t * self.under_gate(head, level - tailwater, submergence)
        };
        one * self.count as f64
    }

    /// Flow under one gate that touches the water. `drop` is the upstream water level less the tailwater.
    fn under_gate(&self, head: f64, drop: f64, submergence: f64) -> f64 {
        let drop = drop.max(0.0);
        let free = |h: f64| {
            if self.gate_type == 1 {
                let trunnion =
                    if self.trunnion_height > 0.0 { self.trunnion_height.powf(self.trunnion_exponent) } else { 1.0 };
                self.discharge_coeff
                    * SQRT_2G
                    * self.width
                    * trunnion
                    * self.opening.powf(self.opening_exponent)
                    * h.powf(self.head_exponent)
            } else {
                self.discharge_coeff * SQRT_2G * self.width * self.opening * h.sqrt()
            }
        };
        let submerged = || self.orifice_coeff * self.width * self.opening * SQRT_2G * drop.sqrt();
        if submergence <= 0.67 {
            free(head)
        } else if submergence >= 0.8 {
            submerged()
        } else {
            let t = (submergence - 0.67) / 0.13;
            (1.0 - t) * free(3.0 * drop) + t * submerged()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gates of HEC-RAS Applications Guide Example 12.
    fn group(opening: f64, count: i32) -> GateGroup {
        GateGroup {
            gate_type: 1,
            width: 30.0,
            opening,
            count,
            discharge_coeff: 0.8,
            trunnion_height: 10.0,
            trunnion_exponent: 0.16,
            opening_exponent: 0.72,
            head_exponent: 0.62,
            weir_coeff: Some(3.76),
            weir_shape: 1,
            design_head: 10.0,
            ..Default::default()
        }
    }

    #[test]
    fn radial_gates_match_hec_ras_example_12() {
        for (gates, energy, level, tail, expected) in [
            (group(5.0, 5), 4.56, 4.56, -10.0, 5000.0),
            (group(5.0, 5), 4.06, 4.05, -10.0, 4149.93),
            (group(3.0, 2), 4.06, 4.05, -10.0, 2925.04),
            // 89% submerged.
            (group(10.0, 5), 18.08, 17.89, 16.09, 12923.65),
        ] {
            let q = gates.flow(energy, level, tail);
            assert!((q / expected - 1.0).abs() < 0.003, "{q} instead of {expected}");
        }
    }

    #[test]
    fn flow_has_no_large_jump_between_free_and_submerged() {
        for kind in [0, 1] {
            let mut gates = group(3.0, 1);
            gates.gate_type = kind;
            let mut last = gates.flow(10.0, 10.0, 6.0);
            for i in 1..=400 {
                let q = gates.flow(10.0, 10.0, 6.0 + i as f64 * 0.01);
                assert!(q <= last + 1e-9 && last - q < 0.08 * gates.flow(10.0, 10.0, 0.0), "type {kind}, step {i}: {last} to {q}");
                last = q;
            }
        }
    }

    #[test]
    fn metric_gates_pass_the_same_flow() {
        let us = group(3.0, 2);
        let m = crate::utils::FT_TO_M;
        let metric = GateGroup {
            width: us.width * m,
            opening: us.opening * m,
            trunnion_height: us.trunnion_height * m,
            design_head: us.design_head * m,
            weir_coeff: Some(3.76 * m.sqrt()),
            ..us.clone()
        };
        for level in [2.0, 3.3, 6.0] {
            let (a, b) = (us.in_feet(false).flow(level, level, 0.0), metric.in_feet(true).flow(level, level, 0.0));
            assert!((a / b - 1.0).abs() < 1e-9, "{a} {b}");
        }
    }
}
