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
use crate::utils::G_METRIC;

use super::high_flow::{bradley_weir_submergence_factor, effective_weir_submergence};

/// Step used to find the first water level that balances, as a share of the search range.
const SEARCH_STEPS: usize = 400;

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
        if n == 0 || z > self.elevations[n - 1] + 1e-9 {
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
        self.widths[n - 1]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LowFlowChoice {
    Energy,
    Momentum,
    Yarnell,
    /// Largest upstream energy of energy and the methods that are switched on.
    Highest { momentum: bool, yarnell: bool },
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
    pub drag_coeff: f64,
    pub yarnell_k: f64,
    /// Sluice gate coefficient; 0 uses the HEC-RAS curve.
    pub inlet_coeff: f64,
    pub orifice_coeff: f64,
    /// Metric weir coefficient.
    pub weir_coeff: f64,
    pub max_submergence: f64,
    pub min_weir_elevation: Option<f64>,
    /// Critical levels found so far, as (section, flow, level). Start empty.
    pub(crate) critical_levels: std::cell::RefCell<Vec<(Section, f64, f64)>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FourSectionResult {
    pub wsel: f64,
    pub regime: &'static str,
    pub q_weir: f64,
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
    /// Momentum coefficient of the channel and overbanks together.
    beta: f64,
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
    let p = integrate(section.xs, &FaceDeck::default(), &[], &[], wsel);
    (area > 1e-5 && conveyance > 1e-9).then_some(SectionForce { area, conveyance, moment: p.moment, beta: p.beta })
}

impl Props {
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
            beta: f(self.beta, other.beta),
        }
    }

    fn velocity_head(&self, q: f64) -> f64 {
        self.alpha * q * q / (2.0 * G_METRIC * self.area * self.area)
    }

    /// Momentum flux plus hydrostatic force, over the unit weight of water.
    fn specific_force(&self, q: f64) -> f64 {
        q * q / (G_METRIC * self.area) + self.moment
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Section {
    Two,
    Bu,
    Bd,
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
            (Section::Two | Section::Bd, Some(piers)) => piers,
            _ => &self.piers,
        }
    }

    fn face(&self, section: Section) -> (&ReachSection<'_>, &FaceDeck) {
        match section {
            Section::Two | Section::Bu => (&self.upstream, &self.deck_up),
            Section::Bd | Section::Three => (&self.downstream, &self.deck_down),
        }
    }

    fn bed(&self, section: Section) -> f64 {
        self.face(section).0.xs.y.iter().copied().fold(f64::INFINITY, f64::min)
    }

    fn recall(&self, section: Section, moment: bool, wsel: f64, exact: impl Fn(f64) -> Props) -> Props {
        match &self.memory {
            Some((memory, number)) => memory.props((*number, section, moment), wsel, exact),
            None => exact(wsel),
        }
    }

    fn props(&self, section: Section, wsel: f64) -> Option<Props> {
        let p = match section {
            Section::Two | Section::Three => {
                let (reach, _) = self.face(section);
                let exact = |w: f64| {
                    let row = geometry_row_at_elevation(reach.table, Some(reach.xs), w, None, None);
                    Props {
                        area: flow_area_for_row(&row),
                        conveyance: row.conveyance,
                        alpha: row.alpha,
                        top_width: row.top_width,
                        ..Props::default()
                    }
                };
                self.recall(section, false, wsel, exact)
            }
            Section::Bu | Section::Bd => {
                let (reach, deck) = self.face(section);
                let exact = |w: f64| integrate(reach.xs, deck, self.face_piers(section), &self.abutments, w);
                self.recall(section, false, wsel, exact)
            }
        };
        (p.area > 1e-5 && p.conveyance > 1e-9).then_some(p)
    }

    /// [`Self::props`] with the first moment of area, which sections 2 and 3 only need here.
    fn force_props(&self, section: Section, wsel: f64) -> Option<Props> {
        let mut p = self.props(section, wsel)?;
        if matches!(section, Section::Two | Section::Three) {
            let xs = self.face(section).0.xs;
            let exact = |w: f64| integrate(xs, &FaceDeck::default(), &[], &[], w);
            p.moment = self.recall(section, true, wsel, exact).moment;
        }
        Some(p)
    }
    fn low_chord_max(&self, section: Section) -> f64 {
        self.face(section).1.low.iter().copied().fold(f64::NEG_INFINITY, f64::max)
    }

    /// Water level of least energy. Inside the bridge the search stops at the deck.
    fn critical(&self, section: Section, q: f64) -> f64 {
        let known = self.critical_levels.borrow().iter().find(|k| k.0 == section && k.1 == q).map(|k| k.2);
        known.unwrap_or_else(|| {
            let level = self.find_critical(section, q);
            self.critical_levels.borrow_mut().push((section, q, level));
            level
        })
    }

    fn find_critical(&self, section: Section, q: f64) -> f64 {
        let bed = self.bed(section);
        let ground_top = self.face(section).0.xs.y.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let top = match section {
            Section::Bu | Section::Bd => self.low_chord_max(section),
            _ => ground_top.max(self.low_chord_max(Section::Bu)),
        };
        let energy = |w: f64| {
            self.props(section, w).map_or(f64::INFINITY, |p| w + p.velocity_head(q))
        };
        let n = self.search_steps();
        let step = (top - bed).max(1e-3) / n as f64;
        let best = (1..=n)
            .map(|i| bed + i as f64 * step)
            .map(|w| (w, energy(w)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(top, |(w, _)| w);
        let (mut low, mut high) = ((best - step).max(bed), (best + step).min(top));
        while high - low > 1e-7 {
            let (a, b) = (low + (high - low) / 3.0, high - (high - low) / 3.0);
            if energy(a) < energy(b) {
                high = b;
            } else {
                low = a;
            }
        }
        0.5 * (low + high)
    }

    /// First water level going away from critical depth where `residual` changes sign.
    fn root_from(&self, start: f64, end: f64, residual: impl Fn(f64) -> Option<f64>) -> Option<f64> {
        let step = (end - start) / self.search_steps() as f64;
        let mut a = start;
        let mut ra = residual(a);
        for i in 1..=self.search_steps() {
            let b = start + i as f64 * step;
            let rb = residual(b);
            if let (Some(x), Some(y)) = (ra, rb) {
                if x == 0.0 {
                    return Some(a);
                }
                if x * y <= 0.0 {
                    return Some(refine((a, x), (b, y), |w| residual(w)));
                }
            }
            (a, ra) = (b, rb);
        }
        None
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
        let critical = self.critical(to, q);
        let Some(p1) = self.props(from, w1) else {
            return critical;
        };
        let (h1, length) = (p1.velocity_head(q), self.length_between(from, to));
        let residual = |w2: f64| {
            let p2 = self.props(to, w2)?;
            let h2 = p2.velocity_head(q);
            let sf = self.friction.slope(q, p1.conveyance, q, p2.conveyance)?;
            let (upstream, downstream) = if subcritical { (h2, h1) } else { (h1, h2) };
            let c = if downstream > upstream { self.contraction } else { self.expansion };
            let loss = length * sf + c * (h2 - h1).abs();
            let sign = if subcritical { 1.0 } else { -1.0 };
            Some(w2 + h2 - (w1 + h1 + sign * loss))
        };
        let end = if subcritical {
            critical.max(w1) + 15.0
        } else {
            self.bed(to) + 1e-4
        };
        match residual(critical) {
            // More energy is needed than there is: the flow passes through critical depth.
            Some(r) if r >= 0.0 => critical,
            _ => self.root_from(critical, end, residual).unwrap_or(critical),
        }
    }

    fn momentum_step(&self, from: Section, w1: f64, to: Section, q: f64) -> f64 {
        let critical = self.critical(to, q);
        let length = self.length_between(from, to);
        let bed_drop = self.bed(to) - self.bed(from);
        let Some(p1) = self.force_props(from, w1) else {
            return critical;
        };
        let residual = |w2: f64| {
            let p2 = self.force_props(to, w2)?;
            let target = match (from, to) {
                (Section::Three, _) => p1.specific_force(q) - p2.pier_moment,
                (_, Section::Two) => {
                    p1.specific_force(q)
                        + p1.pier_moment
                        + 0.5 * self.drag_coeff * p1.pier_area * q * q
                            / (G_METRIC * p2.area * p2.area)
                }
                _ => p1.specific_force(q),
            };
            let sf = (2.0 * q / (p1.conveyance + p2.conveyance)).powi(2);
            // Friction holds the water back and the bed slope carries it along.
            let outside = 0.5 * (p1.area + p2.area) * (sf * length - bed_drop);
            Some(p2.specific_force(q) - target - outside)
        };
        match residual(critical) {
            Some(r) if r >= 0.0 => critical,
            _ => self
                .root_from(critical, critical.max(w1) + 15.0, residual)
                .unwrap_or(critical),
        }
    }

    fn energy_grade(&self, section: Section, w: f64, q: f64) -> f64 {
        self.props(section, w).map_or(w, |p| w + p.velocity_head(q))
    }

    /// Deepest water level at section 2 that carries the given energy.
    fn level_for_energy(&self, energy: f64, q: f64) -> f64 {
        let critical = self.critical(Section::Two, q);
        self.root_from(energy.max(critical) + 1e-6, critical, |w| {
            Some(self.energy_grade(Section::Two, w, q) - energy)
        })
        .unwrap_or(critical)
    }

    pub(crate) fn energy_answer(&self, tailwater: f64, q: f64) -> f64 {
        let bd = self.energy_step(Section::Three, tailwater, Section::Bd, q, true);
        let bu = self.energy_step(Section::Bd, bd, Section::Bu, q, true);
        self.energy_step(Section::Bu, bu, Section::Two, q, true)
    }

    pub(crate) fn momentum_answer(&self, tailwater: f64, q: f64) -> f64 {
        let bd = self.momentum_step(Section::Three, tailwater, Section::Bd, q);
        let bu = self.momentum_step(Section::Bd, bd, Section::Bu, q);
        self.momentum_step(Section::Bu, bu, Section::Two, q)
    }

    /// Yarnell pier loss, for flow that stays subcritical through the bridge.
    pub(crate) fn yarnell_answer(&self, tailwater: f64, q: f64) -> Option<f64> {
        let opening = self.props(Section::Bd, tailwater)?;
        let critical = self.critical(Section::Bd, q).max(self.critical(Section::Bu, q));
        if opening.pier_area <= 0.0 || tailwater <= critical {
            return None;
        }
        let three = self.props(Section::Three, tailwater)?;
        let ratio = opening.pier_area / (opening.area + opening.pier_area);
        let velocity_head = (q / three.area).powi(2) / (2.0 * G_METRIC);
        let omega = velocity_head / (tailwater - self.bed(Section::Three));
        let k = self.yarnell_k;
        Some(
            tailwater
                + 2.0 * k * (k + 10.0 * omega - 0.6) * (ratio + 15.0 * ratio.powi(4))
                    * velocity_head,
        )
    }

    fn low_flow_answer(&self, tailwater: f64, q: f64) -> f64 {
        let energy = || self.energy_answer(tailwater, q);
        match self.low_flow {
            LowFlowChoice::Energy => energy(),
            LowFlowChoice::Momentum => {
                // Faces of different width can give the balance a level with less energy than the
                // water downstream has.
                let level = self.momentum_answer(tailwater, q);
                let gains = self.energy_grade(Section::Two, level, q)
                    < self.energy_grade(Section::Three, tailwater, q) - 1e-6;
                if gains { energy() } else { level }
            }
            LowFlowChoice::Yarnell => self.yarnell_answer(tailwater, q).unwrap_or_else(energy),
            LowFlowChoice::Highest { momentum, yarnell } => {
                let mut best = energy();
                if momentum {
                    best = best.max(self.momentum_answer(tailwater, q));
                }
                if yarnell {
                    best = best.max(self.yarnell_answer(tailwater, q).unwrap_or(best));
                }
                best
            }
        }
    }

    /// Properties of the opening under the deck, full to the highest low chord. Water over the
    /// road and past the ends of the deck is not part of it.
    fn full_opening(&self, face: Section) -> Option<Props> {
        let (reach, deck) = self.face(face);
        let (first, last) = (*deck.stations.first()?, *deck.stations.last()?);
        let padded = |ends: [f64; 2], inner: &[f64], outer: [f64; 2]| {
            [&ends[..], inner, &outer[..]].concat()
        };
        let closed = FaceDeck {
            stations: padded([reach.xs.x[0].min(first), first], &deck.stations, [last, reach.xs.x.last()?.max(last)]),
            low: padded([-1e6; 2], &deck.low, [-1e6; 2]),
            high: vec![1e6; deck.stations.len() + 4],
        };
        let wsel = self.low_chord_max(face) - 1e-6;
        let p = integrate(reach.xs, &closed, self.face_piers(face), &self.abutments, wsel);
        (p.area > 1e-5 && p.conveyance > 1e-9).then_some(p)
    }

    fn full_downstream(&self, tailwater: f64, q: f64) -> bool {
        let bd = self.energy_step(Section::Three, tailwater, Section::Bd, q, true);
        bd.max(tailwater) >= self.low_chord_max(Section::Bd) - 1e-4
    }

    /// Flow through the full opening for a given energy at section 2.
    fn pressure_flow(&self, openings: &[Option<Props>; 2], energy: f64, tailwater: f64, bd: f64, q: f64) -> f64 {
        let low = self.low_chord_max(Section::Bu);
        let [Some(open), down] = openings else {
            return 0.0;
        };
        if bd.max(tailwater) >= self.low_chord_max(Section::Bd) - 1e-4 {
            let head = (energy - tailwater).max(0.0);
            // Full on both sides: the smaller opening controls.
            let area = down.as_ref().map_or(open.area, |p| p.area.min(open.area));
            return self.orifice_coeff * area * (2.0 * G_METRIC * head).sqrt();
        }
        // Sluice gate flow: only the upstream side of the deck touches the water.
        let z = (open.area + open.pier_area) / (open.top_width + self.pier_width(low)).max(1e-3);
        let bed = low - z;
        let depth = energy - bed;
        let coeff = if self.inlet_coeff > 1e-6 {
            self.inlet_coeff
        } else {
            sluice_coeff((self.level_for_energy(energy, q) - bed) / z)
        };
        coeff * open.area * (2.0 * G_METRIC * (depth - 0.5 * z).max(0.0)).sqrt()
    }

    fn pier_width(&self, z: f64) -> f64 {
        self.piers.iter().map(|p| p.width_at(z)).sum()
    }

    /// Weir flow over the road and its effective submergence for upstream energy `energy` (HEC-RAS
    /// section 3 = `Section::Two`), downstream water surface `tailwater` (HEC-RAS section 2 =
    /// `Section::Three`), and downstream energy grade `eg_down` (HEC-RAS section 2). Both faces of
    /// the bridge are tried and the one that lets less water over controls, as in HEC-RAS.
    fn weir_flow(&self, energy: f64, tailwater: f64, eg_down: f64) -> (f64, f64) {
        if energy <= self.min_weir_elevation() {
            return (0.0, 0.0);
        }
        let up = self.face_weir_flow(Section::Bu, energy, tailwater, eg_down);
        let down = self.face_weir_flow(Section::Bd, energy, tailwater, eg_down);
        if down.0 < up.0 { down } else { up }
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
        let (x_min, x_max) = (xs.x[0], xs.x[xs.x.len() - 1]);
        let mut breaks: Vec<f64> = deck.stations.iter().chain(&xs.x).copied().collect();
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
            any_wet = true;
            let h0 = (energy - wy0).max(0.0);
            let h1 = (energy - wy1).max(0.0);
            let q_free = if (h1 - h0).abs() > 1e-12 {
                self.weir_coeff * len * 0.4 * (h1.powf(2.5) - h0.powf(2.5)) / (h1 - h0)
            } else {
                self.weir_coeff * len * (0.5 * (h0 + h1)).powf(1.5)
            };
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
        let bd = self.energy_step(Section::Three, tailwater, Section::Bd, q, true);
        let eg_down = self.energy_grade(Section::Three, tailwater, q);
        let openings = [self.full_opening(Section::Bu), self.full_opening(Section::Bd)];
        let carried = |energy: f64| {
            let weir = if with_weir { self.weir_flow(energy, tailwater, eg_down).0 } else { 0.0 };
            self.pressure_flow(&openings, energy, tailwater, bd, q) + weir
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

    /// Water level at section 2 for a known level at section 3.
    pub fn solve_upstream(&self, tailwater: f64, q: f64) -> FourSectionResult {
        let low = self.low_flow_answer(tailwater, q);
        let low_energy = self.energy_grade(Section::Two, low, q);
        let deck_low = self.low_chord_max(Section::Bu);
        let critical = self.critical(Section::Bd, q).max(self.critical(Section::Bu, q));
        let low_result = FourSectionResult {
            wsel: low,
            regime: if tailwater > critical { "low_a" } else { "low_b" },
            q_weir: 0.0,
        };
        if low_energy <= deck_low {
            return low_result;
        }
        let energy_result = || FourSectionResult {
            wsel: self.energy_answer(tailwater, q),
            regime: "energy",
            q_weir: 0.0,
        };
        if self.high_flow_energy {
            return energy_result();
        }
        let energy = self.pressure_weir_energy(tailwater, q, true);
        let eg_down = self.energy_grade(Section::Three, tailwater, q);
        let (q_weir, submergence) = self.weir_flow(energy, tailwater, eg_down);
        if submergence > self.max_submergence {
            return energy_result();
        }
        // While the downstream face is open, pressure flow only takes over once it needs more energy
        // than open flow. An opening that is full on both sides has no open flow.
        if q_weir <= 0.0 && energy < low_energy && !self.full_downstream(tailwater, q) {
            return low_result;
        }
        FourSectionResult {
            wsel: self.level_for_energy(energy, q),
            regime: if q_weir > 0.0 { "weir" } else { "pressure" },
            q_weir,
        }
    }

    /// Supercritical water level at section 3 for a known level at section 2.
    pub fn solve_downstream(&self, headwater: f64, q: f64) -> FourSectionResult {
        let bu = self.energy_step(Section::Two, headwater, Section::Bu, q, false);
        let bd = self.energy_step(Section::Bu, bu, Section::Bd, q, false);
        FourSectionResult {
            wsel: self.energy_step(Section::Bd, bd, Section::Three, q, false),
            regime: "low_c",
            q_weir: 0.0,
        }
    }

    /// Read-only diagnostic wrapper exposing [`Self::weir_flow`] and controlling face.
    pub fn diagnostic_weir_flow(&self, energy: f64, tailwater: f64, q: f64) -> (f64, f64, &'static str) {
        if energy <= self.min_weir_elevation() {
            return (0.0, 0.0, "none");
        }
        let eg_down = self.energy_grade(Section::Three, tailwater, q);
        let up = self.face_weir_flow(Section::Bu, energy, tailwater, eg_down);
        let down = self.face_weir_flow(Section::Bd, energy, tailwater, eg_down);
        if down.0 < up.0 {
            (down.0, down.1, "DS")
        } else {
            (up.0, up.1, "US")
        }
    }

    /// Read-only diagnostic wrapper exposing [`Self::pressure_flow`], its mode, and full opening areas.
    pub fn diagnostic_pressure_flow(
        &self,
        energy: f64,
        tailwater: f64,
        q: f64,
    ) -> (f64, &'static str, f64, f64) {
        let bd = self.energy_step(Section::Three, tailwater, Section::Bd, q, true);
        let openings = [self.full_opening(Section::Bu), self.full_opening(Section::Bd)];
        let q_press = self.pressure_flow(&openings, energy, tailwater, bd, q);
        let mode = if bd.max(tailwater) >= self.low_chord_max(Section::Bd) - 1e-4 {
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

    /// Read-only diagnostic wrapper: [`Self::energy_answer`] with over-road flow blocked so only
    /// flow through the bridge opening under the deck is routed.
    pub fn diagnostic_energy_answer_opening_only(&self, tailwater: f64, q: f64) -> f64 {
        let close_deck = |xs: &CrossSection, deck: &FaceDeck| -> FaceDeck {
            let first = deck.stations.first().copied().unwrap_or(xs.x[0]);
            let last = deck.stations.last().copied().unwrap_or(*xs.x.last().unwrap());
            let x0 = xs.x[0].min(first);
            let x1 = xs.x.last().copied().unwrap_or(last).max(last);
            let mut stations = Vec::with_capacity(deck.stations.len() + 4);
            let mut low = Vec::with_capacity(deck.low.len() + 4);
            stations.extend_from_slice(&[x0, first]);
            stations.extend_from_slice(&deck.stations);
            stations.extend_from_slice(&[last, x1]);
            low.extend_from_slice(&[-1e6, -1e6]);
            low.extend_from_slice(&deck.low);
            low.extend_from_slice(&[-1e6, -1e6]);
            let high = vec![1e6; stations.len()];
            FaceDeck { stations, low, high }
        };
        let closed = FourSectionBridge {
            upstream: ReachSection { table: self.upstream.table, xs: self.upstream.xs },
            downstream: ReachSection { table: self.downstream.table, xs: self.downstream.xs },
            deck_up: close_deck(self.upstream.xs, &self.deck_up),
            deck_down: close_deck(self.downstream.xs, &self.deck_down),
            memory: None,
            piers: self.piers.clone(),
            piers_down: self.piers_down.clone(),
            abutments: self.abutments.clone(),
            lengths: self.lengths,
            contraction: self.contraction,
            expansion: self.expansion,
            friction: self.friction,
            low_flow: self.low_flow,
            high_flow_energy: self.high_flow_energy,
            drag_coeff: self.drag_coeff,
            yarnell_k: self.yarnell_k,
            inlet_coeff: self.inlet_coeff,
            orifice_coeff: self.orifice_coeff,
            weir_coeff: self.weir_coeff,
            max_submergence: self.max_submergence,
            min_weir_elevation: self.min_weir_elevation,
            critical_levels: Default::default(),
        };
        closed.energy_answer(tailwater, q)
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

/// HEC-RAS sluice gate coefficient for a depth over opening height ratio.
fn sluice_coeff(ratio: f64) -> f64 {
    const CURVE: [(f64, f64); 6] =
        [(1.1, 0.27), (1.2, 0.37), (1.3, 0.43), (1.4, 0.47), (1.5, 0.49), (1.6, 0.5)];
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
fn exposed_wall(a: Option<(f64, f64)>, b: Option<(f64, f64)>) -> f64 {
    match (a, b) {
        (None, None) => 0.0,
        (Some(s), None) | (None, Some(s)) => s.1 - s.0,
        (Some(a), Some(b)) => {
            let shared = (a.1.min(b.1) - a.0.max(b.0)).max(0.0);
            (a.1 - a.0) + (b.1 - b.0) - 2.0 * shared
        }
    }
}

/// Hydraulic properties of a section with a deck and piers in it, under and over the deck.
fn integrate(
    xs: &CrossSection,
    deck: &FaceDeck,
    piers: &[FacePier],
    abutments: &[BlockedObstruction],
    wsel: f64,
) -> Props {
    let (x_min, x_max) = (xs.x[0], xs.x[xs.x.len() - 1]);
    let ineffective = xs.ineffective_flow_areas.as_ref().filter(|i| i.is_configured());
    let mut blocked: Vec<BlockedObstruction> =
        xs.blocked_obstructions.iter().flatten().chain(abutments).cloned().collect();
    // Water below the top of a permanent ineffective area never flows, so it acts as ground.
    if let Some(i) = ineffective {
        let left = i.left_blocks.iter().map(|b| (b, b.start.unwrap_or(x_min), b.station));
        let right = i.right_blocks.iter().map(|b| (b, b.station, x_max));
        for (b, from, to) in left.chain(right) {
            if b.permanent && wsel >= b.elevation && to > from {
                blocked.push(BlockedObstruction {
                    stations: vec![from, to],
                    elevations: vec![b.elevation; 2],
                });
            }
        }
    }
    let blocked = Some(blocked.as_slice()).filter(|b| !b.is_empty());

    let mut breaks: Vec<f64> = xs.x.clone();
    breaks.extend(&deck.stations);
    breaks.extend(&xs.n_stations);
    blocked.iter().flat_map(|b| b.iter()).for_each(|b| breaks.extend(&b.stations));
    if let Some(i) = ineffective {
        breaks.extend(i.edges());
    }
    breaks.retain(|x| (x_min..=x_max).contains(x));
    breaks.sort_by(|a, b| a.total_cmp(b));
    breaks.dedup_by(|a, b| (*a - *b).abs() < 1e-9);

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

    let mut parts: Vec<Part> = Vec::new();
    let mut out = Props { alpha: 1.0, beta: 1.0, ..Props::default() };
    // Wet spans (bottom, top) under and over the deck at the right end of the last piece.
    let mut previous = [None::<(f64, f64)>; 2];
    let mut previous_n15 = 0.0f64;
    let ground_at = |x: f64, inset: f64| {
        let g = ground_between(xs, x, inset);
        obstruction_top_at(x + inset, blocked).map_or(g, |top| top.max(g))
    };

    // Also break where the top of an obstruction or abutment meets the ground.
    let crossings: Vec<f64> = breaks
        .windows(2)
        .filter_map(|w| {
            let eps = 1e-6 * (w[1] - w[0]);
            let gap = |x: f64, inset: f64| {
                obstruction_top_at(x + inset, blocked).map(|t| t - ground_between(xs, x, inset))
            };
            let (a, b) = (gap(w[0], eps)?, gap(w[1], -eps)?);
            (a * b < 0.0).then(|| w[0] + a / (a - b) * (w[1] - w[0]))
        })
        .collect();
    breaks.extend(crossings);
    breaks.sort_by(|a, b| a.total_cmp(b));

    for w in breaks.windows(2) {
        let eps = 1e-6 * (w[1] - w[0]);
        let ga = ground_at(w[0], eps);
        let gb = ground_at(w[1], -eps);
        let chords = deck.chords_between(w[0], w[1]);
        // Every line is straight between breaks, so split where any two of them cross.
        let mut lines = vec![(ga, gb), (wsel, wsel)];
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
            let ground = (ga, gb);
            let surface = (wsel, wsel);
            let mut spans = [None; 2];
            if let Some([(la, ha), (lb, hb)]) = chords {
                let (low, high) = ((la, lb), (ha, hb));
                if at(low, tm) > at(ground, tm) && wsel > at(ground, tm) {
                    let top = if wsel > at(low, tm) { low } else { surface };
                    spans[0] = Some((ground, top));
                }
                let crest = if at(high, tm) > at(ground, tm) { high } else { ground };
                let is_open = spans[0].is_some() && at(high, tm) <= at(low, tm);
                if wsel > at(crest, tm) && !is_open {
                    spans[1] = Some((crest, surface));
                }
            } else if wsel > at(ground, tm) {
                spans[0] = Some((ground, surface));
            }
            if ineff {
                spans = [None; 2];
            }

            // The channel is one part unless its roughness divides it. An overbank has a new part after every dry
            // gap and every change of roughness.
            if spans.iter().any(|s| s.is_some()) {
                let continues = parts.last().is_some_and(|p| {
                    p.zone == zone
                        && (previous_n15 == n15 || (zone == 1 && !channel_divides))
                        && (zone == 1 || previous[0].or(previous[1]).is_some())
                });
                if !continues {
                    parts.push(Part { zone, start: x_mid - 0.5 * width, end: x_mid, flow: Zone::default() });
                }
            }
            for (k, span) in spans.iter().enumerate() {
                let left = span.map(|(b, t)| (at(b, c[0]), at(t, c[0])));
                // Vertical faces between neighbouring pieces, such as an abutment.
                let wall = exposed_wall(previous[k], left);
                if wall > 1e-9 {
                    let n = if left.is_some() { n15 } else { previous_n15 };
                    if let Some(part) = parts.last_mut() {
                        part.flow.perimeter += wall;
                        part.flow.pn15 += wall * n;
                    }
                }
                previous[k] = span.map(|(b, t)| (at(b, c[1]), at(t, c[1])));
                let Some((bottom, top)) = span else { continue };
                let heights = [c[0], tm, c[1]].map(|t| {
                    let (b, t) = (at(*bottom, t), at(*top, t));
                    (b, t)
                });
                let part = parts.last_mut().expect("a wet piece has a part");
                part.end = x_mid + 0.5 * width;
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

    for pier in piers {
        if pier.station <= x_min || pier.station >= x_max {
            continue;
        }
        let bottom = ground_at(pier.station, 0.0);
        let eps = 1e-6;
        let low = deck
            .chords_between(pier.station - eps, pier.station + eps)
            .map_or(f64::INFINITY, |c| c[0].0);
        let top = wsel.min(low);
        if top <= bottom {
            continue;
        }
        let Some(part) =
            parts.iter_mut().find(|p| (p.start..=p.end).contains(&pier.station))
        else {
            continue;
        };
        let (area, moment) = pier.area_and_moment(bottom, top, wsel);
        let n15 = xs.get_manning_n(pier.station).powf(1.5);
        out.pier_area += area;
        out.pier_moment += moment;
        part.flow.area -= area;
        // The sides of the pier are wet instead of the bed under it.
        let wetted = pier.side_length(bottom, top) - pier.width_at(bottom);
        let wetted = wetted.max(0.01 * part.flow.perimeter - part.flow.perimeter);
        part.flow.perimeter += wetted;
        part.flow.pn15 = (part.flow.pn15 + wetted * n15).max(0.0);
        if wsel <= low {
            out.top_width -= pier.width_at(wsel);
        }
    }
    out.area -= out.pier_area;
    out.moment -= out.pier_moment;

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
        let pressure: f64 =
            k.iter().zip(&areas).filter(|(_, &a)| a > 1e-9).map(|(k, a)| k.powi(2) / a).sum();
        out.beta = (pressure * out.area / out.conveyance.powi(2)).max(1.0);
        out.alpha = (sum * out.area.powi(2) / out.conveyance.powi(3)).max(1.0);
    }
    out
}
