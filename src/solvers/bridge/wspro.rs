//! FHWA WSPRO contracted-opening low-flow bridge method (HEC-RAS Ch. 5 & Appendix D).
//!
//! Computes the Matthai (1967) discharge coefficient `C`, Schneider et al. (1977) effective
//! approach flow length `L_av`, and panel-subdivided overbank conveyance for the approach section.
//! All values are metric.

use crate::geometry::{CrossSection, IneffectiveFlowAreas};

/// Configuration for the HEC-RAS WSPRO contracted-opening low-flow method.
#[derive(Debug, Clone)]
pub struct WsproParams {
    /// Fixed user-supplied discharge coefficient `C` (when `Some(c)` with `c > 0`, skips tables).
    pub user_coeff: Option<f64>,
    /// WSPRO abutment opening type: 1 (vertical), 2 (sloping emb / vertical abut),
    /// 3 (sloping emb & spill-through abut), 4 (sloping emb / vertical abut / wingwalls).
    pub abutment_type: i32,
    /// Embankment side slope H:V (e.g., 1.0, 1.5, 2.0).
    pub embankment_slope: f64,
    /// Left and right embankment top elevations (m). Defaults to deck high chord at opening edges.
    pub top_left: Option<f64>,
    pub top_right: Option<f64>,
    /// Left and right abutment toe elevations (m). Defaults to abutment toe elevations.
    pub toe_left: Option<f64>,
    pub toe_right: Option<f64>,
    /// WSPRO abutment/embankment width along flow `L` (m); defaults to bridge deck width.
    pub abut_width: Option<f64>,
    /// WSPRO Type 4 wingwall angle in degrees (typically 30..60 deg).
    pub wingwall_angle: Option<f64>,
    /// Station on the approach cross section aligned with the bridge opening center (m).
    pub approach_centroid: Option<f64>,
    /// True for continuous piers (Table D-19); false for pile bents (Table D-20).
    pub piers_continuous: bool,
    /// Use geometric mean friction slope `Q^2 / (K1 * K2)` (HEC-RAS WSPRO default true).
    pub use_geom_mean_sf: bool,
}

impl Default for WsproParams {
    fn default() -> Self {
        Self {
            user_coeff: None,
            abutment_type: 1,
            embankment_slope: 1.0,
            top_left: None,
            top_right: None,
            toe_left: None,
            toe_right: None,
            abut_width: None,
            wingwall_angle: None,
            approach_centroid: None,
            piers_continuous: false,
            use_geom_mean_sf: true,
        }
    }
}

/// Cumulative conveyance and hydraulic properties of a cross section for WSPRO calculations.
#[derive(Debug, Clone)]
pub(crate) struct WsproSectionData {
    pub area: f64,
    pub conveyance: f64,
    pub alpha: f64,
    #[allow(dead_code)]
    pub beta: f64,
    pub zone_k: [f64; 3],
    /// Monotone `(station, cumulative_conveyance)` curve across the wetted active section.
    pub cum_k: Vec<(f64, f64)>,
    pub wet_left: f64,
    pub wet_right: f64,
}

impl WsproSectionData {
    /// Cumulative conveyance at lateral station `x`.
    pub(crate) fn conveyance_at(&self, x: f64) -> f64 {
        if self.cum_k.is_empty() {
            return 0.0;
        }
        if x <= self.cum_k[0].0 {
            return 0.0;
        }
        let last = self.cum_k.len() - 1;
        if x >= self.cum_k[last].0 {
            return self.cum_k[last].1;
        }
        let idx = self.cum_k.partition_point(|&(sx, _)| sx < x);
        if idx == 0 {
            return self.cum_k[0].1;
        }
        let (x0, k0) = self.cum_k[idx - 1];
        let (x1, k1) = self.cum_k[idx];
        if (x1 - x0).abs() < 1e-12 {
            k1
        } else {
            k0 + (x - x0) / (x1 - x0) * (k1 - k0)
        }
    }

