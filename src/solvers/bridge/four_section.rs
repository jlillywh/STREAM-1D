//! Bridge solution over the four HEC-RAS bridge sections.
//!
//! Section 2 is the cross section above the bridge and section 3 the one below it. The program
//! builds BU and BD, just inside the upstream and downstream faces, from the ground of sections
//! 2 and 3 with the deck, abutments and piers taken out. Reference: HEC-RAS Hydraulic Reference
//! Manual, chapter 5. All values are metric.

use crate::solvers::memory::StructureMemory;
use crate::geometry::{
    flow_area_for_row, geometry_row_at_elevation, obstruction_top_at, BlockedObstruction,
    CrossSection, GeometryTable,
};
use crate::solvers::steady::FrictionSlopeMethod;
use crate::utils::{FT_TO_M, G_METRIC};

use super::high_flow::{bradley_weir_submergence_factor, effective_weir_submergence};
use super::low_flow::yarnell_head_loss_eq_5_8;
use super::opening::wspro_expansion_loss;
use super::wspro::{
    compute_wspro_cd, effective_approach_length, flow_weighted_length,
    non_permanent_ineff_triggers, wspro_section_data, wspro_section_data_with_breaks, WsproParams,
};

/// Step used to find the first water level that balances, as a share of the search range.
const SEARCH_STEPS: usize = 400;

/// HEC-RAS `B_D_M` weight-off rerun threshold (m): when `Add Weight` is enabled and any bridge
/// momentum step (`Three -> Bd -> Bu -> Two`) shows an upstream energy drop (< 0.0 ft), HEC-RAS
/// disables the weight term and re-runs `B_MOMENT` once. Verified on level-6 `B_D_M` logs of the
/// B07 narrow sloping-abutment bridge (`Q=1400` keeps weight with 1 `B_MOMENT` call; `Q=1420`
/// triggers 2 `B_MOMENT` calls and matches `Add Weight = off`).
const HEC_MOMENTUM_WEIGHT_DROP_TOL_M: f64 = 1e-9;

/// HEC-RAS `B_D_END` per-step momentum energy-drop tolerance (0.03 ft): after any weight-off
/// rerun, HEC-RAS keeps the momentum profile if total energy does not drop across the bridge
/// (`EG_Two >= EG_Three`) and no individual step drops by more than `0.03 ft`; otherwise it
/// defaults to the Energy (Standard Step) solution. Verified on level-6 `B_D_M`/`B_D_END` sweeps
/// of the B07 narrow sloping-abutment bridge with and without `Add Weight`: `Q=1750..1875`
/// (`dEG_3 = -0.020..-0.029 ft`) keep `MOMENTUM`, while `Q=1890` (`dEG_3 <= -0.030 ft`) switches
/// to `ENERGY` (`19.5623 ft` vs momentum `19.31 ft`).
const HEC_MOMENTUM_STEP_DROP_TOL_FT: f64 = 0.03;
const HEC_MOMENTUM_STEP_DROP_TOL_M: f64 = HEC_MOMENTUM_STEP_DROP_TOL_FT * FT_TO_M;

/// Deck and roadway outline across one face, in cross-section stations.
#[derive(Debug, Clone, Default)]
pub struct FaceDeck {
    pub stations: Vec<f64>,
    pub low: Vec<f64>,
    pub high: Vec<f64>,
}

impl FaceDeck {
    /// Low and high chord between two breakpoints, or `None` outside the deck.
    fn chords_between(&self, xa: f64, xb: f64) -> Option<[(f64, f64); 2]> {
        let mid = 0.5 * (xa + xb);
        let i = self
            .stations
            .windows(2)
            .position(|w| w[0] <= mid && mid <= w[1] && w[1] > w[0])?;
        let (s0, s1) = (self.stations[i], self.stations[i + 1]);
        let at = |v: &[f64], x: f64| v[i] + (x - s0) / (s1 - s0) * (v[i + 1] - v[i]);
        Some([
            (at(&self.low, xa), at(&self.high, xa)),
            (at(&self.low, xb), at(&self.high, xb)),
        ])
    }
}

/// Pier centred on `station` with a width that varies with elevation.
#[derive(Debug, Clone)]
pub struct FacePier {
    pub station: f64,
    pub elevations: Vec<f64>,
    pub widths: Vec<f64>,
}

impl FacePier {
    fn width_at(&self, z: f64) -> f64 {
        let n = self.elevations.len();
        if n == 0 {
            return 0.0;
        }
        if z <= self.elevations[0] {
            return self.widths[0];
        }
        for i in 1..n {
            if z <= self.elevations[i] {
                let span = self.elevations[i] - self.elevations[i - 1];
                if span < 1e-9 {
                    return self.widths[i];
                }
                let t = (z - self.elevations[i - 1]) / span;
                return self.widths[i - 1] + t * (self.widths[i] - self.widths[i - 1]);
            }
        }
        // HEC-RAS extends the top pier width vertically up to the deck low chord.
        self.widths[n - 1]
    }

    /// Exact strictly-increasing pier obstruction layers up to `z_cap` (the deck low chord) when
    /// pier width is non-increasing with elevation (HEC-RAS standard pier geometry). Vertical
    /// width steps are emitted as separate stacked layers so every [`BlockedObstruction`] has
    /// strictly increasing stations. Returns `None` only for overhanging piers whose width
    /// increases with height.
    fn as_obstructions(&self, z_cap: f64) -> Option<Vec<BlockedObstruction>> {
        let n = self.elevations.len();
        if n == 0 || self.widths.len() != n || self.widths[0] <= 1e-9 {
            return None;
        }
        if !self.widths.windows(2).all(|w| w[1] <= w[0] + 1e-9)
            || !self.elevations.windows(2).all(|z| z[1] >= z[0] - 1e-9)
        {
            return None;
        }
        let mut left: Vec<(f64, f64)> = Vec::with_capacity(n + 1);
        let push_left = |pts: &mut Vec<(f64, f64)>, x: f64, z: f64| {
            let len = pts.len();
            if let Some(last) = pts.last_mut() {
                if (last.0 - x).abs() < 1e-9 {
                    if len == 1 {
                        last.1 = last.1.max(z);
                        return;
                    }
                    if (last.1 - z).abs() < 1e-9 {
                        return;
                    }
                }
            }
            pts.push((x, z));
        };
        let mut reached_cap = false;
        for i in 0..n {
            if self.elevations[i] >= z_cap {
                let w_cap = self.width_at(z_cap);
                if w_cap > 1e-9 {
                    push_left(&mut left, self.station - 0.5 * w_cap, z_cap);
                }
                reached_cap = true;
                break;
            }
            if self.widths[i] > 1e-9 {
                push_left(&mut left, self.station - 0.5 * self.widths[i], self.elevations[i]);
            }
        }
        if !reached_cap {
            let w_top = self.widths[n - 1];
            if w_top > 1e-9 {
                push_left(&mut left, self.station - 0.5 * w_top, z_cap);
            }
        }
        if left.is_empty() {
            return None;
        }
        // Split `left` into strictly increasing runs in `x`; each run mirrors symmetrically around
        // `self.station` into a valid `BlockedObstruction`, and their pointwise maximum equals the
        // exact stepped/tapered pier profile.
        let mut layers: Vec<BlockedObstruction> = Vec::new();
        let mut run: Vec<(f64, f64)> = Vec::new();
        let emit_run = |run: &[(f64, f64)], layers: &mut Vec<BlockedObstruction>| {
            if run.is_empty() {
                return;
            }
            let mut stations = Vec::with_capacity(run.len() * 2);
            let mut elevations = Vec::with_capacity(run.len() * 2);
            for &(x, z) in run {
                stations.push(x);
                elevations.push(z);
            }
            for &(x, z) in run.iter().rev() {
                let xr = 2.0 * self.station - x;
                if stations.last().is_none_or(|&prev| xr > prev + 1e-9) {
                    stations.push(xr);
                    elevations.push(z);
                }
            }
            if stations.len() >= 2 {
                layers.push(BlockedObstruction { stations, elevations });
            }
        };
        for &(x, z) in &left {
            if let Some(&prev) = run.last() {
                if x <= prev.0 + 1e-9 {
                    emit_run(&run, &mut layers);
                    run.clear();
                }
            }
            run.push((x, z));
        }
        emit_run(&run, &mut layers);
        (!layers.is_empty()).then_some(layers)
    }

    /// Length of both sides between two elevations, along their slope.
    fn side_length(&self, bottom: f64, top: f64) -> f64 {
        let mut levels = vec![bottom];
        levels.extend(self.elevations.iter().copied().filter(|z| *z > bottom && *z < top));
        levels.push(top);
        levels.windows(2).map(|w| 2.0 * (w[1] - w[0]).hypot(0.5 * (self.width_at(w[1]) - self.width_at(w[0])))).sum()
    }

    /// Area and first moment about the water surface between `bottom` and `top`.
    fn area_and_moment(&self, bottom: f64, top: f64, wsel: f64) -> (f64, f64) {
        const N: usize = 20;
        let dz = (top - bottom).max(0.0) / N as f64;
        (0..N).fold((0.0, 0.0), |(a, m), i| {
            let z = bottom + (i as f64 + 0.5) * dz;
            let da = self.width_at(z) * dz;
            (a + da, m + da * (wsel - z))
        })
    }
}

/// Section 2 or 3: a cross section together with its lookup table.
pub struct ReachSection<'a> {
    pub table: &'a GeometryTable,
    pub xs: &'a CrossSection,
}

/// Neighboring exit (section 1) or approach (section 4) cross section used by WSPRO.
pub struct WsproNeighbor<'a> {
    pub section: ReachSection<'a>,
    /// Reach lengths `[left, channel, right]` to the adjacent bridge bounding section (m).
    pub lengths: [f64; 3],
    /// Subcritical critical water surface elevation at this section (m).
    pub critical: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LowFlowChoice {
    Energy,
    Momentum,
    Yarnell,
    Wspro,
    /// Largest upstream energy of energy and the methods that are switched on.
    Highest { momentum: bool, yarnell: bool, wspro: bool },
}