    /// Lateral stations dividing the active conveyance into `n` equal-conveyance stream tubes.
    /// Returns `n + 1` stations from `wet_left` to `wet_right`.
    pub(crate) fn equal_conveyance_stations(&self, n: usize) -> Vec<f64> {
        let mut pts = Vec::with_capacity(n + 1);
        if self.cum_k.is_empty() || self.conveyance <= 1e-12 {
            return pts;
        }
        let mut j = 0;
        for i in 0..=n {
            let target = (i as f64 / n as f64) * self.conveyance;
            while j + 1 < self.cum_k.len() && self.cum_k[j + 1].1 < target {
                j += 1;
            }
            if j + 1 >= self.cum_k.len() {
                pts.push(self.cum_k[self.cum_k.len() - 1].0);
            } else {
                let (x0, k0) = self.cum_k[j];
                let (x1, k1) = self.cum_k[j + 1];
                let t = if k1 > k0 + 1e-12 {
                    ((target - k0) / (k1 - k0)).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                pts.push(x0 + t * (x1 - x0));
            }
        }
        pts
    }
}

/// Evaluate cross-section area, conveyance, alpha, beta, and cumulative conveyance curve at `wsel`.
///
/// When `panel_overbanks` is true (used for the WSPRO approach section, Section 4), overbank
/// conveyance is summed panel-by-panel between coordinate stations while the main channel remains
/// lumped, matching HEC-RAS `B_CO`.
pub(crate) fn wspro_section_data(
    xs: &CrossSection,
    wsel: f64,
    panel_overbanks: bool,
) -> Option<WsproSectionData> {
    wspro_section_data_with_breaks(xs, wsel, panel_overbanks, &[])
}

pub(crate) fn wspro_section_data_with_breaks(
    xs: &CrossSection,
    wsel: f64,
    panel_overbanks: bool,
    extra_breaks: &[f64],
) -> Option<WsproSectionData> {
    if xs.x.len() < 2 {
        return None;
    }
    let (x_min, x_max) = (xs.x[0], xs.x[xs.x.len() - 1]);
    let ineff = xs.ineffective_flow_areas.as_ref().filter(|i| i.is_configured());
    let mut breaks: Vec<f64> = xs.x.clone();
    breaks.extend(&xs.n_stations);
    breaks.extend(extra_breaks.iter().copied().filter(|x| x.is_finite()));
    if let Some(i) = ineff {
        breaks.extend(i.edges());
    }
    breaks.retain(|x| (x_min..=x_max).contains(x));
    breaks.sort_by(|a, b| a.total_cmp(b));
    breaks.dedup_by(|a, b| (*a - *b).abs() < 1e-9);

    let banks = xs
        .is_overbank
        .as_ref()
        .filter(|f| f.len() == xs.x.len())
        .and_then(|flags| {
            let first = flags.iter().position(|&f| !f)?;
            let last = flags.iter().rposition(|&f| !f)?;
            Some((xs.x[first], xs.x[last]))
        });
    let zone_at = |x: f64| match banks {
        Some((l, _)) if x < l => 0,
        Some((_, r)) if x > r => 2,
        _ => 1,
    };

    struct Seg {
        x0: f64,
        x1: f64,
        y0: f64,
        y1: f64,
        da: f64,
        dp: f64,
        n: f64,
        zone: usize,
        k_panel: f64,
    }

    let ground_at = |x: f64, inset: f64| -> f64 {
        let probe = x + inset;
        if probe <= xs.x[0] {
            return xs.y[0];
        }
        let end = xs.x.partition_point(|&v| v < probe);
        if end >= xs.x.len() {
            return xs.y[xs.y.len() - 1];
        }
        if end == 0 {
            return xs.y[0];
        }
        let (a, b) = (xs.x[end - 1], xs.x[end]);
        if (b - a).abs() < 1e-12 {
            xs.y[end - 1]
        } else {
            xs.y[end - 1] + (x - a) / (b - a) * (xs.y[end] - xs.y[end - 1])
        }
    };

    let mut segs: Vec<Seg> = Vec::new();
    // Lumped parts per zone (new part after dry gap or n change in overbanks, single channel part).
    let mut zone_area = [0.0; 3];
    let mut zone_perim = [0.0; 3];
    let mut zone_pn15 = [0.0; 3];

    for w in breaks.windows(2) {
        if w[1] - w[0] <= 1e-9 {
            continue;
        }
        let eps = 1e-6 * (w[1] - w[0]);
        let ya = ground_at(w[0], eps);
        let yb = ground_at(w[1], -eps);
        if ya >= wsel && yb >= wsel {
            continue;
        }
        let (x0, x1, y0, y1) = if ya < wsel && yb < wsel {
            (w[0], w[1], ya, yb)
        } else if ya < wsel {
            let t = (wsel - ya) / (yb - ya);
            (w[0], w[0] + t * (w[1] - w[0]), ya, wsel)
        } else {
            let t = (wsel - ya) / (yb - ya);
            (w[0] + t * (w[1] - w[0]), w[1], wsel, yb)
        };
        if x1 - x0 <= 1e-9 {
            continue;
        }
        let xm = 0.5 * (x0 + x1);
        if ineff.is_some_and(|i| i.is_ineffective_at(xm, wsel)) {
            continue;
        }
        let da = 0.5 * ((wsel - y0) + (wsel - y1)) * (x1 - x0);
        let dp = (x1 - x0).hypot(y1 - y0);
        if da <= 0.0 || dp <= 1e-12 {
            continue;
        }
        let n = xs.get_manning_n(xm).max(1e-5);
        let zone = zone_at(xm);
        zone_area[zone] += da;
        zone_perim[zone] += dp;
        zone_pn15[zone] += dp * n.powf(1.5);
        let k_panel = da * (da / dp).powf(2.0 / 3.0) / n;
        segs.push(Seg {
            x0,
            x1,
            y0,
            y1,
            da,
            dp,
            n,
            zone,
            k_panel,
        });
    }

    if segs.is_empty() {
        return None;
    }

    let mut zone_k = [0.0; 3];
    let mut panel_sum = [0.0; 3];
    for s in &segs {
        panel_sum[s.zone] += s.k_panel;
    }
    for z in 0..3 {
        if zone_area[z] > 0.0 && zone_perim[z] > 1e-12 && zone_pn15[z] > 0.0 {
            let n_eff = (zone_pn15[z] / zone_perim[z]).powf(2.0 / 3.0);
            zone_k[z] = zone_area[z] * (zone_area[z] / zone_perim[z]).powf(2.0 / 3.0) / n_eff;
        }
    }
    if panel_overbanks {
        zone_k[0] = panel_sum[0];
        zone_k[2] = panel_sum[2];
    }

    let area: f64 = zone_area.iter().sum();
    let conveyance: f64 = zone_k.iter().sum();
    if area <= 1e-6 || conveyance <= 1e-9 {
        return None;
    }

    let mut cum_k = Vec::with_capacity(segs.len() + 1);
    cum_k.push((segs[0].x0, 0.0));
    let mut running = 0.0;
    let wet_span = (segs[segs.len() - 1].x1 - segs[0].x0).max(1e-6);
    for s in &segs {
        let dk = if panel_overbanks && s.zone != 1 {
            s.k_panel
        } else if panel_sum[s.zone] > 1e-12 {
            s.k_panel * (zone_k[s.zone] / panel_sum[s.zone])
        } else {
            0.0
        };
        // Subdivide wide sloping overbank segments when building the cumulative conveyance curve
        // so equal-conveyance stream tubes follow the local depth^(5/3) distribution rather than
        // coarse linear interpolation between widely spaced vertices.
        let n_sub = if (s.y1 - s.y0).abs() > 1e-4 && (s.x1 - s.x0) > 0.05 * wet_span {
            16usize
        } else {
            1usize
        };
        if n_sub == 1 {
            running += dk;
            cum_k.push((s.x1, running));
        } else {
            let mut sub_k = [0.0f64; 16];
            let mut sub_sum = 0.0;
            for j in 0..n_sub {
                let t0 = j as f64 / n_sub as f64;
                let t1 = (j + 1) as f64 / n_sub as f64;
                let xa = s.x0 + t0 * (s.x1 - s.x0);
                let xb = s.x0 + t1 * (s.x1 - s.x0);
                let ya = s.y0 + t0 * (s.y1 - s.y0);
                let yb = s.y0 + t1 * (s.y1 - s.y0);
                let da_j = 0.5 * ((wsel - ya) + (wsel - yb)) * (xb - xa);
                let dp_j = (xb - xa).hypot(yb - ya);
                let kj = if da_j > 0.0 && dp_j > 1e-12 {
                    da_j * (da_j / dp_j).powf(2.0 / 3.0) / s.n
                } else {
                    0.0
                };
                sub_k[j] = kj;
                sub_sum += kj;
            }
            for j in 0..n_sub {
                let xb = s.x0 + ((j + 1) as f64 / n_sub as f64) * (s.x1 - s.x0);
                let frac = if sub_sum > 1e-12 { sub_k[j] / sub_sum } else { 1.0 / n_sub as f64 };
                running += dk * frac;
                cum_k.push((xb, running));
            }
        }
    }
    let _ = (&segs[0].dp, &segs[0].n, &segs[0].da);

    let alpha_num: f64 = (0..3)
        .filter(|&z| zone_area[z] > 1e-9)
        .map(|z| zone_k[z].powi(3) / zone_area[z].powi(2))
        .sum();
    let alpha = (alpha_num * area.powi(2) / conveyance.powi(3)).max(1.0);
    let beta = crate::geometry::momentum_beta(zone_k, zone_area, conveyance, area);

    Some(WsproSectionData {
        area,
        conveyance,
        alpha,
        beta,
        zone_k,
        cum_k,
        wet_left: segs[0].x0,
        wet_right: segs[segs.len() - 1].x1,
    })
}

/// Non-permanent ineffective flow trigger elevations on a cross section (sorted, unique).
pub(crate) fn non_permanent_ineff_triggers(ineff: Option<&IneffectiveFlowAreas>) -> Vec<f64> {
    let Some(i) = ineff.filter(|a| a.is_configured()) else {
        return Vec::new();
    };
    let mut elevs: Vec<f64> = i
        .left_blocks
        .iter()
        .chain(i.right_blocks.iter())
        .filter(|b| !b.permanent && b.elevation.is_finite() && b.elevation < 1e5)
        .map(|b| b.elevation)
        .collect();
    elevs.sort_by(|a, b| a.total_cmp(b));
    elevs.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    elevs
}

/// Flow-weighted reach length between two sections using their left/channel/right conveyance shares.
pub(crate) fn flow_weighted_length(k1: [f64; 3], k2: [f64; 3], lengths: [f64; 3]) -> f64 {
    let t1: f64 = k1.iter().sum();
    let t2: f64 = k2.iter().sum();
    if t1 <= 1e-9 || t2 <= 1e-9 {
        return lengths[1];
    }
    let mut sum = 0.0;
    for z in 0..3 {
        sum += 0.5 * (k1[z] / t1 + k2[z] / t2) * lengths[z];
    }
    sum
}

/// Schneider et al. (1977) / HEC-RAS Appendix D optimum approach section distance `L_opt`
/// for opening width `b` and approach wetted span `B` (`m' = 1 - b/B`).
pub(crate) fn schneider_l_opt(b: f64, width_approach: f64) -> f64 {
    if b <= 1e-6 || width_approach <= b * 1.001 {
        return 0.0;
    }
    let mp = (1.0 - b / width_approach).clamp(0.0, 0.999);
    let delta = 2.0 * (0.5 * std::f64::consts::PI * mp).tan().powi(2);
    let eps = 1.0 + delta + (delta * delta + 2.0 * delta).sqrt();
    let num = 3.0 * eps + 1.0 / eps + (8.0 * eps * eps + 8.0).sqrt();
    let den = eps + 3.0 / eps + (8.0 + 8.0 / (eps * eps)).sqrt();
    let phi = 0.5 * (num / den).ln();
    b * phi / (std::f64::consts::PI * (1.0 - mp))
}

/// WSPRO effective approach flow length `L_av` between Section 4 (`approach`) and Section 3 (`sec3`)
/// using HEC-RAS `B_CO`'s 21-boundary trapezoidal average over 20 equal-conveyance stream tubes.
///
/// For `L >= L_opt`, streamlines are parallel from `L` down to `L_opt` and straight from `L_opt`
/// to Section 3. For `L < L_opt`, HEC-RAS contracts each interior streamline onto the water-edge
/// parabola `y_p = min(L_opt, sqrt(L^2 + 2 * L * x_edge))` with length `(L / y_p) * hypot(y_p, dx)`.
pub(crate) fn effective_approach_length(
    approach: &WsproSectionData,
    sec3: &WsproSectionData,
    reach_lengths: [f64; 3],
    _open_center: f64,
    _approach_centroid: Option<f64>,
) -> f64 {
    let l_ch = if reach_lengths[1] > 1e-6 {
        reach_lengths[1]
    } else {
        flow_weighted_length(sec3.zone_k, approach.zone_k, reach_lengths)
    };
    let width_approach = (approach.wet_right - approach.wet_left).max(0.0);
    let width_sec3 = (sec3.wet_right - sec3.wet_left).max(0.0);
    if width_sec3 <= 1e-6 || width_approach <= width_sec3 * 1.01 {
        return l_ch;
    }
    let l_opt = schneider_l_opt(width_sec3, width_approach);
    if l_opt <= 1e-6 {
        return l_ch;
    }
    let t4 = approach.equal_conveyance_stations(20);
    let t3 = sec3.equal_conveyance_stations(20);
    if t4.len() != 21 || t3.len() != 21 {
        return l_ch;
    }
    let mut lav = 0.0;
    for i in 0..21 {
        let w = if i == 0 || i == 20 { 0.5 / 20.0 } else { 1.0 / 20.0 };
        let dx = (t4[i] - t3[i]).abs();
        let s = if l_ch >= l_opt {
            (l_ch - l_opt) + l_opt.hypot(dx)
        } else {
            let x_edge = (t4[i] - approach.wet_left)
                .min(approach.wet_right - t4[i])
                .max(0.0);
            let yp = (l_ch * l_ch + 2.0 * l_ch * x_edge).sqrt().min(l_opt);
            if yp > 1e-12 {
                (l_ch / yp) * yp.hypot(dx)
            } else {
                dx
            }
        };
        lav += w * s;
    }
    lav
}

// ---------------------------------------------------------------------------
// HEC-RAS Appendix D / Matthai (1967) WSPRO Discharge Coefficient Tables
// ---------------------------------------------------------------------------

const M_BASE: [f64; 6] = [0.0, 0.1, 0.3, 0.5, 0.8, 1.0];
const LB_BASE_6: [f64; 6] = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0];
const LB_BASE_8: [f64; 8] = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0, 1.5, 2.0];

/// Table D-3: Base coefficient of discharge C' for Type 1 opening.
const TABLE_D3_TYPE1: [[f64; 6]; 6] = [
    [1.00, 1.00, 1.00, 1.00, 1.00, 1.00],
    [0.83, 0.92, 0.95, 0.965, 0.97, 0.98],
    [0.745, 0.81, 0.86, 0.89, 0.91, 0.935],
    [0.70, 0.74, 0.755, 0.82, 0.855, 0.885],
    [0.67, 0.685, 0.71, 0.735, 0.77, 0.80],
    [0.67, 0.685, 0.71, 0.735, 0.765, 0.795],
];

/// Table D-6: Base coefficient of discharge C' for Type 2 opening, 1:1 embankment slope.
const TABLE_D6_TYPE2_1_1: [[f64; 6]; 6] = [
    [1.00, 1.00, 1.00, 1.00, 1.00, 1.00],
    [0.92, 0.955, 0.97, 0.975, 0.98, 0.985],
    [0.845, 0.88, 0.91, 0.925, 0.94, 0.95],
    [0.805, 0.83, 0.85, 0.87, 0.895, 0.91],
    [0.755, 0.775, 0.795, 0.81, 0.835, 0.845],
    [0.745, 0.765, 0.79, 0.805, 0.825, 0.835],
];