pub struct FourSectionBridge<'a> {
    pub upstream: ReachSection<'a>,
    pub downstream: ReachSection<'a>,
    pub deck_up: FaceDeck,
    pub deck_down: FaceDeck,
    /// Shared by the solutions of an unsteady simulation, with the number of this bridge in it.
    pub memory: Option<(std::sync::Arc<StructureMemory>, usize)>,
    pub piers: Vec<FacePier>,
    /// Piers of the downstream face, where they stand at other stations.
    pub piers_down: Option<Vec<FacePier>>,
    /// Solid fill inside the opening, given by its top line in cross-section stations.
    pub abutments: Vec<BlockedObstruction>,
    /// Section 2 to BU, BU to BD, BD to section 3.
    pub lengths: [f64; 3],
    pub contraction: f64,
    pub expansion: f64,
    pub friction: FrictionSlopeMethod,
    pub low_flow: LowFlowChoice,
    pub high_flow_energy: bool,
    /// Pressure flow trigger criterion: true = upstream energy grade line (default),
    /// false = upstream water surface elevation (HEC-RAS "Use EG for Pressure Criteria").
    pub pressure_flow_use_energy: bool,
    /// Include the channel friction force term in bridge momentum steps, matching HEC-RAS's
    /// "Add Friction" momentum option (`Bridge Culvert` field 1).
    pub momentum_add_friction: bool,
    /// Include the channel bed weight term in the momentum balance inside the bridge (`Bu <-> Bd`),
    /// matching HEC-RAS's "Add Weight" momentum option (`Bridge Culvert` field 2).
    pub momentum_add_weight: bool,
    pub drag_coeff: f64,
    pub yarnell_k: f64,
    /// Sluice gate coefficient; 0 uses the HEC-RAS curve.
    pub inlet_coeff: f64,
    pub orifice_coeff: f64,
    /// Metric weir coefficient.
    pub weir_coeff: f64,
    pub max_submergence: f64,
    pub min_weir_elevation: Option<f64>,
    /// WSPRO contracted-opening parameters.
    pub wspro: WsproParams,
    /// Optional downstream exit section (HEC-RAS section 1) and its known WSEL (m) for WSPRO.
    pub wspro_exit: Option<(WsproNeighbor<'a>, f64)>,
    /// Optional upstream approach section (HEC-RAS section 4) for WSPRO.
    pub wspro_approach: Option<WsproNeighbor<'a>>,
    /// Standard-step water-surface convergence tolerance (m), used to mirror HEC-RAS
    /// STDSTPBR's f32 residual tiebreak across ineffective-area branches.
    pub std_step_tol: f64,
    /// Critical levels found so far, as `(section, q.to_bits(), level)`. Start empty.
    pub(crate) critical_levels: std::cell::RefCell<Vec<(Section, u64, f64)>>,
    /// Warning message recorded if a bridge root finder fails to find a valid root and falls back
    /// to critical depth (Audit H-3).
    pub(crate) root_fallback: std::cell::Cell<Option<&'static str>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FourSectionResult {
    pub wsel: f64,
    pub regime: &'static str,
    pub q_weir: f64,
    /// Supercritical tailwater at section 3 when mixed-flow energy or momentum goes critical
    /// inside the bridge and supercritical momentum controls downstream (`B_D_S_MX`).
    pub downstream_super_wsel: Option<f64>,
    /// Updated downstream bounding section WSEL (HEC-RAS section 2) when WSPRO controls.
    pub wsel_downstream: Option<f64>,
    /// Computed upstream approach section WSEL (HEC-RAS section 4) when WSPRO controls.
    pub wsel_approach: Option<f64>,
    /// Set when the requested low-flow method could not be used and another replaced it:
    /// `(requested, used)`.
    pub replaced_method: Option<(&'static str, &'static str)>,
    /// Set when a bridge root-finding step could not find a valid root (residual > tolerance or
    /// bracket exhausted) and fell back to critical depth.
    pub root_fallback_warning: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Props {
    area: f64,
    conveyance: f64,
    alpha: f64,
    top_width: f64,
    /// First moment of the wetted area about the water surface.
    moment: f64,
    pier_area: f64,
    pier_moment: f64,
    /// Hydrostatic first moment of submerged bridge deck and abutments about the water surface
    /// (HEC-RAS R1_STAT / R4_STAT in B_MOMENT).
    deck_moment: f64,
    /// Momentum coefficient of the channel and overbanks together.
    beta: f64,
    /// Mean elevation of the wetted open ground (excluding pier footprints at the bed).
    bed_elevation: f64,
    /// Total wetted width under the opening (including wetted arch spans, excluding pier footprints).
    wetted_width: f64,
}

/// Area, conveyance, first moment of area and momentum coefficient of a section at `wsel` (metric).
pub(crate) struct SectionForce {
    pub area: f64,
    pub conveyance: f64,
    pub moment: f64,
    pub beta: f64,
}

pub(crate) fn section_force(section: &ReachSection<'_>, wsel: f64) -> Option<SectionForce> {
    let row = geometry_row_at_elevation(section.table, Some(section.xs), wsel, None, None);
    let (area, conveyance) = (flow_area_for_row(&row), row.conveyance);
    let p = integrate(section.xs, &FaceDeck::default(), &[], &[], wsel, false);
    (area > 1e-5 && conveyance > 1e-9).then_some(SectionForce { area, conveyance, moment: p.moment, beta: p.beta })
}

/// Maximum cached critical-level entries per `FourSectionBridge` instance (Audit M-4 / L-6).
const MAX_CRITICAL_LEVEL_ENTRIES: usize = 1024;

impl Props {
    #[cfg(test)]
    pub(crate) fn set_test_area(&mut self, area: f64) {
        self.area = area;
    }

    #[cfg(test)]
    pub(crate) fn test_area(&self) -> f64 {
        self.area
    }

    pub(crate) fn mix(&self, other: &Props, t: f64) -> Props {
        let f = |a: f64, b: f64| a + t * (b - a);
        Props {
            area: f(self.area, other.area),
            conveyance: f(self.conveyance, other.conveyance),
            alpha: f(self.alpha, other.alpha),
            top_width: f(self.top_width, other.top_width),
            moment: f(self.moment, other.moment),
            pier_area: f(self.pier_area, other.pier_area),
            pier_moment: f(self.pier_moment, other.pier_moment),
            deck_moment: f(self.deck_moment, other.deck_moment),
            beta: f(self.beta, other.beta),
            bed_elevation: f(self.bed_elevation, other.bed_elevation),
            wetted_width: f(self.wetted_width, other.wetted_width),
        }
    }

    fn velocity_head(&self, q: f64) -> f64 {
        self.alpha * q * q / (2.0 * G_METRIC * self.area * self.area)
    }

    /// Momentum flux plus hydrostatic force, over the unit weight of water.
    fn specific_force(&self, q: f64) -> f64 {
        let beta = if self.beta.is_finite() && self.beta >= 1.0 { self.beta } else { 1.0 };
        beta * q * q / (G_METRIC * self.area) + self.moment
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Section {
    Two,
    Bu,
    Bd,
    /// Bridge faces with over-road and off-deck spans blocked (opening under the deck only),
    /// used in low-flow + weir combination flow.
    BuOpen,
    BdOpen,
    Three,
}

/// Part of a section with its own conveyance: the channel, or a piece of an overbank.
struct Part {
    /// 0 = left overbank, 1 = channel, 2 = right overbank.
    zone: usize,
    start: f64,
    end: f64,
    flow: Zone,
}

#[derive(Default, Clone, Copy)]
struct Zone {
    area: f64,
    perimeter: f64,
    pn15: f64,
}

impl Zone {
    fn conveyance(&self) -> f64 {
        if self.perimeter < 1e-9 || self.area <= 0.0 || self.pn15 <= 0.0 {
            return 0.0;
        }
        let n = (self.pn15 / self.perimeter).powf(2.0 / 3.0);
        self.area * (self.area / self.perimeter).powf(2.0 / 3.0) / n
    }
}

impl FourSectionBridge<'_> {
    fn search_steps(&self) -> usize {
        if self.memory.is_some() { StructureMemory::SEARCH_STEPS } else { SEARCH_STEPS }
    }

    fn face_piers(&self, section: Section) -> &[FacePier] {
        match (section, &self.piers_down) {
            (Section::Two | Section::Bd | Section::BdOpen, Some(piers)) => piers,
            _ => &self.piers,
        }
    }

    fn face(&self, section: Section) -> (&ReachSection<'_>, &FaceDeck) {
        match section {
            Section::Two | Section::Bu | Section::BuOpen => (&self.upstream, &self.deck_up),
            Section::Bd | Section::BdOpen | Section::Three => (&self.downstream, &self.deck_down),
        }
    }

    fn bed(&self, section: Section) -> f64 {
        self.face(section).0.xs.y.iter().copied().fold(f64::INFINITY, f64::min)
    }

    /// Returns `true` when the 1 cm memory grid cell `[lo, hi]` contains any elevation
    /// discontinuity for `section` (low/high deck chords, stepped pier transitions, abutment
    /// vertices, non-permanent ineffective-area triggers, blocked-obstruction crests, or levee
    /// crests) so `StructureMemory` evaluates exact properties instead of interpolating across
    /// the jump (Audit M-4).
    fn cell_crosses_discontinuity(&self, section: Section, lo: f64, hi: f64) -> bool {
        let in_cell = |z: f64| z.is_finite() && z >= lo - 1e-6 && z <= hi + 1e-6;
        let (reach, deck) = self.face(section);
        if reach.table.levee_left.is_some_and(|(_, z)| z.is_some_and(in_cell))
            || reach.table.levee_right.is_some_and(|(_, z)| z.is_some_and(in_cell))
        {
            return true;
        }
        if let Some(flags) = reach.xs.is_overbank.as_ref().filter(|f| f.len() == reach.xs.y.len()) {
            if let Some(first) = flags.iter().position(|&ob| !ob) {
                if in_cell(reach.xs.y[first]) {
                    return true;
                }
            }
            if let Some(last) = flags.iter().rposition(|&ob| !ob) {
                if in_cell(reach.xs.y[last]) {
                    return true;
                }
            }
        }
        if let Some(ineff) = reach.xs.ineffective_flow_areas.as_ref() {
            if ineff
                .left_blocks
                .iter()
                .chain(ineff.right_blocks.iter())
                .any(|b| !b.permanent && in_cell(b.elevation))
            {
                return true;
            }
        }
        if let Some(blocks) = reach.xs.blocked_obstructions.as_ref() {
            if blocks.iter().any(|b| b.elevations.iter().copied().any(in_cell)) {
                return true;
            }
        }
        if !matches!(section, Section::Two | Section::Three) {
            if deck.low.iter().copied().any(in_cell)
                || deck.high.iter().copied().any(in_cell)
                || self.min_weir_elevation.is_some_and(in_cell)
            {
                return true;
            }
            if self
                .face_piers(section)
                .iter()
                .any(|p| p.elevations.iter().copied().any(in_cell))
            {
                return true;
            }
            if self
                .abutments
                .iter()
                .any(|a| a.elevations.iter().copied().any(in_cell))
            {
                return true;
            }
        }
        false
    }

    fn recall(&self, section: Section, moment: bool, wsel: f64, exact: impl Fn(f64) -> Props) -> Props {
        match &self.memory {
            Some((memory, number)) => memory.props(
                (*number, section, moment),
                wsel,
                |lo, hi| self.cell_crosses_discontinuity(section, lo, hi),
                exact,
            ),
            None => exact(wsel),
        }
    }

    fn exact_props_raw(&self, section: Section, wsel: f64) -> Props {
        match section {
            Section::Two | Section::Three => {
                let (reach, _) = self.face(section);
                let row = geometry_row_at_elevation(reach.table, Some(reach.xs), wsel, None, None);
                Props {
                    area: flow_area_for_row(&row),
                    conveyance: row.conveyance,
                    alpha: row.alpha,
                    top_width: row.top_width,
                    ..Props::default()
                }
            }
            Section::Bu | Section::Bd => {
                let (reach, deck) = self.face(section);
                integrate(reach.xs, deck, self.face_piers(section), &self.abutments, wsel, false)
            }
            Section::BuOpen | Section::BdOpen => {
                let (reach, deck) = self.face(section);
                integrate(reach.xs, deck, self.face_piers(section), &self.abutments, wsel, true)
            }
        }
    }

    fn exact_props(&self, section: Section, wsel: f64) -> Option<Props> {
        let p = self.exact_props_raw(section, wsel);
        (p.area > 1e-5 && p.conveyance > 1e-9).then_some(p)
    }

    fn props(&self, section: Section, wsel: f64) -> Option<Props> {
        let p = self.recall(section, false, wsel, |w| self.exact_props_raw(section, w));
        (p.area > 1e-5 && p.conveyance > 1e-9).then_some(p)
    }

    /// [`Self::props`] with the first moment of area and momentum coefficient `beta`.
    fn force_props(&self, section: Section, wsel: f64) -> Option<Props> {
        let mut p = self.props(section, wsel)?;
        if matches!(section, Section::Two | Section::Three) {
            let xs = self.face(section).0.xs;
            let exact = |w: f64| integrate(xs, &FaceDeck::default(), &[], &[], w, false);
            let integrated = self.recall(section, true, wsel, exact);
            p.moment = integrated.moment;
            p.beta = integrated.beta;
        }
        Some(p)
    }
    fn low_chord_max(&self, section: Section) -> f64 {
        self.face(section).1.low.iter().copied().fold(f64::NEG_INFINITY, f64::max)
    }

    /// Seed a pre-computed critical water surface elevation (for example from the reach's
    /// parabolic critical-depth sweep at bounding sections `Two` and `Three`).
    pub(crate) fn seed_critical(&self, section: Section, q: f64, level: f64) {
        let q_bits = q.to_bits();
        let mut levels = self.critical_levels.borrow_mut();
        if let Some(entry) = levels.iter_mut().find(|k| k.0 == section && k.1 == q_bits) {
            entry.2 = level;
        } else {
            if levels.len() >= MAX_CRITICAL_LEVEL_ENTRIES {
                levels.clear();
            }
            levels.push((section, q_bits, level));
        }
    }

    /// Water level of least energy. Inside the bridge the search stops at the deck for open-only
    /// faces (`BuOpen`/`BdOpen`), while full faces (`Bu`/`Bd`) search across the full cross
    /// section using smooth interior minima so the low-chord lid step does not create a false
    /// cliff minimum.
    fn critical(&self, section: Section, q: f64) -> f64 {
        let q_bits = q.to_bits();
        let known = self
            .critical_levels
            .borrow()
            .iter()
            .find(|k| k.0 == section && k.1 == q_bits)
            .map(|k| k.2);
        known.unwrap_or_else(|| {
            let level = self.find_critical(section, q);
            let mut levels = self.critical_levels.borrow_mut();
            if levels.len() >= MAX_CRITICAL_LEVEL_ENTRIES {
                levels.clear();
            }
            levels.push((section, q_bits, level));
            level
        })
    }

    fn find_critical(&self, section: Section, q: f64) -> f64 {
        let bed = self.bed(section);
        let ground_top = self.face(section).0.xs.y.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let survey_top = ground_top.max(self.low_chord_max(Section::Bu));
        let top = match section {
            Section::BuOpen | Section::BdOpen => self.low_chord_max(section),
            // Full sections extend with vertical end walls above the surveyed ground top,
            // matching HEC-RAS CRITWS when high flows push critical depth above the survey.
            _ => survey_top + 2.0 * (survey_top - bed).max(5.0),
        };
        let energy = |w: f64| {
            self.props(section, w).map_or(f64::INFINITY, |p| w + p.velocity_head(q))
        };
        let exact_energy = |w: f64| {
            self.exact_props(section, w).map_or(f64::INFINITY, |p| w + p.velocity_head(q))
        };
        let refine_min = |mut low: f64, mut high: f64| -> (f64, f64) {
            let (orig_low, orig_high) = (low, high);
            // Narrow quickly with cached properties, then refine around the minimum using exact
            // properties (golden-section search: 1 exact eval/step) so 1 cm grid knots never pin wc.
            if self.memory.is_some() {
                while high - low > 0.04 {
                    let (a, b) = (low + (high - low) / 3.0, high - (high - low) / 3.0);
                    if energy(a) < energy(b) {
                        high = b;
                    } else {
                        low = a;
                    }
                }
                low = (low - 0.015).max(orig_low);
                high = (high + 0.015).min(orig_high);
            }
            const INV_PHI: f64 = 0.618_033_988_749_894_9;
            let mut c = high - (high - low) * INV_PHI;
            let mut d = low + (high - low) * INV_PHI;
            let mut fc = exact_energy(c);
            let mut fd = exact_energy(d);
            while high - low > 1e-6 {
                if fc < fd {
                    high = d;
                    d = c;
                    fd = fc;
                    c = high - (high - low) * INV_PHI;
                    fc = exact_energy(c);
                } else {
                    low = c;
                    c = d;
                    fc = fd;
                    d = low + (high - low) * INV_PHI;
                    fd = exact_energy(d);
                }
            }
            let w = 0.5 * (low + high);
            (w, exact_energy(w))
        };

        // For full bridge faces (`Bu`/`Bd`), water contacting the underside of the deck creates a
        // discontinuous step-down in alpha and specific energy right at `low_chord_max`. Partition
        // around `low_chord_max` (and `survey_top`) and look for smooth interior local minima
        // (`dE/dy = 0`) matching HEC-RAS's secant critical-depth solver; fall back to global
        // minimum if none exists.
        if matches!(section, Section::Bu | Section::Bd) {
            let low_chord = self.low_chord_max(section);
            let eps = 1e-4;
            let mut segments: Vec<(f64, f64)> = Vec::new();
            if low_chord.is_finite() && low_chord > bed + 2.0 * eps && low_chord < survey_top - 2.0 * eps {
                segments.push((bed + eps, low_chord - eps));
                segments.push((low_chord + eps, survey_top));
                if top > survey_top + 2.0 * eps {
                    segments.push((survey_top, top));
                }
            } else {
                segments.push((bed + eps, survey_top));
                if top > survey_top + 2.0 * eps {
                    segments.push((survey_top, top));
                }
            }
            let total_span = (top - bed).max(1e-3);
            let total_n = self.search_steps().max(80);
            let mut best_smooth: Option<(f64, f64)> = None;
            let mut best_global: Option<(f64, f64, f64, f64)> = None;
            for (seg_lo, seg_hi) in segments {
                let span = seg_hi - seg_lo;
                if span <= 1e-5 {
                    continue;
                }
                let n_seg = (((span / total_span) * total_n as f64).ceil() as usize).max(16);
                let step = span / n_seg as f64;
                let samples: Vec<(f64, f64)> = (0..=n_seg)
                    .map(|i| {
                        let w = (seg_lo + i as f64 * step).min(seg_hi);
                        (w, energy(w))
                    })
                    .collect();
                // Check for a smooth interior minimum inside the first or last sub-interval
                // (e.g. just above `low_chord` where water contacts the bridge deck ceiling and
                // specific energy dips before rising within one coarse grid step, as on Wailupe
                // Bridge .595 BU at 35.06 ft vs low_chord 35.00 ft).
                if samples.len() >= 2
                    && samples[0].1.is_finite()
                    && samples[1].1.is_finite()
                    && samples[0].1 < samples[1].1
                {
                    let (rw, re) = refine_min(samples[0].0, samples[1].0);
                    if rw > samples[0].0 + 1e-4
                        && re.is_finite()
                        && re < samples[0].1
                        && best_smooth.is_none_or(|b| re < b.1)
                    {
                        best_smooth = Some((rw, re));
                    }
                }
                if samples.len() >= 2 {
                    let last = samples.len() - 1;
                    if samples[last].1.is_finite()
                        && samples[last - 1].1.is_finite()
                        && samples[last].1 < samples[last - 1].1
                    {
                        let (rw, re) = refine_min(samples[last - 1].0, samples[last].0);
                        if rw < samples[last].0 - 1e-4
                            && re.is_finite()
                            && re < samples[last].1
                            && best_smooth.is_none_or(|b| re < b.1)
                        {
                            best_smooth = Some((rw, re));
                        }
                    }
                }
                for (k, &(w, e)) in samples.iter().enumerate() {
                    if e.is_finite()
                        && best_global.is_none_or(|g| e < g.1)
                    {
                        let lo = if k > 0 { samples[k - 1].0 } else { seg_lo };
                        let hi = if k + 1 < samples.len() { samples[k + 1].0 } else { seg_hi };
                        best_global = Some((w, e, lo, hi));
                    }
                    if k > 0
                        && k + 1 < samples.len()
                        && e.is_finite()
                        && samples[k - 1].1.is_finite()
                        && samples[k + 1].1.is_finite()
                        && e <= samples[k - 1].1
                        && e < samples[k + 1].1
                    {
                        let (rw, re) = refine_min(samples[k - 1].0, samples[k + 1].0);
                        if re.is_finite() && best_smooth.is_none_or(|b| re < b.1) {
                            best_smooth = Some((rw, re));
                        }
                    }
                }
            }
            if let Some((w, _)) = best_smooth {
                return w;
            }
            if let Some((_, _, lo, hi)) = best_global {
                return refine_min(lo, hi).0;
            }
            return top;
        }

        let n = self.search_steps();
        let step = (top - bed).max(1e-3) / n as f64;
        let best = (1..=n)
            .map(|i| bed + i as f64 * step)
            .map(|w| (w, energy(w)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(top, |(w, _)| w);
        let (low, high) = ((best - step).max(bed), (best + step).min(top));
        refine_min(low, high).0
    }

    fn high_chord_max(&self, section: Section) -> f64 {
        self.face(section).1.high.iter().copied().fold(f64::NEG_INFINITY, f64::max)
    }

    /// Geometry-sized upper bound for a subcritical search above `base` (m), ensuring tall
    /// embankments, high chords, and large upstream energy heads are covered (Audit H-3).
    fn subcritical_search_end(&self, section: Section, base: f64, q: f64) -> f64 {
        let ground_top = self
            .face(section)
            .0
            .xs
            .y
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max);
        let deck_top = self.high_chord_max(section);
        let geom_top = ground_top.max(deck_top);
        let hv = self
            .props(section, base)
            .map_or(0.0, |p| p.velocity_head(q))
            .clamp(0.0, 200.0);
        let top = if geom_top.is_finite() { base.max(geom_top) } else { base };
        top + 15.0 + hv
    }

    /// First water level going away from `start` toward `end` where `residual` crosses zero AND
    /// satisfies `|residual(w*)| <= tol`. False roots at discontinuities (low chords, ineffective
    /// triggers, dry/wet edges) are rejected so scanning continues to the next bracket (Audit H-3).
    fn root_from_tol(
        &self,
        start: f64,
        end: f64,
        residual: impl Fn(f64) -> Option<f64>,
        tol: f64,
    ) -> Option<f64> {
        let span = (end - start).abs();
        if span <= 1e-12 {
            return residual(start).filter(|r| r.abs() <= tol).map(|_| start);
        }
        let steps = self
            .search_steps()
            .max((span / 0.035).ceil() as usize)
            .min(3000);
        let step = (end - start) / steps as f64;
        let mut a = start;
        let mut ra = residual(a);
        if let Some(x) = ra {
            if x.abs() <= tol && x == 0.0 {
                return Some(a);
            }
        }
        for i in 1..=steps {
            let b = start + i as f64 * step;
            let rb = residual(b);
            if let (Some(x), Some(y)) = (ra, rb) {
                if x == 0.0 {
                    return Some(a);
                }
                if x * y <= 0.0 {
                    let cand = refine((a, x), (b, y), |w| residual(w));
                    if residual(cand).is_some_and(|r| r.is_finite() && r.abs() <= tol) {
                        return Some(cand);
                    }
                }
            }
            (a, ra) = (b, rb);
        }
        None
    }

    /// Subcritical root search starting at `start`: tries the local `[start, start + 15 m]` window
    /// first (avoiding unnecessary far-above-deck evaluations) and expands through `initial_end`
    /// up to 500 m whenever the residual remains negative (large backwater > 15 m, Audit H-3).
    fn root_from_subcritical(
        &self,
        start: f64,
        initial_end: f64,
        residual: impl Fn(f64) -> Option<f64>,
        tol: f64,
    ) -> Option<f64> {
        let mut lo = start;
        let mut hi = start + 15.0;
        if let Some(w) = self.root_from_tol(lo, hi, &residual, tol) {
            return Some(w);
        }
        if initial_end > hi + 1e-6 && residual(hi).is_some_and(|r| r < 0.0) {
            lo = hi;
            hi = initial_end;
            if let Some(w) = self.root_from_tol(lo, hi, &residual, tol) {
                return Some(w);
            }
        }
        for _ in 0..5 {
            let r_hi = residual(hi);
            if !r_hi.is_some_and(|r| r < 0.0) || hi - start >= 500.0 {
                break;
            }
            let span = (hi - start).max(15.0);
            lo = hi;
            hi = (start + (span * 2.0).min(500.0)).max(lo + 15.0);
            if let Some(w) = self.root_from_tol(lo, hi, &residual, tol) {
                return Some(w);
            }
        }
        None
    }

    /// Finds a physical monotone upward crossing (`residual` stepping from `< 0` to `> 0`) within
    /// `max_jump` (e.g. `0.05 m` < HEC-RAS `Max Error Tol` 0.3 ft) when a natural overbank ridge
    /// merge or bridge deck soffit causes a tiny conveyance step with no continuous `|r| <= 1e-4`
    /// root anywhere in the subcritical window. Never accepts downward jumps or dry/wet edges.
    fn subcritical_step_crossing(
        &self,
        start: f64,
        end: f64,
        residual: impl Fn(f64) -> Option<f64>,
        max_jump: f64,
    ) -> Option<f64> {
        let span = (end - start).abs();
        if span <= 1e-12 {
            return None;
        }
        let steps = self.search_steps().max((span / 0.035).ceil() as usize).min(3000);
        let step = (end - start) / steps as f64;
        let mut a = start;
        let mut ra = residual(a);
        for i in 1..=steps {
            let b = start + i as f64 * step;
            let rb = residual(b);
            if let (Some(x), Some(y)) = (ra, rb) {
                let (r_lo, r_hi) = if a < b { (x, y) } else { (y, x) };
                if r_lo < 0.0 && r_hi > 0.0 {
                    let mut cand = refine((a, x), (b, y), |w| residual(w));
                    if let Some(r) = residual(cand) {
                        if r.is_finite() && r.abs() <= max_jump {
                            // At an upward step discontinuity (r(z-) < 0 < r(z+)), midpoint
                            // rounding of `refine` can arbitrarily land on z- or z+. Step onto
                            // the upper side (r >= 0) so energy is deterministically conserved
                            // (`EG >= EG_1 + HL`, matching HEC-RAS WSCHECK `w - r` upward step).
                            if r < -1e-4 {
                                let cand_hi = cand + 1e-6;
                                if residual(cand_hi).is_some_and(|rh| {
                                    rh.is_finite() && rh >= 0.0 && rh <= max_jump
                                }) {
                                    cand = cand_hi;
                                }
                            }
                            return Some(cand);
                        }
                    }
                }
            }
            (a, ra) = (b, rb);
        }
        None
    }

    /// First water level going away from critical depth where `residual` crosses zero within 1e-4.
    fn root_from(&self, start: f64, end: f64, residual: impl Fn(f64) -> Option<f64>) -> Option<f64> {
        self.root_from_tol(start, end, residual, 1e-4)
    }

    fn length_between(&self, a: Section, b: Section) -> f64 {
        match (a, b) {
            (Section::Two, _) | (_, Section::Two) => self.lengths[0],
            (Section::Three, _) | (_, Section::Three) => self.lengths[2],
            _ => self.lengths[1],
        }
    }

    /// Energy step from a known section to its neighbour. `subcritical` steps go upstream.
    /// Falls back to critical depth when the energy equation has no answer in that regime.
    fn energy_step(&self, from: Section, w1: f64, to: Section, q: f64, subcritical: bool) -> f64 {
        self.energy_step_flow(from, w1, q, to, q, subcritical)
    }

    /// Energy step with distinct discharges `q1` at `from` and `q2` at `to` (used when flow
    /// splits between the bridge opening `q_open` and the roadway weir `q_weir`, while bounding
    /// sections `Section::Two` and `Section::Three` carry total flow `q_total`).
    fn energy_step_flow(
        &self,
        from: Section,
        w1: f64,
        q1: f64,
        to: Section,
        q2: f64,
        subcritical: bool,
    ) -> f64 {
        let critical = self.critical(to, q2);
        let Some(p1) = self.props(from, w1) else {
            return critical;
        };
        let (h1, length) = (p1.velocity_head(q1), self.length_between(from, to));
        let residual = |w2: f64| {
            let p2 = self.props(to, w2)?;
            let h2 = p2.velocity_head(q2);
            let sf = self.friction.slope(q1, p1.conveyance, q2, p2.conveyance, subcritical)?;
            let (upstream, downstream) = if subcritical { (h2, h1) } else { (h1, h2) };
            let c = if downstream > upstream { self.contraction } else { self.expansion };
            let loss = length * sf + c * (h2 - h1).abs();
            let sign = if subcritical { 1.0 } else { -1.0 };
            Some(w2 + h2 - (w1 + h1 + sign * loss))
        };
        let end = if subcritical {
            self.subcritical_search_end(to, critical.max(w1), q2)
        } else {
            self.bed(to) + 1e-4
        };
        // HEC-RAS STDSTPBR checks for multiple subcritical solutions when a bounding section
        // has non-permanent ineffective flow areas. When two balanced solutions straddle an
        // ineffective trigger (`r_low < z_trig < r_high`), adopt the overtopped root when it
        // needs less energy or when the lower branch's energy already overtops the roadway crest.
        if subcritical && matches!(to, Section::Two | Section::Three) {
            let triggers =
                non_permanent_ineff_triggers(self.face(to).0.xs.ineffective_flow_areas.as_ref());
            if !triggers.is_empty() {
                let mut bounds = vec![critical];
                bounds.extend(triggers.iter().copied().filter(|&z| z > critical + 1e-4 && z < end));
                bounds.push(end);
                let mut roots: Vec<f64> = Vec::new();
                for w in bounds.windows(2) {
                    let lo = w[0] + if w[0] > critical { 1e-4 } else { 0.0 };
                    let hi = w[1] - if w[1] < end { 1e-4 } else { 0.0 };
                    if hi <= lo {
                        continue;
                    }
                    if let Some(r) = self.root_from(lo, hi, &residual) {
                        if residual(r).is_some_and(|v| v.abs() < 1e-3) {
                            roots.push(r);
                        }
                    }
                }
                if roots.len() == 1 {
                    return roots[0];
                }
                if roots.len() >= 2 {
                    let r_low = roots[0];
                    let r_high = *roots.last().unwrap();
                    let eg_low = self.energy_grade(to, r_low, q2);
                    let eg_high = self.energy_grade(to, r_high, q2);
                    let roadway_crest = self.min_weir_elevation();
                    let trig = triggers
                        .iter()
                        .copied()
                        .find(|&z| r_low < z && z < r_high)
                        .unwrap_or(roadway_crest);
                    // Mirror HEC-RAS STDSTPBR's f32 residual tiebreak (see steady.rs TOP_ERR_TIE_M):
                    // when Std Step Tol is tight (<= ~0.00016 ft), both branches converge to 0.0000
                    // in f32 and `|err_top| <= |err_best|` selects the upper branch.
                    let top_err_ties = self.std_step_tol <= 5e-5;
                    let over_trig_in_high_flow = matches!(from, Section::Bu)
                        && w1 >= self.low_chord_max(Section::Bu) - 1e-4
                        && eg_low >= trig - 1e-4;
                    if eg_high <= eg_low + 1e-6
                        || eg_low >= roadway_crest - 1e-4
                        || top_err_ties
                        || over_trig_in_high_flow
                    {
                        return r_high;
                    }
                    return r_low;
                }
            }
        }
        if subcritical {
            // For submerged bridge faces (`Bd`/`Bu`), if `find_critical` jumped above the deck
            // high chord to the over-roadway minimum while an exact subcritical root exists in
            // the pressurized under-deck band `[low_chord, high_chord]`, adopt that under-deck
            // root first (matching HEC-RAS B_STDSTP starting from the subcritical tailwater).
            if matches!(to, Section::Bd | Section::Bu) {
                let low_chord = self.low_chord_max(to);
                let high_chord = self.min_weir_elevation();
                if w1 < high_chord && critical > high_chord && high_chord > low_chord + 2e-4 {
                    let lo = low_chord + 1e-4;
                    let hi = high_chord - 1e-4;
                    let closed_band = match (self.props(to, lo), self.props(to, hi)) {
                        (Some(p_lo), Some(p_hi)) if p_lo.area > 1e-6 => {
                            (p_hi.area - p_lo.area).abs() <= 1e-3 * p_lo.area
                        }
                        _ => false,
                    };
                    if closed_band {
                        if let (Some(r_lo), Some(r_hi)) = (residual(lo), residual(hi)) {
                            if r_lo <= 0.0 && r_hi >= 0.0 {
                                if let Some(root) = self.root_from(lo, hi, &residual) {
                                    return root;
                                }
                            }
                        }
                    }
                }
            }
            // Run HEC-RAS's `B_STDSTP` subcritical trial sequence (`STD_REAL` + `WSCHECK`) on
            // bridge energy steps (`Bd`, `Bu`, `Two`), capping below `high_chord` when a
            // pressurized under-deck root is bracketed (matching `STDSTPBR` and preventing secant
            // leaps over submerged decks). Falls back to the exact-root solver below whenever
            // `bridge_subcritical_trials` returns `None` (no wet trial, or `CriticalDepth` when
            // `residual(critical) < 0`).
            if matches!(to, Section::Bd | Section::Bu | Section::Two) {
                let high_chord_cap = if matches!(to, Section::Bd | Section::Bu) {
                    let hc = self.min_weir_elevation();
                    if hc.is_finite()
                        && hc > critical + 2e-4
                        && residual(critical).is_some_and(|r| r <= 0.0)
                        && residual(hc - 1e-4).is_some_and(|r| r >= 0.0)
                    {
                        Some(hc - 1e-4)
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(w) = crate::solvers::steady::std_step::bridge_subcritical_trials(
                    self.bed(to),
                    self.bed(from),
                    w1,
                    critical,
                    high_chord_cap,
                    self.std_step_tol,
                    &residual,
                ) {
                    return w;
                }
            }
            match residual(critical) {
                // More energy is needed than there is: the flow passes through critical depth.
                Some(r) if r >= 0.0 => critical,
                _ => self
                    .root_from_subcritical(critical, end, &residual, 1e-4)
                    .or_else(|| self.subcritical_step_crossing(critical, end, &residual, 0.05))
                    .unwrap_or_else(|| {
                        self.root_fallback.set(Some(
                            "bridge energy root finder failed to converge and fell back to critical depth",
                        ));
                        critical
                    }),
            }
        } else {
            // In supercritical flow, moving below critical increases velocity head h2, which can
            // reduce expansion loss c_exp * (h1 - h2) faster than EG(w2) rises near critical depth.
            // Scanning upward from bed toward critical selects the physical supercritical branch
            // (d(residual)/dw < 0) rather than an expansion-induced upper root near critical depth.
            if let Some(root) = self.root_from(end, critical, &residual) {
                return root;
            }
            // When no exact supercritical root exists, HEC-RAS WSCHECK accepts the minimum-error
            // computed water surface (`w_min - residual(w_min)`) if its error is within the
            // 0.10 ft supercritical minimum-error tolerance and it stays below critical depth.
            const SUPER_MIN_ERROR_TOL_M: f64 = 0.10 * 0.3048;
            let n = self.search_steps();
            let step = (critical - end) / n as f64;
            let mut best: Option<(f64, f64)> = None;
            for i in 1..n {
                let w = end + i as f64 * step;
                if let Some(r) = residual(w) {
                    if best.is_none_or(|(_, br)| r.abs() < br.abs()) {
                        best = Some((w, r));
                    }
                }
            }
            if let Some((w_coarse, _)) = best {
                let mut lo = (w_coarse - step).max(end);
                let mut hi = (w_coarse + step).min(critical);
                let phi = 0.5 * (5.0_f64.sqrt() - 1.0);
                let mut x1 = hi - phi * (hi - lo);
                let mut x2 = lo + phi * (hi - lo);
                let mut f1 = residual(x1).map_or(f64::INFINITY, f64::abs);
                let mut f2 = residual(x2).map_or(f64::INFINITY, f64::abs);
                for _ in 0..40 {
                    if (hi - lo).abs() < 1e-7 {
                        break;
                    }
                    if f1 < f2 {
                        hi = x2;
                        x2 = x1;
                        f2 = f1;
                        x1 = hi - phi * (hi - lo);
                        f1 = residual(x1).map_or(f64::INFINITY, f64::abs);
                    } else {
                        lo = x1;
                        x1 = x2;
                        f1 = f2;
                        x2 = lo + phi * (hi - lo);
                        f2 = residual(x2).map_or(f64::INFINITY, f64::abs);
                    }
                }
                let w_min = 0.5 * (lo + hi);
                let r_crit = residual(critical);
                if let Some(r_min) = residual(w_min) {
                    let interior_min = w_min < critical - 1e-3
                        && r_crit.is_none_or(|rc| r_min.abs() < rc.abs() - 1e-4);
                    let ws_comp = w_min - r_min;
                    if interior_min
                        && r_min.abs() <= SUPER_MIN_ERROR_TOL_M
                        && ws_comp <= critical
                        && ws_comp > end
                    {
                        return ws_comp;
                    }
                }
            }
            critical
        }
    }

    /// Mean bed elevation at critical depth (`WSEL_c - A_c / T_c`), matching HEC-RAS's
    /// channel bed slope calculation for the momentum weight term (`W_x`).
    fn momentum_bed_elevation(&self, section: Section, q: f64) -> f64 {
        let wc = self.critical(section, q);
        if let Some(p) = self.exact_props(section, wc) {
            if p.wetted_width > 1e-9 {
                return wc - p.area / p.wetted_width;
            }
        }
        self.bed(section)
    }

    /// Mean bed rise across the main channel caused by bridge abutments encroaching inside the
    /// channel banks below the main-channel critical depth for the channel discharge share
    /// `q_ch = q * K_ch / K_tot`. Used for HEC-RAS's `WEIGHT` term on the approach (`Bu -> Two`)
    /// and exit (`Three -> Bd`) momentum steps when `Add Weight` is enabled.
    fn abutment_channel_bed_rise(&self, reach: &ReachSection<'_>, w_stage: f64, q: f64) -> f64 {
        let xs = reach.xs;
        if self.abutments.is_empty() || xs.x.len() < 2 {
            return 0.0;
        }
        let Some((bank_l, bank_r)) =
            xs.is_overbank.as_ref().filter(|f| f.len() == xs.x.len()).and_then(|flags| {
                let first = flags.iter().position(|&f| !f)?;
                let last = flags.iter().rposition(|&f| !f)?;
                Some((xs.x[first], xs.x[last]))
            })
        else {
            return 0.0;
        };
        let ch_width = bank_r - bank_l;
        if ch_width <= 1e-6 {
            return 0.0;
        }
        let row = geometry_row_at_elevation(reach.table, Some(xs), w_stage, None, None);
        let k_ch = (row.conveyance - row.conveyance_left - row.conveyance_right).max(0.0);
        let q_ch = if row.conveyance > 1e-9 && k_ch > 1e-9 {
            q * (k_ch / row.conveyance).clamp(0.0, 1.0)
        } else {
            q
        };
        let abut_slice = Some(self.abutments.as_slice());
        let mut breaks: Vec<f64> = vec![bank_l, bank_r];
        breaks.extend(xs.x.iter().copied().filter(|&x| x > bank_l && x < bank_r));
        for a in &self.abutments {
            breaks.extend(a.stations.iter().copied().filter(|&x| x > bank_l && x < bank_r));
        }
        breaks.sort_by(|a, b| a.total_cmp(b));
        breaks.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        let mut ch_bed = f64::INFINITY;
        let mut ch_top = f64::NEG_INFINITY;
        let mut segs: Vec<(f64, f64, f64, f64, f64)> = Vec::new();
        for seg in breaks.windows(2) {
            let dx = seg[1] - seg[0];
            if dx <= 1e-9 {
                continue;
            }
            let eps = 1e-6 * dx;
            let ga = ground_between(xs, seg[0], eps);
            let gb = ground_between(xs, seg[1], -eps);
            let aa = obstruction_top_at(seg[0] + eps, abut_slice).map_or(ga, |t| t.max(ga));
            let ab = obstruction_top_at(seg[1] - eps, abut_slice).map_or(gb, |t| t.max(gb));
            ch_bed = ch_bed.min(ga).min(gb);
            ch_top = ch_top.max(ga).max(gb).max(aa).max(ab);
            segs.push((dx, ga, gb, aa, ab));
        }
        if !ch_bed.is_finite() {
            return 0.0;
        }
        let has_abut = segs.iter().any(|&(_, ga, gb, aa, ab)| aa > ga + 1e-12 || ab > gb + 1e-12);
        if !has_abut {
            return 0.0;
        }
        // Main-channel critical water level for `q_ch` (unobstructed channel between bank_l..bank_r).
        let ch_area = |w: f64| -> f64 {
            let mut a = 0.0;
            for &(dx, ga, gb, _, _) in &segs {
                if w <= ga && w <= gb {
                    continue;
                }
                if w >= ga && w >= gb {
                    a += dx * (w - 0.5 * (ga + gb));
                } else {
                    let t = ((w - ga) / (gb - ga)).clamp(0.0, 1.0);
                    let wet = if w > ga { t * dx } else { (1.0 - t) * dx };
                    let depth = (w - ga.min(gb)).max(0.0);
                    a += 0.5 * wet * depth;
                }
            }
            a
        };
        let eg_ch = |w: f64| -> f64 {
            let a = ch_area(w);
            if a <= 1e-9 {
                f64::INFINITY
            } else {
                w + (q_ch / a).powi(2) / (2.0 * G_METRIC)
            }
        };
        let mut lo = ch_bed + 1e-4;
        let mut hi = ch_top.max(w_stage) + 10.0;
        for _ in 0..40 {
            let m1 = lo + (hi - lo) / 3.0;
            let m2 = hi - (hi - lo) / 3.0;
            if eg_ch(m1) < eg_ch(m2) {
                hi = m2;
            } else {
                lo = m1;
            }
        }
        let w = 0.5 * (lo + hi);
        let mut area = 0.0;
        for &(dx, ga, gb, aa, ab) in &segs {
            if aa <= ga + 1e-12 && ab <= gb + 1e-12 {
                continue;
            }
            let mut cuts = vec![0.0, 1.0];
            let lines = [(ga, gb), (aa, ab), (w, w)];
            for i in 0..lines.len() {
                for j in 0..i {
                    let (da, db) = (lines[i].0 - lines[j].0, lines[i].1 - lines[j].1);
                    if da * db < 0.0 {
                        cuts.push(da / (da - db));
                    }
                }
            }
            cuts.sort_by(|a, b| a.total_cmp(b));
            for c in cuts.windows(2).filter(|c| c[1] - c[0] > 1e-9) {
                let tm = 0.5 * (c[0] + c[1]);
                let g = ga + tm * (gb - ga);
                let a = aa + tm * (ab - aa);
                let top = a.min(w);
                let bot = g.min(w);
                if top > bot {
                    area += (c[1] - c[0]) * dx * (top - bot);
                }
            }
        }
        area / ch_width
    }

    fn momentum_step_weighted(
        &self,
        from: Section,
        w1: f64,
        to: Section,
        q: f64,
        add_weight: bool,
    ) -> f64 {
        let critical = self.critical(to, q);
        let length = self.length_between(from, to);
        // Bed weight acts across all three bridge steps when enabled by "Add Weight": inside the
        // bridge (Bd -> Bu) from mean critical bed slope, and across the exit/approach steps
        // (Three -> Bd and Bu -> Two) when sloping abutments raise the main-channel bed.
        let bed_drop = if add_weight {
            match (from, to) {
                (Section::Bd, Section::Bu) => {
                    self.momentum_bed_elevation(to, q) - self.momentum_bed_elevation(from, q)
                }
                (Section::Three, Section::Bd) => {
                    self.abutment_channel_bed_rise(&self.downstream, w1, q)
                }
                (Section::Bu, Section::Two) => {
                    -self.abutment_channel_bed_rise(&self.upstream, w1, q)
                }
                _ => 0.0,
            }
        } else {
            0.0
        };
        let Some(p1) = self.force_props(from, w1) else {
            return critical;
        };
        let residual = |w2: f64| {
            let p2 = self.force_props(to, w2)?;
            let target = match (from, to) {
                (Section::Three, _) => p1.specific_force(q) - p2.pier_moment - p2.deck_moment,
                (_, Section::Two) => {
                    let deck_m = if w2 < w1 {
                        self.props(from, w2).map_or(0.0, |p| p.deck_moment)
                    } else {
                        p1.deck_moment
                    };
                    // HEC-RAS Ch. 5 Eq. 5-7: pier drag F_D = 0.5 * C_D * A_p * V_3^2 / g
                    // evaluates the obstructed pier area A_p at the upstream WSEL (w2).
                    let pier_area_up = self.props(from, w2).map_or(p1.pier_area, |p| p.pier_area);
                    p1.specific_force(q)
                        + p1.pier_moment
                        + deck_m
                        + 0.5 * self.drag_coeff * pier_area_up * q * q
                            / (G_METRIC * p2.area * p2.area)
                }
                _ => p1.specific_force(q),
            };
            let fric_term = if self.momentum_add_friction {
                (2.0 * q / (p1.conveyance + p2.conveyance)).powi(2) * length
            } else {
                0.0
            };
            // Friction holds the water back and the bed slope carries it along.
            let outside = 0.5 * (p1.area + p2.area) * (fric_term - bed_drop);
            Some(p2.specific_force(q) - target - outside)
        };
        let mom_tol = 1e-4 * p1.specific_force(q).abs().max(1.0);
        let end = self.subcritical_search_end(to, critical.max(w1), q);
        match residual(critical) {
            Some(r) if r >= 0.0 => critical,
            _ => self
                .root_from_subcritical(critical, end, residual, mom_tol)
                .unwrap_or_else(|| {
                    self.root_fallback.set(Some(
                        "bridge momentum root finder failed to converge and fell back to critical depth",
                    ));
                    critical
                }),
        }
    }

    /// Supercritical downstream momentum step (`Two -> Bu -> Bd -> Three`) for Class C momentum
    /// flow and HEC-RAS `B_D_S_MX` when Class B momentum passes through critical depth inside the
    /// bridge. Returns `None` when there is no supercritical momentum balance below critical depth
    /// (HEC-RAS `NOT ENOUGH MOMENTUM FOR VALID ANSWER FOR THE GIVEN FLOW REGIME`).
    fn momentum_step_down_opt(&self, from: Section, w1: f64, to: Section, q: f64) -> Option<f64> {
        let critical = self.critical(to, q);
        let length = self.length_between(from, to);
        // Bed weight acts inside the bridge (Bu -> Bd) when enabled by "Add Weight"; HEC-RAS sets
        // WEIGHT = 0 across the short approach and exit transitions (Two -> Bu and Bd -> Three).
        let bed_drop = if self.momentum_add_weight && matches!((from, to), (Section::Bu, Section::Bd)) {
            self.momentum_bed_elevation(from, q) - self.momentum_bed_elevation(to, q)
        } else {
            0.0
        };
        let p1 = self.force_props(from, w1)?;
        let residual = |w2: f64| {
            let p2 = self.force_props(to, w2)?;
            let friction = if self.momentum_add_friction {
                let sf = (2.0 * q / (p1.conveyance + p2.conveyance)).powi(2);
                0.5 * (p1.area + p2.area) * sf * length
            } else {
                0.0
            };
            let weight = 0.5 * (p1.area + p2.area) * bed_drop;
            let structure_net = match (from, to) {
                (Section::Two, Section::Bu) => {
                    // Upstream pier and deck/abutment hydrostatic forces plus pier drag oppose
                    // downstream flow (HEC-RAS Ch. 5, Eq. 5-6 / 5-7): pier drag evaluates the
                    // obstructed pier area A_p at the upstream section WSEL (w1).
                    let pier_area_up =
                        self.props(Section::Bu, w1).map_or(p2.pier_area, |p| p.pier_area);
                    p2.pier_moment
                        + p2.deck_moment
                        + 0.5 * self.drag_coeff * pier_area_up * q * q
                            / (G_METRIC * p1.area * p1.area)
                }
                (Section::Bd, Section::Three) => -p1.pier_moment - p1.deck_moment,
                _ => 0.0,
            };
            // Downstream balance: SF_2 + F_fric - F_weight + F_structure_net = SF_1.
            Some(p2.specific_force(q) + friction - weight + structure_net - p1.specific_force(q))
        };
        // Scan upward from bed toward critical depth so pier drag on Two -> Bu selects the
        // physical supercritical branch (d(residual)/dy < 0) rather than a drag-induced upper
        // root where faster approach flow would deepen the opening.
        let mom_tol = 1e-4 * p1.specific_force(q).abs().max(1.0);
        self.root_from_tol(self.bed(to) + 1e-4, critical, residual, mom_tol)
    }

    fn momentum_step_down(&self, from: Section, w1: f64, to: Section, q: f64) -> f64 {
        let critical = self.critical(to, q);
        self.momentum_step_down_opt(from, w1, to, q).unwrap_or(critical)
    }

    fn mixed_specific_force(&self, section: Section, wsel: f64, q: f64) -> Option<f64> {
        let p = self.force_props(section, wsel)?;
        let beta = if p.beta.is_finite() && p.beta >= 1.0 { p.beta } else { 1.0 };
        Some(beta * q * q / (G_METRIC * p.area) + p.moment)
    }

    fn energy_grade(&self, section: Section, w: f64, q: f64) -> f64 {
        self.props(section, w).map_or(w, |p| w + p.velocity_head(q))
    }

    /// Deepest water level at section 2 that carries the given energy.
    fn level_for_energy(&self, energy: f64, q: f64) -> f64 {
        let critical = self.critical(Section::Two, q);
        let top = energy.max(critical) + 1e-6;
        let res = |w: f64| Some(self.energy_grade(Section::Two, w, q) - energy);
        self.root_from_tol(top, critical, &res, 1e-4)
            .or_else(|| self.subcritical_step_crossing(top, critical, &res, 0.05))
            .unwrap_or_else(|| {
                if !energy.is_finite() || self.energy_grade(Section::Two, critical, q) < energy {
                    self.root_fallback.set(Some(
                        "bridge energy-level root finder failed to converge and fell back to critical depth",
                    ));
                }
                critical
            })
    }

    /// Subcritical water level at section 2 for sluice-gate pressure flow (`B_PR_SL`), which
    /// searches upward from critical depth on continuous intervals so a genuine lower branch
    /// below a non-permanent ineffective trigger is found before an overtopped branch, while
    /// never trapping on a downward jump discontinuity at the trigger elevation.
    fn level_for_energy_sluice(&self, energy: f64, q: f64) -> f64 {
        let critical = self.critical(Section::Two, q);
        let top = energy.max(critical) + 1e-6;
        let residual = |w: f64| Some(self.energy_grade(Section::Two, w, q) - energy);
        let triggers =
            non_permanent_ineff_triggers(self.upstream.xs.ineffective_flow_areas.as_ref());
        if !triggers.is_empty() {
            let mut bounds = vec![critical];
            bounds.extend(triggers.into_iter().filter(|&z| z > critical + 1e-4 && z < top));
            bounds.push(top);
            for w in bounds.windows(2) {
                let lo = w[0] + if w[0] > critical { 1e-4 } else { 0.0 };
                let hi = w[1] - if w[1] < top { 1e-4 } else { 0.0 };
                if hi <= lo {
                    continue;
                }
                if let Some(r) = self.root_from(lo, hi, residual) {
                    if residual(r).is_some_and(|v| v.abs() < 1e-3) {
                        return r;
                    }
                }
            }
        }
        self.level_for_energy(energy, q)
    }

    fn energy_profile(&self, tailwater: f64, q: f64) -> (f64, f64, f64) {
        let bd = self.energy_step(Section::Three, tailwater, Section::Bd, q, true);
        let bu = self.energy_step(Section::Bd, bd, Section::Bu, q, true);
        let two = self.energy_step(Section::Bu, bu, Section::Two, q, true);
        (bd, bu, two)
    }

    pub(crate) fn energy_answer(&self, tailwater: f64, q: f64) -> f64 {
        self.energy_profile(tailwater, q).2
    }

    /// Four-section energy answer when `q_open` passes through the bridge opening (`BdOpen` ->
    /// `BuOpen`, with over-road spans blocked) and total flow `q_total` passes at the bounding
    /// sections (`Section::Three` downstream, `Section::Two` upstream).
    pub(crate) fn energy_opening_answer(&self, tailwater: f64, q_total: f64, q_open: f64) -> f64 {
        let bd = self.energy_step_flow(Section::Three, tailwater, q_total, Section::BdOpen, q_open, true);
        let bu = self.energy_step_flow(Section::BdOpen, bd, q_open, Section::BuOpen, q_open, true);
        self.energy_step_flow(Section::BuOpen, bu, q_open, Section::Two, q_total, true)
    }

    /// Yarnell pier loss through the bridge opening (`BdOpen`/`BuOpen`) for opening flow `q_open`.
    fn yarnell_opening_answer(&self, tailwater: f64, q_open: f64) -> Option<f64> {
        let opening = self.props(Section::BdOpen, tailwater)?;
        let critical = self.critical(Section::BdOpen, q_open).max(self.critical(Section::BuOpen, q_open));
        if opening.pier_area <= 0.0 || tailwater <= critical {
            return None;
        }
        let three = self.props(Section::Three, tailwater)?;
        let hl = yarnell_head_loss_eq_5_8(
            q_open,
            opening.pier_area,
            opening.area,
            three.area,
            three.top_width,
            three.alpha,
            (tailwater - self.bed(Section::Three)).max(1e-6),
            self.yarnell_k,
        );
        Some(tailwater + hl)
    }

    fn momentum_profile(&self, tailwater: f64, q: f64) -> (f64, f64, f64) {
        self.momentum_profile_for_regime(tailwater, q, false)
    }

    fn momentum_profile_for_regime(&self, tailwater: f64, q: f64, mixed: bool) -> (f64, f64, f64) {
        let crit_bd = self.critical(Section::Bd, q);
        let crit_bu = self.critical(Section::Bu, q);
        let pass = |add_weight: bool| {
            let bd = self.momentum_step_weighted(Section::Three, tailwater, Section::Bd, q, add_weight);
            // In HEC-RAS mixed-flow B_D_M, when Three -> Bd runs out of momentum and defaults
            // BD to critical depth (Class B), HEC-RAS skips the subcritical Bd -> Bu step, sets
            // BU directly to critical depth, and steps subcritically upstream from BU to Two.
            let bu = if mixed && bd <= crit_bd + 1e-4 {
                crit_bu
            } else {
                self.momentum_step_weighted(Section::Bd, bd, Section::Bu, q, add_weight)
            };
            let two = self.momentum_step_weighted(Section::Bu, bu, Section::Two, q, add_weight);
            (bd, bu, two)
        };
        let (bd, bu, two) = pass(self.momentum_add_weight);
        if self.momentum_add_weight {
            // In HEC-RAS B_D_M, when Add Weight is enabled and the resulting momentum profile
            // shows an energy drop going upstream on any of the three bridge steps, HEC-RAS
            // turns off the weight term and re-runs B_MOMENT once.
            let eg_three = self.energy_grade(Section::Three, tailwater, q);
            let eg_bd = self.energy_grade(Section::Bd, bd, q);
            let eg_bu = self.energy_grade(Section::Bu, bu, q);
            let eg_two = self.energy_grade(Section::Two, two, q);
            if eg_bd < eg_three - HEC_MOMENTUM_WEIGHT_DROP_TOL_M
                || eg_bu < eg_bd - HEC_MOMENTUM_WEIGHT_DROP_TOL_M
                || eg_two < eg_bu - HEC_MOMENTUM_WEIGHT_DROP_TOL_M
            {
                return pass(false);
            }
        }
        (bd, bu, two)
    }

    #[cfg(test)]
    pub(crate) fn momentum_answer(&self, tailwater: f64, q: f64) -> f64 {
        self.momentum_profile(tailwater, q).2
    }

    /// Yarnell pier loss, for flow that stays subcritical through the bridge.
    pub(crate) fn yarnell_answer(&self, tailwater: f64, q: f64) -> Option<f64> {
        let opening = self.props(Section::Bd, tailwater)?;
        let critical = self.critical(Section::Bd, q).max(self.critical(Section::Bu, q));
        if opening.pier_area <= 0.0 || tailwater <= critical {
            return None;
        }
        let three = self.props(Section::Three, tailwater)?;
        let hl = yarnell_head_loss_eq_5_8(
            q,
            opening.pier_area,
            opening.area,
            three.area,
            three.top_width,
            three.alpha,
            (tailwater - self.bed(Section::Three)).max(1e-6),
            self.yarnell_k,
        );
        Some(tailwater + hl)
    }

    /// Evaluates HEC-RAS `B_D_S_MX`: when an energy or momentum bridge pass goes critical at
    /// `Bu` or `Bd`, steps supercritical downstream to section 3 and returns the supercritical
    /// level at section 3 if its specific force exceeds the subcritical specific force there.
    fn mixed_downstream_exit(
        &self,
        tailwater: f64,
        q: f64,
        bd: f64,
        bu: f64,
        use_momentum: bool,
    ) -> Option<f64> {
        let crit_bu = self.critical(Section::Bu, q);
        let crit_bd = self.critical(Section::Bd, q);
        let bu_crit = bu <= crit_bu + 1e-4;
        let bd_crit = bd <= crit_bd + 1e-4;
        if !bu_crit && !bd_crit {
            return None;
        }
        let bd_sup = if bu_crit {
            let b = if use_momentum {
                self.momentum_step_down(Section::Bu, crit_bu, Section::Bd, q)
            } else {
                self.energy_step(Section::Bu, crit_bu, Section::Bd, q, false)
            };
            if !bd_crit {
                if b >= crit_bd - 1e-5 {
                    return None;
                }
                // HEC-RAS B_D_S_MX runs MIX_CHCK at BD before stepping to section 3: if subcritical
                // specific force at BD already exceeds supercritical specific force, the hydraulic
                // jump occurs inside the bridge and subcritical controls downstream.
                let sf_bd_sup = self.mixed_specific_force(Section::Bd, b, q)?;
                let sf_bd_sub = self.mixed_specific_force(Section::Bd, bd, q)?;
                if sf_bd_sup <= sf_bd_sub {
                    return None;
                }
            }
            b
        } else {
            crit_bd
        };
        let crit_three = self.critical(Section::Three, q);
        let three_sup = if use_momentum {
            let m = self.momentum_step_down(Section::Bd, bd_sup, Section::Three, q);
            if m < crit_three - 1e-5
                && self.energy_grade(Section::Three, m, q)
                    > self.energy_grade(Section::Bd, bd_sup, q) + 1e-6
            {
                self.energy_step(Section::Bd, bd_sup, Section::Three, q, false)
            } else {
                m
            }
        } else {
            self.energy_step(Section::Bd, bd_sup, Section::Three, q, false)
        };
        if three_sup >= crit_three - 1e-5 {
            return None;
        }
        let sf_sup = self.mixed_specific_force(Section::Three, three_sup, q)?;
        let sf_sub = self.mixed_specific_force(Section::Three, tailwater, q)?;
        (sf_sup > sf_sub).then_some(three_sup)
    }

    /// Wetted opening left/right stations and embankment top elevations at `wsel` for WSPRO.
    fn wspro_opening_span(&self, wsel: f64) -> Option<(f64, f64, f64, f64)> {
        let xs = self.downstream.xs;
        let deck = &self.deck_down;
        if xs.x.len() < 2 {
            return None;
        }
        let (x_min, x_max) = (xs.x[0], xs.x[xs.x.len() - 1]);
        let mut blocked: Vec<BlockedObstruction> =
            xs.blocked_obstructions.iter().flatten().cloned().collect();
        blocked.extend(self.abutments.iter().cloned());
        let blocked_slice = (!blocked.is_empty()).then_some(blocked.as_slice());

        let mut breaks: Vec<f64> = xs.x.clone();
        breaks.extend(&deck.stations);
        for b in &blocked {
            breaks.extend(&b.stations);
        }
        breaks.retain(|x| (x_min..=x_max).contains(x));
        breaks.sort_by(|a, b| a.total_cmp(b));
        breaks.dedup_by(|a, b| (*a - *b).abs() < 1e-9);

        let ground_at = |x: f64, inset: f64| {
            let g = ground_between(xs, x, inset);
            obstruction_top_at(x + inset, blocked_slice).map_or(g, |t| t.max(g))
        };

        let mut open_left = f64::INFINITY;
        let mut open_right = f64::NEG_INFINITY;
        let mut top_left_deck = f64::NEG_INFINITY;
        let mut top_right_deck = f64::NEG_INFINITY;
        for w in breaks.windows(2) {
            if w[1] - w[0] <= 1e-9 {
                continue;
            }
            let eps = 1e-6 * (w[1] - w[0]);
            let ga = ground_at(w[0], eps);
            let gb = ground_at(w[1], -eps);
            let Some([(la, ha), (lb, hb)]) = deck.chords_between(w[0], w[1]) else {
                continue;
            };
            if la <= ga + 1e-6 && lb <= gb + 1e-6 {
                continue;
            }
            // Clip to the wet portion where ground < wsel.
            if ga >= wsel && gb >= wsel {
                continue;
            }
            let (wx0, wx1) = if ga < wsel && gb < wsel {
                (w[0], w[1])
            } else if ga < wsel {
                let t = ((wsel - ga) / (gb - ga)).clamp(0.0, 1.0);
                (w[0], w[0] + t * (w[1] - w[0]))
            } else {
                let t = ((wsel - ga) / (gb - ga)).clamp(0.0, 1.0);
                (w[0] + t * (w[1] - w[0]), w[1])
            };
            if wx1 - wx0 > 1e-9 {
                if wx0 < open_left {
                    open_left = wx0;
                    top_left_deck = ha;
                }
                if wx1 > open_right {
                    open_right = wx1;
                    top_right_deck = hb;
                }
            }
        }
        if !open_left.is_finite() || open_right <= open_left + 1e-6 {
            return None;
        }
        let top_l = self.wspro.top_left.unwrap_or(top_left_deck);
        let top_r = self.wspro.top_right.unwrap_or(top_right_deck);
        Some((open_left, open_right, top_l, top_r))
    }

    fn wspro_sf(&self, q: f64, k1: f64, k2: f64) -> Option<f64> {
        if self.wspro.use_geom_mean_sf {
            (k1 > 1e-9 && k2 > 1e-9).then(|| q * q / (k1 * k2))
        } else {
            self.friction.slope(q, k1, q, k2, true)
        }
    }

    /// Highest balanced subcritical root of `residual` over `[start, end]`, partitioning across
    /// non-permanent ineffective-flow trigger elevations (matching HEC-RAS `STDSTPBR`).
    ///
    /// Because WSPRO uses `alpha_c = 1 / C^2 > 1` at section 2 and BD, the true minimum-energy
    /// depth can lie above the `alpha = 1` critical depth `start`, making `residual(start) > 0`
    /// on the supercritical limb. Therefore we specifically locate an upward (subcritical) zero
    /// crossing `ra <= 0 && rb >= 0`, falling back to the minimum-residual depth if the entire
    /// curve stays strictly positive.
    fn wspro_solve_root(
        &self,
        start: f64,
        end: f64,
        triggers: &[f64],
        residual: impl Fn(f64) -> Option<f64>,
    ) -> f64 {
        let subcritical_root = |lo: f64, hi: f64| -> (Option<f64>, f64, f64) {
            let steps = self.search_steps().max(1);
            let step = (hi - lo) / steps as f64;
            let mut a = lo;
            let mut ra = residual(a);
            let mut best_w = lo;
            let mut best_r = ra.unwrap_or(f64::INFINITY);
            let mut root = None;
            for i in 1..=steps {
                let b = lo + i as f64 * step;
                let rb = residual(b);
                if let Some(v) = rb {
                    if v < best_r {
                        best_r = v;
                        best_w = b;
                    }
                }
                if let (Some(x), Some(y)) = (ra, rb) {
                    if x <= 0.0 && y >= 0.0 {
                        let cand = if (y - x).abs() < 1e-12 {
                            0.5 * (a + b)
                        } else {
                            refine((a, x), (b, y), |w| residual(w))
                        };
                        if residual(cand).is_some_and(|v| v.abs() < 1e-3) {
                            root = Some(cand);
                        }
                    }
                }
                (a, ra) = (b, rb);
            }
            (root, best_w, best_r)
        };

        if !triggers.is_empty() {
            let mut bounds = vec![start];
            bounds.extend(triggers.iter().copied().filter(|&z| z > start + 1e-4 && z < end));
            bounds.push(end);
            let mut upper = None;
            let mut min_w = start;
            let mut min_r = f64::INFINITY;
            for w in bounds.windows(2) {
                let lo = w[0] + if w[0] > start { 1e-4 } else { 0.0 };
                let hi = w[1] - if w[1] < end { 1e-4 } else { 0.0 };
                if hi <= lo {
                    continue;
                }
                let (r_opt, bw, br) = subcritical_root(lo, hi);
                if br < min_r {
                    min_r = br;
                    min_w = bw;
                }
                if let Some(r) = r_opt {
                    upper = Some(r);
                }
            }
            if let Some(r) = upper {
                return r;
            }
            // Match HEC-RAS WSCHECK: when no balanced subcritical root exists and the
            // minimum energy error exceeds 0.30 ft (0.09144 m), default to critical depth.
            return if min_r > 0.30 * 0.3048 { start } else { min_w };
        }
        let (r_opt, best_w, best_r) = subcritical_root(start, end);
        r_opt.unwrap_or_else(|| if best_r > 0.30 * 0.3048 { start } else { best_w })
    }

    /// HEC-RAS `B_D_CO` / `B_CO` WSPRO contracted-opening low-flow solution.
    ///
    /// Returns `(bd, bu, sec3, sec2_opt, sec4_opt)`. When the exit section (section 1) is
    /// provided via `wspro_exit`, performs the full iterative contracted-opening balance from
    /// section 1 through section 2, BD, BU, section 3 and (when present) section 4. Without
    /// an exit section, solves the four-section bridge with section 2 as the exit reference.
    pub(crate) fn wspro_profile(
        &self,
        tailwater: f64,
        q: f64,
    ) -> Option<(f64, f64, f64, Option<f64>, Option<f64>)> {
        if q <= 1e-9 {
            return Some((tailwater, tailwater, tailwater, None, None));
        }
        let (bd_init, bu_init, two_init) = self.energy_profile(tailwater, q);
        let crit_three = self.critical(Section::Three, q);
        let crit_bd = self.critical(Section::Bd, q);
        let crit_bu = self.critical(Section::Bu, q);
        let crit_two = self.critical(Section::Two, q);

        let triggers_three =
            non_permanent_ineff_triggers(self.downstream.xs.ineffective_flow_areas.as_ref());
        let triggers_two =
            non_permanent_ineff_triggers(self.upstream.xs.ineffective_flow_areas.as_ref());

        // Reference exit section hydraulics: section 1 when available, else section 2 (tailwater).
        let (has_exit, a_exit, k_exit, alpha_exit, beta_exit, eg_exit, zone_k_exit, exit_lengths) =
            if let Some((ref exit_nb, ws_exit)) = self.wspro_exit {
                let row = geometry_row_at_elevation(
                    exit_nb.section.table,
                    Some(exit_nb.section.xs),
                    ws_exit,
                    None,
                    None,
                );
                let a = flow_area_for_row(&row);
                let k = row.conveyance;
                if a <= 1e-5 || k <= 1e-9 {
                    return None;
                }
                let k_ch = (k - row.conveyance_left - row.conveyance_right).max(0.0);
                let eg = ws_exit + row.alpha * q * q / (2.0 * G_METRIC * a * a);
                (
                    true,
                    a,
                    k,
                    row.alpha,
                    row.beta,
                    eg,
                    [row.conveyance_left, k_ch, row.conveyance_right],
                    exit_nb.lengths,
                )
            } else {
                let row = geometry_row_at_elevation(
                    self.downstream.table,
                    Some(self.downstream.xs),
                    tailwater,
                    None,
                    None,
                );
                let a = flow_area_for_row(&row);
                let k = row.conveyance;
                if a <= 1e-5 || k <= 1e-9 {
                    return None;
                }
                let k_ch = (k - row.conveyance_left - row.conveyance_right).max(0.0);
                let eg = tailwater + row.alpha * q * q / (2.0 * G_METRIC * a * a);
                (
                    false,
                    a,
                    k,
                    row.alpha,
                    row.beta,
                    eg,
                    [row.conveyance_left, k_ch, row.conveyance_right],
                    [0.0; 3],
                )
            };

        let mut ws_three = tailwater;
        let mut ws_bd = bd_init;
        let mut ws_bu = bu_init;
        let mut ws_two = two_init;
        let mut ws_app: Option<f64> = self
            .wspro_approach
            .as_ref()
            .map(|app_nb| ws_two.max(app_nb.critical));

        // Initial estimate for approach section (section 4) via geometric-mean energy step.
        if let (Some(ref app_nb), Some(ref mut w_app)) = (&self.wspro_approach, &mut ws_app) {
            if let Some(p_two) = self.props(Section::Two, ws_two) {
                let eg_two = ws_two + p_two.velocity_head(q);
                let res_init = |w: f64| {
                    let row = geometry_row_at_elevation(
                        app_nb.section.table,
                        Some(app_nb.section.xs),
                        w,
                        None,
                        None,
                    );
                    let a = flow_area_for_row(&row);
                    if a <= 1e-5 || row.conveyance <= 1e-9 {
                        return None;
                    }
                    let sf = self.wspro_sf(q, p_two.conveyance, row.conveyance)?;
                    let hv = row.alpha * q * q / (2.0 * G_METRIC * a * a);
                    Some(w + hv - (eg_two + app_nb.lengths[1] * sf))
                };
                *w_app = self.wspro_solve_root(
                    app_nb.critical,
                    self.subcritical_search_end(Section::Two, ws_two.max(app_nb.critical), q),
                    &[],
                    res_init,
                );
            }
        }

        let max_iters = 20;
        for it in 0..max_iters {
            let p_bd_prev = self.props(Section::Bd, ws_bd)?;
            let span = self.wspro_opening_span(ws_bd);
            let (open_center, cd) = if let Some(user_c) = self.wspro.user_coeff.filter(|&c| c > 0.0) {
                let center = span.map_or_else(
                    || {
                        let xs = self.downstream.xs;
                        0.5 * (xs.x[0] + xs.x[xs.x.len() - 1])
                    },
                    |(xl, xr, _, _)| 0.5 * (xl + xr),
                );
                (center, user_c.clamp(0.1, 1.0))
            } else {
                let (x_l, x_r, top_l, top_r) = span?;
                // Per Matthai (1967) and HEC-RAS Ch. 5 / Appendix D, WSPRO contracted width `b`
                // is the gross wetted water-surface width inside the bridge opening at BD
                // (including piers), which narrows along sloping abutments and below bankfull.
                let pier_w_bd: f64 = self
                    .face_piers(Section::Bd)
                    .iter()
                    .filter(|p| p.station > x_l && p.station < x_r)
                    .map(|p| {
                        let g = ground_between(self.downstream.xs, p.station, 0.0);
                        if ws_bd > g { p.width_at(ws_bd) } else { 0.0 }
                    })
                    .sum();
                let b_open = (p_bd_prev.top_width + pier_w_bd).clamp(1e-3, (x_r - x_l).max(1e-3));
                let center = 0.5 * (x_l + x_r);
                let centroid = self.wspro.approach_centroid.unwrap_or(center);
                let kq_edges = [centroid - 0.5 * b_open, centroid + 0.5 * b_open];
                let app_data = match (&self.wspro_approach, ws_app) {
                    (Some(app_nb), Some(w_app)) => {
                        wspro_section_data_with_breaks(app_nb.section.xs, w_app, true, &kq_edges)
                    }
                    _ => wspro_section_data_with_breaks(self.upstream.xs, ws_two, true, &kq_edges),
                };
                let m = if let Some(ref app) = app_data {
                    let kq = (app.conveyance_at(kq_edges[1]) - app.conveyance_at(kq_edges[0]))
                        .max(0.0);
                    (1.0 - kq / app.conveyance).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let base_abut_width = self.wspro.abut_width.unwrap_or(self.lengths[1]);
                let y_a = self.wspro.toe_left.map_or(0.0, |t| (ws_bd - t).max(0.0));
                let y_b = self.wspro.toe_right.map_or(0.0, |t| (ws_bd - t).max(0.0));
                let y_over_b = (y_a + y_b) / (2.0 * b_open);
                // HEC-RAS B_CO_C_B (Matthai 1967 Fig. 4 / Appendix D Tables D-10..D-15):
                // For Type 3 sloping embankment & spill-through abutments, the unwetted embankment
                // height above the approach water surface `ws_app` lengthens the flow-parallel
                // embankment width `L_eff = L + 2 * SS * h_unwet` and sets `x / b = h_unwet / b`.
                let ws_unwet_ref = ws_app.unwrap_or(ws_two);
                let h_unwet = if self.wspro.abutment_type == 3 && !self.abutments.is_empty() {
                    0.5 * ((top_l - ws_unwet_ref).max(0.0) + (top_r - ws_unwet_ref).max(0.0))
                } else {
                    0.0
                };
                let l_eff = if self.wspro.abutment_type == 3
                    && self.wspro.embankment_slope > 0.0
                    && h_unwet > 0.0
                {
                    base_abut_width + 2.0 * self.wspro.embankment_slope * h_unwet
                } else {
                    base_abut_width
                };
                let l_over_b = l_eff / b_open;
                let x_over_b = if self.wspro.embankment_slope > 0.0 {
                    (h_unwet / b_open).max(0.0)
                } else {
                    0.0
                };
                // Type 1 k_F uses the Froude number at HEC-RAS Section 3 (upstream bounding
                // section, `Section::Two`).
                let froude = self
                    .props(Section::Two, ws_two)
                    .map(|p2| {
                        let y_h = (p2.area / p2.top_width.max(1e-6)).max(1e-6);
                        (q / p2.area) / (G_METRIC * y_h).sqrt()
                    })
                    .unwrap_or_else(|| {
                        let y_h = (p_bd_prev.area / b_open).max(1e-6);
                        (q / p_bd_prev.area) / (G_METRIC * y_h).sqrt()
                    });
                let pier_j = if p_bd_prev.pier_area > 0.0 {
                    p_bd_prev.pier_area / (p_bd_prev.area + p_bd_prev.pier_area)
                } else {
                    0.0
                };
                (
                    center,
                    compute_wspro_cd(
                        &self.wspro,
                        m,
                        l_over_b,
                        x_over_b,
                        y_over_b,
                        froude,
                        pier_j,
                    ),
                )
            };

            let alpha_c = 1.0 / (cd * cd);
            let he = wspro_expansion_loss(q, a_exit, alpha_exit, beta_exit, p_bd_prev.area, cd)
                .max(0.0);

            // Step 1: Section 2 (Section::Three) from Section 1 (exit) when exit section is present.
            let (ws_three_new, eg_three, k_three) = if has_exit {
                let res_three = |w: f64| {
                    let row = geometry_row_at_elevation(
                        self.downstream.table,
                        Some(self.downstream.xs),
                        w,
                        None,
                        None,
                    );
                    let a = flow_area_for_row(&row);
                    let k = row.conveyance;
                    if a <= 1e-5 || k <= 1e-9 {
                        return None;
                    }
                    let k_ch = (k - row.conveyance_left - row.conveyance_right).max(0.0);
                    let l_ex = flow_weighted_length(
                        zone_k_exit,
                        [row.conveyance_left, k_ch, row.conveyance_right],
                        exit_lengths,
                    );
                    let sf = self.wspro_sf(q, k_exit, k)?;
                    let hv = alpha_c * q * q / (2.0 * G_METRIC * a * a);
                    Some(w + hv - (eg_exit + l_ex * sf + he))
                };
                let w3 = self.wspro_solve_root(
                    crit_three,
                    self.subcritical_search_end(Section::Three, crit_three.max(ws_three), q),
                    &triggers_three,
                    res_three,
                );
                let p3 = self.props(Section::Three, w3)?;
                let eg3 = w3 + alpha_c * q * q / (2.0 * G_METRIC * p3.area * p3.area);
                (w3, eg3, p3.conveyance)
            } else {
                (tailwater, eg_exit + he, k_exit)
            };

            // Step 2: BD from Section 2 (uses alpha_c = 1 / C^2, zero C/E loss).
            let res_bd = |w: f64| {
                let p = self.props(Section::Bd, w)?;
                let sf = self.wspro_sf(q, k_three, p.conveyance)?;
                let hv = alpha_c * q * q / (2.0 * G_METRIC * p.area * p.area);
                Some(w + hv - (eg_three + self.lengths[2] * sf))
            };
            let ws_bd_new = self.wspro_solve_root(
                crit_bd,
                self.subcritical_search_end(Section::Bd, crit_bd.max(ws_three_new), q),
                &[],
                res_bd,
            );
            let p_bd = self.props(Section::Bd, ws_bd_new)?;
            let eg_bd = ws_bd_new + alpha_c * q * q / (2.0 * G_METRIC * p_bd.area * p_bd.area);

            // Step 3: BU from BD (uses standard alpha at BU, zero C/E loss).
            let res_bu = |w: f64| {
                let p = self.props(Section::Bu, w)?;
                let sf = self.wspro_sf(q, p_bd.conveyance, p.conveyance)?;
                Some(w + p.velocity_head(q) - (eg_bd + self.lengths[1] * sf))
            };
            let ws_bu_new = self.wspro_solve_root(
                crit_bu,
                self.subcritical_search_end(Section::Bu, crit_bu.max(ws_bd_new), q),
                &[],
                res_bu,
            );
            let p_bu = self.props(Section::Bu, ws_bu_new)?;
            let eg_bu = ws_bu_new + p_bu.velocity_head(q);

            // Step 4: Section 3 (Section::Two) from BU (uses standard alpha, zero C/E loss).
            let res_two = |w: f64| {
                let p = self.props(Section::Two, w)?;
                let sf = self.wspro_sf(q, p_bu.conveyance, p.conveyance)?;
                Some(w + p.velocity_head(q) - (eg_bu + self.lengths[0] * sf))
            };
            let ws_two_new = self.wspro_solve_root(
                crit_two,
                self.subcritical_search_end(Section::Two, crit_two.max(ws_bu_new), q),
                &triggers_two,
                res_two,
            );
            let p_two = self.props(Section::Two, ws_two_new)?;
            let eg_two = ws_two_new + p_two.velocity_head(q);

            // Step 5: Approach Section (Section 4) from Section 3 using panel-overbank conveyance
            // and 20-stream-tube effective flow length L_av.
            let ws_app_new = if let Some(ref app_nb) = self.wspro_approach {
                let sec3_data = wspro_section_data(self.upstream.xs, ws_two_new, false);
                let triggers_app =
                    non_permanent_ineff_triggers(app_nb.section.xs.ineffective_flow_areas.as_ref());
                let res_app = |w: f64| {
                    let app_data = wspro_section_data(app_nb.section.xs, w, true)?;
                    let l_av = if let Some(ref s3) = sec3_data {
                        effective_approach_length(
                            &app_data,
                            s3,
                            app_nb.lengths,
                            open_center,
                            self.wspro.approach_centroid,
                        )
                    } else {
                        app_nb.lengths[1]
                    };
                    let sf = self.wspro_sf(q, p_two.conveyance, app_data.conveyance)?;
                    let hv =
                        app_data.alpha * q * q / (2.0 * G_METRIC * app_data.area * app_data.area);
                    Some(w + hv - (eg_two + l_av * sf))
                };
                let start_app = app_nb.critical;
                let end_app = self.subcritical_search_end(Section::Two, ws_two_new.max(start_app), q);
                Some(self.wspro_solve_root(start_app, end_app, &triggers_app, res_app))
            } else {
                None
            };

            let mut max_diff = (ws_three_new - ws_three)
                .abs()
                .max((ws_bd_new - ws_bd).abs())
                .max((ws_bu_new - ws_bu).abs())
                .max((ws_two_new - ws_two).abs());
            if let (Some(a_old), Some(a_new)) = (ws_app, ws_app_new) {
                max_diff = max_diff.max((a_new - a_old).abs());
            }

            if it >= 1 && max_diff >= 1e-5 {
                // Damp oscillating iterations (e.g. strong contractions where d(HE)/d(y_bd) < -1
                // or near ineffective-flow triggers).
                ws_three = 0.5 * (ws_three + ws_three_new);
                ws_bd = 0.5 * (ws_bd + ws_bd_new);
                ws_bu = 0.5 * (ws_bu + ws_bu_new);
                ws_two = 0.5 * (ws_two + ws_two_new);
                ws_app = match (ws_app, ws_app_new) {
                    (Some(a), Some(b)) => Some(0.5 * (a + b)),
                    (_, b) => b,
                };
            } else {
                ws_three = ws_three_new;
                ws_bd = ws_bd_new;
                ws_bu = ws_bu_new;
                ws_two = ws_two_new;
                ws_app = ws_app_new;
            }

            if max_diff < 1e-5 {
                break;
            }
        }

        Some((
            ws_bd,
            ws_bu,
            ws_two,
            has_exit.then_some(ws_three),
            ws_app,
        ))
    }

    /// Checks HEC-RAS's `B_D_END` momentum energy-monotonicity criterion: total energy must not
    /// decrease across the bridge (`Two >= Three`) or drop by more than
    /// `HEC_MOMENTUM_STEP_DROP_TOL_FT` (`0.03 ft`) on any individual step (`Three -> Bd -> Bu -> Two`).
    fn momentum_energy_valid(&self, tailwater: f64, bd: f64, bu: f64, two: f64, q: f64) -> bool {
        let eg_three = self.energy_grade(Section::Three, tailwater, q);
        let eg_bd = self.energy_grade(Section::Bd, bd, q);
        let eg_bu = self.energy_grade(Section::Bu, bu, q);
        let eg_two = self.energy_grade(Section::Two, two, q);
        eg_two >= eg_three - 1e-6
            && eg_bd >= eg_three - HEC_MOMENTUM_STEP_DROP_TOL_M
            && eg_bu >= eg_bd - HEC_MOMENTUM_STEP_DROP_TOL_M
            && eg_two >= eg_bu - HEC_MOMENTUM_STEP_DROP_TOL_M
    }

    /// Evaluates the requested low-flow bridge method.
    ///
    /// Returns `(internal_faces, ws_two, used_momentum, used_wspro, wspro_down, wspro_app, replaced_method)`.
    /// `internal_faces` is `Some((bd, bu))` for methods that compute internal bridge-face levels
    /// (Energy, Momentum, WSPRO) and `None` for Yarnell, matching HEC-RAS `B_YARNEL`/`.O01` where
    /// BU/BD are left blank because Yarnell solves Section 3 -> Section 2 directly (Audit M-5).
    fn low_flow_choice_detail(
        &self,
        tailwater: f64,
        q: f64,
        mixed: bool,
    ) -> (Option<(f64, f64)>, f64, bool, bool, Option<f64>, Option<f64>, Option<(&'static str, &'static str)>) {
        let deck_low = self.low_chord_max(Section::Bu);
        let crit_bu = self.critical(Section::Bu, q);
        let crit_bd = self.critical(Section::Bd, q);
        match self.low_flow {
            LowFlowChoice::Energy => {
                let (bd, bu, two) = self.energy_profile(tailwater, q);
                // Per HEC-RAS Ch. 5 (B_D_M), on bridges with piers even when Energy is the only
                // selected low-flow method, HEC-RAS checks momentum for Class B low flow (below
                // the low chord and weir crest) and adopts momentum when Class B occurs.
                let eg_e = self.energy_grade(Section::Two, two, q);
                if !self.piers.is_empty() && eg_e < deck_low && eg_e < self.min_weir_elevation() {
                    let (bd_m, bu_m, two_m) = self.momentum_profile_for_regime(tailwater, q, mixed);
                    let valid_m = self.momentum_energy_valid(tailwater, bd_m, bu_m, two_m, q);
                    if valid_m
                        && bu_m < deck_low
                        && (bu_m <= crit_bu + 1e-4 || bd_m <= crit_bd + 1e-4)
                    {
                        return (Some((bd_m, bu_m)), two_m, true, false, None, None, None);
                    }
                }
                (Some((bd, bu)), two, false, false, None, None, None)
            }
            LowFlowChoice::Momentum => {
                // Per HEC-RAS Ch. 5 (B_D_END), if the momentum balance still produces an energy
                // decrease going upstream on any bridge step after disabling weight, HEC-RAS
                // defaults to the Energy (Standard Step) solution.
                let (bd, bu, two) = self.momentum_profile_for_regime(tailwater, q, mixed);
                if !self.momentum_energy_valid(tailwater, bd, bu, two, q) {
                    let (bd_e, bu_e, two_e) = self.energy_profile(tailwater, q);
                    (Some((bd_e, bu_e)), two_e, false, false, None, None, Some(("momentum", "energy")))
                } else {
                    (Some((bd, bu)), two, true, false, None, None, None)
                }
            }
            LowFlowChoice::Yarnell => {
                // Per HEC-RAS Ch. 5, Yarnell applies only to Class A low flow; when B_D_M detects
                // Class B low flow (critical depth inside the bridge below the low chord and weir
                // crest), HEC-RAS adopts the Momentum Class B solution.
                if !self.piers.is_empty() {
                    let (bd_m, bu_m, two_m) = self.momentum_profile_for_regime(tailwater, q, mixed);
                    let eg_m = self.energy_grade(Section::Two, two_m, q);
                    let valid_m = self.momentum_energy_valid(tailwater, bd_m, bu_m, two_m, q);
                    if valid_m
                        && bu_m < deck_low
                        && eg_m < self.min_weir_elevation()
                        && (bu_m <= crit_bu + 1e-4 || bd_m <= crit_bd + 1e-4)
                    {
                        return (Some((bd_m, bu_m)), two_m, true, false, None, None, None);
                    }
                }
                if let Some(y) = self.yarnell_answer(tailwater, q) {
                    (None, y, false, false, None, None, None)
                } else {
                    let (bd, bu, two) = self.energy_profile(tailwater, q);
                    (Some((bd, bu)), two, false, false, None, None, Some(("Yarnell", "energy")))
                }
            }
            LowFlowChoice::Wspro => {
                if let Some((bd, bu, two, down, app)) = self.wspro_profile(tailwater, q) {
                    (Some((bd, bu)), two, false, true, down, app, None)
                } else {
                    let (bd, bu, two) = self.energy_profile(tailwater, q);
                    (Some((bd, bu)), two, false, false, None, None, Some(("WSPRO", "energy")))
                }
            }
            LowFlowChoice::Highest { momentum, yarnell, wspro } => {
                let (bd_e, bu_e, two_e) = self.energy_profile(tailwater, q);
                let mut best = (Some((bd_e, bu_e)), two_e, false, false, None, None, None);
                if momentum {
                    let (bd_m, bu_m, two_m) = self.momentum_profile_for_regime(tailwater, q, mixed);
                    let valid_m = self.momentum_energy_valid(tailwater, bd_m, bu_m, two_m, q);
                    // Per HEC-RAS Ch. 5 (Class B low flow), when momentum is enabled and the
                    // water passes through critical depth inside the bridge below the low chord,
                    // momentum controls over energy even under Highest Energy selection.
                    let class_b_m = valid_m
                        && bu_m < deck_low
                        && (bu_m <= crit_bu + 1e-4 || bd_m <= crit_bd + 1e-4);
                    if class_b_m || (valid_m && two_m > best.1) {
                        best = (Some((bd_m, bu_m)), two_m, true, false, None, None, None);
                    }
                }
                let class_b_locked = best.2
                    && best.0.is_some_and(|(bd, bu)| {
                        bu < deck_low && (bu <= crit_bu + 1e-4 || bd <= crit_bd + 1e-4)
                    });
                if yarnell && !class_b_locked {
                    if let Some(y) = self.yarnell_answer(tailwater, q) {
                        if y > best.1 {
                            best = (None, y, false, false, None, None, None);
                        }
                    }
                }
                if wspro && !class_b_locked {
                    if let Some((bd_w, bu_w, two_w, down_w, app_w)) = self.wspro_profile(tailwater, q) {
                        let eg_w = self.energy_grade(Section::Two, two_w, q);
                        let eg_best = self.energy_grade(Section::Two, best.1, q);
                        if eg_w > eg_best {
                            best = (Some((bd_w, bu_w)), two_w, false, true, down_w, app_w, None);
                        }
                    }
                }
                best
            }
        }
    }

    fn low_flow_answer(&self, tailwater: f64, q: f64) -> f64 {
        self.low_flow_choice_detail(tailwater, q, false).1
    }

    /// Properties of the opening under the deck, full to the highest low chord. Water over the
    /// road and past the ends of the deck is not part of it.
    fn full_opening(&self, face: Section) -> Option<Props> {
        let (reach, deck) = self.face(face);
        if deck.stations.is_empty() {
            return None;
        }
        let wsel = self.low_chord_max(face) - 1e-6;
        let p = integrate(reach.xs, deck, self.face_piers(face), &self.abutments, wsel, true);
        (p.area > 1e-5 && p.conveyance > 1e-9).then_some(p)
    }

    fn full_downstream(&self, tailwater: f64) -> bool {
        tailwater >= self.low_chord_max(Section::Bd) - 1e-4
    }

    /// Flow through the full opening for a given energy at section 2.
    fn pressure_flow(&self, openings: &[Option<Props>; 2], energy: f64, tailwater: f64, q: f64) -> f64 {
        let low = self.low_chord_max(Section::Bu);
        let [Some(open), down] = openings else {
            return 0.0;
        };
        // HEC-RAS sets the SLUICE flag in B_BEG from downstream section 2 tailwater alone
        // (tailwater >= downstream max low chord uses the full orifice equation; otherwise
        // sluice gate, even when high-flow standard step BD rises above the low chord).
        if self.full_downstream(tailwater) {
            let head = (energy - tailwater).max(0.0);
            // Full on both sides: the smaller opening controls.
            let area = down.as_ref().map_or(open.area, |p| p.area.min(open.area));
            return self.orifice_coeff * area * (2.0 * G_METRIC * head).sqrt();
        }
        // Sluice gate flow: only the upstream side of the deck touches the water.
        let bed = open.bed_elevation;
        let z = (low - bed).max(1e-3);
        let depth = energy - bed;
        let coeff = if self.inlet_coeff > 1e-6 {
            self.inlet_coeff
        } else {
            sluice_coeff((self.level_for_energy_sluice(energy, q) - bed) / z)
        };
        coeff * open.area * (2.0 * G_METRIC * (depth - 0.5 * z).max(0.0)).sqrt()
    }

    /// Maximum crest elevation (`max(deck_high, ground)` over the deck span) across both bridge
    /// faces (m). HEC-RAS `B_BEG`/`B_W_ITR` selects the controlling weir face (`BU` vs `BD`) by
    /// comparing `face_weir_flow` at `W_TEST = max_crest + 1.0 ft (0.3048 m)`: when `eg_down <
    /// W_TEST`, the face with smaller weir flow controls; when `eg_down >= W_TEST`, both faces
    /// evaluate to zero (100% submerged) and HEC-RAS keeps the default upstream face `Section::Bu`
    /// (verified against HEC-RAS 7.0.2 level-6 logs on Napa Creek RS 979 across `Q = 8480..8954`,
    /// where the switch from `BD` to `BU` occurs at exact `EG_2 = 19.94 + 1.00 = 20.94 ft`, and
    /// shifts to `21.44 ft` when RS 956 peak ground is raised `19.94 -> 20.44 ft`).
    fn max_weir_crest_elevation(&self) -> f64 {
        let face_max = |face: Section| -> f64 {
            let (reach, deck) = self.face(face);
            let xs = reach.xs;
            let mut hi = deck.high.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if let (Some(&d0), Some(&d1)) = (deck.stations.first(), deck.stations.last()) {
                for (&x, &y) in xs.x.iter().zip(&xs.y) {
                    if x >= d0 - 1e-9 && x <= d1 + 1e-9 {
                        hi = hi.max(y);
                    }
                }
            } else {
                hi = xs.y.iter().copied().fold(hi, f64::max);
            }
            hi
        };
        face_max(Section::Bu).max(face_max(Section::Bd))
    }

    /// Controlling weir face (`Section::Bu` vs `Section::Bd`) for a given downstream state
    /// `(tailwater, eg_down)`, matching HEC-RAS `B_WEIR`'s `W_TEST = max_crest + 1.0 ft` check.
    fn controlling_weir_face(&self, tailwater: f64, eg_down: f64) -> Section {
        let max_crest = self.max_weir_crest_elevation();
        if !max_crest.is_finite() {
            return Section::Bu;
        }
        let w_test = max_crest + 0.3048;
        let q_up = self.face_weir_flow(Section::Bu, w_test, tailwater, eg_down).0;
        let q_down = self.face_weir_flow(Section::Bd, w_test, tailwater, eg_down).0;
        if q_down < q_up { Section::Bd } else { Section::Bu }
    }

    /// Weir flow over the road and its effective submergence for upstream energy `energy` (HEC-RAS
    /// section 3 = `Section::Two`), downstream water surface `tailwater` (HEC-RAS section 2 =
    /// `Section::Three`), and downstream energy grade `eg_down` (HEC-RAS section 2).
    fn weir_flow(&self, energy: f64, tailwater: f64, eg_down: f64) -> (f64, f64) {
        if energy <= self.min_weir_elevation() {
            return (0.0, 0.0);
        }
        let face = self.controlling_weir_face(tailwater, eg_down);
        self.face_weir_flow(face, energy, tailwater, eg_down)
    }

    /// [`Self::weir_flow`] for one face. Past the ends of the deck the ground is the weir.
    ///
    /// Per-segment scheme (matching the Baxter verification in `weir_lab_results.md`):
    /// 1. Partition `[x_min, x_max]` at the sorted union of `deck.stations` and `xs.x`. Inside the
    ///    deck span, `crest = max(deck_high, ground)` (splitting at any exact deck/ground crossing
    ///    so every crest segment is linear); outside the deck span, `crest = ground`.
    /// 2. Clip each linear segment to the wetted span where `crest < energy` (`EG_3`).
    /// 3. For each wetted segment `(wx0, wx1, wy0, wy1)` of length `len = wx1 - wx0`, integrate
    ///    free flow analytically (`C·len·(2/5)·(h1^2.5 - h0^2.5)/(h1 - h0)`, reducing to exact
    ///    `C·len·H^1.5` for a level crest), evaluate HEC-RAS's effective submergence at segment
    ///    midpoint `crest_mid = 0.5*(wy0 + wy1)` using `(EG_3, WS_2, EG_2)`, and apply the
    ///    10-knot Bradley reduction curve.
    /// 4. Aggregate face submergence by submerged segment flow (`sum(q_i * sub_i) / sum(q_i)`).
    fn face_weir_flow(&self, face: Section, energy: f64, tailwater: f64, eg_down: f64) -> (f64, f64) {
        let (reach, deck) = self.face(face);
        let xs = reach.xs;
        let us_ineff = (face == Section::Bu)
            .then(|| xs.ineffective_flow_areas.as_ref().filter(|i| i.is_configured()))
            .flatten();
        let (x_min, x_max) = (xs.x[0], xs.x[xs.x.len() - 1]);
        let mut breaks: Vec<f64> = deck.stations.iter().chain(&xs.x).copied().collect();
        if let Some(ineff) = us_ineff {
            breaks.extend(ineff.edges());
        }
        breaks.retain(|x| (x_min..=x_max).contains(x));
        breaks.sort_by(|a, b| a.total_cmp(b));

        let (mut flow, mut submerged, mut any_wet) = (0.0, 0.0, false);
        let mut eval_segment = |x0: f64, x1: f64, y0: f64, y1: f64| {
            if x1 - x0 <= 1e-9 || (y0 >= energy && y1 >= energy) {
                return;
            }
            let (wx0, wx1, wy0, wy1) = if y0 <= energy && y1 <= energy {
                (x0, x1, y0, y1)
            } else if y0 < energy {
                let t = (energy - y0) / (y1 - y0);
                (x0, x0 + t * (x1 - x0), y0, energy)
            } else {
                let t = (energy - y0) / (y1 - y0);
                (x0 + t * (x1 - x0), x1, energy, y1)
            };
            let len = wx1 - wx0;
            if len <= 1e-9 {
                return;
            }
            if us_ineff.is_some_and(|i| i.is_ineffective_at(0.5 * (wx0 + wx1), energy)) {
                return;
            }
            any_wet = true;
            let h0 = (energy - wy0).max(0.0);
            let h1 = (energy - wy1).max(0.0);
            // HEC-RAS B_WEIR evaluates free weir flow on each wetted linear crest segment from
            // segment length and average head `H_mid = 0.5 * (h0 + h1)` (`Q_free = C * L * H_mid^1.5`).
            let q_free = self.weir_coeff * len * (0.5 * (h0 + h1)).powf(1.5);
            let crest_mid = 0.5 * (wy0 + wy1);
            let sub = effective_weir_submergence(energy, tailwater, eg_down, crest_mid);
            let q = q_free * bradley_weir_submergence_factor(sub);
            flow += q;
            submerged += q * sub;
        };

        for w in breaks.windows(2).filter(|w| w[1] - w[0] > 1e-9) {
            let eps = 1e-6 * (w[1] - w[0]);
            let g0 = ground_between(xs, w[0], eps);
            let g1 = ground_between(xs, w[1], -eps);
            if let Some([(_, d0), (_, d1)]) = deck.chords_between(w[0], w[1]) {
                let (diff0, diff1) = (d0 - g0, d1 - g1);
                if diff0 * diff1 < 0.0 {
                    let t = diff0 / (diff0 - diff1);
                    let xm = w[0] + t * (w[1] - w[0]);
                    let ym = g0 + t * (g1 - g0);
                    eval_segment(w[0], xm, d0.max(g0), ym);
                    eval_segment(xm, w[1], ym, d1.max(g1));
                } else {
                    eval_segment(w[0], w[1], d0.max(g0), d1.max(g1));
                }
            } else {
                eval_segment(w[0], w[1], g0, g1);
            }
        }
        let sub = if flow > 0.0 {
            submerged / flow
        } else if any_wet {
            1.0
        } else {
            0.0
        };
        (flow, sub)
    }

    fn min_weir_elevation(&self) -> f64 {
        self.min_weir_elevation
            .unwrap_or_else(|| self.deck_up.high.iter().copied().fold(f64::INFINITY, f64::min))
    }

    /// Upstream energy at which pressure flow plus weir flow carries `q`.
    pub(crate) fn pressure_weir_energy(&self, tailwater: f64, q: f64, with_weir: bool) -> f64 {
        let eg_down = self.energy_grade(Section::Three, tailwater, q);
        let openings = [self.full_opening(Section::Bu), self.full_opening(Section::Bd)];
        let carried = |energy: f64| {
            let weir = if with_weir { self.weir_flow(energy, tailwater, eg_down).0 } else { 0.0 };
            self.pressure_flow(&openings, energy, tailwater, q) + weir
        };
        let (mut low, mut high) = (self.bed(Section::Two), tailwater.max(self.min_weir_elevation()) + 50.0);
        while high - low > 1e-8 {
            let mid = 0.5 * (low + high);
            if carried(mid) < q {
                low = mid;
            } else {
                high = mid;
            }
        }
        0.5 * (low + high)
    }

    /// Low-flow + weir combination flow balance (HEC-RAS "Combination Flow"):
    ///
    /// > "Sometimes combinations of low flow or pressure flow occur with weir flow. In these cases,
    /// > an iterative procedure is used to determine the amount of each type of flow. The program
    /// > continues to iterate until both the low flow method (or pressure flow) and the weir flow
    /// > method have the same energy (within a specified tolerance) upstream of the bridge
    /// > (section 3). The combination of low flow and weir flow can only be computed with the
    /// > energy and Yarnell low flow method."
    /// > — HEC-RAS Hydraulic Reference Manual, Chapter 5, *Combination Flow*
    /// > (`https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/latest/modeling-bridges/hydraulic-computations-through-the-bridge/combination-flow`)
    ///
    /// > "Min Weir Flow El - This field is used to set the minimum elevation for which weir flow
    /// > will begin to be evaluated. Once the computed upstream energy becomes higher than this
    /// > elevation, the program begins to calculate weir flow. ... If this field is left blank, the
    /// > elevation that triggers weir flow is based on the lowest high chord elevation on the
    /// > upstream side of the bridge deck. Also, weir flow is based on the elevation of the energy
    /// > grade line and not the water surface."
    /// > — HEC-RAS User's Manual, *Entering and Editing Bridge Data* (`Bridge Deck/Roadway`)
    /// > (`https://www.hec.usace.army.mil/confluence/rasdocs/rasum/latest/entering-and-editing-geometric-data/bridges-and-culverts/entering-and-editing-bridge-data`)
    ///
    /// Iterates on weir discharge `q_weir` in `[0, q]` with opening flow `q_open = q - q_weir`.
    /// Because upstream energy `E_open(q_open)` decreases as `q_weir` rises while
    /// `weir_flow(E_open)` decreases with it, `f(q_weir) = weir_flow(E_open(q - q_weir)) - q_weir`
    /// is strictly decreasing on `[0, q]` and converges without nested root-finding to flow
    /// tolerance `1e-5 * q` (tighter than HEC-RAS's default `0.001 * q`).
    ///
    /// Returns `(ws_up, energy_up, q_weir, submergence)` when positive weir flow balances.
    fn low_flow_weir_balance(
        &self,
        tailwater: f64,
        q: f64,
        eg_down: f64,
        opening_ws: impl Fn(f64) -> f64,
    ) -> Option<(f64, f64, f64, f64)> {
        let eval = |q_weir_trial: f64| {
            let q_open = (q - q_weir_trial).max(0.0);
            let ws_up = opening_ws(q_open);
            let energy = self.energy_grade(Section::Two, ws_up, q);
            let (q_weir_calc, sub) = self.weir_flow(energy, tailwater, eg_down);
            (ws_up, energy, q_weir_calc, sub, q_weir_calc - q_weir_trial)
        };

        let (_, _, qw0, _, res0) = eval(0.0);
        if res0 <= 0.0 || qw0 <= 0.0 {
            return None;
        }

        let mut lo = 0.0;
        let mut hi = qw0.min(q);
        let (mut ws_best, mut e_best, mut qw_best, mut sub_best, mut res_hi) = eval(hi);
        if res_hi > 0.0 && hi < q {
            hi = q;
            (ws_best, e_best, qw_best, sub_best, res_hi) = eval(hi);
        }
        if res_hi >= 0.0 {
            return (qw_best > 0.0).then_some((ws_best, e_best, qw_best.min(q), sub_best));
        }

        let flow_tol = 1e-5 * q.max(1e-9);
        let (mut wa, mut wb) = (res0, res_hi);
        for k in 0..60 {
            let guess = lo + wa / (wa - wb) * (hi - lo);
            let mid = if k % 3 == 2 || !guess.is_finite() || guess <= lo || guess >= hi {
                0.5 * (lo + hi)
            } else {
                guess
            };
            let (ws, energy, qw_calc, sub, res) = eval(mid);
            (ws_best, e_best, qw_best, sub_best) = (ws, energy, 0.5 * (mid + qw_calc), sub);
            if res.abs() <= flow_tol || (hi - lo) <= flow_tol {
                break;
            }
            if res > 0.0 {
                lo = mid;
                wa = res;
                wb *= 0.5;
            } else {
                hi = mid;
                wb = res;
                wa *= 0.5;
            }
        }
        (qw_best > 0.0).then_some((ws_best, e_best, qw_best, sub_best))
    }

    /// Low-flow + weir combination solution for the bridge's configured low-flow method(s).
    fn solve_low_flow_weir(
        &self,
        tailwater: f64,
        q: f64,
        low_result: FourSectionResult,
        low_energy: f64,
    ) -> Option<FourSectionResult> {
        if self.high_flow_energy
            || q <= 0.0
            || low_energy <= self.min_weir_elevation()
            || matches!(self.low_flow, LowFlowChoice::Momentum)
        {
            return None;
        }
        let eg_down = self.energy_grade(Section::Three, tailwater, q);
        if self.weir_flow(low_energy, tailwater, eg_down).0 <= 0.0 {
            return None;
        }

        let energy_comb = || {
            self.low_flow_weir_balance(tailwater, q, eg_down, |q_open| {
                self.energy_opening_answer(tailwater, q, q_open)
            })
        };
        let yarnell_comb = || {
            // Only combine Yarnell when Yarnell applies to the opening (has piers & subcritical).
            self.yarnell_opening_answer(tailwater, q)?;
            self.low_flow_weir_balance(tailwater, q, eg_down, |q_open| {
                self.yarnell_opening_answer(tailwater, q_open)
                    .unwrap_or_else(|| self.energy_opening_answer(tailwater, q, q_open))
            })
        };

        let (candidate, replaced_method) = match self.low_flow {
            LowFlowChoice::Energy => (energy_comb(), None),
            LowFlowChoice::Wspro => (energy_comb(), Some(("WSPRO", "energy"))),
            LowFlowChoice::Yarnell => match yarnell_comb() {
                Some(y) => (Some(y), None),
                None => (energy_comb(), Some(("Yarnell", "energy"))),
            },
            LowFlowChoice::Momentum => (None, None),
            LowFlowChoice::Highest { momentum, yarnell, .. } => {
                let mut best = energy_comb();
                if yarnell {
                    if let Some(y) = yarnell_comb() {
                        if best.is_none_or(|b| y.1 > b.1) {
                            best = Some(y);
                        }
                    }
                }
                if momentum {
                    let (bd_m, bu_m, m_ws) = self.momentum_profile(tailwater, q);
                    let valid_m = self.momentum_energy_valid(tailwater, bd_m, bu_m, m_ws, q);
                    let m_e = self.energy_grade(Section::Two, m_ws, q);
                    if valid_m && best.is_some_and(|b| m_e > b.1) {
                        return Some(FourSectionResult {
                            wsel: m_ws,
                            regime: low_result.regime,
                            q_weir: 0.0,
                            downstream_super_wsel: None,
                            wsel_downstream: None,
                            wsel_approach: None,
                            replaced_method: None,
                            root_fallback_warning: self.root_fallback.get(),
                        });
                    }
                }
                (best, None)
            }
        };
        let (ws, energy, q_weir, submergence) = candidate?;
        // If extreme submergence reduces weir capacity below open-channel over-road conveyance
        // (raising upstream energy above the full-section low-flow energy), keep full-section low flow.
        if energy > low_energy && submergence > self.max_submergence {
            return None;
        }
        Some(FourSectionResult {
            wsel: ws,
            regime: "weir",
            q_weir,
            downstream_super_wsel: None,
            wsel_downstream: None,
            wsel_approach: None,
            replaced_method,
            root_fallback_warning: self.root_fallback.get(),
        })
    }

    /// Water level at section 2 for a known level at section 3.
    pub fn solve_upstream(&self, tailwater: f64, q: f64) -> FourSectionResult {
        self.solve_upstream_with_mixed(tailwater, q, false)
    }

    /// Water level at section 2 for a known level at section 3, with optional mixed-flow
    /// downstream supercritical check (`B_D_S_MX`) when flow passes through critical depth
    /// inside the bridge.
    pub fn solve_upstream_with_mixed(
        &self,
        tailwater: f64,
        q: f64,
        mixed_flow: bool,
    ) -> FourSectionResult {
        self.root_fallback.set(None);
        let (internal_faces, low, used_momentum, used_wspro, wspro_down, wspro_app, replaced_method) =
            self.low_flow_choice_detail(tailwater, q, mixed_flow);
        let low_fallback = self.root_fallback.get();
        let low_energy = self.energy_grade(Section::Two, low, q);
        let deck_low = self.low_chord_max(Section::Bu);
        let crit_bu = self.critical(Section::Bu, q);
        let crit_bd = self.critical(Section::Bd, q);
        let critical = crit_bd.max(crit_bu);
        let low_super_exit = if mixed_flow && !used_wspro {
            internal_faces.and_then(|(bd_low, bu_low)| {
                self.mixed_downstream_exit(tailwater, q, bd_low, bu_low, used_momentum)
            })
        } else {
            None
        };
        let low_result = FourSectionResult {
            wsel: low,
            regime: if tailwater > critical { "low_a" } else { "low_b" },
            q_weir: 0.0,
            downstream_super_wsel: low_super_exit,
            wsel_downstream: wspro_down,
            wsel_approach: wspro_app,
            replaced_method,
            root_fallback_warning: low_fallback,
        };
        // HEC-RAS compares the controlling low-flow upstream energy grade line (default) or
        // upstream water surface elevation (when Use EG for Pressure Criteria is off) against
        // the maximum upstream low chord. Weir flow checks always use upstream energy.
        let pressure_criterion = if self.pressure_flow_use_energy {
            low_energy
        } else {
            low
        };
        if pressure_criterion <= deck_low {
            if let Some(comb) = self.solve_low_flow_weir(tailwater, q, low_result, low_energy) {
                return comb;
            }
            return low_result;
        }
        if self.high_flow_energy {
            // In HEC-RAS, High-Flow Energy only replaces a Momentum or WSPRO low-flow solution
            // once the water surface itself reaches the deck low chord (at section 3, BU, or BD).
            // When the opening and upstream section remain below the low chord (e.g. Putah Creek
            // Class B Momentum or Bogue Chitto 1.5x P2 WSPRO), HEC-RAS keeps the low-flow answer.
            let deck_low_bd = self.low_chord_max(Section::Bd);
            if let Some((bd_low, bu_low)) = internal_faces {
                if used_momentum && bu_low < deck_low && bd_low < deck_low_bd {
                    return low_result;
                }
                if used_wspro && low < deck_low && bu_low < deck_low && bd_low < deck_low_bd {
                    return low_result;
                }
            }
            self.root_fallback.set(None);
            let (bd_e, bu_e, two_e) = self.energy_profile(tailwater, q);
            return FourSectionResult {
                wsel: two_e,
                regime: "energy",
                q_weir: 0.0,
                downstream_super_wsel: if mixed_flow {
                    self.mixed_downstream_exit(tailwater, q, bd_e, bu_e, false)
                } else {
                    None
                },
                wsel_downstream: None,
                wsel_approach: None,
                replaced_method: None,
                root_fallback_warning: self.root_fallback.get(),
            };
        }
        let energy_result = || {
            self.root_fallback.set(None);
            let (bd_e, bu_e, two_e) = self.energy_profile(tailwater, q);
            FourSectionResult {
                wsel: two_e,
                regime: "energy",
                q_weir: 0.0,
                downstream_super_wsel: if mixed_flow {
                    self.mixed_downstream_exit(tailwater, q, bd_e, bu_e, false)
                } else {
                    None
                },
                wsel_downstream: None,
                wsel_approach: None,
                replaced_method: None,
                root_fallback_warning: self.root_fallback.get(),
            }
        };
        let energy = self.pressure_weir_energy(tailwater, q, true);
        let eg_down = self.energy_grade(Section::Three, tailwater, q);
        let (q_weir, submergence) = self.weir_flow(energy, tailwater, eg_down);
        if submergence > self.max_submergence {
            return energy_result();
        }
        // While the downstream face is open, pressure flow only takes over once it needs more energy
        // than open flow. An opening that is full on both sides has no open flow.
        let full_down = self.full_downstream(tailwater);
        if q_weir <= 0.0 && energy < low_energy && !full_down {
            return low_result;
        }
        // In HEC-RAS B_D_PR + B_D_END, if the pressure/weir upstream energy falls below the
        // controlling critical-depth energy at Section 3 (e.g. a compound approach section whose
        // main-channel critical depth has higher energy than the combined pressure/weir EGL, as
        // on Wailupe 0.105 at 1.5x P1 where EG_pr = 9.86 < EG(yc = 6.57) = 9.88), B_D_PR clamps
        // Section 3 to critical depth and B_D_END falls back to the High-Flow Energy solution.
        // If `crit_two` sits below a non-permanent ineffective-area trigger that is already
        // overtopped at `energy` (as on Beaver Creek P3 where `crit_two = 216.2 < trigger 216.7`),
        // include the open-branch minimum just above each overtopped trigger so closed-ineffective
        // energy does not falsely force a High-Flow Energy fallback.
        let crit_two = self.critical(Section::Two, q);
        let mut eg_crit_two = self.energy_grade(Section::Two, crit_two, q);
        for z_trig in non_permanent_ineff_triggers(self.upstream.xs.ineffective_flow_areas.as_ref())
        {
            if z_trig > crit_two - 1e-4 && z_trig < energy {
                eg_crit_two = eg_crit_two.min(self.energy_grade(Section::Two, z_trig + 1e-3, q));
            }
        }
        if energy < eg_crit_two - 1e-6 {
            return energy_result();
        }
        // In HEC-RAS B_DRIVER, sluice-gate pressure flow (no weir flow, downstream face open)
        // only computes Section 3 upstream; when the preceding Energy pass (B_D_SS) went through
        // critical depth inside the opening below the low chord (Class B) and B_D_S_MX found a
        // controlling supercritical exit at Section 2, HEC-RAS keeps that Energy exit (not the
        // Momentum exit). When weir flow or a submerged downstream face controls (as at Wailupe
        // 0.105 P3), the B_D_S_MX exit is not kept.
        let pressure_super_exit = if mixed_flow && q_weir <= 0.0 && !full_down {
            let (bd_e, bu_e, _) = self.energy_profile(tailwater, q);
            let deck_low_bd = self.low_chord_max(Section::Bd);
            if bu_e < deck_low && bd_e < deck_low_bd {
                self.mixed_downstream_exit(tailwater, q, bd_e, bu_e, false)
            } else {
                None
            }
        } else {
            None
        };
        self.root_fallback.set(None);
        let wsel = if !full_down && self.inlet_coeff <= 1e-6 {
            self.level_for_energy_sluice(energy, q)
        } else {
            self.level_for_energy(energy, q)
        };
        FourSectionResult {
            wsel,
            regime: if q_weir > 0.0 { "weir" } else { "pressure" },
            q_weir,
            downstream_super_wsel: pressure_super_exit,
            wsel_downstream: None,
            wsel_approach: None,
            replaced_method: None,
            root_fallback_warning: self.root_fallback.get(),
        }
    }

    /// Supercritical water level at section 3 for a known level at section 2 (Class C low flow).
    ///
    /// Per HEC-RAS Ch. 5, Yarnell and WSPRO do not apply to supercritical flow; only Energy and
    /// Momentum can solve Class C. When Momentum is enabled (either alone or alongside Energy
    /// under Highest Energy), Momentum steps downstream (`Two -> Bu -> Bd -> Three`) while flow
    /// stays below the deck low chord and does not gain energy; otherwise Energy is used.
    pub fn solve_downstream(&self, headwater: f64, q: f64) -> FourSectionResult {
        self.root_fallback.set(None);
        let energy_down = || {
            let bu = self.energy_step(Section::Two, headwater, Section::Bu, q, false);
            let bd = self.energy_step(Section::Bu, bu, Section::Bd, q, false);
            self.energy_step(Section::Bd, bd, Section::Three, q, false)
        };
        let mom_down = || {
            let bu = self.momentum_step_down_opt(Section::Two, headwater, Section::Bu, q)?;
            let bd = self.momentum_step_down(Section::Bu, bu, Section::Bd, q);
            let three = self.momentum_step_down(Section::Bd, bd, Section::Three, q);
            let under_deck =
                bu < self.low_chord_max(Section::Bu) && bd < self.low_chord_max(Section::Bd);
            let valid_energy = self.energy_grade(Section::Three, three, q)
                <= self.energy_grade(Section::Two, headwater, q) + 1e-6;
            (under_deck && valid_energy).then_some(three)
        };
        let mut replaced_method = match self.low_flow {
            LowFlowChoice::Yarnell => Some(("Yarnell", "energy")),
            LowFlowChoice::Wspro => Some(("WSPRO", "energy")),
            _ => None,
        };
        let wsel = match self.low_flow {
            LowFlowChoice::Momentum => {
                if let Some(three) = mom_down() {
                    three
                } else {
                    replaced_method = Some(("momentum", "energy"));
                    self.root_fallback.set(None);
                    energy_down()
                }
            }
            LowFlowChoice::Highest { momentum: true, .. } => {
                let eng = energy_down();
                if let Some(mom) = mom_down() {
                    // Per HEC-RAS Ch. 5 (B_D_SUP / B_D_END), under Highest Energy selection in
                    // Class C supercritical flow, the method with greater head loss (lower
                    // downstream energy grade / higher downstream water surface) controls.
                    mom.max(eng)
                } else {
                    eng
                }
            }
            _ => energy_down(),
        };
        FourSectionResult {
            wsel,
            regime: "low_c",
            q_weir: 0.0,
            downstream_super_wsel: None,
            wsel_downstream: None,
            wsel_approach: None,
            replaced_method,
            root_fallback_warning: self.root_fallback.get(),
        }
    }

    /// Read-only diagnostic wrapper exposing [`Self::weir_flow`] and controlling face.
    pub fn diagnostic_weir_flow(&self, energy: f64, tailwater: f64, q: f64) -> (f64, f64, &'static str) {
        if energy <= self.min_weir_elevation() {
            return (0.0, 0.0, "none");
        }
        let eg_down = self.energy_grade(Section::Three, tailwater, q);
        let face = self.controlling_weir_face(tailwater, eg_down);
        let (flow, sub) = self.face_weir_flow(face, energy, tailwater, eg_down);
        (flow, sub, if face == Section::Bd { "DS" } else { "US" })
    }

    /// Read-only diagnostic wrapper exposing [`Self::pressure_flow`], its mode, and full opening areas.
    pub fn diagnostic_pressure_flow(
        &self,
        energy: f64,
        tailwater: f64,
        q: f64,
    ) -> (f64, &'static str, f64, f64) {
        let openings = [self.full_opening(Section::Bu), self.full_opening(Section::Bd)];
        let q_press = self.pressure_flow(&openings, energy, tailwater, q);
        let mode = if self.full_downstream(tailwater) {
            "orifice"
        } else {
            "sluice"
        };
        let area_bu = openings[0].map_or(0.0, |p| p.area);
        let area_bd = openings[1].map_or(0.0, |p| p.area);
        (q_press, mode, area_bu, area_bd)
    }

    /// Read-only diagnostic wrapper exposing upstream energy grade at Section::Two.
    pub fn diagnostic_energy_grade_upstream(&self, wsel: f64, q: f64) -> f64 {
        self.energy_grade(Section::Two, wsel, q)
    }

    /// Read-only diagnostic wrapper exposing [`Self::energy_answer`].
    pub fn diagnostic_energy_answer(&self, tailwater: f64, q: f64) -> f64 {
        self.energy_answer(tailwater, q)
    }

    /// Read-only diagnostic wrapper exposing [`Self::low_flow_answer`].
    pub fn diagnostic_low_flow_answer(&self, tailwater: f64, q: f64) -> f64 {
        self.low_flow_answer(tailwater, q)
    }

    /// Read-only diagnostic wrapper exposing [`Self::pressure_weir_energy`].
    pub fn diagnostic_pressure_weir_energy(&self, tailwater: f64, q: f64, with_weir: bool) -> f64 {
        self.pressure_weir_energy(tailwater, q, with_weir)
    }

    /// Read-only diagnostic wrapper returning `(low_chord_max_bu, low_chord_max_bd)` in meters.
    pub fn diagnostic_low_chord_max(&self) -> (f64, f64) {
        (self.low_chord_max(Section::Bu), self.low_chord_max(Section::Bd))
    }

    /// Read-only diagnostic wrapper exposing [`Self::min_weir_elevation`].
    pub fn diagnostic_min_weir_elevation(&self) -> f64 {
        self.min_weir_elevation()
    }

    /// Read-only diagnostic wrapper: [`Self::energy_opening_answer`] with `q_open` through the
    /// bridge opening (`BdOpen` -> `BuOpen`) and `q_total` at the bounding sections.
    pub fn diagnostic_energy_opening_answer(&self, tailwater: f64, q_total: f64, q_open: f64) -> f64 {
        self.energy_opening_answer(tailwater, q_total, q_open)
    }

    /// Read-only diagnostic wrapper: [`Self::energy_answer`] with over-road flow blocked so only
    /// flow through the bridge opening under the deck is routed.
    pub fn diagnostic_energy_answer_opening_only(&self, tailwater: f64, q: f64) -> f64 {
        self.energy_opening_answer(tailwater, q, q)
    }
}

/// Root between two points with residuals of opposite sign: false position (Illinois), with a
/// bisection wherever that makes slow progress or the residual has no value.
fn refine((mut a, mut ra): (f64, f64), (mut b, mut rb): (f64, f64), residual: impl Fn(f64) -> Option<f64>) -> f64 {
    let sign = ra.signum();
    let (mut wa, mut wb) = (ra, rb);
    for k in 0..100 {
        if (b - a).abs() < 1e-10 || ra == 0.0 || rb == 0.0 {
            break;
        }
        let guess = a + wa / (wa - wb) * (b - a);
        let mid = if k % 3 == 2 || !guess.is_finite() { 0.5 * (a + b) } else { guess };
        match residual(mid) {
            Some(r) if r * sign > 0.0 => {
                (a, ra, wa) = (mid, r, r);
                wb *= 0.5;
            }
            Some(r) => {
                (b, rb, wb) = (mid, r, r);
                wa *= 0.5;
            }
            None => {
                // No value counts as the far side.
                (b, wb) = (mid, -sign * ra.abs());
                rb = wb;
            }
        }
    }
    if ra == 0.0 {
        a
    } else if rb == 0.0 {
        b
    } else {
        0.5 * (a + b)
    }
}

/// HEC-RAS sluice gate coefficient (Hydraulic Reference Manual Figure 5-5 / FHWA 1978) for a
/// depth over opening height ratio `Y3 / Z`.
fn sluice_coeff(ratio: f64) -> f64 {
    const CURVE: [(f64, f64); 16] = [
        (1.050, 0.270),
        (1.051, 0.2795),
        (1.057, 0.2970),
        (1.066, 0.3155),
        (1.0835, 0.3520),
        (1.100, 0.369),
        (1.125, 0.397),
        (1.150, 0.415),
        (1.175, 0.431),
        (1.200, 0.443),
        (1.250, 0.461),
        (1.300, 0.474),
        (1.400, 0.485),
        (1.500, 0.494),
        (1.600, 0.497),
        (1.700, 0.500),
    ];
    if ratio <= CURVE[0].0 {
        return CURVE[0].1;
    }
    CURVE
        .windows(2)
        .find(|w| ratio <= w[1].0)
        .map_or(0.5, |w| w[0].1 + (ratio - w[0].0) / (w[1].0 - w[0].0) * (w[1].1 - w[0].1))
}

/// Ground elevation at `x`, taken from the piece on the side that `inset` points to.
fn ground_between(xs: &CrossSection, x: f64, inset: f64) -> f64 {
    let probe = x + inset;
    if probe < xs.x[0] {
        return xs.y[0];
    }
    // First piece with a width that contains the probe.
    let end = if probe > xs.x[0] {
        xs.x.partition_point(|&v| v < probe)
    } else {
        xs.x.partition_point(|&v| v <= probe)
    };
    if end >= xs.x.len() {
        return xs.y[xs.y.len() - 1];
    }
    let (a, b) = (xs.x[end - 1], xs.x[end]);
    xs.y[end - 1] + (x - a) / (b - a) * (xs.y[end] - xs.y[end - 1])
}

/// Length of vertical face between two wet spans that meet at the same station.
fn exposed_wall_sides(a: Option<(f64, f64)>, b: Option<(f64, f64)>) -> (f64, f64) {
    match (a, b) {
        (None, None) => (0.0, 0.0),
        (Some(s), None) => (s.1 - s.0, 0.0),
        (None, Some(s)) => (0.0, s.1 - s.0),
        (Some(a), Some(b)) => {
            let shared = (a.1.min(b.1) - a.0.max(b.0)).max(0.0);
            (((a.1 - a.0) - shared).max(0.0), ((b.1 - b.0) - shared).max(0.0))
        }
    }
}

/// Hydraulic properties of a section with a deck and piers in it, under and over the deck.
/// When `opening_only` is true, water over the deck and past its ends is excluded (only the
/// opening beneath the low chord conveys flow).
fn integrate(
    xs: &CrossSection,
    deck: &FaceDeck,
    piers: &[FacePier],
    abutments: &[BlockedObstruction],
    wsel: f64,
    opening_only: bool,
) -> Props {
    let (x_min, x_max) = (xs.x[0], xs.x[xs.x.len() - 1]);
    let ineffective = xs.ineffective_flow_areas.as_ref().filter(|i| i.is_configured());
    let mut base_blocked: Vec<BlockedObstruction> =
        xs.blocked_obstructions.iter().flatten().cloned().collect();
    // Water below the top of a permanent ineffective area never flows, so it acts as ground.
    if let Some(i) = ineffective {
        let left = i.left_blocks.iter().map(|b| (b, b.start.unwrap_or(x_min), b.station));
        let right = i.right_blocks.iter().map(|b| (b, b.station, x_max));
        for (b, from, to) in left.chain(right) {
            if b.permanent && wsel >= b.elevation && to > from {
                base_blocked.push(BlockedObstruction {
                    stations: vec![from, to],
                    elevations: vec![b.elevation; 2],
                });
            }
        }
    }
    let mut no_pier_blocked = base_blocked.clone();
    no_pier_blocked.extend(abutments.iter().cloned());
    let mut pier_blocked: Vec<BlockedObstruction> = Vec::new();
    let mut fallback_piers: Vec<&FacePier> = Vec::new();
    for pier in piers {
        if pier.station <= x_min || pier.station >= x_max {
            continue;
        }
        let low = deck
            .chords_between(pier.station - 1e-6, pier.station + 1e-6)
            .map_or(f64::INFINITY, |c| c[0].0);
        let z_cap = if low.is_finite() {
            low
        } else {
            wsel.max(pier.elevations.last().copied().unwrap_or(wsel)) + 1.0
        };
        if let Some(obs) = pier.as_obstructions(z_cap) {
            pier_blocked.extend(obs);
        } else {
            fallback_piers.push(pier);
        }
    }
    let mut all_blocked = no_pier_blocked.clone();
    all_blocked.extend(pier_blocked.iter().cloned());

    let base_blocked = Some(base_blocked.as_slice()).filter(|b| !b.is_empty());
    let no_pier_blocked = Some(no_pier_blocked.as_slice()).filter(|b| !b.is_empty());
    let pier_blocked = Some(pier_blocked.as_slice()).filter(|b| !b.is_empty());
    let all_blocked = Some(all_blocked.as_slice()).filter(|b| !b.is_empty());

    let banks = xs.is_overbank.as_ref().filter(|f| f.len() == xs.x.len()).and_then(|flags| {
        let first = flags.iter().position(|&f| !f)?;
        let last = flags.iter().rposition(|&f| !f)?;
        Some((xs.x[first], xs.x[last]))
    });
    let channel_divides = banks.is_some_and(|(l, r)| xs.channel_divides_at_n(l, r));
    let zone_at = |x: f64| match banks {
        Some((l, _)) if x < l => 0,
        Some((_, r)) if x > r => 2,
        _ => 1,
    };

    let base_ground_at = |x: f64, inset: f64| {
        let g = ground_between(xs, x, inset);
        obstruction_top_at(x + inset, base_blocked).map_or(g, |top| top.max(g))
    };
    let no_pier_ground_at = |x: f64, inset: f64| {
        let g = ground_between(xs, x, inset);
        obstruction_top_at(x + inset, no_pier_blocked).map_or(g, |top| top.max(g))
    };
    let ground_at = |x: f64, inset: f64| {
        let g = no_pier_ground_at(x, inset);
        obstruction_top_at(x + inset, pier_blocked).map_or(g, |top| top.max(g))
    };

    // Active overhanging fallback piers in an overbank split that overbank into separate panels.
    let mut overbank_pier_cuts: Vec<f64> = Vec::new();
    for pier in &fallback_piers {
        if zone_at(pier.station) == 1 {
            continue;
        }
        let bottom = ground_at(pier.station, 0.0);
        let low = deck
            .chords_between(pier.station - 1e-6, pier.station + 1e-6)
            .map_or(f64::INFINITY, |c| c[0].0);
        if wsel.min(low) > bottom {
            overbank_pier_cuts.push(pier.station);
        }
    }

    let mut breaks: Vec<f64> = xs.x.clone();
    breaks.extend(&deck.stations);
    breaks.extend(&xs.n_stations);
    breaks.extend(&overbank_pier_cuts);
    all_blocked.iter().flat_map(|b| b.iter()).for_each(|b| breaks.extend(&b.stations));
    if let Some(i) = ineffective {
        breaks.extend(i.edges());
    }
    breaks.retain(|x| (x_min..=x_max).contains(x));
    breaks.sort_by(|a, b| a.total_cmp(b));
    breaks.dedup_by(|a, b| (*a - *b).abs() < 1e-9);

    let mut parts: Vec<Part> = Vec::new();
    let mut out = Props { alpha: 1.0, beta: 1.0, ..Props::default() };
    let mut bed_sum = 0.0;
    let mut bed_width = 0.0;
    // Wet spans (bottom, top) under and over the deck at the right end of the last piece:
    // `previous` tracks active conveyance water; `previous_wet` tracks geometric water before
    // ineffective-area masking so water-to-water ineffective boundaries never add solid walls.
    let mut previous = [None::<(f64, f64)>; 2];
    let mut previous_wet = [None::<(f64, f64)>; 2];
    let mut previous_n15 = 0.0f64;

    // Also break where abutments/obstructions meet the ground, and where piers meet abutments/ground.
    let mut crossings: Vec<f64> = Vec::new();
    for w in breaks.windows(2) {
        let eps = 1e-6 * (w[1] - w[0]);
        let gap_ob = |x: f64, inset: f64| {
            obstruction_top_at(x + inset, no_pier_blocked)
                .map(|t| t - ground_between(xs, x, inset))
        };
        if let (Some(a), Some(b)) = (gap_ob(w[0], eps), gap_ob(w[1], -eps)) {
            if a * b < 0.0 {
                crossings.push(w[0] + a / (a - b) * (w[1] - w[0]));
            }
        }
        let gap_pier = |x: f64, inset: f64| {
            obstruction_top_at(x + inset, pier_blocked)
                .map(|t| t - no_pier_ground_at(x, inset))
        };
        if let (Some(a), Some(b)) = (gap_pier(w[0], eps), gap_pier(w[1], -eps)) {
            if a * b < 0.0 {
                crossings.push(w[0] + a / (a - b) * (w[1] - w[0]));
            }
        }
    }
    breaks.extend(crossings);
    breaks.sort_by(|a, b| a.total_cmp(b));
    breaks.dedup_by(|a, b| (*a - *b).abs() < 1e-9);

    for w in breaks.windows(2) {
        let eps = 1e-6 * (w[1] - w[0]);
        let bga = base_ground_at(w[0], eps);
        let bgb = base_ground_at(w[1], -eps);
        let npa = no_pier_ground_at(w[0], eps);
        let npb = no_pier_ground_at(w[1], -eps);
        let ga = ground_at(w[0], eps);
        let gb = ground_at(w[1], -eps);
        let chords = deck.chords_between(w[0], w[1]);
        if opening_only && previous[0].is_none() {
            let Some([(la, _), (lb, _)]) = chords else { continue };
            if la <= ga && lb <= gb {
                continue;
            }
        }
        // Every line is straight between breaks, so split where any two of them cross.
        let mut lines = vec![(ga, gb), (wsel, wsel)];
        if bga < npa - 1e-9 || bgb < npb - 1e-9 {
            lines.push((bga, bgb));
        }
        if npa < ga - 1e-9 || npb < gb - 1e-9 {
            lines.push((npa, npb));
        }
        if let Some([(la, ha), (lb, hb)]) = chords {
            lines.push((la, lb));
            lines.push((ha, hb));
        }
        let mut cuts = vec![0.0, 1.0];
        for i in 0..lines.len() {
            for j in 0..i {
                let (da, db) = (lines[i].0 - lines[j].0, lines[i].1 - lines[j].1);
                if da * db < 0.0 {
                    cuts.push(da / (da - db));
                }
            }
        }
        cuts.sort_by(|a, b| a.total_cmp(b));

        for c in cuts.windows(2).filter(|c| c[1] - c[0] > 1e-9) {
            let at = |line: (f64, f64), t: f64| line.0 + t * (line.1 - line.0);
            let tm = 0.5 * (c[0] + c[1]);
            let width = (c[1] - c[0]) * (w[1] - w[0]);
            let x_mid = w[0] + tm * (w[1] - w[0]);
            let ineff = ineffective.is_some_and(|i| i.is_ineffective_at(x_mid, wsel));
            let zone = zone_at(x_mid);
            let n15 = xs.get_manning_n(x_mid).powf(1.5);
            // Bottom and top lines of the water under and over the deck.
            let base_ground = (bga, bgb);
            let no_pier_ground = (npa, npb);
            let ground = (ga, gb);
            let surface = (wsel, wsel);
            let moment_between = |bot: (f64, f64), top: (f64, f64)| {
                let m = [c[0], tm, c[1]].map(|t| {
                    let (b, t) = (at(bot, t), at(top, t));
                    0.5 * ((wsel - b).powi(2) - (wsel - t).powi(2))
                });
                width * (m[0] + 4.0 * m[1] + m[2]) / 6.0
            };
            if !ineff && !opening_only {
                if at(no_pier_ground, tm) > at(base_ground, tm) && wsel > at(base_ground, tm) {
                    let top = if wsel > at(no_pier_ground, tm) { no_pier_ground } else { surface };
                    out.deck_moment += moment_between(base_ground, top);
                }
                if let Some([(la, ha), (lb, hb)]) = chords {
                    let (low, high) = ((la, lb), (ha, hb));
                    let bot = if at(low, tm) > at(no_pier_ground, tm) { low } else { no_pier_ground };
                    if at(high, tm) > at(bot, tm) && wsel > at(bot, tm) {
                        let top = if wsel > at(high, tm) { high } else { surface };
                        out.deck_moment += moment_between(bot, top);
                    }
                }
            }
            if !ineff && at(ground, tm) > at(no_pier_ground, tm) + 1e-12 && wsel > at(no_pier_ground, tm) {
                let p_lim = match chords {
                    Some([(la, _), (lb, _)]) if at((la, lb), tm) < wsel => (la, lb),
                    _ => surface,
                };
                if at(p_lim, tm) > at(no_pier_ground, tm) {
                    let p_top = if at(ground, tm) < at(p_lim, tm) { ground } else { p_lim };
                    out.pier_area += width * (at(p_top, tm) - at(no_pier_ground, tm));
                    out.pier_moment += moment_between(no_pier_ground, p_top);
                }
            }
            let mut spans = [None; 2];
            if let Some([(la, ha), (lb, hb)]) = chords {
                let (low, high) = ((la, lb), (ha, hb));
                if at(low, tm) > at(ground, tm) && wsel > at(ground, tm) {
                    let top = if wsel > at(low, tm) { low } else { surface };
                    spans[0] = Some((ground, top));
                }
                if !opening_only {
                    let crest = if at(high, tm) > at(ground, tm) { high } else { ground };
                    let is_open = spans[0].is_some() && at(high, tm) <= at(low, tm);
                    if wsel > at(crest, tm) && !is_open {
                        spans[1] = Some((crest, surface));
                    }
                }
            } else if !opening_only && wsel > at(ground, tm) {
                spans[0] = Some((ground, surface));
            }
            let raw_lefts = spans.map(|span| span.map(|(b, t)| (at(b, c[0]), at(t, c[0]))));
            let raw_rights = spans.map(|span| span.map(|(b, t)| (at(b, c[1]), at(t, c[1]))));
            if ineff {
                spans = [None; 2];
            }

            let walls = [
                exposed_wall_sides(previous_wet[0], raw_lefts[0]),
                exposed_wall_sides(previous_wet[1], raw_lefts[1]),
            ];
            // Vertical faces wetted by the previous piece belong to the previous part (e.g. a
            // right abutment wall closing an under-deck opening before entering the right overbank).
            // Only solid boundaries (deck/abutment/pier/obstruction) add wetted walls — never
            // water-to-water ineffective flow boundaries.
            for (k, &(wall_prev, _)) in walls.iter().enumerate() {
                if wall_prev > 1e-9 && previous[k].is_some() {
                    if let Some(part) = parts.last_mut() {
                        part.flow.perimeter += wall_prev;
                        part.flow.pn15 += wall_prev * previous_n15;
                    }
                }
            }

            // The channel is one part unless its roughness divides it. An overbank has a new part after every dry
            // gap, every active pier, and every change of roughness.
            if spans.iter().any(|s| s.is_some()) {
                let left_edge = x_mid - 0.5 * width;
                let pier_split = zone != 1
                    && overbank_pier_cuts.iter().any(|&p| (p - left_edge).abs() < 1e-6);
                let continues = !pier_split
                    && parts.last().is_some_and(|p| {
                        p.zone == zone
                            && (previous_n15 == n15 || (zone == 1 && !channel_divides))
                            && (zone == 1
                                || (previous[0].or(previous[1]).is_some()
                                    && previous[0].is_some() == spans[0].is_some()))
                    });
                if !continues {
                    parts.push(Part { zone, start: left_edge, end: x_mid, flow: Zone::default() });
                }
            }
            for (k, span) in spans.iter().enumerate() {
                let wall_curr = walls[k].1;
                if wall_curr > 1e-9 && span.is_some() {
                    if let Some(part) = parts.last_mut() {
                        part.flow.perimeter += wall_curr;
                        part.flow.pn15 += wall_curr * n15;
                    }
                }
                previous[k] = span.map(|(b, t)| (at(b, c[1]), at(t, c[1])));
                previous_wet[k] = raw_rights[k];
                let Some((bottom, top)) = span else { continue };
                let heights = [c[0], tm, c[1]].map(|t| {
                    let (b, t) = (at(*bottom, t), at(*top, t));
                    (b, t)
                });
                let part = parts.last_mut().expect("a wet piece has a part");
                part.end = x_mid + 0.5 * width;
                if k == 0 {
                    bed_sum += width * heights[1].0;
                    bed_width += width;
                }
                out.area += width * (heights[1].1 - heights[1].0);
                part.flow.area += width * (heights[1].1 - heights[1].0);
                let m = heights.map(|(b, t)| 0.5 * ((wsel - b).powi(2) - (wsel - t).powi(2)));
                out.moment += width * (m[0] + 4.0 * m[1] + m[2]) / 6.0;
                let mut wetted = width.hypot(heights[2].0 - heights[0].0);
                if heights[1].1 < wsel - 1e-9 {
                    wetted += width.hypot(heights[2].1 - heights[0].1);
                } else {
                    out.top_width += width;
                }
                part.flow.perimeter += wetted;
                part.flow.pn15 += wetted * n15;
            }
            if spans.iter().any(|s| s.is_some()) {
                previous_n15 = n15;
            }
        }
    }
    for span in previous.iter().flatten() {
        let wall = span.1 - span.0;
        if let Some(part) = parts.last_mut() {
            part.flow.perimeter += wall;
            part.flow.pn15 += wall * previous_n15;
        }
    }

    let mut fallback_pier_area = 0.0;
    let mut fallback_pier_moment = 0.0;
    for pier in fallback_piers {
        let bottom = ground_at(pier.station, 0.0);
        let eps = 1e-6;
        let low = deck
            .chords_between(pier.station - eps, pier.station + eps)
            .map_or(f64::INFINITY, |c| c[0].0);
        let top = wsel.min(low);
        if top <= bottom {
            continue;
        }
        let p_zone = zone_at(pier.station);
        let targets: (Option<usize>, Option<usize>) = if p_zone != 1 {
            let li = parts
                .iter()
                .position(|p| p.zone == p_zone && (p.end - pier.station).abs() < 1e-5);
            let ri = parts
                .iter()
                .position(|p| p.zone == p_zone && (p.start - pier.station).abs() < 1e-5);
            if li.is_some() || ri.is_some() {
                (li, ri)
            } else {
                (
                    parts
                        .iter()
                        .position(|p| (p.start..=p.end).contains(&pier.station)),
                    None,
                )
            }
        } else {
            (
                parts
                    .iter()
                    .position(|p| (p.start..=p.end).contains(&pier.station)),
                None,
            )
        };
        if targets.0.is_none() && targets.1.is_none() {
            continue;
        }
        let (area, moment) = pier.area_and_moment(bottom, top, wsel);
        let n15 = xs.get_manning_n(pier.station).powf(1.5);
        out.pier_area += area;
        out.pier_moment += moment;
        fallback_pier_area += area;
        fallback_pier_moment += moment;
        let w_bed = pier.width_at(bottom);
        let w_ceil = if wsel > low { pier.width_at(low) } else { 0.0 };
        bed_sum -= w_bed * bottom;
        bed_width -= w_bed;
        // The sides of the pier are wet instead of the bed under it (and the deck ceiling above it
        // when water reaches the low chord).
        let wetted = pier.side_length(bottom, top) - w_bed - w_ceil;
        let apply_pier = |part: &mut Part, a: f64, wp: f64| {
            part.flow.area = (part.flow.area - a).max(0.0);
            let wp_clamped = wp.max(0.01 * part.flow.perimeter - part.flow.perimeter);
            part.flow.perimeter += wp_clamped;
            part.flow.pn15 = (part.flow.pn15 + wp_clamped * n15).max(0.0);
        };
        match targets {
            (Some(li), Some(ri)) if li != ri => {
                apply_pier(&mut parts[li], 0.5 * area, 0.5 * wetted);
                apply_pier(&mut parts[ri], 0.5 * area, 0.5 * wetted);
            }
            (Some(idx), _) | (_, Some(idx)) => {
                apply_pier(&mut parts[idx], area, wetted);
            }
            (None, None) => {}
        }
        if wsel <= low {
            out.top_width -= pier.width_at(wsel);
        }
    }
    out.area -= fallback_pier_area;
    out.moment -= fallback_pier_moment;
    out.bed_elevation = if bed_width > 1e-9 { bed_sum / bed_width } else { 0.0 };
    out.wetted_width = bed_width.max(0.0);

    // Conveyance and area of the left overbank, channel and right overbank.
    let mut k = [0.0; 3];
    let mut areas = [0.0; 3];
    for part in &parts {
        k[part.zone] += part.flow.conveyance();
        areas[part.zone] += part.flow.area;
    }
    out.conveyance = k.iter().sum();
    if out.conveyance > 1e-9 && out.area > 1e-9 {
        let sum: f64 = k
            .iter()
            .zip(&areas)
            .filter(|(_, &a)| a > 1e-9)
            .map(|(k, a)| k.powi(3) / a.powi(2))
            .sum();
        out.beta = crate::geometry::momentum_beta(k, areas, out.conveyance, out.area);
        out.alpha = (sum * out.area.powi(2) / out.conveyance.powi(3)).max(1.0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{IneffectiveBlock, IneffectiveFlowAreas};
    use crate::utils::UnitSystem;

    fn make_sloping_roadway_xs(station: f64, ineff_elev: Option<f64>) -> (CrossSection, GeometryTable) {
        // Channel x in [10, 30] bed at 0 m, right floodplain x in [30, 80] at 3.5 m, walls to 12 m.
        let xs = CrossSection {
            station,
            x: vec![0.0, 10.0, 10.0, 30.0, 30.0, 80.0, 80.0],
            y: vec![12.0, 12.0, 0.0, 0.0, 3.5, 3.5, 12.0],
            n_stations: vec![0.0, 10.0, 30.0],
            n_values: vec![0.06, 0.03, 0.06],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![true, true, false, false, true, true, true]),
            blocked_obstructions: None,
            coeff_contraction: None,
            coeff_expansion: None,
            ineffective_flow_areas: ineff_elev.map(|elev| IneffectiveFlowAreas {
                left_blocks: vec![],
                right_blocks: vec![IneffectiveBlock {
                    station: 30.0,
                    elevation: elev,
                    start: None,
                    permanent: false,
                }],
            }),
            guide_banks: None,
        };
        let table = xs.generate_lookup_table(40);
        (xs, table)
    }

    fn make_bridge<'a>(
        up: ReachSection<'a>,
        dn: ReachSection<'a>,
        low_flow: LowFlowChoice,
        high_flow_energy: bool,
    ) -> FourSectionBridge<'a> {
        // Opening under deck at x in [10, 30] with low chord = 8.0 m, high chord = 9.0 m;
        // right approach roadway x in [30, 80] dips to 4.5 m (< low chord 8.0 m).
        let deck = FaceDeck {
            stations: vec![0.0, 10.0, 10.0, 30.0, 30.0, 80.0],
            low: vec![0.0, 0.0, 8.0, 8.0, 0.0, 0.0],
            high: vec![10.0, 9.0, 9.0, 9.0, 4.5, 4.5],
        };
        FourSectionBridge {
            upstream: up,
            downstream: dn,
            deck_up: deck.clone(),
            deck_down: deck,
            memory: None,
            piers: vec![],
            piers_down: None,
            abutments: vec![],
            lengths: [15.0, 10.0, 15.0],
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
            low_flow,
            high_flow_energy,
            pressure_flow_use_energy: true,
            momentum_add_friction: true,
            momentum_add_weight: true,
            drag_coeff: 2.0,
            yarnell_k: 1.25,
            inlet_coeff: 0.0,
            orifice_coeff: 0.8,
            weir_coeff: 1.44,
            max_submergence: 0.98,
            min_weir_elevation: None,
            wspro: WsproParams::default(),
            wspro_exit: None,
            wspro_approach: None,
            std_step_tol: 0.003048,
            critical_levels: Default::default(),
            root_fallback: Default::default(),
        }
    }

    #[test]
    fn low_flow_energy_plus_weir_splits_flow_and_balances_energy() {
        let (xs_up, tbl_up) = make_sloping_roadway_xs(40.0, None);
        let (xs_dn, tbl_dn) = make_sloping_roadway_xs(0.0, None);
        let bridge = make_bridge(
            ReachSection { table: &tbl_up, xs: &xs_up },
            ReachSection { table: &tbl_dn, xs: &xs_dn },
            LowFlowChoice::Energy,
            false,
        );

        let tw = 5.2; // above road crest 4.5 m, well below low chord 8.0 m
        let q = 300.0;
        let res = bridge.solve_upstream(tw, q);
        assert_eq!(res.regime, "weir");
        assert!(res.q_weir > 0.0 && res.q_weir < q, "q_weir={}", res.q_weir);

        // Verify energy balance between opening flow and weir flow at the converged upstream EG.
        let eg_up = bridge.energy_grade(Section::Two, res.wsel, q);
        let eg_dn = bridge.energy_grade(Section::Three, tw, q);
        assert!(eg_up > 4.5 && eg_up < 8.0, "eg_up={eg_up}");
        let (q_weir_check, _) = bridge.weir_flow(eg_up, tw, eg_dn);
        assert!(
            (q_weir_check - res.q_weir).abs() < 1e-3 * q,
            "weir mismatch: {q_weir_check} vs {}",
            res.q_weir
        );
        let ws_open = bridge.energy_opening_answer(tw, q, q - res.q_weir);
        assert!(
            (ws_open - res.wsel).abs() < 1e-4,
            "opening WS mismatch: {ws_open} vs {}",
            res.wsel
        );

        // Full-section Manning energy carries less over the road than the weir, so E+W lowers WSEL.
        let full_energy_ws = bridge.energy_answer(tw, q);
        assert!(
            res.wsel < full_energy_ws,
            "E+W wsel {} should be lower than full-section energy {}",
            res.wsel,
            full_energy_ws
        );

        // Below the roadway crest (4.5 m), stays pure low_a with q_weir = 0.
        let low = bridge.solve_upstream(3.0, 80.0);
        assert_eq!(low.regime, "low_a");
        assert_eq!(low.q_weir, 0.0);
    }

    #[test]
    fn low_flow_weir_respects_high_flow_energy_momentum_and_us_ineffective() {
        let (xs_up, tbl_up) = make_sloping_roadway_xs(40.0, None);
        let (xs_dn, tbl_dn) = make_sloping_roadway_xs(0.0, None);

        // High-flow Energy Only disables weir combination.
        let br_en = make_bridge(
            ReachSection { table: &tbl_up, xs: &xs_up },
            ReachSection { table: &tbl_dn, xs: &xs_dn },
            LowFlowChoice::Energy,
            true,
        );
        let r_en = br_en.solve_upstream(5.2, 300.0);
        assert_eq!(r_en.regime, "low_a");
        assert_eq!(r_en.q_weir, 0.0);

        // Momentum low-flow method does not combine with weir flow (HEC-RAS Ch. 5).
        let br_mom = make_bridge(
            ReachSection { table: &tbl_up, xs: &xs_up },
            ReachSection { table: &tbl_dn, xs: &xs_dn },
            LowFlowChoice::Momentum,
            false,
        );
        let r_mom = br_mom.solve_upstream(5.2, 300.0);
        assert_eq!(r_mom.regime, "low_a");
        assert_eq!(r_mom.q_weir, 0.0);

        // Active US ineffective flow area over the roadway (trigger 6.0 m > EG) suppresses weir flow;
        // once EG exceeds 6.0 m, E+W activates.
        let (xs_up_in, tbl_up_in) = make_sloping_roadway_xs(40.0, Some(6.0));
        let br_in = make_bridge(
            ReachSection { table: &tbl_up_in, xs: &xs_up_in },
            ReachSection { table: &tbl_dn, xs: &xs_dn },
            LowFlowChoice::Energy,
            false,
        );
        let r_blocked = br_in.solve_upstream(5.2, 300.0);
        assert_eq!(r_blocked.regime, "low_a");
        assert_eq!(r_blocked.q_weir, 0.0);

        let r_active = br_in.solve_upstream(6.2, 400.0);
        assert_eq!(r_active.regime, "weir");
        assert!(r_active.q_weir > 0.0);
    }

    #[test]
    fn bridge_face_critical_depth_ignores_low_chord_lid_cliff() {
        // Channel (x = 80..90 m, bed 0 m, n = 0.03) with a rough left overbank (x = 0..80 m,
        // bed 2.0 m, n = 0.12) and bridge deck spanning only the channel with low chord 3.5 m.
        // At Q = 200 m3/s, a smooth critical minimum sits below 3.5 m (~3.15 m); hitting the lid
        // at 3.5 m drops channel conveyance and alpha, creating a step-down cliff in E(y) at 3.5 m+.
        // find_critical(Section::Bu) must find the smooth minimum below 3.5 m rather than 3.5 m+.
        // At Q = 600 m3/s, no smooth minimum exists below 3.5 m, so it must find the smooth
        // minimum above 3.5 m (not capped at low_chord).
        let make_xs = |station: f64| {
            let xs = CrossSection {
                station,
                x: vec![0.0, 0.0, 79.0, 80.0, 80.0, 90.0, 90.0, 91.0],
                y: vec![10.0, 2.0, 2.0, 4.0, 0.0, 0.0, 4.0, 10.0],
                n_stations: vec![0.0, 80.0, 90.0],
                n_values: vec![0.12, 0.03, 0.12],
                unit_system: UnitSystem::Metric,
                is_overbank: Some(vec![true, true, true, false, false, false, false, true]),
                ..Default::default()
            };
            let table = xs.generate_lookup_table(100);
            (xs, table)
        };
        let (xs_up, tbl_up) = make_xs(20.0);
        let (xs_dn, tbl_dn) = make_xs(0.0);
        let bridge = FourSectionBridge {
            upstream: ReachSection { table: &tbl_up, xs: &xs_up },
            downstream: ReachSection { table: &tbl_dn, xs: &xs_dn },
            deck_up: FaceDeck {
                stations: vec![80.0, 90.0],
                low: vec![3.5, 3.5],
                high: vec![5.0, 5.0],
            },
            deck_down: FaceDeck {
                stations: vec![80.0, 90.0],
                low: vec![3.5, 3.5],
                high: vec![5.0, 5.0],
            },
            piers: vec![],
            piers_down: None,
            abutments: vec![],
            lengths: [2.0, 16.0, 2.0],
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
            memory: None,
            low_flow: LowFlowChoice::Energy,
            high_flow_energy: true,
            pressure_flow_use_energy: true,
            momentum_add_friction: true,
            momentum_add_weight: true,
            inlet_coeff: 0.0,
            orifice_coeff: 0.8,
            weir_coeff: 1.44,
            drag_coeff: 1.33,
            yarnell_k: 0.0,
            max_submergence: 0.95,
            min_weir_elevation: None,
            wspro: WsproParams::default(),
            wspro_exit: None,
            wspro_approach: None,
            std_step_tol: 0.003048,
            critical_levels: std::cell::RefCell::new(Vec::new()),
            root_fallback: std::cell::Cell::new(None),
        };

        let crit_low_q = bridge.critical(Section::Bu, 200.0);
        assert!(
            crit_low_q < 3.45 && crit_low_q > 2.5,
            "low-flow Bu critical depth must lie at the smooth confined minimum below 3.5 m, got {crit_low_q:.3} m"
        );
        let crit_high_q = bridge.critical(Section::Bu, 600.0);
        assert!(
            crit_high_q > 3.55,
            "high-flow Bu critical depth must rise above low_chord 3.5 m when no confined minimum exists, got {crit_high_q:.3} m"
        );
    }

    #[test]
    fn mixed_flow_bridge_detects_b_d_s_mx_supercritical_exit_and_skips_pressure_exit() {
        // Steep drop across a bridge: Bu goes critical under energy low flow and steps
        // supercritical to Section::Three, where SF_sup > SF_sub (B_D_S_MX returns Some).
        // Under high-tailwater pressure/weir flow, B_D_S_MX is not triggered (returns None).
        let make_rect = |station: f64, bed: f64| {
            let xs = CrossSection {
                station,
                x: vec![0.0, 0.0, 10.0, 10.0],
                y: vec![bed + 10.0, bed, bed, bed + 10.0],
                n_stations: vec![0.0],
                n_values: vec![0.02],
                unit_system: UnitSystem::Metric,
                ..Default::default()
            };
            let table = xs.generate_lookup_table(100);
            (xs, table)
        };
        let (xs_up, tbl_up) = make_rect(20.0, 2.0);
        let (xs_dn, tbl_dn) = make_rect(0.0, 0.0);
        let bridge = FourSectionBridge {
            upstream: ReachSection { table: &tbl_up, xs: &xs_up },
            downstream: ReachSection { table: &tbl_dn, xs: &xs_dn },
            deck_up: FaceDeck {
                stations: vec![0.0, 10.0],
                low: vec![7.0, 7.0],
                high: vec![8.0, 8.0],
            },
            deck_down: FaceDeck {
                stations: vec![0.0, 10.0],
                low: vec![5.0, 5.0],
                high: vec![6.0, 6.0],
            },
            piers: vec![],
            piers_down: None,
            abutments: vec![],
            lengths: [2.0, 16.0, 2.0],
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
            memory: None,
            low_flow: LowFlowChoice::Energy,
            high_flow_energy: false,
            pressure_flow_use_energy: true,
            momentum_add_friction: true,
            momentum_add_weight: true,
            inlet_coeff: 0.0,
            orifice_coeff: 0.8,
            weir_coeff: 1.44,
            drag_coeff: 1.33,
            yarnell_k: 0.0,
            max_submergence: 0.95,
            min_weir_elevation: None,
            wspro: WsproParams::default(),
            wspro_exit: None,
            wspro_approach: None,
            std_step_tol: 0.003048,
            critical_levels: std::cell::RefCell::new(Vec::new()),
            root_fallback: std::cell::Cell::new(None),
        };

        let q = 80.0;
        let yc_dn = (q * q / (G_METRIC * 100.0)).cbrt();
        let res_low_tw = bridge.solve_upstream_with_mixed(yc_dn + 0.05, q, true);
        let super_exit = res_low_tw
            .downstream_super_wsel
            .expect("Class B energy drop must produce B_D_S_MX supercritical downstream exit");
        assert!(
            super_exit < yc_dn,
            "supercritical exit ({super_exit:.3} m) must lie below downstream critical depth ({yc_dn:.3} m)"
        );

        let res_pressure = bridge.solve_upstream_with_mixed(6.5, 400.0, true);
        assert!(
            matches!(res_pressure.regime, "pressure" | "weir"),
            "expected pressure/weir regime, got {}",
            res_pressure.regime
        );
        assert!(
            res_pressure.downstream_super_wsel.is_none(),
            "pressure/weir high flow must not overwrite downstream section with supercritical exit"
        );
    }

    #[test]
    fn sluice_coeff_matches_hecras_figure_5_5_and_wailupe_trials() {
        // HEC-RAS 7.0.2 Figure 5-5 / B_PR_SL table values across 1.05..2.0.
        assert!((sluice_coeff(1.0497) - 0.270).abs() < 1e-6);
        assert!((sluice_coeff(1.1808) - 0.4334).abs() < 0.001);
        assert!((sluice_coeff(1.20) - 0.443).abs() < 1e-6);
        assert!((sluice_coeff(1.2790) - 0.4685).abs() < 0.001);
        assert!((sluice_coeff(1.30) - 0.474).abs() < 1e-6);
        assert!((sluice_coeff(1.40) - 0.485).abs() < 1e-6);
        assert!((sluice_coeff(1.50) - 0.494).abs() < 1e-6);
        assert!((sluice_coeff(1.70) - 0.500).abs() < 1e-6);
        assert!((sluice_coeff(2.05) - 0.500).abs() < 1e-6);
    }

    #[test]
    fn stepped_pier_extends_to_low_chord_and_mean_bed_excludes_pier_footprint() {
        // Trapezoidal channel: bed at 0.0 from x=2..8, sloping banks to y=4.0 at x=0 and x=10.
        // Deck low chord at y=4.0 across [0, 10].
        // Stepped pier at x=5.0: width 1.0 from z=-1..2, width 2.0 from z=2..3 (top entered
        // below low chord 4.0). HEC-RAS extends width 2.0 from z=3 up to low chord 4.0.
        // Gross area below 4.0 = 0.5 * (6 + 10) * 4 = 32.0 m^2.
        // Pier area = 1.0 * (2 - 0) + 2.0 * (4 - 2) = 6.0 m^2 -> net area = 26.0 m^2.
        // Gross bed integral = 2 * (0.5 * 2 * 4) + 6 * 0 = 8.0 m^2 over width 10.0 m.
        // Excluding pier bed footprint (width 1.0 at y=0.0): mean bed = 8.0 / 9.0 m.
        let xs = CrossSection {
            station: 20.0,
            x: vec![0.0, 2.0, 8.0, 10.0],
            y: vec![4.0, 0.0, 0.0, 4.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            ..Default::default()
        };
        let deck = FaceDeck {
            stations: vec![0.0, 10.0],
            low: vec![4.0, 4.0],
            high: vec![6.0, 6.0],
        };
        let pier = FacePier {
            station: 5.0,
            elevations: vec![-1.0, 2.0, 2.0, 3.0],
            widths: vec![1.0, 1.0, 2.0, 2.0],
        };
        assert!((pier.width_at(3.8) - 2.0).abs() < 1e-9);

        let p = integrate(&xs, &deck, &[pier], &[], 4.0 - 1e-6, true);
        assert!(
            (p.area - 26.0).abs() < 1e-3,
            "net opening area with pier extended to low chord should be 26.0, got {:.4}",
            p.area
        );
        assert!(
            (p.pier_area - 6.0).abs() < 1e-3,
            "pier area extended from z=3 to low chord 4 should be 6.0, got {:.4}",
            p.pier_area
        );
        let expected_bed = 8.0 / 9.0;
        assert!(
            (p.bed_elevation - expected_bed).abs() < 1e-3,
            "mean open bed excluding pier footprint should be {expected_bed:.4}, got {:.4}",
            p.bed_elevation
        );
    }

    #[test]
    fn sluice_pressure_flow_matches_hand_worked_balance() {
        // Rectangular channel width 10 m, bed 0 m, deck low chord 4 m, high chord 10 m, no piers.
        // At WSEL_3 = 5.0 m (Y3/Z = 5/4 = 1.25 -> Cd = 0.461), A_3 = 50 m^2, A_bu = 40 m^2.
        // Pick Q so that E_3 = WSEL_3 + (Q/50)^2 / (2g) and Q = Cd * 40 * sqrt(2g * (E_3 - 2.0)).
        // Solving Q^2 = (0.461 * 40)^2 * 2g * (3.0 + Q^2 / (2g * 2500)):
        //   Q^2 * (1 - (18.44 / 50)^2) = 18.44^2 * 2g * 3.0 -> Q = 152.1426 m^3/s.
        let make_rect = |station: f64| {
            let xs = CrossSection {
                station,
                x: vec![0.0, 0.0, 10.0, 10.0],
                y: vec![12.0, 0.0, 0.0, 12.0],
                n_stations: vec![0.0],
                n_values: vec![0.02],
                unit_system: UnitSystem::Metric,
                ..Default::default()
            };
            let table = xs.generate_lookup_table(120);
            (xs, table)
        };
        let (xs_up, tbl_up) = make_rect(20.0);
        let (xs_dn, tbl_dn) = make_rect(0.0);
        let bridge = FourSectionBridge {
            upstream: ReachSection { table: &tbl_up, xs: &xs_up },
            downstream: ReachSection { table: &tbl_dn, xs: &xs_dn },
            deck_up: FaceDeck {
                stations: vec![0.0, 10.0],
                low: vec![4.0, 4.0],
                high: vec![10.0, 10.0],
            },
            deck_down: FaceDeck {
                stations: vec![0.0, 10.0],
                low: vec![4.0, 4.0],
                high: vec![10.0, 10.0],
            },
            piers: vec![],
            piers_down: None,
            abutments: vec![],
            lengths: [2.0, 16.0, 2.0],
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
            memory: None,
            low_flow: LowFlowChoice::Energy,
            high_flow_energy: false,
            pressure_flow_use_energy: true,
            momentum_add_friction: true,
            momentum_add_weight: true,
            inlet_coeff: 0.0,
            orifice_coeff: 0.8,
            weir_coeff: 1.44,
            drag_coeff: 0.0,
            yarnell_k: 0.0,
            max_submergence: 0.95,
            min_weir_elevation: None,
            wspro: WsproParams::default(),
            wspro_exit: None,
            wspro_approach: None,
            std_step_tol: 0.003048,
            critical_levels: std::cell::RefCell::new(Vec::new()),
            root_fallback: std::cell::Cell::new(None),
        };

        let c_a = 0.461 * 40.0;
        let q = (c_a * c_a * 2.0 * G_METRIC * 3.0 / (1.0 - (c_a / 50.0).powi(2))).sqrt();
        let res = bridge.solve_upstream(3.5, q);
        assert_eq!(res.regime, "pressure");
        assert!(
            (res.wsel - 5.0).abs() < 1e-3,
            "sluice pressure WSEL should match analytical 5.000 m, got {:.4} m",
            res.wsel
        );
    }

    #[test]
    fn class_c_momentum_matches_hand_worked_balance_and_method_selection() {
        // Rectangular channel width B = 10 m, Manning n = 0.02, bed drop z_Two = 1.0 m ->
        // z_Three = 0.0 m, bridge lengths [5, 20, 5] m, single centered pier width wp = 1.0 m
        // (net opening width Bo = 9.0 m), Cd = 2.0, deck low chord = 10.0 m (well above flow).
        // Discharge Q = 100 m^3/s, upstream supercritical depth y2 = 1.2 m (wsel2 = 2.2 m;
        // yc_Two = (100^2 / (9.80665 * 100))^(1/3) = 2.168 m).
        let make_rect = |station: f64, bed: f64| {
            let xs = CrossSection {
                station,
                x: vec![0.0, 0.0, 10.0, 10.0],
                y: vec![bed + 12.0, bed, bed, bed + 12.0],
                n_stations: vec![0.0],
                n_values: vec![0.02],
                unit_system: UnitSystem::Metric,
                ..Default::default()
            };
            let table = xs.generate_lookup_table(120);
            (xs, table)
        };
        let (xs_up, tbl_up) = make_rect(30.0, 1.0);
        let (xs_dn, tbl_dn) = make_rect(0.0, 0.0);
        let build = |low_flow: LowFlowChoice, add_weight: bool| FourSectionBridge {
            upstream: ReachSection { table: &tbl_up, xs: &xs_up },
            downstream: ReachSection { table: &tbl_dn, xs: &xs_dn },
            deck_up: FaceDeck {
                stations: vec![0.0, 10.0],
                low: vec![10.0, 10.0],
                high: vec![12.0, 12.0],
            },
            deck_down: FaceDeck {
                stations: vec![0.0, 10.0],
                low: vec![10.0, 10.0],
                high: vec![12.0, 12.0],
            },
            piers: vec![FacePier {
                station: 5.0,
                elevations: vec![-1.0, 10.0],
                widths: vec![1.0, 1.0],
            }],
            piers_down: None,
            abutments: vec![],
            lengths: [5.0, 20.0, 5.0],
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
            memory: None,
            low_flow,
            high_flow_energy: true,
            pressure_flow_use_energy: true,
            momentum_add_friction: true,
            momentum_add_weight: add_weight,
            inlet_coeff: 0.0,
            orifice_coeff: 0.8,
            weir_coeff: 1.44,
            drag_coeff: 2.0,
            yarnell_k: 1.25,
            max_submergence: 0.95,
            min_weir_elevation: None,
            wspro: WsproParams::default(),
            wspro_exit: None,
            wspro_approach: None,
            std_step_tol: 0.003048,
            critical_levels: std::cell::RefCell::new(Vec::new()),
            root_fallback: std::cell::Cell::new(None),
        };

        let q = 100.0;
        let n = 0.02;
        let b_full = 10.0;
        let b_open = 9.0;
        let wp = 1.0;
        let cd = 2.0;

        // Exact rectangular-channel hydraulics (beta = 1):
        //   Two/Three: A = 10 y, P = 10 + 2 y, M = 5 y^2
        //   Bu/Bd:     A = 9 y,  P = 9 + 4 y (two bank walls + two pier faces), M = 4.5 y^2,
        //              P_pier = 0.5 * wp * y^2, A_pier = wp * y.
        let sf_rect = |w: f64, y: f64| q * q / (G_METRIC * w * y) + 0.5 * w * y * y;
        let k_rect = |w: f64, p: f64, y: f64| {
            let a = w * y;
            (1.0 / n) * a * (a / p).powf(2.0 / 3.0)
        };
        let bisect = |mut lo: f64, mut hi: f64, f: &dyn Fn(f64) -> f64| -> f64 {
            let flo = f(lo);
            for _ in 0..80 {
                let mid = 0.5 * (lo + hi);
                if flo * f(mid) <= 0.0 {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            0.5 * (lo + hi)
        };

        // Step 1 (Two -> Bu, L = 5 m, bed_drop = 0):
        //   SF_Bu + P_pier_Bu + 0.5 * Cd * A_p(Two) * Q^2 / (g * A_Two^2) + F_fric = SF_Two.
        let y_two = 1.2;
        let a_two = b_full * y_two;
        let k_two = k_rect(b_full, b_full + 2.0 * y_two, y_two);
        let sf_two = sf_rect(b_full, y_two);
        let yc_bu = (q * q / (G_METRIC * b_open * b_open)).cbrt();
        let y_bu_exact = bisect(0.2, yc_bu, &|y| {
            let a = b_open * y;
            let k = k_rect(b_open, b_open + 4.0 * y, y);
            let s_f = (2.0 * q / (k_two + k)).powi(2);
            let f_fric = 0.5 * (a_two + a) * s_f * 5.0;
            let p_pier = 0.5 * wp * y * y;
            let f_drag = 0.5 * cd * (wp * y_two) * q * q / (G_METRIC * a_two * a_two);
            sf_rect(b_open, y) + p_pier + f_drag + f_fric - sf_two
        });

        // Step 2 (Bu -> Bd, L = 20 m, bed_drop = 1.0 m):
        //   SF_Bd + F_fric - 0.5 * (A_Bu + A_Bd) * 1.0 = SF_Bu.
        let a_bu = b_open * y_bu_exact;
        let k_bu = k_rect(b_open, b_open + 4.0 * y_bu_exact, y_bu_exact);
        let sf_bu = sf_rect(b_open, y_bu_exact);
        let y_bd_exact = bisect(0.2, yc_bu, &|y| {
            let a = b_open * y;
            let k = k_rect(b_open, b_open + 4.0 * y, y);
            let s_f = (2.0 * q / (k_bu + k)).powi(2);
            let f_fric = 0.5 * (a_bu + a) * s_f * 20.0;
            let f_wt = 0.5 * (a_bu + a) * 1.0;
            sf_rect(b_open, y) + f_fric - f_wt - sf_bu
        });

        // Step 3 (Bd -> Three, L = 5 m, bed_drop = 0):
        //   SF_Three + F_fric - P_pier_Bd = SF_Bd.
        let a_bd = b_open * y_bd_exact;
        let k_bd = k_rect(b_open, b_open + 4.0 * y_bd_exact, y_bd_exact);
        let sf_bd = sf_rect(b_open, y_bd_exact);
        let p_pier_bd = 0.5 * wp * y_bd_exact * y_bd_exact;
        let yc_three = (q * q / (G_METRIC * b_full * b_full)).cbrt();
        let y_three_exact = bisect(0.2, yc_three, &|y| {
            let a = b_full * y;
            let k = k_rect(b_full, b_full + 2.0 * y, y);
            let s_f = (2.0 * q / (k_bd + k)).powi(2);
            let f_fric = 0.5 * (a_bd + a) * s_f * 5.0;
            sf_rect(b_full, y) + f_fric - p_pier_bd - sf_bd
        });

        let br_mom = build(LowFlowChoice::Momentum, true);
        let bu_num = br_mom.momentum_step_down(Section::Two, 1.0 + y_two, Section::Bu, q);
        let bd_num = br_mom.momentum_step_down(Section::Bu, bu_num, Section::Bd, q);
        let res_mom = br_mom.solve_downstream(1.0 + y_two, q);

        assert_eq!(res_mom.regime, "low_c");
        assert!(
            ((bu_num - 1.0) - y_bu_exact).abs() < 2e-3,
            "Bu supercritical depth: expected {y_bu_exact:.4} m, got {:.4} m",
            bu_num - 1.0
        );
        assert!(
            (bd_num - y_bd_exact).abs() < 2e-3,
            "Bd supercritical depth: expected {y_bd_exact:.4} m, got {bd_num:.4} m"
        );
        assert!(
            (res_mom.wsel - y_three_exact).abs() < 2e-3,
            "Section 3 supercritical depth: expected {y_three_exact:.4} m, got {:.4} m",
            res_mom.wsel
        );

        // Method selection in Class C:
        //   - Highest { momentum: true, .. } uses Momentum (matches Momentum).
        //   - Energy, Yarnell, and Highest { momentum: false, yarnell: true } use Energy.
        let res_both = build(LowFlowChoice::Highest { momentum: true, yarnell: false, wspro: false }, true)
            .solve_downstream(1.0 + y_two, q);
        let res_eng = build(LowFlowChoice::Energy, true).solve_downstream(1.0 + y_two, q);
        let res_yarn = build(LowFlowChoice::Yarnell, true).solve_downstream(1.0 + y_two, q);
        let res_eng_yarn = build(LowFlowChoice::Highest { momentum: false, yarnell: true, wspro: false }, true)
            .solve_downstream(1.0 + y_two, q);

        assert!((res_both.wsel - res_mom.wsel.max(res_eng.wsel)).abs() < 1e-9);
        assert!((res_yarn.wsel - res_eng.wsel).abs() < 1e-9);
        assert!((res_eng_yarn.wsel - res_eng.wsel).abs() < 1e-9);
        assert!(
            (res_mom.wsel - res_eng.wsel).abs() > 0.05,
            "pier drag in Class C momentum ({:.4}) should differ clearly from Energy ({:.4})",
            res_mom.wsel,
            res_eng.wsel
        );

        // Omitting bed weight (Add Weight = false) removes the gravity push along Bu -> Bd,
        // slowing the supercritical jet and raising the downstream depth.
        let res_no_wt = build(LowFlowChoice::Momentum, false).solve_downstream(1.0 + y_two, q);
        assert!(
            res_no_wt.wsel > res_mom.wsel + 0.05,
            "Class C momentum without bed weight ({:.4}) should be deeper than with weight ({:.4})",
            res_no_wt.wsel,
            res_mom.wsel
        );
    }

    #[test]
    fn class_b_momentum_kept_under_high_flow_energy_and_overridden_by_pressure_weir() {
        // Steep rectangular channel with a single pier where Class B flow goes critical at Bu
        // below the low chord, while upstream EGL at Section 2 exceeds the low chord (as in
        // Putah Creek Example 9 Plan 1 vs Plan 2).
        let make_rect = |station: f64, bed: f64| {
            let xs = CrossSection {
                station,
                x: vec![0.0, 0.0, 10.0, 10.0],
                y: vec![bed + 12.0, bed, bed, bed + 12.0],
                n_stations: vec![0.0],
                n_values: vec![0.025],
                unit_system: UnitSystem::Metric,
                ..Default::default()
            };
            let table = xs.generate_lookup_table(120);
            (xs, table)
        };
        let (xs_up, tbl_up) = make_rect(30.0, 1.5);
        let (xs_dn, tbl_dn) = make_rect(0.0, 0.0);
        let build = |low_chord: f64, low_flow: LowFlowChoice, high_flow_energy: bool| FourSectionBridge {
            upstream: ReachSection { table: &tbl_up, xs: &xs_up },
            downstream: ReachSection { table: &tbl_dn, xs: &xs_dn },
            deck_up: FaceDeck {
                stations: vec![0.0, 10.0],
                low: vec![low_chord, low_chord],
                high: vec![low_chord + 2.0, low_chord + 2.0],
            },
            deck_down: FaceDeck {
                stations: vec![0.0, 10.0],
                low: vec![low_chord, low_chord],
                high: vec![low_chord + 2.0, low_chord + 2.0],
            },
            piers: vec![FacePier {
                station: 5.0,
                elevations: vec![-1.0, low_chord + 1.0],
                widths: vec![1.5, 1.5],
            }],
            piers_down: None,
            abutments: vec![],
            lengths: [5.0, 20.0, 5.0],
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
            memory: None,
            low_flow,
            high_flow_energy,
            pressure_flow_use_energy: true,
            momentum_add_friction: true,
            momentum_add_weight: true,
            inlet_coeff: 0.0,
            orifice_coeff: 0.8,
            weir_coeff: 1.44,
            drag_coeff: 1.33,
            yarnell_k: 1.25,
            max_submergence: 0.95,
            min_weir_elevation: None,
            wspro: WsproParams::default(),
            wspro_exit: None,
            wspro_approach: None,
            std_step_tol: 0.003048,
            critical_levels: std::cell::RefCell::new(Vec::new()),
            root_fallback: std::cell::Cell::new(None),
        };

        let q = 90.0;
        let yc_dn = (q * q / (G_METRIC * 100.0)).cbrt();
        let tw = yc_dn + 0.05;
        // At Bu (bed 1.5 m, open width 8.5 m), yc_bu ~ 2.25 m -> WSEL_bu ~ 3.75 m.
        // Upstream EGL at Section 2 exceeds 4.8 m, so low_chord = 4.2 m sits between BU WSEL
        // (~3.75 m) and upstream EGL (~5.1 m).
        let br_p1 = build(4.2, LowFlowChoice::Highest { momentum: true, yarnell: false, wspro: false }, true);
        let res_p1 = br_p1.solve_upstream_with_mixed(tw, q, true);
        let res_mom_only = build(4.2, LowFlowChoice::Momentum, true).solve_upstream_with_mixed(tw, q, true);
        let res_eng_only = build(4.2, LowFlowChoice::Energy, true).solve_upstream_with_mixed(tw, q, true);

        assert_eq!(res_p1.regime, "low_b");
        assert!((res_p1.wsel - res_mom_only.wsel).abs() < 1e-6);
        assert!(res_p1.downstream_super_wsel.is_some());
        assert_eq!(res_eng_only.regime, "energy");

        // When the deck drops to contact water inside the bridge (low_chord = 3.5 m < BU crit),
        // High-Flow Energy takes over even when Momentum is enabled.
        let br_touch = build(3.5, LowFlowChoice::Highest { momentum: true, yarnell: false, wspro: false }, true);
        let res_touch = br_touch.solve_upstream_with_mixed(tw, q, true);
        assert_eq!(res_touch.regime, "energy");

        // With high_flow_energy = false (Pressure/Weir, like Putah Creek Plan 2), upstream EGL
        // above low_chord = 4.2 m triggers sluice-gate pressure takeover while keeping the Energy
        // (B_D_SS) Class B supercritical exit (not the Momentum exit).
        let br_p2 = build(4.2, LowFlowChoice::Highest { momentum: true, yarnell: false, wspro: false }, false);
        let res_p2 = br_p2.solve_upstream_with_mixed(tw, q, true);
        assert_eq!(res_p2.regime, "pressure");
        assert!(res_p2.wsel > res_p1.wsel);
        let p2_exit = res_p2
            .downstream_super_wsel
            .expect("sluice pressure after Class B low flow must keep B_D_SS supercritical exit");
        let eng_exit = res_eng_only
            .downstream_super_wsel
            .expect("energy pass must produce supercritical exit");
        let mom_exit = res_mom_only
            .downstream_super_wsel
            .expect("momentum pass must produce supercritical exit");
        assert!(
            (p2_exit - eng_exit).abs() < 1e-9,
            "sluice pressure exit ({p2_exit:.5}) must match Energy exit ({eng_exit:.5}), not Momentum ({mom_exit:.5})"
        );
        assert!(
            (p2_exit - mom_exit).abs() > 1e-3,
            "test geometry should distinguish Energy ({eng_exit:.5}) and Momentum ({mom_exit:.5}) exits"
        );
    }

    #[test]
    fn momentum_add_weight_omits_adverse_bed_slope_when_disabled() {
        // Subcritical bridge with an adverse bed step (upstream bed 0.0 m, downstream bed 1.0 m,
        // like Baxter 77737. with Add Weight = False).
        let make_rect = |station: f64, bed: f64| {
            let xs = CrossSection {
                station,
                x: vec![0.0, 0.0, 20.0, 20.0],
                y: vec![bed + 12.0, bed, bed, bed + 12.0],
                n_stations: vec![0.0],
                n_values: vec![0.03],
                unit_system: UnitSystem::Metric,
                ..Default::default()
            };
            let table = xs.generate_lookup_table(120);
            (xs, table)
        };
        let (xs_up, tbl_up) = make_rect(40.0, 0.0);
        let (xs_dn, tbl_dn) = make_rect(0.0, 1.0);
        let build = |add_weight: bool| FourSectionBridge {
            upstream: ReachSection { table: &tbl_up, xs: &xs_up },
            downstream: ReachSection { table: &tbl_dn, xs: &xs_dn },
            deck_up: FaceDeck {
                stations: vec![0.0, 20.0],
                low: vec![10.0, 10.0],
                high: vec![12.0, 12.0],
            },
            deck_down: FaceDeck {
                stations: vec![0.0, 20.0],
                low: vec![10.0, 10.0],
                high: vec![12.0, 12.0],
            },
            piers: vec![FacePier {
                station: 10.0,
                elevations: vec![-1.0, 10.0],
                widths: vec![1.0, 1.0],
            }],
            piers_down: None,
            abutments: vec![],
            lengths: [5.0, 30.0, 5.0],
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
            memory: None,
            low_flow: LowFlowChoice::Momentum,
            high_flow_energy: true,
            pressure_flow_use_energy: true,
            momentum_add_friction: true,
            momentum_add_weight: add_weight,
            inlet_coeff: 0.0,
            orifice_coeff: 0.8,
            weir_coeff: 1.44,
            drag_coeff: 2.0,
            yarnell_k: 1.25,
            max_submergence: 0.95,
            min_weir_elevation: None,
            wspro: WsproParams::default(),
            wspro_exit: None,
            wspro_approach: None,
            std_step_tol: 0.003048,
            critical_levels: std::cell::RefCell::new(Vec::new()),
            root_fallback: std::cell::Cell::new(None),
        };

        let w_with = build(true).momentum_answer(5.0, 80.0);
        let w_without = build(false).momentum_answer(5.0, 80.0);
        assert!(
            w_with > w_without + 0.3,
            "adverse bed weight should inflate upstream momentum WSEL: with={w_with:.4}, without={w_without:.4}"
        );
    }

    #[test]
    fn pressure_weir_split_uses_tailwater_not_bd_and_matches_hand_worked_balance() {
        // Rectangular 20 m channel, bed = 0 m, deck low chord = 3.0 m, level crest = 4.0 m.
        // Opening area A = 20 * 3 = 60 m^2, mean bed = 0 m, Z = 3.0 m, Cw = 1.60, Cd_orifice = 0.80.
        let make_rect = |station: f64| {
            let xs = CrossSection {
                station,
                x: vec![0.0, 0.0, 20.0, 20.0],
                y: vec![12.0, 0.0, 0.0, 12.0],
                n_stations: vec![0.0],
                n_values: vec![0.03],
                unit_system: UnitSystem::Metric,
                ..Default::default()
            };
            let table = xs.generate_lookup_table(160);
            (xs, table)
        };
        let (xs_up, tbl_up) = make_rect(30.0);
        let (xs_dn, tbl_dn) = make_rect(0.0);
        let bridge = FourSectionBridge {
            upstream: ReachSection { table: &tbl_up, xs: &xs_up },
            downstream: ReachSection { table: &tbl_dn, xs: &xs_dn },
            deck_up: FaceDeck {
                stations: vec![0.0, 20.0],
                low: vec![3.0, 3.0],
                high: vec![4.0, 4.0],
            },
            deck_down: FaceDeck {
                stations: vec![0.0, 20.0],
                low: vec![3.0, 3.0],
                high: vec![4.0, 4.0],
            },
            piers: vec![],
            piers_down: None,
            abutments: vec![],
            lengths: [5.0, 20.0, 5.0],
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
            memory: None,
            low_flow: LowFlowChoice::Energy,
            high_flow_energy: false,
            pressure_flow_use_energy: true,
            momentum_add_friction: true,
            momentum_add_weight: false,
            inlet_coeff: 0.0,
            orifice_coeff: 0.8,
            weir_coeff: 1.6,
            drag_coeff: 2.0,
            yarnell_k: 1.25,
            max_submergence: 0.95,
            min_weir_elevation: None,
            wspro: WsproParams::default(),
            wspro_exit: None,
            wspro_approach: None,
            std_step_tol: 0.003048,
            critical_levels: std::cell::RefCell::new(Vec::new()),
            root_fallback: std::cell::Cell::new(None),
        };

        // Case A: tailwater 2.8 m < low chord 3.0 m, high Q so standard-step BD rises above 3.0 m.
        // Target upstream EG = 5.9 m:
        //   Q_sluice = 0.500 * 60 * sqrt(2 * g * (5.9 - 1.5))
        //   Q_weir   = 1.60 * 20 * (5.9 - 4.0)^1.5   (free weir, tw = 2.8 < 4.0)
        //   WSEL_3 solves W + Q_total^2 / (2 * g * (20 * W)^2) = 5.9 (~5.293 m, Y3/Z = 1.76 > 1.70 -> Cd = 0.500).
        let tw_open = 2.8;
        let eg_sluice_expected = 5.9;
        let q_sluice_expected = 0.500 * 60.0 * (2.0 * G_METRIC * (eg_sluice_expected - 1.5)).sqrt();
        let q_weir_a_expected = 1.6 * 20.0 * (eg_sluice_expected - 4.0_f64).powf(1.5);
        let q_total_a = q_sluice_expected + q_weir_a_expected;

        // Confirm standard-step BD actually exceeds low chord 3.0 m (reproducing Putah Creek new_p6000).
        let bd_ss = bridge.energy_step(Section::Three, tw_open, Section::Bd, q_total_a, true);
        assert!(bd_ss > 3.0, "expected high-flow BD > low chord 3.0 m, got {bd_ss:.4}");

        let res_a = bridge.solve_upstream(tw_open, q_total_a);
        let eg_a = bridge.energy_grade(Section::Two, res_a.wsel, q_total_a);
        let (_, mode_a, _, _) = bridge.diagnostic_pressure_flow(eg_a, tw_open, q_total_a);
        assert_eq!(res_a.regime, "weir");
        assert_eq!(mode_a, "sluice");
        assert!(
            (eg_a - eg_sluice_expected).abs() < 1e-4,
            "sluice+weir EG should match {eg_sluice_expected:.4} m, got {eg_a:.4} m"
        );
        assert!(
            (res_a.q_weir - q_weir_a_expected).abs() < 0.05,
            "sluice+weir Q_weir should match {q_weir_a_expected:.3}, got {:.3}",
            res_a.q_weir
        );
        // Verify WSEL satisfies exact energy balance with total discharge Q_total.
        let hv_a = q_total_a * q_total_a / (2.0 * G_METRIC * (20.0 * res_a.wsel).powi(2));
        assert!((res_a.wsel + hv_a - eg_sluice_expected).abs() < 1e-4);

        // Case B: tailwater 3.1 m >= low chord 3.0 m (submerged outlet, free weir since 3.1 < 4.0).
        // Target upstream EG = 5.0 m:
        //   Q_orifice = 0.80 * 60 * sqrt(2 * g * (5.0 - 3.1))
        //   Q_weir    = 1.60 * 20 * (5.0 - 4.0)^1.5 = 32.0
        let tw_sub = 3.1;
        let eg_orifice_expected = 5.0;
        let q_orifice_expected = 0.80 * 60.0 * (2.0 * G_METRIC * (eg_orifice_expected - tw_sub)).sqrt();
        let q_weir_b_expected = 1.6 * 20.0 * (eg_orifice_expected - 4.0_f64).powf(1.5);
        let q_total_b = q_orifice_expected + q_weir_b_expected;

        let res_b = bridge.solve_upstream(tw_sub, q_total_b);
        let eg_b = bridge.energy_grade(Section::Two, res_b.wsel, q_total_b);
        let (_, mode_b, _, _) = bridge.diagnostic_pressure_flow(eg_b, tw_sub, q_total_b);
        assert_eq!(res_b.regime, "weir");
        assert_eq!(mode_b, "orifice");
        assert!(
            (eg_b - eg_orifice_expected).abs() < 1e-4,
            "orifice+weir EG should match {eg_orifice_expected:.4} m, got {eg_b:.4} m"
        );
        assert!(
            (res_b.q_weir - q_weir_b_expected).abs() < 0.05,
            "orifice+weir Q_weir should match {q_weir_b_expected:.3}, got {:.3}",
            res_b.q_weir
        );
    }

    #[test]
    fn arch_bridge_hand_worked_hydraulics_and_momentum() {
        // Rectangular channel B = 10 m (bed y = 0, walls at x = 0 and x = 10, n = 0.03) with a
        // symmetric polygonal arch deck on both BU and BD:
        //   stations = [0, 2, 4, 6, 8, 10]
        //   low      = [0, 0, 4, 4, 0, 0]  (sloping arch haunches z = 2(x-2) on [2,4] and mirror on [6,8])
        //   high     = [6, 6, 6, 6, 6, 6]
        let make_rect = |station: f64, bed: f64| {
            let xs = CrossSection {
                station,
                x: vec![0.0, 0.0, 10.0, 10.0],
                y: vec![bed + 12.0, bed, bed, bed + 12.0],
                n_stations: vec![0.0],
                n_values: vec![0.03],
                unit_system: UnitSystem::Metric,
                ..Default::default()
            };
            let table = xs.generate_lookup_table(160);
            (xs, table)
        };
        let (xs_up, tbl_up) = make_rect(30.0, 0.0);
        let (xs_dn, tbl_dn) = make_rect(0.0, 0.0);
        let deck = FaceDeck {
            stations: vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0],
            low: vec![0.0, 0.0, 4.0, 4.0, 0.0, 0.0],
            high: vec![6.0, 6.0, 6.0, 6.0, 6.0, 6.0],
        };

        // 1. Hand-worked arch section properties at w = 3.0 m (below the 4.0 m crown, touching
        //    both sloping arch haunches over x in [2, 3.5] and [6.5, 8]):
        //    - Open area: 2 * (0.5 * 1.5 * 3.0) + 3.0 * 3.0 = 13.5 m^2
        //    - Wetted perimeter: 2 * (1.5 + 1.5 * sqrt(5)) + 3.0 = 6.0 + 3.0 * sqrt(5) m
        //    - Open hydrostatic moment: 2 * 4.5 + 13.5 = 22.5 m^3
        //    - Submerged deck hydrostatic moment (R4_STAT / R1_STAT): 2 * (9.0 + 2.25) = 22.5 m^3
        //      (Open + Deck moment = 45.0 m^3 = 10 * 0.5 * 3^2, exact full-channel hydrostatic moment.)
        let p3 = integrate(&xs_dn, &deck, &[], &[], 3.0, false);
        let expected_p = 6.0 + 3.0 * 5.0_f64.sqrt();
        let expected_k = (1.0 / 0.03) * 13.5 * (13.5 / expected_p).powf(2.0 / 3.0);
        assert!((p3.area - 13.5).abs() < 1e-6, "area={}", p3.area);
        assert!((p3.moment - 22.5).abs() < 1e-6, "moment={}", p3.moment);
        assert!((p3.deck_moment - 22.5).abs() < 1e-6, "deck_moment={}", p3.deck_moment);
        assert!((p3.conveyance - expected_k).abs() < 1e-3, "K={} vs {expected_k}", p3.conveyance);
        assert!((p3.top_width - 3.0).abs() < 1e-6, "top_width={}", p3.top_width);
        assert!((p3.wetted_width - 6.0).abs() < 1e-6, "wetted_width={}", p3.wetted_width);

        // 2. Hand-worked 4-section momentum balance at Q = 30 m^3/s, tailwater = 3.0 m, L = [5, 20, 5] m.
        let arch_exact = |w: f64| {
            // Valid for 0 < w <= 4.0 m on the symmetric arch above.
            let h = w.min(4.0);
            let s = 0.5 * h; // horizontal wetted projection of each arch haunch
            let free_w = 6.0 - 2.0 * s;
            let a = s * h + free_w * h;
            let p = 6.0 + 2.0 * s * 5.0_f64.sqrt();
            let k = (1.0 / 0.03) * a * (a / p).powf(2.0 / 3.0);
            let m_haunch_deck = s * h * h / 6.0;
            let m_wall_deck = 2.0 * 0.5 * h * h;
            let m_deck = 2.0 * (m_wall_deck + m_haunch_deck);
            let m_open = 10.0 * 0.5 * h * h - m_deck;
            (a, k, m_open, m_deck)
        };
        let rect_exact = |w: f64| {
            let a = 10.0 * w;
            let p = 10.0 + 2.0 * w;
            let k = (1.0 / 0.03) * a * (a / p).powf(2.0 / 3.0);
            let m = 5.0 * w * w;
            (a, k, m)
        };
        let bisect = |mut lo: f64, mut hi: f64, f: &dyn Fn(f64) -> f64| {
            let flo = f(lo);
            for _ in 0..80 {
                let mid = 0.5 * (lo + hi);
                if flo * f(mid) <= 0.0 {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            0.5 * (lo + hi)
        };

        let q = 30.0;
        let tw = 3.0;
        let (a3, k3, m3) = rect_exact(tw);
        let sf3 = q * q / (G_METRIC * a3) + m3;

        // Three -> Bd (includes +M_deck(w_bd) = R4_STAT):
        let w_bd_exact = bisect(2.0, 3.8, &|w| {
            let (a, k, m_open, m_deck) = arch_exact(w);
            let sf = q * q / (G_METRIC * a) + m_open;
            let sl = (2.0 * q / (k3 + k)).powi(2);
            sf + m_deck - 0.5 * (a3 + a) * sl * 5.0 - sf3
        });
        let (abd, kbd, mbd, _) = arch_exact(w_bd_exact);
        let sf_bd = q * q / (G_METRIC * abd) + mbd;

        // Bd -> Bu (horizontal bed, L = 20 m):
        let w_bu_exact = bisect(2.0, 3.9, &|w| {
            let (a, k, m_open, _) = arch_exact(w);
            let sf = q * q / (G_METRIC * a) + m_open;
            let sl = (2.0 * q / (kbd + k)).powi(2);
            sf - 0.5 * (abd + a) * sl * 20.0 - sf_bd
        });
        let (abu, kbu, mbu, md_bu) = arch_exact(w_bu_exact);
        let sf_bu = q * q / (G_METRIC * abu) + mbu;

        // Bu -> Two (includes -M_deck(w_bu) = R1_STAT):
        let w_two_exact = bisect(2.0, 4.0, &|w| {
            let (a, k, m) = rect_exact(w);
            let sf = q * q / (G_METRIC * a) + m;
            let sl = (2.0 * q / (kbu + k)).powi(2);
            sf - md_bu - 0.5 * (abu + a) * sl * 5.0 - sf_bu
        });

        let bridge = FourSectionBridge {
            upstream: ReachSection { table: &tbl_up, xs: &xs_up },
            downstream: ReachSection { table: &tbl_dn, xs: &xs_dn },
            deck_up: deck.clone(),
            deck_down: deck.clone(),
            piers: vec![],
            piers_down: None,
            abutments: vec![],
            lengths: [5.0, 20.0, 5.0],
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
            memory: None,
            low_flow: LowFlowChoice::Momentum,
            high_flow_energy: false,
            pressure_flow_use_energy: true,
            momentum_add_friction: true,
            momentum_add_weight: true,
            inlet_coeff: 0.0,
            orifice_coeff: 0.8,
            weir_coeff: 1.44,
            drag_coeff: 2.0,
            yarnell_k: 1.25,
            max_submergence: 0.95,
            min_weir_elevation: None,
            wspro: WsproParams::default(),
            wspro_exit: None,
            wspro_approach: None,
            std_step_tol: 0.003048,
            critical_levels: Default::default(),
            root_fallback: Default::default(),
        };

        let (bd, bu, two) = bridge.momentum_profile(tw, q);
        assert!(
            (bd - w_bd_exact).abs() < 1e-3,
            "arch BD: expected {w_bd_exact:.4} m, got {bd:.4} m"
        );
        assert!(
            (bu - w_bu_exact).abs() < 1e-3,
            "arch BU: expected {w_bu_exact:.4} m, got {bu:.4} m"
        );
        assert!(
            (two - w_two_exact).abs() < 1e-3,
            "arch Two: expected {w_two_exact:.4} m, got {two:.4} m"
        );

        // 3. Adverse bed step (upstream bed 0.0 m, downstream bed 1.0 m, like Napa 979):
        //    Pass 1 with weight inflates BU and yields EG_Two < EG_Bu, so B_D_M retries with
        //    WEIGHT = 0 and matches the weight-off profile, letting Energy control under Highest.
        let (xs_dn_hi, tbl_dn_hi) = make_rect(0.0, 1.0);
        let deck_adv = FaceDeck {
            stations: vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0],
            low: vec![0.0, 0.0, 6.0, 6.0, 0.0, 0.0],
            high: vec![8.0, 8.0, 8.0, 8.0, 8.0, 8.0],
        };
        let build_adv = |add_weight: bool, low_flow: LowFlowChoice| FourSectionBridge {
            upstream: ReachSection { table: &tbl_up, xs: &xs_up },
            downstream: ReachSection { table: &tbl_dn_hi, xs: &xs_dn_hi },
            deck_up: deck_adv.clone(),
            deck_down: deck_adv.clone(),
            piers: vec![],
            piers_down: None,
            abutments: vec![],
            lengths: [2.0, 15.0, 2.0],
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
            memory: None,
            low_flow,
            high_flow_energy: false,
            pressure_flow_use_energy: true,
            momentum_add_friction: true,
            momentum_add_weight: add_weight,
            inlet_coeff: 0.0,
            orifice_coeff: 0.8,
            weir_coeff: 1.44,
            drag_coeff: 2.0,
            yarnell_k: 1.25,
            max_submergence: 0.95,
            min_weir_elevation: None,
            wspro: WsproParams::default(),
            wspro_exit: None,
            wspro_approach: None,
            std_step_tol: 0.003048,
            critical_levels: Default::default(),
            root_fallback: Default::default(),
        };
        let p_with = build_adv(true, LowFlowChoice::Momentum).momentum_profile(4.2, 35.0);
        let p_without = build_adv(false, LowFlowChoice::Momentum).momentum_profile(4.2, 35.0);
        assert!(
            (p_with.2 - p_without.2).abs() < 1e-6,
            "adverse-bed arch momentum must retry with weight=0: with={:.4}, without={:.4}",
            p_with.2,
            p_without.2
        );
        let res_hi = build_adv(true, LowFlowChoice::Highest { momentum: true, yarnell: false, wspro: false })
            .solve_upstream(4.2, 35.0);
        let res_en = build_adv(true, LowFlowChoice::Energy).solve_upstream(4.2, 35.0);
        assert_eq!(res_hi.regime, "low_a");
        assert!(
            (res_hi.wsel - res_en.wsel).abs() < 1e-6,
            "Energy must control after adverse-bed momentum retry drops below downstream energy"
        );
    }

    #[test]
    fn pressure_flow_use_energy_switches_trigger_while_weir_uses_energy() {
        // Rectangular 10 m channel, low chord = 4.0 m, high chord = 6.0 m.
        // At Q = 110 m^3/s, tailwater = 3.5 m: low-flow upstream WSEL ~ 3.74 m (< 4.0 m) while
        // upstream EGL ~ 4.18 m (> 4.0 m).
        let make_rect = |station: f64| {
            let xs = CrossSection {
                station,
                x: vec![0.0, 0.0, 10.0, 10.0],
                y: vec![12.0, 0.0, 0.0, 12.0],
                n_stations: vec![0.0],
                n_values: vec![0.025],
                unit_system: UnitSystem::Metric,
                ..Default::default()
            };
            let table = xs.generate_lookup_table(120);
            (xs, table)
        };
        let (xs_up, tbl_up) = make_rect(20.0);
        let (xs_dn, tbl_dn) = make_rect(0.0);
        let build = |use_energy: bool, min_weir: Option<f64>| FourSectionBridge {
            upstream: ReachSection { table: &tbl_up, xs: &xs_up },
            downstream: ReachSection { table: &tbl_dn, xs: &xs_dn },
            deck_up: FaceDeck {
                stations: vec![0.0, 10.0],
                low: vec![4.0, 4.0],
                high: vec![6.0, 6.0],
            },
            deck_down: FaceDeck {
                stations: vec![0.0, 10.0],
                low: vec![4.0, 4.0],
                high: vec![6.0, 6.0],
            },
            piers: vec![],
            piers_down: None,
            abutments: vec![],
            lengths: [2.0, 16.0, 2.0],
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
            memory: None,
            low_flow: LowFlowChoice::Energy,
            high_flow_energy: false,
            pressure_flow_use_energy: use_energy,
            momentum_add_friction: true,
            momentum_add_weight: false,
            inlet_coeff: 0.34,
            orifice_coeff: 0.8,
            weir_coeff: 1.44,
            drag_coeff: 2.0,
            yarnell_k: 1.25,
            max_submergence: 0.95,
            min_weir_elevation: min_weir,
            wspro: WsproParams::default(),
            wspro_exit: None,
            wspro_approach: None,
            std_step_tol: 0.003048,
            critical_levels: Default::default(),
            root_fallback: Default::default(),
        };

        let br_eg = build(true, None);
        let br_ws = build(false, None);
        let low_ws = br_eg.energy_answer(3.5, 110.0);
        let low_eg = br_eg.energy_grade(Section::Two, low_ws, 110.0);
        assert!(
            low_ws < 4.0 && low_eg > 4.0,
            "setup requires low_ws ({low_ws:.3}) < 4.0 < low_eg ({low_eg:.3})"
        );

        let r_eg = br_eg.solve_upstream(3.5, 110.0);
        let r_ws = br_ws.solve_upstream(3.5, 110.0);
        assert_eq!(r_eg.regime, "pressure");
        assert_eq!(r_ws.regime, "low_a");
        assert!((r_ws.wsel - low_ws).abs() < 1e-6);
        assert!(r_eg.wsel > r_ws.wsel + 0.3);

        // Even with pressure_flow_use_energy = false, low-flow + weir combination still triggers
        // from upstream energy (not water surface) when a lower roadway crest is overtopped by EGL.
        let (xs_up_r, tbl_up_r) = make_sloping_roadway_xs(40.0, None);
        let (xs_dn_r, tbl_dn_r) = make_sloping_roadway_xs(0.0, None);
        let mut br_road = make_bridge(
            ReachSection { table: &tbl_up_r, xs: &xs_up_r },
            ReachSection { table: &tbl_dn_r, xs: &xs_dn_r },
            LowFlowChoice::Energy,
            false,
        );
        br_road.pressure_flow_use_energy = false;
        let low_r_ws = br_road.energy_answer(4.3, 180.0);
        let low_r_eg = br_road.energy_grade(Section::Two, low_r_ws, 180.0);
        assert!(
            low_r_ws < 4.5 && low_r_eg > 4.5,
            "sloping roadway setup requires low_ws ({low_r_ws:.3}) < 4.5 < low_eg ({low_r_eg:.3})"
        );
        let r_comb = br_road.solve_upstream(4.3, 180.0);
        assert_eq!(r_comb.regime, "weir");
        assert!(r_comb.q_weir > 0.0);
    }

    #[test]
    fn wspro_hand_worked_six_section_and_highest_energy() {
        // Hand-worked 6-section WSPRO bridge (metric, flat bed z=0, n=0.030, Q=150 m^3/s):
        //   Exit (Sec 1) & Approach (Sec 4): rectangular W = 100 m, y1 = 3.00 m.
        //   Bounding Sec 2 & Sec 3: W = 100 m with non-permanent ineffective [0,40] and [60,100]
        //   to elev 8.0 m, giving active opening width b = 20 m centered at x = 50 m.
        //   Bridge deck: low = 6.0 m, high = 8.0 m on [40,60]; solid embankment outside.
        //   Length L = 10 m, lengths = [5, 10, 5] m, exit/approach distance = 25 m.
        //   One continuous pier at x = 50 m, width 1.0 m (j = 0.05).
        // Exact analytical / Appendix D values:
        //   m = 0.80, L/b = 0.50, C' = 0.7225 (Table D-3), k_j = 0.9850 (Table D-19),
        //   CD = 0.7116625, alpha_c = 1.974476, L_opt = 23.595586 m, L_av = 41.034623 m,
        //   HE = 0.58775 m, y2 = 2.96463 m, y_bd = 2.84743 m, y_bu = 3.36622 m,
        //   y3 = 3.40761 m, y4 = 3.65392 m.
        let make_xs = |station: f64, with_ineff: bool| {
            let mut xs = CrossSection {
                station,
                x: vec![0.0, 0.0, 100.0, 100.0],
                y: vec![10.0, 0.0, 0.0, 10.0],
                n_stations: vec![0.0],
                n_values: vec![0.030],
                unit_system: UnitSystem::Metric,
                ..Default::default()
            };
            if with_ineff {
                xs.ineffective_flow_areas = Some(IneffectiveFlowAreas {
                    left_blocks: vec![
                        IneffectiveBlock { station: 40.0, elevation: 8.0, start: Some(0.0), permanent: false },
                        IneffectiveBlock { station: 100.0, elevation: 8.0, start: Some(60.0), permanent: false },
                    ],
                    right_blocks: vec![],
                });
            }
            let tbl = xs.generate_lookup_table(120);
            (xs, tbl)
        };
        let (xs1, tbl1) = make_xs(0.0, false);
        let (xs2, tbl2) = make_xs(25.0, true);
        let (xs3, tbl3) = make_xs(45.0, true);
        let (xs4, tbl4) = make_xs(70.0, false);
        let deck = FaceDeck {
            stations: vec![0.0, 40.0, 40.0, 60.0, 60.0, 100.0],
            low: vec![0.0, 0.0, 6.0, 6.0, 0.0, 0.0],
            high: vec![8.0, 8.0, 8.0, 8.0, 8.0, 8.0],
        };
        let pier = FacePier {
            station: 50.0,
            elevations: vec![0.0, 6.0],
            widths: vec![1.0, 1.0],
        };
        let yc_wide = (150.0_f64.powi(2) / (G_METRIC * 100.0_f64.powi(2))).cbrt();

        let build = |choice: LowFlowChoice| FourSectionBridge {
            upstream: ReachSection { table: &tbl3, xs: &xs3 },
            downstream: ReachSection { table: &tbl2, xs: &xs2 },
            deck_up: deck.clone(),
            deck_down: deck.clone(),
            piers: vec![pier.clone()],
            piers_down: None,
            abutments: vec![],
            lengths: [5.0, 10.0, 5.0],
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
            memory: None,
            low_flow: choice,
            high_flow_energy: false,
            pressure_flow_use_energy: true,
            momentum_add_friction: true,
            momentum_add_weight: false,
            inlet_coeff: 0.0,
            orifice_coeff: 0.8,
            weir_coeff: 1.44,
            drag_coeff: 2.0,
            yarnell_k: 1.25,
            max_submergence: 0.95,
            min_weir_elevation: None,
            wspro: WsproParams {
                abutment_type: 1,
                piers_continuous: true,
                use_geom_mean_sf: true,
                ..Default::default()
            },
            wspro_exit: Some((
                WsproNeighbor {
                    section: ReachSection { table: &tbl1, xs: &xs1 },
                    lengths: [25.0, 25.0, 25.0],
                    critical: yc_wide,
                },
                3.0,
            )),
            wspro_approach: Some(WsproNeighbor {
                section: ReachSection { table: &tbl4, xs: &xs4 },
                lengths: [25.0, 25.0, 25.0],
                critical: yc_wide,
            }),
            std_step_tol: 0.003048,
            critical_levels: Default::default(),
            root_fallback: Default::default(),
        };

        let r_wspro = build(LowFlowChoice::Wspro).solve_upstream(3.0, 150.0);
        assert_eq!(r_wspro.regime, "low_a");
        assert!(r_wspro.replaced_method.is_none());
        let y2 = r_wspro.wsel_downstream.expect("WSPRO updates Sec 2 WSEL");
        let y4 = r_wspro.wsel_approach.expect("WSPRO computes Sec 4 WSEL");
        assert!((y2 - 2.97279).abs() < 2e-3, "y2={y2:.5}, expected ~2.97279");
        assert!((r_wspro.wsel - 3.45146).abs() < 2e-3, "y3={:.5}, expected ~3.45146", r_wspro.wsel);
        assert!((y4 - 3.689).abs() < 5e-3, "y4={y4:.5}, expected ~3.689");

        // Standard-step energy produces lower upstream level than WSPRO here.
        let r_energy = build(LowFlowChoice::Energy).solve_upstream(3.0, 150.0);
        assert!(r_wspro.wsel > r_energy.wsel + 0.05);

        // Highest energy with WSPRO ticked must pick WSPRO and propagate its Sec 2 / Sec 4 levels.
        let r_hi_wspro = build(LowFlowChoice::Highest {
            momentum: false,
            yarnell: false,
            wspro: true,
        })
        .solve_upstream(3.0, 150.0);
        assert!((r_hi_wspro.wsel - r_wspro.wsel).abs() < 1e-6);
        assert_eq!(r_hi_wspro.wsel_downstream, r_wspro.wsel_downstream);
        assert_eq!(r_hi_wspro.wsel_approach, r_wspro.wsel_approach);

        // Highest energy without WSPRO ticked keeps energy and leaves Sec 2 / Sec 4 untouched.
        let r_hi_no_wspro = build(LowFlowChoice::Highest {
            momentum: false,
            yarnell: false,
            wspro: false,
        })
        .solve_upstream(3.0, 150.0);
        assert!((r_hi_no_wspro.wsel - r_energy.wsel).abs() < 1e-6);
        assert!(r_hi_no_wspro.wsel_downstream.is_none());
        assert!(r_hi_no_wspro.wsel_approach.is_none());
    }

    #[test]
    fn overbank_piers_split_conveyance_and_deduct_ceiling_perimeter() {
        // Left overbank [0, 30] with one 2 m pier at x = 15, main channel [30, 50] with one 2 m
        // pier at x = 40, flat bed z = 0, n = 0.05 (overbank) and 0.03 (channel), deck low = 4 m.
        let xs = CrossSection {
            station: 10.0,
            x: vec![0.0, 0.0, 30.0, 50.0, 50.0],
            y: vec![10.0, 0.0, 0.0, 0.0, 10.0],
            n_stations: vec![0.0, 30.0],
            n_values: vec![0.05, 0.03],
            is_overbank: Some(vec![true, true, false, false, false]),
            unit_system: UnitSystem::Metric,
            ..Default::default()
        };
        let deck = FaceDeck {
            stations: vec![0.0, 50.0],
            low: vec![4.0, 4.0],
            high: vec![6.0, 6.0],
        };
        let piers = vec![
            FacePier { station: 15.0, elevations: vec![0.0, 4.0], widths: vec![2.0, 2.0] },
            FacePier { station: 40.0, elevations: vec![0.0, 4.0], widths: vec![2.0, 2.0] },
        ];
        // At wsel = 5.0 m (> low = 4.0 m): water under deck has height 4 m.
        // Left overbank splits at x=15 into two panels: [0,15] and [15,30], each losing 1 m pier
        // width (area = 14*4 = 56 each, total 112). Deck ceiling per panel loses 1 m of pier width
        // (14 m ceiling + 14 m bed + 4 m pier side + 4 m left wall on panel 1).
        // Main channel [30,50] stays lumped: area = 18*4 = 72, bed = 18, ceiling = 18 (20 - 2),
        // pier sides = 8, right wall = 4 => P_ch = 48 m.
        let p = integrate(&xs, &deck, &piers, &[], 5.0, true);
        let a_ob = 112.0;
        let a_ch = 72.0;
        assert!((p.area - (a_ob + a_ch)).abs() < 1e-6, "area={}", p.area);
        // Panel 1: A=56, P = 4 (wall) + 14 (bed) + 14 (ceiling) + 4 (pier side) = 36
        // Panel 2: A=56, P = 14 (bed) + 14 (ceiling) + 4 (pier side) = 32
        // Channel: A=72, P = 18 (bed) + 18 (ceiling) + 8 (pier sides) + 4 (wall) = 48
        let k_exp = (1.0 / 0.05) * 56.0 * (56.0_f64 / 36.0).powf(2.0 / 3.0)
            + (1.0 / 0.05) * 56.0 * (56.0_f64 / 32.0).powf(2.0 / 3.0)
            + (1.0 / 0.03) * 72.0 * (72.0_f64 / 48.0).powf(2.0 / 3.0);
        assert!(
            (p.conveyance - k_exp).abs() < 1e-3,
            "conveyance={}, expected={k_exp}",
            p.conveyance
        );
    }

    #[test]
    fn find_critical_extends_above_surveyed_ground_top() {
        // Rectangular 10 m channel whose surveyed walls stop at y = 4.0 m, with vertical wall
        // extension above 4.0 m. For Q = 350 m^3/s, yc = (350^2 / (9.80665 * 100))^(1/3) = 4.999 m,
        // which is above the 4.0 m surveyed top (like Beaver Creek 2.2x P3 BD).
        let xs = CrossSection {
            station: 10.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![4.0, 0.0, 0.0, 4.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            ..Default::default()
        };
        let tbl = xs.generate_lookup_table(80);
        let deck = FaceDeck {
            stations: vec![0.0, 10.0],
            low: vec![2.5, 2.5],
            high: vec![3.5, 3.5],
        };
        let br = FourSectionBridge {
            upstream: ReachSection { table: &tbl, xs: &xs },
            downstream: ReachSection { table: &tbl, xs: &xs },
            deck_up: deck.clone(),
            deck_down: deck,
            piers: vec![],
            piers_down: None,
            abutments: vec![],
            lengths: [2.0, 10.0, 2.0],
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
            memory: None,
            low_flow: LowFlowChoice::Energy,
            high_flow_energy: true,
            pressure_flow_use_energy: true,
            momentum_add_friction: true,
            momentum_add_weight: false,
            inlet_coeff: 0.0,
            orifice_coeff: 0.8,
            weir_coeff: 1.44,
            drag_coeff: 2.0,
            yarnell_k: 1.25,
            max_submergence: 0.95,
            min_weir_elevation: None,
            wspro: WsproParams::default(),
            wspro_exit: None,
            wspro_approach: None,
            std_step_tol: 0.003048,
            critical_levels: Default::default(),
            root_fallback: Default::default(),
        };
        let yc = br.critical(Section::Bd, 350.0);
        assert!(
            yc > 4.5,
            "critical depth at full BD section must extend above 4.0 m survey top, got {yc:.4} m"
        );
    }

    #[test]
    fn sluice_coeff_and_sluice_level_below_ineffective_trigger() {
        // Verify HEC-RAS B_PR_SL sluice-gate Cd values across the transition region Y3/Z = 1.10..1.20.
        assert!((sluice_coeff(1.10) - 0.369).abs() < 1e-6);
        assert!((sluice_coeff(1.125) - 0.397).abs() < 1e-6);
        assert!((sluice_coeff(1.15) - 0.415).abs() < 1e-6);
        assert!((sluice_coeff(1.175) - 0.431).abs() < 1e-6);
        assert!((sluice_coeff(1.20) - 0.443).abs() < 1e-6);

        // Wide overbank section with non-permanent ineffective trigger at z = 6.0 m:
        // for a target energy EG = 6.15 m above trigger, there is a continuous confined subcritical
        // root below 6.0 m (higher velocity head) and an overtopped root above 6.0 m (lower velocity
        // head). `level_for_energy_sluice` must stay on the lower continuous branch, whereas
        // `level_for_energy` (full-orifice downward search) picks the upper overtopped branch.
        let mut xs = CrossSection {
            station: 20.0,
            x: vec![0.0, 0.0, 20.0, 30.0, 50.0, 50.0],
            y: vec![10.0, 3.0, 3.0, 0.0, 3.0, 10.0],
            n_stations: vec![0.0],
            n_values: vec![0.035],
            unit_system: UnitSystem::Metric,
            ..Default::default()
        };
        xs.ineffective_flow_areas = Some(IneffectiveFlowAreas {
            left_blocks: vec![
                IneffectiveBlock { station: 20.0, elevation: 6.0, start: Some(0.0), permanent: false },
                IneffectiveBlock { station: 50.0, elevation: 6.0, start: Some(30.0), permanent: false },
            ],
            right_blocks: vec![],
        });
        let tbl = xs.generate_lookup_table(120);
        let deck = FaceDeck {
            stations: vec![0.0, 20.0, 20.0, 30.0, 30.0, 50.0],
            low: vec![0.0, 0.0, 5.0, 5.0, 0.0, 0.0],
            high: vec![6.0, 6.0, 6.0, 6.0, 6.0, 6.0],
        };
        let br = FourSectionBridge {
            upstream: ReachSection { table: &tbl, xs: &xs },
            downstream: ReachSection { table: &tbl, xs: &xs },
            deck_up: deck.clone(),
            deck_down: deck,
            piers: vec![],
            piers_down: None,
            abutments: vec![],
            lengths: [2.0, 10.0, 2.0],
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
            memory: None,
            low_flow: LowFlowChoice::Energy,
            high_flow_energy: false,
            pressure_flow_use_energy: true,
            momentum_add_friction: true,
            momentum_add_weight: false,
            inlet_coeff: 0.0,
            orifice_coeff: 0.8,
            weir_coeff: 1.44,
            drag_coeff: 2.0,
            yarnell_k: 1.25,
            max_submergence: 0.95,
            min_weir_elevation: None,
            wspro: WsproParams::default(),
            wspro_exit: None,
            wspro_approach: None,
            std_step_tol: 0.003048,
            critical_levels: Default::default(),
            root_fallback: Default::default(),
        };
        let q = 140.0;
        let eg_target = 6.15;
        let w_down = br.level_for_energy(eg_target, q);
        let w_sluice = br.level_for_energy_sluice(eg_target, q);
        assert!(w_down > 6.0, "downward search should find overtopped branch, got {w_down:.4}");
        assert!(w_sluice < 6.0, "sluice upward search should stay below trigger 6.0 m, got {w_sluice:.4}");
        assert!(
            (br.energy_grade(Section::Two, w_sluice, q) - eg_target).abs() < 1e-3,
            "sluice root must balance target energy"
        );
    }

    /// Audit H-3 verification 1: a momentum step with the low chord only 0.3 ft (0.0914 m) above
    /// the subcritical root must produce identical answers in both memory and non-memory mode.
    #[test]
    fn audit_h3_low_chord_close_root_matches_memory_and_non_memory() {
        let make_xs = |station: f64| {
            let xs = CrossSection {
                station,
                x: vec![0.0, 0.0, 20.0, 20.0],
                y: vec![15.0, 0.0, 0.0, 15.0],
                n_stations: vec![0.0],
                n_values: vec![0.03],
                unit_system: UnitSystem::Metric,
                is_overbank: None,
                blocked_obstructions: None,
                coeff_contraction: None,
                coeff_expansion: None,
                ineffective_flow_areas: None,
                guide_banks: None,
            };
            let table = xs.generate_lookup_table(40);
            (xs, table)
        };
        let (xs_u, tab_u) = make_xs(100.0);
        let (xs_d, tab_d) = make_xs(0.0);
        let build = |low_chord: f64, mem: Option<std::sync::Arc<StructureMemory>>| {
            let deck = FaceDeck {
                stations: vec![0.0, 20.0],
                low: vec![low_chord; 2],
                high: vec![low_chord + 1.5; 2],
            };
            FourSectionBridge {
                upstream: ReachSection { xs: &xs_u, table: &tab_u },
                downstream: ReachSection { xs: &xs_d, table: &tab_d },
                deck_up: deck.clone(),
                deck_down: deck,
                piers: vec![FacePier {
                    station: 10.0,
                    elevations: vec![0.0, 15.0],
                    widths: vec![2.0, 2.0],
                }],
                piers_down: None,
                abutments: vec![],
                lengths: [10.0, 15.0, 10.0],
                contraction: 0.3,
                expansion: 0.5,
                friction: FrictionSlopeMethod::AverageConveyance,
                memory: mem.map(|m| (m, 0)),
                low_flow: LowFlowChoice::Momentum,
                high_flow_energy: false,
                pressure_flow_use_energy: false,
                momentum_add_friction: true,
                momentum_add_weight: false,
                inlet_coeff: 0.5,
                orifice_coeff: 0.8,
                weir_coeff: 1.44,
                drag_coeff: 2.0,
                yarnell_k: 1.25,
                max_submergence: 0.95,
                min_weir_elevation: None,
                wspro: WsproParams::default(),
                wspro_exit: None,
                wspro_approach: None,
                std_step_tol: 0.0001,
                critical_levels: Default::default(),
                root_fallback: Default::default(),
            }
        };
        let q = 80.0;
        let tw = 3.0;
        // First find the exact BU momentum root with a high deck, then place low chord 0.3 ft above it.
        let (_, bu_high, _) = build(10.0, None).momentum_profile(tw, q);
        let low_chord = bu_high + 0.3 * 0.3048;
        let no_mem = build(low_chord, None);
        let with_mem = build(low_chord, Some(std::sync::Arc::new(StructureMemory::default())));
        let (bd1, bu1, two1) = no_mem.momentum_profile(tw, q);
        let (bd2, bu2, two2) = with_mem.momentum_profile(tw, q);
        assert!(
            (bd1 - bd2).abs() < 1e-3 && (bu1 - bu2).abs() < 1e-3 && (two1 - two2).abs() < 1e-3,
            "H-3 low-chord close root mismatch: no_mem=({bd1:.5},{bu1:.5},{two1:.5}) vs mem=({bd2:.5},{bu2:.5},{two2:.5})"
        );
        assert!(no_mem.root_fallback.get().is_none() && with_mem.root_fallback.get().is_none());
    }

    /// Audit H-3 verification 2: a synthetic bridge with >20 m of backwater above `max(critical, w1)`
    /// must expand its search window and find the true subcritical root rather than falling back to
    /// critical depth.
    #[test]
    fn audit_h3_large_20m_backwater_does_not_fall_back_to_critical() {
        let make_xs = |station: f64| {
            let xs = CrossSection {
                station,
                x: vec![0.0, 0.0, 10.0, 10.0],
                y: vec![60.0, 0.0, 0.0, 60.0],
                n_stations: vec![0.0],
                n_values: vec![0.08],
                unit_system: UnitSystem::Metric,
                is_overbank: None,
                blocked_obstructions: None,
                coeff_contraction: None,
                coeff_expansion: None,
                ineffective_flow_areas: None,
                guide_banks: None,
            };
            let table = xs.generate_lookup_table(60);
            (xs, table)
        };
        let (xs_u, tab_u) = make_xs(1200.0);
        let (xs_d, tab_d) = make_xs(0.0);
        // Very narrow 1.0 m opening under a 50 m high deck over a long steep-loss reach produces >20 m backwater.
        let deck = FaceDeck {
            stations: vec![0.0, 4.5, 4.5, 5.5, 5.5, 10.0],
            low: vec![-1.0, -1.0, 50.0, 50.0, -1.0, -1.0],
            high: vec![55.0; 6],
        };
        let br = FourSectionBridge {
            upstream: ReachSection { xs: &xs_u, table: &tab_u },
            downstream: ReachSection { xs: &xs_d, table: &tab_d },
            deck_up: deck.clone(),
            deck_down: deck,
            piers: vec![],
            piers_down: None,
            abutments: vec![],
            lengths: [400.0, 400.0, 400.0],
            contraction: 0.3,
            expansion: 0.5,
            friction: FrictionSlopeMethod::AverageConveyance,
            memory: None,
            low_flow: LowFlowChoice::Energy,
            high_flow_energy: true,
            pressure_flow_use_energy: true,
            momentum_add_friction: true,
            momentum_add_weight: false,
            inlet_coeff: 0.5,
            orifice_coeff: 0.8,
            weir_coeff: 1.44,
            drag_coeff: 2.0,
            yarnell_k: 1.25,
            max_submergence: 0.95,
            min_weir_elevation: None,
            wspro: WsproParams::default(),
            wspro_exit: None,
            wspro_approach: None,
            std_step_tol: 0.0001,
            critical_levels: Default::default(),
            root_fallback: Default::default(),
        };
        let q = 80.0;
        let tw = 4.0;
        let crit_bu = br.critical(Section::Bu, q);
        let res = br.solve_upstream(tw, q);
        assert!(
            res.wsel > crit_bu.max(tw) + 20.0,
            "expected >20 m backwater above max(crit={crit_bu:.2}, tw={tw:.2}), got {:.2}",
            res.wsel
        );
        assert!(
            res.root_fallback_warning.is_none(),
            "converged 20 m backwater must not emit fallback warning: {:?}",
            res.root_fallback_warning
        );
    }

    /// Audit H-3 verification 3: `root_from_tol` must reject a jump discontinuity (`|r| > tol`) and
    /// continue to the true continuous root, and an unsolvable step must record a fallback warning.
    #[test]
    fn audit_h3_false_discontinuity_rejected_and_fallback_reports_warning() {
        let (xs_u, tab_u) = make_sloping_roadway_xs(100.0, None);
        let (xs_d, tab_d) = make_sloping_roadway_xs(0.0, None);
        let br = make_bridge(
            ReachSection { xs: &xs_u, table: &tab_u },
            ReachSection { xs: &xs_d, table: &tab_d },
            LowFlowChoice::Energy,
            false,
        );
        // Piecewise residual with a jump discontinuity across 0 at w = 3.0 (jumps from -1.0 to +1.0,
        // never near 0!) and a true continuous root at w = 7.25.
        let res_with_jump = |w: f64| -> Option<f64> {
            if w < 3.0 {
                Some(-1.0)
            } else if w < 5.0 {
                Some(1.0)
            } else {
                Some(7.25 - w)
            }
        };
        let r = br.root_from_tol(1.0, 10.0, res_with_jump, 1e-4);
        assert!(
            r.is_some_and(|w| (w - 7.25).abs() < 1e-4),
            "H-3 root_from_tol must skip jump at 3.0 and find true root 7.25, got {r:?}"
        );
        // Pure jump discontinuity with NO continuous root must return None (never a false root).
        let pure_jump = |w: f64| -> Option<f64> { Some(if w < 4.0 { -0.5 } else { 0.5 }) };
        assert!(
            br.root_from_tol(1.0, 10.0, pure_jump, 1e-4).is_none(),
            "H-3 root_from_tol must reject pure jump discontinuity"
        );
        // Fallback warning recording check on level_for_energy when target energy exceeds search.
        let br_warn = br;
        br_warn.root_fallback.set(None);
        let crit = br_warn.critical(Section::Two, 10.0);
        // NaN energy causes root_from_tol to fail and fall back to critical with a recorded warning.
        let w = br_warn.level_for_energy(f64::INFINITY, 10.0);
        assert!((w - crit).abs() < 1e-9);
        assert!(
            br_warn.root_fallback.get().is_some(),
            "expected fallback warning when level_for_energy falls back to critical depth"
        );
    }

    /// Audit M-5: Yarnell solves Section 3 -> Section 2 directly without fabricating internal
    /// BU/BD levels (`internal_faces == None`, matching HEC-RAS `B_YARNEL` / `.O01` BLANK BU/BD).
    #[test]
    fn audit_m5_yarnell_returns_blank_internal_faces() {
        let (xs_u, tab_u) = make_sloping_roadway_xs(100.0, None);
        let (xs_d, tab_d) = make_sloping_roadway_xs(0.0, None);
        let mut br = make_bridge(
            ReachSection { xs: &xs_u, table: &tab_u },
            ReachSection { xs: &xs_d, table: &tab_d },
            LowFlowChoice::Yarnell,
            false,
        );
        br.piers = vec![FacePier {
            station: 15.0,
            elevations: vec![0.0, 10.0],
            widths: vec![1.0, 1.0],
        }];
        let detail = br.low_flow_choice_detail(4.0, 20.0, false);
        assert!(
            detail.0.is_none(),
            "Yarnell must leave internal BU/BD faces blank (None), got {:?}",
            detail.0
        );
        assert!(detail.1 > 4.0, "Yarnell upstream WSEL must exceed tailwater, got {}", detail.1);
    }

    /// Regression test (Wailupe `new_w0_68` RM 0.12 P2): a flat horizontal overbank shelf creates
    /// a real upward step in `EG(w) = w + alpha * V^2 / (2g)` where wetted perimeter turns on
    /// instantaneously (`eg(shelf-) < target < eg(shelf+)`). `level_for_energy` must resolve the
    /// shelf elevation via `subcritical_step_crossing` instead of falling back to critical depth.
    #[test]
    fn audit_h3_level_for_energy_handles_horizontal_overbank_bench_step() {
        let shelf = 2.4384; // 8.00 ft
        let x = vec![0.0, 100.0, 200.0, 210.0, 230.0, 240.0, 245.0, 345.0, 450.0];
        let y = vec![5.0, 2.1, shelf, 1.5, 0.0, 1.5, shelf, shelf, 5.0];
        let xs_u = CrossSection {
            station: 100.0,
            x,
            y,
            n_stations: vec![0.0, 210.0, 240.0],
            n_values: vec![0.12, 0.037, 0.12],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![true, true, true, false, false, false, true, true, true]),
            blocked_obstructions: None,
            coeff_contraction: Some(0.1),
            coeff_expansion: Some(0.3),
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let tab_u = xs_u.generate_lookup_table(200);
        let (xs_d, tab_d) = make_sloping_roadway_xs(0.0, None);
        let br = make_bridge(
            ReachSection { xs: &xs_u, table: &tab_u },
            ReachSection { xs: &xs_d, table: &tab_d },
            LowFlowChoice::Energy,
            false,
        );
        let q = 100.0;
        let eg_lo = br.energy_grade(Section::Two, shelf - 1e-4, q);
        let eg_hi = br.energy_grade(Section::Two, shelf + 1e-4, q);
        assert!(
            eg_hi > eg_lo + 5e-4,
            "expected flat-shelf Manning upward EG jump across {shelf}: lo={eg_lo:.6}, hi={eg_hi:.6}"
        );
        let target_eg = 0.5 * (eg_lo + eg_hi);
        br.root_fallback.set(None);
        let w = br.level_for_energy(target_eg, q);
        assert!(
            (w - shelf).abs() < 1e-3,
            "level_for_energy must resolve horizontal bench at {shelf:.4} m, got {w:.4} m (crit={:.4})",
            br.critical(Section::Two, q)
        );
        assert!(
            br.root_fallback.get().is_none(),
            "resolved bench crossing must not emit fallback warning: {:?}",
            br.root_fallback.get()
        );
        // Must deterministically settle on the upper (r >= 0, EG >= target_eg) side of the
        // upward step discontinuity so downstream bridge steps never drop energy across the bench.
        for frac in [0.15, 0.35, 0.5, 0.65, 0.85] {
            let tgt = eg_lo + frac * (eg_hi - eg_lo);
            let w_f = br.level_for_energy(tgt, q);
            let eg_f = br.energy_grade(Section::Two, w_f, q);
            assert!(
                eg_f >= tgt - 1e-6,
                "frac={frac}: subcritical_step_crossing landed on lower side of step (eg={eg_f:.6} < target={tgt:.6})"
            );
        }
    }
}