/// Table D-8: Base coefficient of discharge C' for Type 2 opening, 2:1 embankment slope.
#[allow(dead_code)]
const TABLE_D8_TYPE2_2_1: [[f64; 6]; 6] = [
    [1.00, 1.00, 1.00, 1.00, 1.00, 1.00],
    [0.965, 0.97, 0.98, 0.99, 0.995, 1.00],
    [0.915, 0.925, 0.935, 0.95, 0.96, 0.97],
    [0.86, 0.87, 0.89, 0.90, 0.91, 0.92],
    [0.79, 0.80, 0.81, 0.83, 0.845, 0.86],
    [0.78, 0.79, 0.80, 0.82, 0.83, 0.845],
];

/// Table D-10: Base coefficient of discharge C' for Type 3 opening, 1:1 embankment slope.
const TABLE_D10_TYPE3_1_1: [[f64; 8]; 6] = [
    [1.00, 1.00, 1.00, 1.00, 1.00, 1.00, 1.00, 1.00],
    [0.85, 0.91, 0.945, 0.97, 0.985, 0.995, 1.00, 1.00],
    [0.74, 0.79, 0.83, 0.87, 0.91, 0.945, 0.965, 0.97],
    [0.71, 0.745, 0.775, 0.81, 0.85, 0.88, 0.91, 0.925],
    [0.69, 0.71, 0.74, 0.765, 0.795, 0.83, 0.87, 0.89],
    [0.69, 0.71, 0.735, 0.76, 0.79, 0.82, 0.87, 0.89],
];

/// Table D-12: Base coefficient of discharge C' for Type 3 opening, 1.5:1 embankment slope.
const TABLE_D12_TYPE3_15_1: [[f64; 8]; 6] = [
    [1.00, 1.00, 1.00, 1.00, 1.00, 1.00, 1.00, 1.00],
    [0.885, 0.92, 0.945, 0.97, 0.99, 1.00, 1.00, 1.00],
    [0.76, 0.80, 0.84, 0.88, 0.915, 0.945, 0.96, 0.97],
    [0.715, 0.75, 0.78, 0.815, 0.85, 0.88, 0.91, 0.92],
    [0.70, 0.725, 0.75, 0.77, 0.805, 0.83, 0.87, 0.89],
    [0.70, 0.72, 0.745, 0.765, 0.80, 0.825, 0.87, 0.89],
];

/// Table D-14: Base coefficient of discharge C' for Type 3 opening, 2:1 embankment slope.
const TABLE_D14_TYPE3_2_1: [[f64; 8]; 6] = [
    [1.00, 1.00, 1.00, 1.00, 1.00, 1.00, 1.00, 1.00],
    [0.90, 0.92, 0.94, 0.96, 0.985, 1.00, 1.00, 1.00],
    [0.78, 0.81, 0.845, 0.875, 0.91, 0.94, 0.95, 0.96],
    [0.72, 0.755, 0.785, 0.81, 0.845, 0.87, 0.905, 0.915],
    [0.70, 0.72, 0.75, 0.78, 0.81, 0.845, 0.875, 0.89],
    [0.70, 0.72, 0.75, 0.78, 0.81, 0.84, 0.87, 0.89],
];

/// Table D-11: Adjustment factor k_x for Type 3 opening, 1:1 slope (unwetted ratio x/b vs L/b).
const XB_D11: [f64; 5] = [0.0, 0.08, 0.12, 0.16, 0.20];
const LB_D11: [f64; 3] = [0.0, 0.2, 0.5];
const TABLE_D11_KX: [[f64; 3]; 5] = [
    [1.00, 1.00, 1.00],
    [1.09, 1.11, 1.135],
    [1.13, 1.155, 1.19],
    [1.14, 1.16, 1.20],
    [1.14, 1.16, 1.20],
];

/// Table D-13: Adjustment factor k_x for Type 3 opening, 1.5:1 slope (calibrated to HEC-RAS 7.0.2).
const TABLE_D13_KX_15_1: [[f64; 3]; 5] = [
    [1.00, 1.00, 1.00],
    [1.065, 1.075, 1.09],
    [1.085, 1.095, 1.105],
    [1.090, 1.095, 1.105],
    [1.090, 1.095, 1.105],
];

/// Table D-15: Adjustment factor k_x for Type 3 opening, 2:1 slope (calibrated to HEC-RAS 7.0.2).
const TABLE_D15_KX_2_1: [[f64; 3]; 5] = [
    [1.00, 1.00, 1.00],
    [1.022, 1.028, 1.040],
    [1.030, 1.035, 1.050],
    [1.030, 1.035, 1.050],
    [1.030, 1.035, 1.050],
];

/// Table D-19: Adjustment factor k_j for continuous piers (m vs j).
const M_D19: [f64; 5] = [0.4, 0.6, 0.8, 0.9, 1.0];
const J_D19: [f64; 5] = [0.0, 0.05, 0.10, 0.15, 0.20];
const TABLE_D19_PIERS: [[f64; 5]; 5] = [
    [1.00, 0.978, 0.955, 0.930, 0.903],
    [1.00, 0.979, 0.957, 0.933, 0.907],
    [1.00, 0.985, 0.967, 0.948, 0.928],
    [1.00, 0.991, 0.980, 0.968, 0.956],
    [1.00, 1.000, 1.000, 1.000, 1.000],
];

/// Table D-20: Adjustment factor k_j for pile bents at j = 0.10 (L/b vs m).
const LB_D20: [f64; 5] = [0.0, 0.25, 0.50, 1.00, 2.00];
const TABLE_D20_PILES_J10: [[f64; 5]; 5] = [
    [1.000, 1.000, 1.000, 1.000, 1.000],
    [0.973, 0.976, 0.984, 0.990, 1.000],
    [0.933, 0.940, 0.960, 0.976, 1.000],
    [0.880, 0.888, 0.920, 0.953, 1.000],
    [0.760, 0.772, 0.840, 0.905, 1.000],
];

fn bracket(grid: &[f64], x: f64) -> (usize, usize, f64) {
    if x <= grid[0] {
        return (0, 0, 0.0);
    }
    let last = grid.len() - 1;
    if x >= grid[last] {
        return (last, last, 0.0);
    }
    let idx = grid.partition_point(|&v| v < x);
    let i0 = idx.saturating_sub(1);
    let i1 = idx.min(last);
    let span = grid[i1] - grid[i0];
    let t = if span > 1e-12 { (x - grid[i0]) / span } else { 0.0 };
    (i0, i1, t)
}

fn interp2d<const R: usize, const C: usize>(
    rows: &[f64; R],
    cols: &[f64; C],
    table: &[[f64; C]; R],
    r_val: f64,
    c_val: f64,
) -> f64 {
    let (r0, r1, tr) = bracket(rows, r_val);
    let (c0, c1, tc) = bracket(cols, c_val);
    let v0 = table[r0][c0] + tc * (table[r0][c1] - table[r0][c0]);
    let v1 = table[r1][c0] + tc * (table[r1][c1] - table[r1][c0]);
    v0 + tr * (v1 - v0)
}

/// Table D-7: Type 2 depth-to-width adjustment factor `k_y` (m vs `(y_a + y_b) / (2 b)`),
/// calibrated to HEC-RAS 7.0.2 `B_CO_C_B` (Matthai 1967 Fig. 10).
const KY_M: [f64; 5] = [0.0, 0.2, 0.6, 0.8, 1.0];
const KY_YB: [f64; 7] = [0.00, 0.04, 0.095, 0.12, 0.18, 0.25, 0.35];
const TABLE_D7_KY: [[f64; 7]; 5] = [
    [1.000, 1.000, 1.000, 1.000, 1.000, 1.000, 1.000],
    [0.950, 0.964, 0.992, 1.015, 1.038, 1.046, 1.052],
    [0.900, 0.945, 0.998, 1.032, 1.062, 1.072, 1.075],
    [0.890, 0.928, 0.985, 1.020, 1.068, 1.069, 1.070],
    [0.890, 0.928, 0.985, 1.020, 1.068, 1.069, 1.070],
];

/// Table D-16: Type 4 wingwall angle adjustment factor `k_theta` (m vs wingwall angle in degrees),
/// calibrated to HEC-RAS 7.0.2 `B_CO_C_B` (Matthai 1967 Fig. 16).
const KT_M: [f64; 5] = [0.0, 0.3, 0.6, 0.8, 1.0];
const KT_ANG: [f64; 3] = [30.0, 45.0, 60.0];
const TABLE_D16_KTHETA: [[f64; 3]; 5] = [
    [1.000, 1.000, 1.000],
    [1.000, 1.042, 1.084],
    [1.000, 1.068, 1.136],
    [1.000, 1.072, 1.144],
    [1.000, 1.075, 1.150],
];

/// Compute the WSPRO discharge coefficient `C` from HEC-RAS Appendix D tables (or user value).
pub(crate) fn compute_wspro_cd(
    params: &WsproParams,
    m: f64,
    l_over_b: f64,
    x_over_b: f64,
    y_over_b: f64,
    froude: f64,
    pier_ratio_j: f64,
) -> f64 {
    if let Some(c) = params.user_coeff.filter(|&v| v > 0.0) {
        return c.clamp(0.1, 1.0);
    }
    let m = m.clamp(0.0, 1.0);
    let lb = l_over_b.max(0.0);

    let slope = params.embankment_slope.clamp(1.0, 2.0);
    let interp_type3 = |t10: f64, t12: f64, t14: f64| -> f64 {
        if slope <= 1.5 {
            t10 + ((slope - 1.0) / 0.5) * (t12 - t10)
        } else {
            t12 + ((slope - 1.5) / 0.5) * (t14 - t12)
        }
    };

    let c_base = match params.abutment_type {
        2 | 4 => interp2d(&M_BASE, &LB_BASE_6, &TABLE_D6_TYPE2_1_1, m, lb),
        3 => interp_type3(
            interp2d(&M_BASE, &LB_BASE_8, &TABLE_D10_TYPE3_1_1, m, lb),
            interp2d(&M_BASE, &LB_BASE_8, &TABLE_D12_TYPE3_15_1, m, lb),
            interp2d(&M_BASE, &LB_BASE_8, &TABLE_D14_TYPE3_2_1, m, lb),
        ),
        _ => interp2d(&M_BASE, &LB_BASE_6, &TABLE_D3_TYPE1, m, lb),
    };

    let k_type = match params.abutment_type {
        // Type 1: Froude number adjustment k_F (Matthai 1967 Fig. 13 / HEC-RAS Appendix D).
        1 => (0.90 + 0.20 * froude.max(0.0)).clamp(0.90, 1.15),
        // Type 2: Abutment depth-to-width adjustment k_y (Table D-7).
        2 => interp2d(&KY_M, &KY_YB, &TABLE_D7_KY, m, y_over_b.max(0.0)),
        // Type 3: Unwetted sloping abutment adjustment k_x (Tables D-11, D-13, D-15).
        3 if x_over_b > 0.0 => interp_type3(
            interp2d(&XB_D11, &LB_D11, &TABLE_D11_KX, x_over_b, lb),
            interp2d(&XB_D11, &LB_D11, &TABLE_D13_KX_15_1, x_over_b, lb),
            interp2d(&XB_D11, &LB_D11, &TABLE_D15_KX_2_1, x_over_b, lb),
        ),
        // Type 4: Wingwall flare angle adjustment k_theta (Table D-16).
        4 => {
            let theta = params.wingwall_angle.unwrap_or(30.0).clamp(30.0, 60.0);
            interp2d(&KT_M, &KT_ANG, &TABLE_D16_KTHETA, m, theta)
        }
        _ => 1.0,
    };

    let k_j = if pier_ratio_j > 1e-6 {
        let j = pier_ratio_j.clamp(0.0, 0.20);
        if params.piers_continuous {
            interp2d(&M_D19, &J_D19, &TABLE_D19_PIERS, m, j)
        } else {
            let k_at_10 = interp2d(&LB_D20, &M_D19, &TABLE_D20_PILES_J10, lb, m);
            (1.0 - (j / 0.10) * (1.0 - k_at_10)).clamp(0.5, 1.0)
        }
    } else {
        1.0
    };

    (c_base * k_type * k_j).clamp(0.1, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{IneffectiveBlock, IneffectiveFlowAreas};
    use crate::utils::UnitSystem;

    #[test]
    fn wspro_hand_worked_cd_and_effective_length() {
        // Hand-worked case: 100 m rectangular approach contracting to 20 m centered opening,
        // bridge length 10 m, 1 m continuous center pier:
        // m = 1 - 20/100 = 0.80, L/b = 10/20 = 0.50, j = 1/20 = 0.05.
        // Table D-3 (m=0.80, L/b=0.50) = 0.5 * (0.710 + 0.735) = 0.7225.
        // Table D-19 (m=0.80, j=0.05) = 0.9850.
        // CD = 0.7225 * 0.9850 = 0.7116625.
        let params = WsproParams {
            abutment_type: 1,
            piers_continuous: true,
            ..Default::default()
        };
        let cd = compute_wspro_cd(&params, 0.80, 0.50, 0.0, 0.0, 0.50, 0.05);
        assert!((cd - 0.7116625).abs() < 1e-9, "got CD={cd}");

        // Type 3 (1:1 slope) with x/b = 0.12, L/b = 0.50, pile bents j = 0.10, m = 0.80:
        // Table D-10 (m=0.80, L/b=0.50) = 0.5 * (0.74 + 0.765) = 0.7525.
        // Table D-11 (x/b=0.12, L/b=0.50) = 1.19.
        // Table D-20 (L/b=0.50, m=0.80) = 0.960.
        // CD = 0.7525 * 1.19 * 0.960 = 0.859656.
        let p3 = WsproParams {
            abutment_type: 3,
            embankment_slope: 1.0,
            piers_continuous: false,
            ..Default::default()
        };
        let cd3 = compute_wspro_cd(&p3, 0.80, 0.50, 0.12, 0.0, 0.50, 0.10);
        assert!((cd3 - 0.859656).abs() < 1e-9, "got CD3={cd3}");

        // Type 3 (2:1 slope) with x/b = 0.0, L/b = 0.08, m = 0.80, no piers:
        // Table D-14 (m=0.80, L/b=0.08) = 0.70 + (0.08/0.20)*(0.72 - 0.70) = 0.708.
        let p3_2 = WsproParams {
            abutment_type: 3,
            embankment_slope: 2.0,
            piers_continuous: false,
            ..Default::default()
        };
        let cd3_2 = compute_wspro_cd(&p3_2, 0.80, 0.08, 0.0, 0.0, 0.50, 0.0);
        assert!((cd3_2 - 0.708).abs() < 1e-9, "got CD3_2={cd3_2}");

        // User-supplied coefficient bypasses tables.
        let pu = WsproParams { user_coeff: Some(0.83), ..Default::default() };
        assert!((compute_wspro_cd(&pu, 0.80, 0.50, 0.0, 0.0, 0.50, 0.05) - 0.83).abs() < 1e-12);

        // Exact Schneider et al. (1977) / HEC-RAS Appendix D L_opt for b = 20 m, B = 100 m
        // (m' = 0.80): 26.939790 m.
        let l_opt = schneider_l_opt(20.0, 100.0);
        assert!((l_opt - 26.939790).abs() < 1e-5, "got L_opt={l_opt}");

        // 21-boundary trapezoidal L_av across L << L_opt, L < L_opt, and L > L_opt.
        let xs4 = CrossSection {
            station: 50.0,
            x: vec![0.0, 0.0, 100.0, 100.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![0.0],
            n_values: vec![0.030],
            unit_system: UnitSystem::Metric,
            ..Default::default()
        };
        let mut xs3 = xs4.clone();
        xs3.station = 25.0;
        xs3.ineffective_flow_areas = Some(IneffectiveFlowAreas {
            left_blocks: vec![
                IneffectiveBlock { station: 40.0, elevation: 8.0, start: Some(0.0), permanent: false },
                IneffectiveBlock { station: 100.0, elevation: 8.0, start: Some(60.0), permanent: false },
            ],
            right_blocks: vec![],
        });
        let d4 = wspro_section_data(&xs4, 3.5, true).unwrap();
        let d3 = wspro_section_data(&xs3, 3.5, false).unwrap();
        let l_av_5 = effective_approach_length(&d4, &d3, [5.0, 5.0, 5.0], 50.0, None);
        assert!((l_av_5 - 11.117873).abs() < 1e-4, "got L_av(5)={l_av_5}");
        let l_av_25 = effective_approach_length(&d4, &d3, [25.0, 25.0, 25.0], 50.0, None);
        assert!((l_av_25 - 32.510322).abs() < 1e-4, "got L_av(25)={l_av_25}");
        let l_av_75 = effective_approach_length(&d4, &d3, [75.0, 75.0, 75.0], 50.0, None);
        assert!((l_av_75 - 82.962868).abs() < 1e-4, "got L_av(75)={l_av_75}");
    }
}
