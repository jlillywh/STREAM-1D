use crate::utils::{G_METRIC, UnitSystem, FT_TO_M};

/// A raw cross-section definition.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct CrossSection {
    /// Station location along the river reach (e.g. downstream is 0, upstream is positive).
    pub station: f64,
    /// X stations across the channel (lateral coordinates).
    pub x: Vec<f64>,
    /// Y elevations of the channel profile.
    pub y: Vec<f64>,
    /// Station points where Manning's n changes.
    pub n_stations: Vec<f64>,
    /// Manning's n values corresponding to each interval.
    pub n_values: Vec<f64>,
    /// The unit system used in these raw inputs.
    pub unit_system: UnitSystem,
    /// Optional overbank flags corresponding to each coordinate point.
    pub is_overbank: Option<Vec<bool>>,
    /// Permanent fill — see `docs/reference/equations.md` §H0.
    #[serde(default)]
    pub blocked_obstructions: Option<Vec<BlockedObstruction>>,
    /// Normal ineffective flow (alias `ineffective_areas`) — see `docs/reference/equations.md` §H0.
    #[serde(
        default,
        alias = "ineffective_areas",
        deserialize_with = "crate::geometry::ineffective_serde::deserialize_ineffective_flow_areas_option",
        serialize_with = "crate::geometry::ineffective_serde::serialize_ineffective_flow_areas_option"
    )]
    pub ineffective_flow_areas: Option<IneffectiveFlowAreas>,
    /// Optional guide banks on this cut (approach / departure); reach lateral `x` frame.
    #[serde(default)]
    pub guide_banks: Option<crate::geometry::GuideBanks>,
    #[serde(default)]
    pub coeff_contraction: Option<f64>,
    #[serde(default)]
    pub coeff_expansion: Option<f64>,
}

pub const DEFAULT_COEFF_CONTRACTION: f64 = 0.1;
pub const DEFAULT_COEFF_EXPANSION: f64 = 0.3;

/// Contraction or expansion coefficient for the reach between two sections.
///
/// `contracting` means the velocity head rises in the direction of flow. As in HEC-RAS, a
/// section's coefficients apply to the reach from it to the next section downstream, so pass
/// the upstream section.
pub fn ec_loss_coefficient(
    contracting: bool,
    upstream_xs: Option<&CrossSection>,
    reach_contraction: f64,
    reach_expansion: f64,
) -> f64 {
    if contracting {
        upstream_xs
            .and_then(|section| section.coeff_contraction)
            .unwrap_or(reach_contraction)
    } else {
        upstream_xs
            .and_then(|section| section.coeff_expansion)
            .unwrap_or(reach_expansion)
    }
}

/// Blocked-obstruction polyline. See `docs/reference/equations.md` §H0.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BlockedObstruction {
    pub stations: Vec<f64>,
    pub elevations: Vec<f64>,
}

impl BlockedObstruction {
    pub fn is_valid(&self) -> bool {
        let n = self.stations.len();
        n >= 2
            && n == self.elevations.len()
            && self.stations.windows(2).all(|w| w[1] > w[0])
    }

    /// Obstruction crest elevation at lateral station `x`, if `x` lies on this polyline.
    pub fn top_at(&self, x: f64) -> Option<f64> {
        if !self.is_valid() {
            return None;
        }
        if x < self.stations[0] || x > self.stations[self.stations.len() - 1] {
            return None;
        }
        for i in 0..self.stations.len() - 1 {
            if x <= self.stations[i + 1] {
                let dx = self.stations[i + 1] - self.stations[i];
                if dx.abs() < 1e-9 {
                    return Some(self.elevations[i]);
                }
                let t = (x - self.stations[i]) / dx;
                return Some(self.elevations[i] + t * (self.elevations[i + 1] - self.elevations[i]));
            }
        }
        Some(self.elevations[self.elevations.len() - 1])
    }
}

/// Maximum obstruction crest elevation at `x` across all polylines.
pub fn obstruction_top_at(x: f64, blocks: Option<&[BlockedObstruction]>) -> Option<f64> {
    let blocks = blocks?;
    blocks
        .iter()
        .filter_map(|b| b.top_at(x))
        .max_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
}

fn effective_bed_elevation(ground: f64, obstruction_top: Option<f64>) -> f64 {
    match obstruction_top {
        Some(ob) if ob > ground => ob,
        _ => ground,
    }
}

/// Fraction of a sub-segment by which obstruction tops are sampled inside its ends. An
/// obstruction edge is a vertical face: sampling exactly on it would raise the bed of the
/// neighbouring unobstructed sub-segment.
const SPLIT_INSET: f64 = 1e-5;

/// Parametric split points along a cross-section segment for blocked-obstruction boundaries.
///
/// Includes obstruction vertices and the points where an obstruction top crosses the
/// ground line, so the effective bed is linear within every sub-segment.
fn fill_segment_blocked_t_splits(
    splits: &mut Vec<f64>,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    blocked: Option<&[BlockedObstruction]>,
) {
    splits.clear();
    splits.push(0.0);
    splits.push(1.0);
    if (x2 - x1).abs() > 1e-9 {
        let (lo, hi) = if x1 < x2 { (x1, x2) } else { (x2, x1) };
        if let Some(blocks) = blocked {
            for block in blocks {
                if !block.is_valid() {
                    continue;
                }
                for &s in &block.stations {
                    if s > lo + 1e-9 && s < hi - 1e-9 {
                        let t = (s - x1) / (x2 - x1);
                        if t > 1e-9 && t < 1.0 - 1e-9 {
                            splits.push(t);
                        }
                    }
                }
            }
        }
    }
    if splits.len() > 2 {
        splits.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        splits.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    }

    let mut crossings = Vec::new();
    for block in blocked.unwrap_or(&[]).iter().filter(|b| b.is_valid()) {
        for pair in splits.windows(2) {
            let (ta, tb) = (pair[0], pair[1]);
            let inset = SPLIT_INSET * (tb - ta);
            let height_above_ground = |t: f64| {
                block
                    .top_at(x1 + t * (x2 - x1))
                    .map(|top| top - (y1 + t * (y2 - y1)))
            };
            if let (Some(ha), Some(hb)) =
                (height_above_ground(ta + inset), height_above_ground(tb - inset))
            {
                if ha * hb < 0.0 {
                    crossings.push(ta + (tb - ta) * ha / (ha - hb));
                }
            }
        }
    }
    if !crossings.is_empty() {
        splits.extend(crossings);
        splits.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        splits.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    }
}

/// One HEC-RAS ineffective-flow block (station boundary + activation elevation).
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct IneffectiveBlock {
    pub station: f64,
    pub elevation: f64,
    /// Other edge of a left block that does not reach the end of the section: the area covers only
    /// `start..station`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<f64>,
    /// A normal block carries flow at full depth once the water is above `elevation`. With a
    /// permanent block, the water below `elevation` never carries flow.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub permanent: bool,
}

/// Ineffective-flow blocks per side (OR logic). See `docs/reference/equations.md` §H0.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct IneffectiveFlowAreas {
    pub left_blocks: Vec<IneffectiveBlock>,
    pub right_blocks: Vec<IneffectiveBlock>,
}

impl IneffectiveFlowAreas {
    pub fn is_configured(&self) -> bool {
        !self.left_blocks.is_empty() || !self.right_blocks.is_empty()
    }

    /// True when water at `x` carries no flow at this water level.
    pub fn is_ineffective_at(&self, x: f64, wsel: f64) -> bool {
        self.blocks_at(x).any(|b| wsel < b.elevation)
    }

    /// Stations where an area begins or ends.
    pub fn edges(&self) -> impl Iterator<Item = f64> + '_ {
        let blocks = self.left_blocks.iter().chain(&self.right_blocks);
        blocks.flat_map(|b| b.start.into_iter().chain([b.station]))
    }

    /// True when at least one configured block is non-permanent (causing a jump in conveyance).
    pub fn has_non_permanent(&self) -> bool {
        self.left_blocks
            .iter()
            .chain(&self.right_blocks)
            .any(|b| !b.permanent)
    }

    /// Trigger elevations of all non-permanent ineffective blocks.
    pub fn non_permanent_elevations(&self) -> impl Iterator<Item = f64> + '_ {
        self.left_blocks
            .iter()
            .chain(&self.right_blocks)
            .filter(|b| !b.permanent)
            .map(|b| b.elevation)
    }

    /// Returns a copy with every non-permanent block locked either active (`elevation = 1e9`)
    /// or inactive (`elevation = -1e9`) according to `ref_wsel`, matching HEC-RAS STDSTPBR's
    /// per-branch evaluation where `STD_REAL` iterates without toggling ineffective triggers.
    pub fn locked_for_branch(&self, ref_wsel: f64) -> Self {
        let lock = |b: &IneffectiveBlock| {
            let mut out = *b;
            if !out.permanent {
                out.elevation = if ref_wsel <= b.elevation { 1e9 } else { -1e9 };
            }
            out
        };
        Self {
            left_blocks: self.left_blocks.iter().map(lock).collect(),
            right_blocks: self.right_blocks.iter().map(lock).collect(),
        }
    }

    fn blocks_at(&self, x: f64) -> impl Iterator<Item = &IneffectiveBlock> {
        let left = self
            .left_blocks
            .iter()
            .filter(move |b| x < b.station && b.start.is_none_or(|start| x > start));
        left.chain(self.right_blocks.iter().filter(move |b| x > b.station))
    }

    /// Top of the permanently ineffective water at `x`, when the water level is above it.
    pub fn permanent_top_at(&self, x: f64, wsel: f64) -> Option<f64> {
        self.blocks_at(x)
            .filter(|b| b.permanent && wsel >= b.elevation)
            .map(|b| b.elevation)
            .reduce(f64::max)
    }

    /// Combine two ineffective definitions with HEC-RAS OR semantics (any matching block applies).
    pub fn merge_or(&self, other: &IneffectiveFlowAreas) -> Self {
        Self {
            left_blocks: self
                .left_blocks
                .iter()
                .chain(other.left_blocks.iter())
                .copied()
                .collect(),
            right_blocks: self
                .right_blocks
                .iter()
                .chain(other.right_blocks.iter())
                .copied()
                .collect(),
        }
    }

    fn blocks_from_pairs(stations: &[f64], elevations: &[f64]) -> Vec<IneffectiveBlock> {
        stations
            .iter()
            .zip(elevations.iter())
            .map(|(&station, &elevation)| IneffectiveBlock {
                station,
                elevation,
                start: None,
                permanent: false,
            })
            .collect()
    }

    /// Build ineffective areas from parallel station/elevation arrays per side.
    pub fn from_block_pairs(
        left_stations: &[f64],
        left_elevations: &[f64],
        right_stations: &[f64],
        right_elevations: &[f64],
    ) -> Option<Self> {
        let left_len = left_stations.len().min(left_elevations.len());
        let right_len = right_stations.len().min(right_elevations.len());
        if left_len == 0 && right_len == 0 {
            return None;
        }
        Some(Self {
            left_blocks: Self::blocks_from_pairs(&left_stations[..left_len], &left_elevations[..left_len]),
            right_blocks: Self::blocks_from_pairs(
                &right_stations[..right_len],
                &right_elevations[..right_len],
            ),
        })
    }

    /// Single left/right block per side (legacy scalar API).
    pub fn from_legacy_single(
        left_station: Option<f64>,
        left_elevation: Option<f64>,
        right_station: Option<f64>,
        right_elevation: Option<f64>,
    ) -> Option<Self> {
        let left_stations = left_station.into_iter().collect::<Vec<_>>();
        let left_elevations = left_elevation.into_iter().collect::<Vec<_>>();
        let right_stations = right_station.into_iter().collect::<Vec<_>>();
        let right_elevations = right_elevation.into_iter().collect::<Vec<_>>();
        Self::from_block_pairs(
            &left_stations,
            &left_elevations,
            &right_stations,
            &right_elevations,
        )
    }

    /// Build one face's blocks; per-face scalars fall back to legacy shared scalars.
    pub fn from_side(
        left_station: Option<f64>,
        left_elevation: Option<f64>,
        right_station: Option<f64>,
        right_elevation: Option<f64>,
        legacy_left_station: Option<f64>,
        legacy_left_elevation: Option<f64>,
        legacy_right_station: Option<f64>,
        legacy_right_elevation: Option<f64>,
    ) -> Option<Self> {
        Self::from_legacy_single(
            left_station.or(legacy_left_station),
            left_elevation.or(legacy_left_elevation),
            right_station.or(legacy_right_station),
            right_elevation.or(legacy_right_elevation),
        )
    }

    pub fn to_metric(&self, units: UnitSystem) -> Self {
        self.convert_units(units, UnitSystem::Metric)
    }

    /// Scale block stations/elevations between unit systems.
    pub fn convert_units(&self, from: UnitSystem, to: UnitSystem) -> Self {
        if from == to {
            return self.clone();
        }
        let scale = match (from, to) {
            (UnitSystem::USCustomary, UnitSystem::Metric) => FT_TO_M,
            (UnitSystem::Metric, UnitSystem::USCustomary) => 1.0 / FT_TO_M,
            _ => 1.0,
        };
        let scale_block = |b: IneffectiveBlock| IneffectiveBlock {
            station: b.station * scale,
            elevation: b.elevation * scale,
            start: b.start.map(|start| start * scale),
            permanent: b.permanent,
        };
        Self {
            left_blocks: self.left_blocks.iter().copied().map(scale_block).collect(),
            right_blocks: self.right_blocks.iter().copied().map(scale_block).collect(),
        }
    }
}

fn default_one() -> f64 {
    1.0
}

/// HEC-RAS momentum coefficient beta = (A_m / K_t^2) * sum(K_j^2 / A_j) across LOB, CH, ROB.
pub(crate) fn momentum_beta(k: [f64; 3], areas: [f64; 3], total_k: f64, total_area: f64) -> f64 {
    if total_k <= 1e-9 || total_area <= 1e-9 {
        return 1.0;
    }
    let sum: f64 = k
        .iter()
        .zip(&areas)
        .filter(|(_, &a)| a > 1e-9)
        .map(|(k, a)| k.powi(2) / a)
        .sum();
    (sum * total_area / total_k.powi(2)).max(1.0)
}

/// A single row in the hydraulic lookup table.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct GeometryRow {
    pub elevation: f64,
    /// Total submerged area (includes ponded ineffective storage).
    pub area: f64,
    pub perimeter: f64,
    pub top_width: f64,
    pub conveyance: f64,
    pub channel_area: f64,
    /// Area conveying flow (excludes ineffective zones below activation elevation).
    pub active_area: f64,
    /// Channel-zone active area when overbanks are subdivided (equals `channel_area` when no ineffective areas).
    pub active_channel_area: f64,
    /// Velocity distribution coefficient alpha.
    pub alpha: f64,
    /// Momentum distribution coefficient beta.
    #[serde(default = "default_one")]
    pub beta: f64,
    /// Share of `conveyance` carried by the left overbank (0 when not subdivided).
    #[serde(default)]
    pub conveyance_left: f64,
    /// Share of `conveyance` carried by the right overbank (0 when not subdivided).
    #[serde(default)]
    pub conveyance_right: f64,
}

/// Areas and conveyances of the left overbank, channel and right overbank.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ZoneSplit {
    /// All water, with that in ineffective areas.
    pub storage: [f64; 3],
    /// Area that carries flow.
    pub active: [f64; 3],
    pub conveyance: [f64; 3],
    /// First moment of submerged area (excluding dry areas behind levees) about the water surface.
    pub area_moment: f64,
}

/// A lookup table mapping elevation to geometric properties.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct GeometryTable {
    /// Rows above the top of the survey, between the vertical walls assumed there.
    #[serde(default)]
    pub above: Vec<GeometryRow>,
    pub rows: Vec<GeometryRow>,
    /// Left levee `(station, crest)` in metric, kept so that sections evaluated at each WSEL
    /// (ineffective areas, obstructions, guide banks) also respect it.
    #[serde(default)]
    pub levee_left: Option<(f64, Option<f64>)>,
    #[serde(default)]
    pub levee_right: Option<(f64, Option<f64>)>,
    /// Minimum of left and right main-channel bank elevations in metric (`min(z_LB, z_RB)`),
    /// used to seed HEC-RAS's parabolic critical-depth search (`CRIT_PAR`).
    #[serde(default)]
    pub bank_min: Option<f64>,
}

/// Shallowest depth (m) a lookup table is read at.
const MIN_DEPTH: f64 = 0.001;
/// Distance (m) between the table rows just below and just above a jump.
pub(crate) const JUMP_WIDTH: f64 = 1e-6;

/// Heights above the top of a section where its table has rows, as fractions of its depth.
const HEIGHTS_ABOVE: [f64; 10] = [0.02, 0.05, 0.1, 0.2, 0.35, 0.5, 0.75, 1.0, 2.0, 4.0];

impl CrossSection {
    /// Converts this cross-section to Metric (SI) units internally.
    /// If already metric, returns a clone.
    pub fn to_metric(&self) -> Self {
        if self.unit_system == UnitSystem::Metric {
            return self.clone();
        }

        let x_metric = self.x.iter().map(|&val| val * FT_TO_M).collect();
        let y_metric = self.y.iter().map(|&val| val * FT_TO_M).collect();
        let n_stations_metric = self.n_stations.iter().map(|&val| val * FT_TO_M).collect();

        let scale_blocked = |b: &BlockedObstruction| BlockedObstruction {
            stations: b.stations.iter().map(|s| s * FT_TO_M).collect(),
            elevations: b.elevations.iter().map(|e| e * FT_TO_M).collect(),
        };
        Self {
            station: self.station * FT_TO_M,
            x: x_metric,
            y: y_metric,
            n_stations: n_stations_metric,
            n_values: self.n_values.clone(),
            unit_system: UnitSystem::Metric,
            is_overbank: self.is_overbank.clone(),
            blocked_obstructions: self
                .blocked_obstructions
                .as_ref()
                .map(|blocks| blocks.iter().map(scale_blocked).collect()),
            ineffective_flow_areas: self.ineffective_flow_areas.as_ref().map(|areas| {
                areas.convert_units(self.unit_system, UnitSystem::Metric)
            }),
            guide_banks: self
                .guide_banks
                .as_ref()
                .map(|g| g.to_metric(self.unit_system)),
            coeff_contraction: self.coeff_contraction,
            coeff_expansion: self.coeff_expansion,
        }
    }

    /// Looks up the Manning's n value at a given lateral coordinate (station).
    pub fn get_manning_n(&self, x_coord: f64) -> f64 {
        if self.n_stations.is_empty() {
            return 0.035; // Default fallback
        }
        if x_coord <= self.n_stations[0] {
            return self.n_values[0];
        }
        let mut active_n = self.n_values[0];
        for (i, &st) in self.n_stations.iter().enumerate() {
            if x_coord >= st {
                active_n = self.n_values[i];
            } else {
                break;
            }
        }
        active_n
    }

    /// Manning's n immediately to the left of `x_coord` (used for rising vertical walls at an `n`
    /// break, where the wetted flow sits on the left side of the wall).
    pub fn get_manning_n_left(&self, x_coord: f64) -> f64 {
        if self.n_stations.is_empty() {
            return 0.035; // Default fallback
        }
        if x_coord <= self.n_stations[0] {
            return self.n_values[0];
        }
        let mut active_n = self.n_values[0];
        for (i, &st) in self.n_stations.iter().enumerate() {
            if x_coord > st {
                active_n = self.n_values[i];
            } else {
                break;
            }
        }
        active_n
    }

    /// Generates a sorted list of unique elevations for the slicing lookup table.
    /// Combines uniform spacing steps with the actual vertices of the channel profile.
    pub fn get_slicing_elevations(&self, num_uniform_slices: usize) -> Vec<f64> {
        if self.y.is_empty() {
            return vec![];
        }

        let mut y_min = self.y[0];
        let mut y_max = self.y[0];
        for &val in &self.y {
            if val < y_min {
                y_min = val;
            }
            if val > y_max {
                y_max = val;
            }
        }

        let mut elevations = Vec::new();

        // 1. Uniform slices
        if num_uniform_slices > 1 && y_max > y_min {
            let step = (y_max - y_min) / (num_uniform_slices - 1) as f64;
            for i in 0..num_uniform_slices {
                elevations.push(y_min + i as f64 * step);
            }
        } else {
            elevations.push(y_min);
            if y_max > y_min {
                elevations.push(y_max);
            }
        }

        // Shallow flow changes fast with depth (K ~ y^(8/3)): use geometric spacing
        // near the bed where the uniform step exceeds 12% of depth.
        if num_uniform_slices > 1 && y_max > y_min {
            let step = (y_max - y_min) / (num_uniform_slices - 1) as f64;
            let mut depth = MIN_DEPTH * 2.0;
            let limit = (y_max - y_min).min(step / 0.12);
            while depth < limit {
                elevations.push(y_min + depth);
                depth *= 1.12;
            }
        }

        // 2. Add raw vertices
        for &val in &self.y {
            elevations.push(val);
        }

        // 3. Add elevations at Manning's n break points (interpolated from profile)
        for &n_st in &self.n_stations {
            if let Some(y_interp) = self.interpolate_y_at_x(n_st) {
                elevations.push(y_interp);
            }
        }

        // Sort
        elevations.sort_by(|a, b| a.partial_cmp(b).unwrap());

        // Deduplicate with small tolerance (e.g. 1e-6 meters)
        let mut unique_elevations = Vec::new();
        if !elevations.is_empty() {
            unique_elevations.push(elevations[0]);
            for &el in &elevations[1..] {
                if (el - unique_elevations.last().unwrap()).abs() > 1e-6 {
                    unique_elevations.push(el);
                }
            }
        }

        unique_elevations
    }

    /// Water levels where area, width or conveyance jump: ground that floods all at once, ground
    /// that joins two pools, and the tops of obstructions and levees.
    fn jump_elevations(
        &self,
        levee_left: Option<(f64, Option<f64>)>,
        levee_right: Option<(f64, Option<f64>)>,
    ) -> Vec<f64> {
        let y = &self.y;
        let mut out = Vec::new();
        for i in 0..y.len() {
            let flat = y.get(i + 1).is_some_and(|next| (next - y[i]).abs() < JUMP_WIDTH);
            let peak = i > 0 && i + 1 < y.len() && y[i] >= y[i - 1] && y[i] >= y[i + 1];
            if flat || peak {
                out.push(y[i]);
            }
        }
        for block in self.blocked_obstructions.iter().flatten() {
            out.extend(block.elevations.iter().copied());
        }
        for (station, top) in levee_left.into_iter().chain(levee_right) {
            out.extend(top.or_else(|| self.ground_elevation_at(station)));
        }
        out
    }

    /// True when HEC-RAS divides the main channel where Manning's n changes: every side between two
    /// changes, or a change and a bank, is flatter than 5 to 1. Otherwise it blends the values.
    pub(crate) fn channel_divides_at_n(&self, left_bank: f64, right_bank: f64) -> bool {
        if !self.n_stations.iter().any(|&s| s > left_bank && s < right_bank) {
            return false;
        }
        let Some(mut prev_y) = self.interpolate_y_at_x(left_bank) else {
            return false;
        };
        let mut prev_s = left_bank;
        for &s in &self.n_stations {
            if s > left_bank && s < right_bank {
                let Some(y) = self.interpolate_y_at_x(s) else {
                    return false;
                };
                if s - prev_s < 5.0 * (y - prev_y).abs() {
                    return false;
                }
                prev_s = s;
                prev_y = y;
            }
        }
        let Some(right_y) = self.interpolate_y_at_x(right_bank) else {
            return false;
        };
        right_bank - prev_s >= 5.0 * (right_y - prev_y).abs()
    }

    /// Linearly interpolates the profile elevation (Y) at a given station (X).
    fn interpolate_y_at_x(&self, x_target: f64) -> Option<f64> {
        let n_pts = self.x.len();
        if n_pts < 2 {
            return None;
        }

        if x_target <= self.x[0] {
            return Some(self.y[0]);
        }
        if x_target >= self.x[n_pts - 1] {
            return Some(self.y[n_pts - 1]);
        }

        for i in 0..n_pts - 1 {
            let x1 = self.x[i];
            let x2 = self.x[i + 1];
            if x_target >= x1 && x_target <= x2 {
                let dx = x2 - x1;
                if dx.abs() < 1e-9 {
                    return Some(self.y[i]);
                }
                let t = (x_target - x1) / dx;
                return Some(self.y[i] + t * (self.y[i + 1] - self.y[i]));
            }
        }
        None
    }

    /// Computes the hydraulic properties for a specific water surface elevation.
    /// All calculations must be in Metric (SI).
    pub fn compute_properties_at_elevation(&self, elev: f64) -> GeometryRow {
        self.compute_properties_at_elevation_with_modifiers(
            elev,
            None,
            self.blocked_obstructions.as_deref(),
            None,
            None,
            None,
        )
    }

    /// Computes properties with optional HEC-RAS ineffective flow areas.
    pub fn compute_properties_at_elevation_with_ineffective(
        &self,
        elev: f64,
        ineffective: Option<&IneffectiveFlowAreas>,
    ) -> GeometryRow {
        self.compute_properties_at_elevation_with_modifiers(
            elev,
            ineffective,
            self.blocked_obstructions.as_deref(),
            None,
            None,
            None,
        )
    }

    /// Computes properties with optional ineffective-flow and blocked-obstruction modifiers.
    pub fn compute_properties_at_elevation_with_modifiers(
        &self,
        elev: f64,
        ineffective: Option<&IneffectiveFlowAreas>,
        blocked: Option<&[BlockedObstruction]>,
        guide_banks: Option<&crate::geometry::GuideBanks>,
        levee_left: Option<(f64, Option<f64>)>,
        levee_right: Option<(f64, Option<f64>)>,
    ) -> GeometryRow {
        self.properties_and_zones(elev, ineffective, blocked, guide_banks, levee_left, levee_right).0
    }

    /// The same properties, also split over the left overbank, channel and right overbank.
    pub(crate) fn properties_and_zones(
        &self,
        elev: f64,
        ineffective: Option<&IneffectiveFlowAreas>,
        blocked: Option<&[BlockedObstruction]>,
        guide_banks: Option<&crate::geometry::GuideBanks>,
        levee_left: Option<(f64, Option<f64>)>,
        levee_right: Option<(f64, Option<f64>)>,
    ) -> (GeometryRow, ZoneSplit) {
        self.properties_and_zones_with_confinement(
            elev,
            ineffective,
            blocked,
            guide_banks,
            levee_left,
            levee_right,
            true,
            true,
        )
    }

    /// Hydraulic properties with explicit levee-confinement toggles so HEC-RAS STDSTPBR can solve
    /// an overtopped branch without landward cutoff while keeping the physical vertical levee wall.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn properties_and_zones_with_confinement(
        &self,
        elev: f64,
        ineffective: Option<&IneffectiveFlowAreas>,
        blocked: Option<&[BlockedObstruction]>,
        guide_banks: Option<&crate::geometry::GuideBanks>,
        levee_left: Option<(f64, Option<f64>)>,
        levee_right: Option<(f64, Option<f64>)>,
        left_levee_confined: bool,
        right_levee_confined: bool,
    ) -> (GeometryRow, ZoneSplit) {
        let n_pts = self.x.len();
        if n_pts < 2 || elev <= self.y.iter().cloned().fold(f64::INFINITY, f64::min) {
            let empty = GeometryRow {
                elevation: elev,
                area: 0.0,
                perimeter: 0.0,
                top_width: 0.0,
                conveyance: 0.0,
                channel_area: 0.0,
                active_area: 0.0,
                active_channel_area: 0.0,
                alpha: 1.0,
                beta: 1.0,
                conveyance_left: 0.0,
                conveyance_right: 0.0,
            };
            return (empty, ZoneSplit::default());
        }

        /// What starts a new subarea.
        #[derive(Clone, Copy, PartialEq)]
        enum Split {
            Never,
            N,
            GapsAndN,
        }

        /// Totals for a zone, plus the subarea being filled. Overbanks have a subarea for every
        /// wet piece cut off by dry ground and for every Manning's n, as in HEC-RAS.
        #[derive(Default)]
        struct ZoneProperties {
            area: f64,
            perimeter: f64,
            top_width: f64,
            sub_area: f64,
            sub_perimeter: f64,
            sub_pn15: f64,
            closed_conveyance: f64,
            last_end: Option<(f64, f64)>,
        }

        impl ZoneProperties {
            fn subarea_conveyance(&self) -> f64 {
                if self.sub_perimeter <= 1e-9 || self.sub_area <= 0.0 {
                    return 0.0;
                }
                let comp_n = (self.sub_pn15 / self.sub_perimeter).powf(2.0 / 3.0);
                if comp_n <= 1e-9 {
                    return 0.0;
                }
                let r = self.sub_area / self.sub_perimeter;
                (1.0 / comp_n) * self.sub_area * r.powf(2.0 / 3.0)
            }

            fn conveyance(&self) -> f64 {
                self.closed_conveyance + self.subarea_conveyance()
            }

            fn add_wall(&mut self, height: f64, n: f64) {
                self.perimeter += height;
                self.sub_perimeter += height;
                self.sub_pn15 += height * n.powf(1.5);
            }

            /// Adds the piece from `xa` to `xb`. `split` says what closes the subarea before it.
            fn add(&mut self, xa: f64, xb: f64, area: f64, wetted: f64, n: f64, scale: f64, split: Split) {
                if split != Split::Never {
                    if let Some((end, last_n)) = self.last_end {
                        let gap = split == Split::GapsAndN && xa > end + 1e-6;
                        if gap || (n - last_n).abs() > 1e-9 {
                            self.closed_conveyance += self.subarea_conveyance();
                            (self.sub_area, self.sub_perimeter, self.sub_pn15) = (0.0, 0.0, 0.0);
                        }
                    }
                }
                self.last_end = Some((xb, n));
                self.area += area * scale;
                self.perimeter += wetted * scale;
                self.top_width += (xb - xa).abs() * scale;
                self.sub_area += area * scale;
                self.sub_perimeter += wetted * scale;
                self.sub_pn15 += wetted * n.powf(1.5) * scale;
            }

            /// Records a wetted ineffective piece so it does not create a dry-ground subarea split.
            /// HEC-RAS combines active overbank slices on both sides of an active interior
            /// ineffective block when they share the same Manning's n (only dry ground or an n
            /// change closes an overbank conveyance slice).
            fn mark_wet_ineffective(&mut self, xa: f64, xb: f64, n: f64, split: Split) {
                if split != Split::Never {
                    if let Some((end, last_n)) = self.last_end {
                        let gap = split == Split::GapsAndN && xa > end + 1e-6;
                        if gap || (n - last_n).abs() > 1e-9 {
                            self.closed_conveyance += self.subarea_conveyance();
                            (self.sub_area, self.sub_perimeter, self.sub_pn15) = (0.0, 0.0, 0.0);
                        }
                    }
                }
                self.last_end = Some((xb, n));
            }
        }

        let mut lob = ZoneProperties::default();
        let mut ch  = ZoneProperties::default();
        let mut rob = ZoneProperties::default();
        let mut lob_active = ZoneProperties::default();
        let mut ch_active  = ZoneProperties::default();
        let mut rob_active = ZoneProperties::default();

        // Areas that hold water: all but those behind a levee.
        let mut storage = [0.0; 3];
        let mut area_moment = 0.0;

        let mut is_subdivided = false;
        let mut left_bank_x = 0.0;
        let mut right_bank_x = 0.0;

        if let Some(ref overbank_flags) = self.is_overbank {
            if overbank_flags.len() == n_pts {
                let first_false = overbank_flags.iter().position(|&flag| !flag);
                let last_false = overbank_flags.iter().rposition(|&flag| !flag);
                if let (Some(l_idx), Some(r_idx)) = (first_false, last_false) {
                    left_bank_x = self.x[l_idx];
                    right_bank_x = self.x[r_idx];
                    is_subdivided = true;
                }
            }
        }

        let channel_divides = is_subdivided && self.channel_divides_at_n(left_bank_x, right_bank_x);
        let ineffective_active = ineffective.filter(|i| i.is_configured());
        let has_blocked = blocked.is_some_and(|b| b.iter().any(|poly| poly.is_valid()));
        let guide_limits = guide_banks
            .filter(|g| g.is_configured())
            .and_then(|gb| crate::geometry::lateral_limits_at_wsel(gb, elev));
        let left_levee_crest = levee_left.map(|(sta, top)| {
            let z = top.unwrap_or_else(|| self.ground_elevation_at(sta).unwrap_or(0.0));
            (sta, z)
        });
        let right_levee_crest = levee_right.map(|(sta, top)| {
            let z = top.unwrap_or_else(|| self.ground_elevation_at(sta).unwrap_or(0.0));
            (sta, z)
        });
        let left_levee_active =
            left_levee_crest.and_then(|(sta, z)| (left_levee_confined && elev <= z).then_some(sta));
        let right_levee_active = right_levee_crest
            .and_then(|(sta, z)| (right_levee_confined && elev <= z).then_some(sta));

        // --- Vertical boundary walls at the survey edge points ---
        // When WSE rises above the leftmost or rightmost survey point, the channel
        // is bounded by an implicit vertical wall at that station.  These walls
        // contribute wetted perimeter (which reduces R = A/P and therefore
        // conveyance) but no additional area or top-width.  Without this term the
        // conveyance jumped discontinuously as WSE crossed an edge elevation,
        // causing the solver to snap WSE downward to compensate.
        // Left edge wall  (x[0], y[0]), which belongs to the first subarea.
        let y0_eff = if has_blocked {
            let eps = if self.x[1] > self.x[0] {
                SPLIT_INSET * (self.x[1] - self.x[0])
            } else {
                1e-9
            };
            effective_bed_elevation(self.y[0], obstruction_top_at(self.x[0] + eps, blocked))
        } else {
            self.y[0]
        };
        if elev > y0_eff {
            let wall_h = elev - y0_eff;
            let n_left = self.get_manning_n(self.x[0]);
            let (zone, zone_active) = if is_subdivided && self.x[0] >= left_bank_x {
                // Edge is inside or right of channel bank — assign to ch or rob
                if self.x[0] > right_bank_x {
                    (&mut rob, &mut rob_active)
                } else {
                    (&mut ch, &mut ch_active)
                }
            } else {
                (&mut lob, &mut lob_active)
            };
            zone.add_wall(wall_h, n_left);
            let left_edge_inactive = ineffective_active
                .is_some_and(|inf| inf.is_ineffective_at(self.x[0] + 1e-9, elev))
                || left_levee_active.is_some_and(|sta| self.x[0] < sta)
                || right_levee_active.is_some_and(|sta| self.x[0] > sta);
            if !left_edge_inactive {
                zone_active.add_wall(wall_h, n_left);
            }
        }

        let mut left_levee_emitted = false;
        let mut right_levee_emitted = false;
        let mut prev_eff_y = y0_eff;
        let mut splits: Vec<f64> = Vec::new();
        {
            let mut add_piece = |sx1: f64, eff_y1: f64, sx2: f64, eff_y2: f64| {
                let y_min_seg = eff_y1.min(eff_y2);
                let y_max_seg = eff_y1.max(eff_y2);

                // Sub-segment is entirely above water level (relative to effective bed)
                if elev <= y_min_seg {
                    return;
                }

                let (xa, ya, xb, yb) = if elev >= y_max_seg {
                    (sx1, eff_y1, sx2, eff_y2)
                } else if (eff_y2 - eff_y1).abs() < 1e-9 {
                    (sx1, eff_y1, sx2, eff_y2)
                } else {
                    let t_int = (elev - eff_y1) / (eff_y2 - eff_y1);
                    let x_int = sx1 + t_int * (sx2 - sx1);
                    if eff_y1 < eff_y2 {
                        (sx1, eff_y1, x_int, elev)
                    } else {
                        (x_int, elev, sx2, eff_y2)
                    }
                };

                let seg_width = (xb - xa).abs();
                let seg_height_a = elev - ya;
                let seg_height_b = elev - yb;

                let seg_wetted_len =
                    (seg_width * seg_width + (yb - ya) * (yb - ya)).sqrt();
                if seg_wetted_len <= 1e-12 {
                    return;
                }
                let seg_area = 0.5 * (seg_height_a + seg_height_b) * seg_width;
                let x_mid = 0.5 * (xa + xb);
                // A vertical wall bounds the flow on its wetted side: rising (yb > ya) faces left,
                // dropping (yb < ya) faces right.
                let is_rising_wall = seg_width <= 1e-12 && yb > ya;
                let is_dropping_wall = seg_width <= 1e-12 && yb < ya;
                let n_val = if is_rising_wall {
                    self.get_manning_n_left(x_mid)
                } else {
                    self.get_manning_n(x_mid)
                };
                let is_ineffective = ineffective_active
                    .map(|inf| segment_is_ineffective(x_mid, elev, inf))
                    .unwrap_or(false);
                let guide_frac = guide_limits
                    .map(|limits| crate::geometry::segment_guide_fraction(xa, xb, limits))
                    .unwrap_or(1.0);
                let is_levee_inactive = left_levee_active.is_some_and(|sta| {
                    if is_rising_wall { x_mid <= sta } else { x_mid < sta }
                }) || right_levee_active.is_some_and(|sta| {
                    if is_dropping_wall { x_mid >= sta } else { x_mid > sta }
                });

                let active_scale = if is_ineffective || is_levee_inactive { 0.0 } else { guide_frac };

                // Dry ground does not divide the main channel.
                let in_lob = is_subdivided && if is_rising_wall {
                    x_mid <= left_bank_x
                } else {
                    x_mid < left_bank_x
                };
                let in_rob = is_subdivided && if is_dropping_wall {
                    x_mid >= right_bank_x
                } else {
                    x_mid > right_bank_x
                };
                let (zone, zone_active, split) = if in_lob {
                    (&mut lob, &mut lob_active, Split::GapsAndN)
                } else if in_rob {
                    (&mut rob, &mut rob_active, Split::GapsAndN)
                } else {
                    (&mut ch, &mut ch_active, if channel_divides { Split::N } else { Split::Never })
                };
                zone.add(xa, xb, seg_area, seg_wetted_len, n_val, 1.0, split);
                if !is_levee_inactive {
                    let side = if in_lob {
                        0
                    } else if in_rob {
                        2
                    } else {
                        1
                    };
                    storage[side] += seg_area;
                    area_moment += (seg_width / 6.0)
                        * (seg_height_a * seg_height_a
                            + seg_height_a * seg_height_b
                            + seg_height_b * seg_height_b);
                }
                if active_scale > 1e-9 {
                    let idle = ineffective_active
                        .and_then(|inf| inf.permanent_top_at(x_mid, elev))
                        .map_or(0.0, |top| mean_depth_below(top, ya, yb) * seg_width);
                    let active_area = (seg_area - idle).max(0.0);
                    zone_active.add(xa, xb, active_area, seg_wetted_len, n_val, active_scale, split);
                } else if is_ineffective && !is_levee_inactive {
                    zone_active.mark_wet_ineffective(xa, xb, n_val, split);
                }
            };

            let mut transition_peak = |x_at: f64, y_from: f64, y_to: f64| -> f64 {
                let mut peak = y_from.max(y_to);
                if !left_levee_emitted {
                    if let Some((sta, z)) = left_levee_crest {
                        if (x_at - sta).abs() <= 1e-7 {
                            peak = peak.max(z);
                            left_levee_emitted = true;
                        }
                    }
                }
                if !right_levee_emitted {
                    if let Some((sta, z)) = right_levee_crest {
                        if (x_at - sta).abs() <= 1e-7 {
                            peak = peak.max(z);
                            right_levee_emitted = true;
                        }
                    }
                }
                peak
            };

            for i in 0..n_pts - 1 {
                let x1 = self.x[i];
                let y1 = self.y[i];
                let x2 = self.x[i + 1];
                let y2 = self.y[i + 1];

                let dx_seg = x2 - x1;
                let dy_seg = y2 - y1;

                if dx_seg <= 1e-12 {
                    let y2_eff = if has_blocked {
                        let x_side = if i + 2 < n_pts && self.x[i + 2] > x1 {
                            x1 + SPLIT_INSET * (self.x[i + 2] - x1)
                        } else if i > 0 && self.x[i - 1] < x1 {
                            x1 - SPLIT_INSET * (x1 - self.x[i - 1])
                        } else {
                            x1
                        };
                        effective_bed_elevation(y2, obstruction_top_at(x_side, blocked))
                    } else {
                        y2
                    };
                    let peak = transition_peak(x1, prev_eff_y, y2_eff);
                    if peak > prev_eff_y + 1e-9 {
                        add_piece(x1, prev_eff_y, x1, peak);
                    }
                    if peak > y2_eff + 1e-9 {
                        add_piece(x1, peak, x1, y2_eff);
                    }
                    prev_eff_y = y2_eff;
                    continue;
                }

                // Blocked obstructions can only raise the bed, so any segment with both ends at or
                // above `elev` is guaranteed dry.
                if elev <= y1.min(y2) {
                    prev_eff_y = y2;
                    continue;
                }

                let has_edge_split = dx_seg > 1e-9
                    && (self.n_stations.iter().any(|&x| x > x1 + 1e-9 && x < x2 - 1e-9)
                        || levee_left.is_some_and(|(x, _)| x > x1 + 1e-9 && x < x2 - 1e-9)
                        || levee_right.is_some_and(|(x, _)| x > x1 + 1e-9 && x < x2 - 1e-9)
                        || ineffective_active
                            .is_some_and(|inf| inf.edges().any(|x| x > x1 + 1e-9 && x < x2 - 1e-9)));

                let mut process_sub = |t1: f64, t2: f64| {
                    let sx1 = x1 + t1 * dx_seg;
                    let sy1 = y1 + t1 * dy_seg;
                    let sx2 = x1 + t2 * dx_seg;
                    let sy2 = y1 + t2 * dy_seg;

                    let (eff_y1, eff_y2) = if has_blocked {
                        let eps = SPLIT_INSET * (sx2 - sx1);
                        (
                            effective_bed_elevation(sy1, obstruction_top_at(sx1 + eps, blocked)),
                            effective_bed_elevation(sy2, obstruction_top_at(sx2 - eps, blocked)),
                        )
                    } else {
                        (sy1, sy2)
                    };

                    let peak = transition_peak(sx1, prev_eff_y, eff_y1);
                    if peak > prev_eff_y + 1e-9 {
                        add_piece(sx1, prev_eff_y, sx1, peak);
                    }
                    if peak > eff_y1 + 1e-9 {
                        add_piece(sx1, peak, sx1, eff_y1);
                    }
                    add_piece(sx1, eff_y1, sx2, eff_y2);
                    prev_eff_y = eff_y2;
                };

                if !has_blocked && !has_edge_split {
                    process_sub(0.0, 1.0);
                } else {
                    if has_blocked {
                        fill_segment_blocked_t_splits(&mut splits, x1, y1, x2, y2, blocked);
                    } else {
                        splits.clear();
                        splits.push(0.0);
                        splits.push(1.0);
                    }
                    if dx_seg > 1e-9 {
                        let edges = ineffective_active
                            .into_iter()
                            .flat_map(|inf| inf.edges())
                            .chain(levee_left.into_iter().chain(levee_right).map(|(x, _)| x))
                            .chain(self.n_stations.iter().copied());
                        let before = splits.len();
                        splits.extend(
                            edges
                                .map(|x| (x - x1) / dx_seg)
                                .filter(|t| *t > 1e-9 && *t < 1.0 - 1e-9),
                        );
                        if splits.len() > before {
                            splits.sort_by(f64::total_cmp);
                            splits.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
                        }
                    }
                    for split in splits.windows(2) {
                        process_sub(split[0], split[1]);
                    }
                }
            }

            let yn_eff = if has_blocked {
                let eps = if self.x[n_pts - 1] > self.x[n_pts - 2] {
                    SPLIT_INSET * (self.x[n_pts - 1] - self.x[n_pts - 2])
                } else {
                    1e-9
                };
                effective_bed_elevation(
                    self.y[n_pts - 1],
                    obstruction_top_at(self.x[n_pts - 1] - eps, blocked),
                )
            } else {
                self.y[n_pts - 1]
            };
            let peak = transition_peak(self.x[n_pts - 1], prev_eff_y, yn_eff);
            if peak > prev_eff_y + 1e-9 {
                add_piece(self.x[n_pts - 1], prev_eff_y, self.x[n_pts - 1], peak);
            }
            if peak > yn_eff + 1e-9 {
                add_piece(self.x[n_pts - 1], peak, self.x[n_pts - 1], yn_eff);
            }
            prev_eff_y = yn_eff;
        }

        // Right edge wall  (x[n-1], y[n-1]), which belongs to the last subarea.
        if elev > prev_eff_y {
            let wall_h = elev - prev_eff_y;
            let n_right = self.get_manning_n_left(self.x[n_pts - 1]);
            let (zone, zone_active) = if is_subdivided && self.x[n_pts - 1] <= right_bank_x {
                // Edge is inside or left of channel bank — assign to ch or lob
                if self.x[n_pts - 1] < left_bank_x {
                    (&mut lob, &mut lob_active)
                } else {
                    (&mut ch, &mut ch_active)
                }
            } else {
                (&mut rob, &mut rob_active)
            };
            zone.add_wall(wall_h, n_right);
            let right_edge_inactive = ineffective_active
                .is_some_and(|inf| inf.is_ineffective_at(self.x[n_pts - 1] - 1e-9, elev))
                || left_levee_active.is_some_and(|sta| self.x[n_pts - 1] < sta)
                || right_levee_active.is_some_and(|sta| self.x[n_pts - 1] > sta);
            if !right_edge_inactive {
                zone_active.add_wall(wall_h, n_right);
            }
        }

        let clip_active = ineffective.filter(|i| i.is_configured()).is_some()
            || guide_banks.filter(|g| g.is_configured()).is_some()
            || levee_left.is_some()
            || levee_right.is_some();

        let area = lob.area + ch.area + rob.area;
        let perimeter = if clip_active {
            lob_active.perimeter + ch_active.perimeter + rob_active.perimeter
        } else {
            lob.perimeter + ch.perimeter + rob.perimeter
        };
        let top_width = if clip_active {
            lob_active.top_width + ch_active.top_width + rob_active.top_width
        } else {
            lob.top_width + ch.top_width + rob.top_width
        };
        let get_conveyance = ZoneProperties::conveyance;

        let active_area = if clip_active {
            lob_active.area + ch_active.area + rob_active.area
        } else {
            area
        };

        let conveyance = if clip_active {
            if is_subdivided {
                get_conveyance(&lob_active) + get_conveyance(&ch_active) + get_conveyance(&rob_active)
            } else {
                get_conveyance(&ch_active)
            }
        } else if is_subdivided {
            get_conveyance(&lob) + get_conveyance(&ch) + get_conveyance(&rob)
        } else {
            get_conveyance(&ch)
        };

        let active_channel_area = if clip_active {
            ch_active.area
        } else {
            ch.area
        };

        let add_zone = |k: f64, a: f64| {
            if a > 1e-9 && k > 1e-9 {
                k.powi(3) / a.powi(2)
            } else {
                0.0
            }
        };
        let k_lob = if clip_active { get_conveyance(&lob_active) } else { get_conveyance(&lob) };
        let k_ch = if clip_active { get_conveyance(&ch_active) } else { get_conveyance(&ch) };
        let k_rob = if clip_active { get_conveyance(&rob_active) } else { get_conveyance(&rob) };
        let a_lob = if clip_active { lob_active.area } else { lob.area };
        let a_ch = if clip_active { ch_active.area } else { ch.area };
        let a_rob = if clip_active { rob_active.area } else { rob.area };

        let alpha = if is_subdivided && active_area > 1e-9 && conveyance > 1e-9 {
            let sum = add_zone(k_lob, a_lob) + add_zone(k_ch, a_ch) + add_zone(k_rob, a_rob);
            let denom = conveyance.powi(3) / active_area.powi(2);
            if denom > 1e-9 {
                (sum / denom).max(1.0)
            } else {
                1.0
            }
        } else {
            1.0
        };

        let beta = if is_subdivided {
            momentum_beta([k_lob, k_ch, k_rob], [a_lob, a_ch, a_rob], conveyance, active_area)
        } else {
            1.0
        };

        let zones = ZoneSplit {
            storage,
            active: [a_lob, a_ch, a_rob],
            conveyance: [k_lob, k_ch, k_rob],
            area_moment,
        };
        let row = GeometryRow {
            elevation: elev,
            area,
            perimeter,
            top_width,
            conveyance,
            channel_area: ch.area,
            active_area,
            active_channel_area,
            alpha,
            beta,
            conveyance_left: if is_subdivided { k_lob } else { 0.0 },
            conveyance_right: if is_subdivided { k_rob } else { 0.0 },
        };
        (row, zones)
    }
}

/// True when a wetted segment is ineffective under HEC-RAS normal ineffective rules.
///
/// OR-logic: any left block with `x < station` and WSEL `< elevation`, or any right block with
/// `x > station` and WSEL `< elevation`, marks the segment ineffective (no conveyance; storage kept).
fn segment_is_ineffective(x_mid: f64, elev: f64, ineffective: &IneffectiveFlowAreas) -> bool {
    ineffective.is_ineffective_at(x_mid, elev)
}

/// Mean height of the part of a straight ground piece that lies below `top`.
fn mean_depth_below(top: f64, ya: f64, yb: f64) -> f64 {
    let (low, high) = (ya.min(yb), ya.max(yb));
    if top >= high {
        top - 0.5 * (low + high)
    } else if top <= low {
        0.0
    } else {
        0.5 * (top - low).powi(2) / (high - low)
    }
}

/// Resolve ineffective blocks for one cross section: optional face override plus `CrossSection` data.
pub fn resolve_ineffective_for_section(
    xs: &CrossSection,
    override_ineffective: Option<&IneffectiveFlowAreas>,
) -> Option<IneffectiveFlowAreas> {
    let from_xs = xs
        .ineffective_flow_areas
        .as_ref()
        .filter(|i| i.is_configured());
    let from_override = override_ineffective.filter(|i| i.is_configured());
    match (from_override, from_xs) {
        (None, None) => None,
        (Some(a), None) => Some(a.clone()),
        (None, Some(b)) => Some(b.clone()),
        (Some(a), Some(b)) => Some(a.merge_or(b)),
    }
}

fn resolved_guide_banks<'a>(
    xs: &'a CrossSection,
    guide_banks: Option<&'a crate::geometry::GuideBanks>,
) -> Option<&'a crate::geometry::GuideBanks> {
    guide_banks
        .or(xs.guide_banks.as_ref())
        .filter(|g| g.is_configured())
}

/// Whether hydraulic properties must be recomputed at each WSEL (ineffective, blocked, guide banks).
pub fn section_needs_dynamic_geometry(
    xs: &CrossSection,
    ineffective_override: Option<&IneffectiveFlowAreas>,
) -> bool {
    resolve_ineffective_for_section(xs, ineffective_override).is_some()
        || xs
            .blocked_obstructions
            .as_ref()
            .is_some_and(|b| b.iter().any(|poly| poly.is_valid()))
        || xs.guide_banks.as_ref().is_some_and(|g| g.is_configured())
}

/// Flow area for velocity and momentum terms (active when conveyance is clipped).
pub fn flow_area_for_row(row: &GeometryRow) -> f64 {
    if row.active_area + 1e-6 < row.area {
        row.active_area
    } else {
        row.area
    }
}

fn as_metric(xs: &CrossSection) -> std::borrow::Cow<'_, CrossSection> {
    if xs.unit_system == UnitSystem::Metric {
        std::borrow::Cow::Borrowed(xs)
    } else {
        std::borrow::Cow::Owned(xs.to_metric())
    }
}

fn exact_properties_and_zones(
    table: &GeometryTable,
    xs: &CrossSection,
    elev: f64,
    ineffective: Option<&IneffectiveFlowAreas>,
    guide_banks: Option<&crate::geometry::GuideBanks>,
) -> (GeometryRow, ZoneSplit) {
    let xs_m = as_metric(xs);
    let merged_ineffective = resolve_ineffective_for_section(&xs_m, ineffective);
    let guide = resolved_guide_banks(&xs_m, guide_banks);
    xs_m.properties_and_zones(
        elev,
        merged_ineffective.as_ref(),
        xs_m.blocked_obstructions.as_deref(),
        guide,
        table.levee_left,
        table.levee_right,
    )
}

/// Exact hydraulic properties computed directly from the cross-section ground points at `elev`.
pub fn row_at_elevation(
    table: &GeometryTable,
    xs: &CrossSection,
    elev: f64,
    ineffective: Option<&IneffectiveFlowAreas>,
    guide_banks: Option<&crate::geometry::GuideBanks>,
) -> GeometryRow {
    exact_properties_and_zones(table, xs, elev, ineffective, guide_banks).0
}

/// Row lookup with explicit levee-confinement flags for STDSTPBR overtopped branches.
pub(crate) fn geometry_row_at_elevation_with_confinement(
    table: &GeometryTable,
    xs: Option<&CrossSection>,
    elev: f64,
    ineffective_override: Option<&IneffectiveFlowAreas>,
    guide_banks: Option<&crate::geometry::GuideBanks>,
    left_levee_confined: bool,
    right_levee_confined: bool,
) -> GeometryRow {
    if let Some(xs) = xs {
        let xs_m = as_metric(xs);
        let merged_ineffective = resolve_ineffective_for_section(&xs_m, ineffective_override);
        let guide = resolved_guide_banks(&xs_m, guide_banks);
        return xs_m
            .properties_and_zones_with_confinement(
                elev,
                merged_ineffective.as_ref(),
                xs_m.blocked_obstructions.as_deref(),
                guide,
                table.levee_left,
                table.levee_right,
                left_levee_confined,
                right_levee_confined,
            )
            .0;
    }
    table.interpolate(elev)
}

/// Row lookup for steady solvers: exact evaluation from ground points whenever `xs` is present,
/// falling back to lookup-table interpolation only for synthetic sections without a polyline.
pub fn geometry_row_at_elevation(
    table: &GeometryTable,
    xs: Option<&CrossSection>,
    elev: f64,
    ineffective_override: Option<&IneffectiveFlowAreas>,
    guide_banks: Option<&crate::geometry::GuideBanks>,
) -> GeometryRow {
    if let Some(xs) = xs {
        return row_at_elevation(table, xs, elev, ineffective_override, guide_banks);
    }
    table.interpolate(elev)
}

/// First moment of submerged area about the water surface, exact from ground points when `xs` is
/// present (including ponded ineffective storage, excluding dry areas behind active levees).
pub fn area_moment_at_elevation(
    table: &GeometryTable,
    xs: Option<&CrossSection>,
    elev: f64,
    ineffective_override: Option<&IneffectiveFlowAreas>,
    guide_banks: Option<&crate::geometry::GuideBanks>,
) -> f64 {
    if let Some(xs) = xs {
        return exact_properties_and_zones(table, xs, elev, ineffective_override, guide_banks)
            .1
            .area_moment;
    }
    table.calculate_area_moment(elev)
}

/// Numerical derivative of conveyance with respect to WSEL (for unsteady friction linearization).
pub fn conveyance_derivative_at_elevation(
    table: &GeometryTable,
    xs: Option<&CrossSection>,
    elev: f64,
    ineffective_override: Option<&IneffectiveFlowAreas>,
    guide_banks: Option<&crate::geometry::GuideBanks>,
    dy: f64,
) -> f64 {
    let k_plus =
        geometry_row_at_elevation(table, xs, elev + dy, ineffective_override, guide_banks).conveyance;
    let k_minus =
        geometry_row_at_elevation(table, xs, elev - dy, ineffective_override, guide_banks).conveyance;
    (k_plus - k_minus) / (2.0 * dy)
}

/// Specific force SF = beta * Q^2 / (g * A_m) + A_t * y_bar (HEC-RAS Ch. 4 definition,
/// using active flow area A_m and total submerged area moment A_t * y_bar including ineffective storage).
pub fn specific_force_at_elevation(
    table: &GeometryTable,
    xs: Option<&CrossSection>,
    elev: f64,
    q: f64,
    ineffective_override: Option<&IneffectiveFlowAreas>,
    guide_banks: Option<&crate::geometry::GuideBanks>,
) -> f64 {
    let (row, area_moment) = if let Some(xs) = xs {
        let (row, zones) =
            exact_properties_and_zones(table, xs, elev, ineffective_override, guide_banks);
        (row, zones.area_moment)
    } else {
        (table.interpolate(elev), table.calculate_area_moment(elev))
    };
    let flow_area = flow_area_for_row(&row);
    if flow_area < 1e-6 {
        return f64::INFINITY;
    }
    (row.beta * q * q) / (G_METRIC * flow_area) + area_moment
}

impl CrossSection {
    /// Minimum of the left and right main-channel bank elevations (in the section's own units),
    /// matching HEC-RAS's `min(z_LB, z_RB)` used to seed the parabolic critical-depth search.
    pub fn min_bank_elevation(&self) -> Option<f64> {
        let n_pts = self.x.len().min(self.y.len());
        if n_pts < 2 {
            return None;
        }
        if let Some(ref overbank_flags) = self.is_overbank {
            if overbank_flags.len() == n_pts {
                let first_false = overbank_flags.iter().position(|&flag| !flag);
                let last_false = overbank_flags.iter().rposition(|&flag| !flag);
                if let (Some(l_idx), Some(r_idx)) = (first_false, last_false) {
                    return Some(self.y[l_idx].min(self.y[r_idx]));
                }
            }
        }
        None
    }

    /// Maximum of the left and right main-channel bank elevations (in the section's own units),
    /// matching HEC-RAS's `max(z_LB, z_RB)` used to define the CRIT_SEC lower channel zone.
    pub fn max_bank_elevation(&self) -> Option<f64> {
        let n_pts = self.x.len().min(self.y.len());
        if n_pts < 2 {
            return None;
        }
        if let Some(ref overbank_flags) = self.is_overbank {
            if overbank_flags.len() == n_pts {
                let first_false = overbank_flags.iter().position(|&flag| !flag);
                let last_false = overbank_flags.iter().rposition(|&flag| !flag);
                if let (Some(l_idx), Some(r_idx)) = (first_false, last_false) {
                    return Some(self.y[l_idx].max(self.y[r_idx]));
                }
            }
        }
        None
    }

    /// Lowest ground elevation between the left and right channel bank stations, if defined.
    pub fn channel_min_elevation(&self) -> Option<f64> {
        let n_pts = self.x.len().min(self.y.len());
        if n_pts < 2 {
            return None;
        }
        if let Some(ref overbank_flags) = self.is_overbank {
            if overbank_flags.len() == n_pts {
                let first_false = overbank_flags.iter().position(|&flag| !flag);
                let last_false = overbank_flags.iter().rposition(|&flag| !flag);
                if let (Some(l_idx), Some(r_idx)) = (first_false, last_false) {
                    return self.y[l_idx..=r_idx]
                        .iter()
                        .copied()
                        .reduce(f64::min);
                }
            }
        }
        None
    }

    /// Linearly interpolates the ground elevation at lateral station `x`.
    pub fn ground_elevation_at(&self, target_x: f64) -> Option<f64> {
        let n = self.x.len();
        if n < 2 {
            return None;
        }
        if target_x <= self.x[0] {
            return Some(self.y[0]);
        }
        if target_x >= self.x[n - 1] {
            return Some(self.y[n - 1]);
        }
        for i in 0..n - 1 {
            let x1 = self.x[i];
            let x2 = self.x[i + 1];
            if target_x >= x1 && target_x <= x2 {
                if (x2 - x1).abs() < 1e-9 {
                    return Some(self.y[i]);
                }
                let t = (target_x - x1) / (x2 - x1);
                return Some(self.y[i] + t * (self.y[i + 1] - self.y[i]));
            }
        }
        None
    }

    /// Generates the full lookup table for this cross-section.
    pub fn generate_lookup_table(&self, num_uniform_slices: usize) -> GeometryTable {
        self.generate_lookup_table_with_levees(num_uniform_slices, None, None)
    }

    /// Properties above the survey, where the section goes on between vertical walls.
    fn rows_above(
        &self,
        elevations: &[f64],
        levee_left: Option<(f64, Option<f64>)>,
        levee_right: Option<(f64, Option<f64>)>,
    ) -> Vec<GeometryRow> {
        let (Some(&bed), Some(&top)) = (elevations.first(), elevations.last()) else {
            return Vec::new();
        };
        let depth = (top - bed).max(1.0);
        HEIGHTS_ABOVE
            .iter()
            .map(|h| {
                self.compute_properties_at_elevation_with_levees(top + h * depth, levee_left, levee_right)
            })
            .collect()
    }

    /// Generates the full lookup table for this cross-section including levee parameters.
    pub fn generate_lookup_table_with_levees(
        &self,
        num_uniform_slices: usize,
        levee_left: Option<(f64, Option<f64>)>,
        levee_right: Option<(f64, Option<f64>)>,
    ) -> GeometryTable {
        let metric_xs = self.to_metric();
        let mut elevs = metric_xs.get_slicing_elevations(num_uniform_slices);
        // A row on each side of every jump, so that no row in between mixes the two.
        let (bed, top) = (elevs.first().copied(), elevs.last().copied());
        for z in metric_xs.jump_elevations(levee_left, levee_right) {
            if bed.is_some_and(|bed| z > bed) && top.is_some_and(|top| z < top - JUMP_WIDTH) {
                if bed.is_some_and(|bed| z > bed + JUMP_WIDTH) {
                    elevs.push(z - JUMP_WIDTH);
                }
                elevs.extend([z, z + JUMP_WIDTH]);
            }
        }
        elevs.sort_by(f64::total_cmp);
        elevs.dedup_by(|b, a| (*b - *a).abs() < 0.5 * JUMP_WIDTH);

        let mut rows = Vec::new();
        for &el in &elevs {
            rows.push(metric_xs.compute_properties_at_elevation_with_levees(el, levee_left, levee_right));
        }

        let above = metric_xs.rows_above(&elevs, levee_left, levee_right);
        let bank_min = metric_xs.min_bank_elevation();
        GeometryTable { rows, above, levee_left, levee_right, bank_min }
    }

    pub fn compute_properties_at_elevation_with_levees(
        &self,
        elev: f64,
        levee_left: Option<(f64, Option<f64>)>,
        levee_right: Option<(f64, Option<f64>)>,
    ) -> GeometryRow {
        self.compute_properties_at_elevation_with_modifiers(
            elev,
            None,
            self.blocked_obstructions.as_deref(),
            None,
            levee_left,
            levee_right,
        )
    }
}

impl GeometryRow {
    /// Straight-line properties between this row and `upper` at `elev`.
    fn towards(&self, upper: &GeometryRow, elev: f64) -> GeometryRow {
        let dy = upper.elevation - self.elevation;
        if dy.abs() < 1e-9 {
            return *self;
        }
        let t = (elev - self.elevation) / dy;
        let mix = |a: f64, b: f64| a + t * (b - a);
        GeometryRow {
            elevation: elev,
            area: mix(self.area, upper.area),
            perimeter: mix(self.perimeter, upper.perimeter),
            top_width: mix(self.top_width, upper.top_width),
            conveyance: mix(self.conveyance, upper.conveyance),
            channel_area: mix(self.channel_area, upper.channel_area),
            active_area: mix(self.active_area, upper.active_area),
            active_channel_area: mix(self.active_channel_area, upper.active_channel_area),
            alpha: mix(self.alpha, upper.alpha),
            beta: mix(self.beta, upper.beta),
            conveyance_left: mix(self.conveyance_left, upper.conveyance_left),
            conveyance_right: mix(self.conveyance_right, upper.conveyance_right),
        }
    }
}

impl GeometryTable {
    /// Linearly interpolates hydraulic properties at a given elevation.
    /// Input elevation must be in Metric. Returns Metric properties.
    pub fn interpolate(&self, elev: f64) -> GeometryRow {
        let n_rows = self.rows.len();
        if n_rows == 0 {
            return GeometryRow {
                elevation: elev,
                area: 0.0,
                perimeter: 0.0,
                top_width: 0.0,
                conveyance: 0.0,
                channel_area: 0.0,
                active_area: 0.0,
                active_channel_area: 0.0,
                alpha: 1.0,
                beta: 1.0,
                conveyance_left: 0.0,
                conveyance_right: 0.0,
            };
        }

        let min_elev = self.rows[0].elevation + MIN_DEPTH;
        let target_elev = elev.max(min_elev);

        // Extrapolate above the highest survey point using Manning-consistent scaling.
        // Area grows by last top_width × dy; perimeter grows by two vertical walls.
        // Conveyance K = (1/n)·A·R^(2/3) scales proportionally: K_new = K_last · (A_new/A_last) · (R_new/R_last)^(2/3).
        // Freezing K at the last value (the old behaviour) produced a discontinuity — as Q rose above
        // the survey top, the solver found a lower WSE to satisfy Q = K√S, causing the "snap" seen in
        // the longitudinal and cross-section plotters.
        if target_elev >= self.rows[n_rows - 1].elevation {
            let mut last = self.rows[n_rows - 1];
            for row in &self.above {
                if target_elev < row.elevation {
                    return last.towards(row, target_elev);
                }
                last = *row;
            }
            let dy = target_elev - last.elevation;
            let new_area      = last.area + last.top_width * dy;
            let new_perimeter = last.perimeter + 2.0 * dy; // vertical boundary-wall extension
            // Scale conveyance using Manning: K ∝ A · R^(2/3)  where R = A/P
            let new_conveyance = if last.area > 1e-9 && last.perimeter > 1e-9 {
                let last_r = last.area / last.perimeter;
                let new_r  = new_area / new_perimeter;
                let r_ratio = if last_r > 1e-9 { (new_r / last_r).powf(2.0 / 3.0) } else { 1.0 };
                last.conveyance * (new_area / last.area) * r_ratio
            } else {
                last.conveyance
            };
            let conveyance_ratio = if last.conveyance > 1e-9 {
                new_conveyance / last.conveyance
            } else {
                1.0
            };
            return GeometryRow {
                elevation: target_elev,
                area: new_area,
                perimeter: new_perimeter,
                top_width: last.top_width,
                conveyance: new_conveyance,
                channel_area: last.channel_area + last.top_width * dy,
                active_area: last.active_area + last.top_width * dy,
                active_channel_area: last.active_channel_area + last.top_width * dy,
                alpha: last.alpha,
                beta: last.beta,
                conveyance_left: last.conveyance_left * conveyance_ratio,
                conveyance_right: last.conveyance_right * conveyance_ratio,
            };
        }

        // Binary search for interval
        let mut low = 0;
        let mut high = n_rows - 1;
        while high - low > 1 {
            let mid = (low + high) / 2;
            if self.rows[mid].elevation <= target_elev {
                low = mid;
            } else {
                high = mid;
            }
        }

        let r1 = self.rows[low];
        let r2 = self.rows[high];

        r1.towards(&r2, target_elev)
    }

    /// Returns `Some((z_lo, z_hi))` when `elev` falls inside a jump-delimiter row pair inserted by
    /// `generate_lookup_table_with_levees` (`z_hi - z_lo <= 2 * JUMP_WIDTH`), or `None` otherwise.
    #[cfg(test)]
    pub(crate) fn jump_interval_at(&self, elev: f64) -> Option<(f64, f64)> {
        let n_rows = self.rows.len();
        if n_rows < 2 {
            return None;
        }
        let min_elev = self.rows[0].elevation + MIN_DEPTH;
        let target_elev = elev.max(min_elev);
        if target_elev >= self.rows[n_rows - 1].elevation {
            return None;
        }
        let mut low = 0;
        let mut high = n_rows - 1;
        while high - low > 1 {
            let mid = (low + high) / 2;
            if self.rows[mid].elevation <= target_elev {
                low = mid;
            } else {
                high = mid;
            }
        }
        let z_lo = self.rows[low].elevation;
        let z_hi = self.rows[high].elevation;
        if z_hi - z_lo <= 2.0 * JUMP_WIDTH {
            Some((z_lo, z_hi))
        } else {
            None
        }
    }

    /// First moment of submerged area about the water surface: ∫ A(y) dy from bed to elev.
    pub fn calculate_area_moment(&self, elev: f64) -> f64 {
        let n_rows = self.rows.len();
        if n_rows == 0 || elev <= self.rows[0].elevation {
            return 0.0;
        }

        let mut moment = 0.0;
        let limit = elev.min(self.rows[n_rows - 1].elevation);

        for i in 0..n_rows - 1 {
            let y1 = self.rows[i].elevation;
            let y2 = self.rows[i + 1].elevation;

            if limit <= y1 {
                break;
            }

            let h = if limit >= y2 {
                y2 - y1
            } else {
                limit - y1
            };

            let a1 = self.rows[i].area;
            let a2 = if limit >= y2 {
                self.rows[i + 1].area
            } else {
                let t = h / (y2 - y1);
                a1 + t * (self.rows[i + 1].area - a1)
            };

            moment += 0.5 * (a1 + a2) * h;
        }

        if elev > self.rows[n_rows - 1].elevation {
            let last = self.rows[n_rows - 1];
            let h = elev - last.elevation;
            moment += last.area * h + 0.5 * last.top_width * h * h;
        }

        moment
    }
}

/// Interpolates a new GeometryTable between table1 (at bed z1) and table2 (at bed z2) at interpolation factor t (0.0 to 1.0).
pub fn interpolate_geometry_table(
    table1: &GeometryTable,
    z1: f64,
    table2: &GeometryTable,
    z2: f64,
    t: f64,
    num_slices: usize,
) -> (GeometryTable, f64) {
    let z_interp = (1.0 - t) * z1 + t * z2;

    // Find maximum depth of both sections
    let max_d1 = table1.rows.last().map(|r| r.elevation - z1).unwrap_or(10.0);
    let max_d2 = table2.rows.last().map(|r| r.elevation - z2).unwrap_or(10.0);
    let max_d = max_d1.max(max_d2);

    let row_at = |depth: f64| {
        let row1 = table1.interpolate(z1 + depth);
        let row2 = table2.interpolate(z2 + depth);
        let mix = |v: fn(&GeometryRow) -> f64| (1.0 - t) * v(&row1) + t * v(&row2);
        GeometryRow {
            elevation: z_interp + depth,
            area: mix(|r| r.area),
            perimeter: mix(|r| r.perimeter),
            top_width: mix(|r| r.top_width),
            conveyance: mix(|r| r.conveyance),
            channel_area: mix(|r| r.channel_area),
            active_area: mix(|r| r.active_area),
            active_channel_area: mix(|r| r.active_channel_area),
            alpha: mix(|r| r.alpha),
            beta: mix(|r| r.beta),
            conveyance_left: mix(|r| r.conveyance_left),
            conveyance_right: mix(|r| r.conveyance_right),
        }
    };
    let step = max_d / (num_slices.max(2) - 1) as f64;
    let mut depths = vec![0.0];
    let mut shallow = 0.5 * step;
    while shallow > 2.0 * MIN_DEPTH {
        depths.push(shallow);
        shallow *= 0.5;
    }
    depths[1..].reverse();
    depths.extend((1..num_slices.max(2)).map(|i| i as f64 * step));
    let rows = depths.into_iter().map(row_at).collect();
    let above = HEIGHTS_ABOVE.iter().map(|h| row_at(max_d + h * max_d.max(1.0))).collect();
    let bank_min = match (table1.bank_min, table2.bank_min) {
        (Some(b1), Some(b2)) => Some((1.0 - t) * b1 + t * b2),
        _ => None,
    };

    (GeometryTable { rows, above, levee_left: None, levee_right: None, bank_min }, z_interp)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two halves of a channel with n of 0.02 and 0.05, and sides of the given slope.
    fn two_roughness_channel(side: f64) -> CrossSection {
        let bank = 20.0 + 4.0 * side;
        CrossSection {
            station: 0.0,
            x: vec![0.0, 4.0 * side, 4.0 * side + 10.0, bank, bank + 4.0 * side],
            y: vec![4.0, 0.0, 0.0, 0.0, 4.0],
            n_stations: vec![0.0, 4.0 * side + 10.0],
            n_values: vec![0.02, 0.05],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![false; 5]),
            ..Default::default()
        }
    }

    #[test]
    fn channel_divides_at_roughness_change_only_with_flat_sides() {
        for (side, divided) in [(6.0, true), (0.5, false)] {
            let xs = two_roughness_channel(side);
            let k = xs.compute_properties_at_elevation(2.0).conveyance;
            let (a, p) = (10.0 * 2.0 + 2.0 * side, 10.0 + 2.0f64.hypot(2.0 * side));
            let part = |n: f64| a * (a / p).powf(2.0 / 3.0) / n;
            let n = ((0.02f64.powf(1.5) + 0.05f64.powf(1.5)) / 2.0).powf(2.0 / 3.0);
            let expected = if divided { part(0.02) + part(0.05) } else { 2.0 * part(n) };
            assert!((k / expected - 1.0).abs() < 1e-6, "side {side}: {k} instead of {expected}");
        }
    }

    #[test]
    fn table_is_exact_just_above_a_flat_floodplain() {
        let xs = CrossSection {
            x: vec![0.0, 0.0, 100.0, 100.0, 110.0, 110.0],
            y: vec![5.0, 2.0, 2.0, 0.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            ..Default::default()
        };
        let table = xs.generate_lookup_table(10);
        assert!((table.interpolate(1.999).top_width - 10.0).abs() < 1e-6);
        assert!((table.interpolate(2.001).top_width - 110.0).abs() < 1e-6);
    }

    #[test]
    fn test_geometry_table_interpolation() {
        // Table 1: Rectangular channel 10m wide, bed z1 = 1.0m
        let xs1 = CrossSection {
            station: 1000.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![6.0, 1.0, 1.0, 6.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            blocked_obstructions: None,
        ineffective_flow_areas: None,
        guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
        };
        let table1 = xs1.generate_lookup_table(10);

        // Table 2: Rectangular channel 20m wide, bed z2 = 0.0m
        let xs2 = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 20.0, 20.0],
            y: vec![5.0, 0.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            blocked_obstructions: None,
        ineffective_flow_areas: None,
        guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
        };
        let table2 = xs2.generate_lookup_table(10);

        // Interpolate at t = 0.5 (midpoint)
        let (table_interp, z_interp) = interpolate_geometry_table(&table1, 1.0, &table2, 0.0, 0.5, 50);

        // Bed elevation should be 0.5m
        assert_eq!(z_interp, 0.5);

        // Query at depth 1.0m (absolute elevation z_interp + 1.0 = 1.5m)
        // Expected width = 15m. Expected area = 15.0 m2. Expected perimeter = 15 + 1 + 1 = 17m.
        let row = table_interp.interpolate(1.5);
        assert!((row.area - 15.0).abs() < 1e-2, "Area was {}", row.area);
        assert!((row.perimeter - 17.0).abs() < 1e-2, "Perimeter was {}", row.perimeter);
        assert!((row.top_width - 15.0).abs() < 1e-2, "Top width was {}", row.top_width);
    }

    #[test]
    fn test_rectangular_channel() {
        // A rectangular channel, 10 meters wide, bottom elevation 0.0.
        // Left wall at X=0, bottom from X=0 to X=10, right wall at X=10.
        let xs = CrossSection {
            station: 100.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![5.0, 0.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            blocked_obstructions: None,
        ineffective_flow_areas: None,
        guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
        };

        // Generating a table
        let table = xs.generate_lookup_table(10);
        
        // At y = 2.0, area should be 20.0, perimeter should be 10 + 2 + 2 = 14.0, top width = 10.0
        let row = table.interpolate(2.0);
        assert!((row.area - 20.0).abs() < 1e-3, "Area was {}", row.area);
        assert!((row.perimeter - 14.0).abs() < 1e-3, "Perimeter was {}", row.perimeter);
        assert!((row.top_width - 10.0).abs() < 1e-3, "Top width was {}", row.top_width);
    }

    #[test]
    fn test_ineffective_from_side_falls_back_to_legacy() {
        let upstream = IneffectiveFlowAreas::from_side(
            None,
            Some(2.5),
            None,
            None,
            Some(30.0),
            Some(3.0),
            None,
            None,
        )
        .unwrap();
        assert_eq!(upstream.left_blocks.len(), 1);
        assert_eq!(upstream.left_blocks[0].station, 30.0);
        assert_eq!(upstream.left_blocks[0].elevation, 2.5);

        let downstream = IneffectiveFlowAreas::from_side(
            None,
            None,
            None,
            Some(4.0),
            Some(30.0),
            Some(3.0),
            Some(40.0),
            Some(3.5),
        )
        .unwrap();
        assert_eq!(downstream.right_blocks[0].elevation, 4.0);
        assert_eq!(downstream.right_blocks[0].station, 40.0);
    }

    #[test]
    fn test_multi_block_ineffective_left_overbank() {
        let xs = CrossSection {
            station: 100.0,
            x: vec![0.0, 0.0, 10.0, 10.0, 20.0, 20.0, 30.0, 30.0, 40.0, 40.0],
            y: vec![5.0, 0.0, 0.0, 5.0, 0.0, 5.0, 0.0, 5.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![
                false, false, false, false, true, true, true, true, true, true,
            ]),
            blocked_obstructions: None,
        ineffective_flow_areas: None,
        guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
        };
        // Single block inactive at WSEL 2.5 (activation 2.0); multi blocks left of 20 and 30.
        let single = IneffectiveFlowAreas::from_block_pairs(&[30.0], &[2.0], &[], &[]).unwrap();
        let multi =
            IneffectiveFlowAreas::from_block_pairs(&[20.0, 30.0], &[3.0, 3.5], &[], &[]).unwrap();

        let row_single = xs.compute_properties_at_elevation_with_ineffective(2.5, Some(&single));
        let row_multi = xs.compute_properties_at_elevation_with_ineffective(2.5, Some(&multi));
        assert!(
            row_multi.active_area < row_single.active_area,
            "extra ineffective block should reduce conveyance at WSEL 2.5"
        );

        let row_multi_high = xs.compute_properties_at_elevation_with_ineffective(3.6, Some(&multi));
        let row_single_high = xs.compute_properties_at_elevation_with_ineffective(3.6, Some(&single));
        assert!(
            row_multi_high.active_area >= row_single_high.active_area,
            "higher WSEL should activate additional overbank conveyance"
        );
    }

    #[test]
    fn row_at_elevation_uses_cross_section_ineffective_without_override() {
        let xs = CrossSection {
            station: 100.0,
            x: vec![0.0, 0.0, 10.0, 10.0, 30.0, 30.0, 40.0, 40.0],
            y: vec![5.0, 0.0, 0.0, 5.0, 0.0, 5.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![false, false, false, false, true, true, true, true]),
            blocked_obstructions: None,
            ineffective_flow_areas: Some(
                IneffectiveFlowAreas::from_block_pairs(&[30.0], &[3.0], &[], &[]).unwrap(),
            ),
            guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
        };
        let table = xs.generate_lookup_table(50);
        let row = super::row_at_elevation(&table, &xs, 2.0, None, None);
        let plain = xs.compute_properties_at_elevation(2.0);
        assert!((row.area - plain.area).abs() < 1e-3);
        assert!(row.active_area < row.area);
        assert!(row.conveyance < plain.conveyance);
    }

    #[test]
    fn area_moment_and_specific_force_use_ineffective_storage() {
        let xs = CrossSection {
            station: 100.0,
            x: vec![0.0, 0.0, 10.0, 10.0, 30.0, 30.0, 40.0, 40.0],
            y: vec![5.0, 0.0, 0.0, 5.0, 0.0, 5.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![false, false, false, false, true, true, true, true]),
            blocked_obstructions: None,
            ineffective_flow_areas: Some(
                IneffectiveFlowAreas::from_block_pairs(&[30.0], &[3.0], &[], &[]).unwrap(),
            ),
            guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
        };
        let table = xs.generate_lookup_table(50);
        let wsel = 2.0;
        let q = 25.0;
        let static_moment = table.calculate_area_moment(wsel);
        let dynamic_moment =
            super::area_moment_at_elevation(&table, Some(&xs), wsel, None, None);
        assert!(
            (dynamic_moment - static_moment).abs() < 1e-2,
            "ineffective storage should match total area moment at low stage"
        );
        let mut xs_plain = xs.clone();
        xs_plain.ineffective_flow_areas = None;
        let plain_force =
            super::specific_force_at_elevation(&table, Some(&xs_plain), wsel, q, None, None);
        let ineff_force =
            super::specific_force_at_elevation(&table, Some(&xs), wsel, q, None, None);
        assert!(
            ineff_force > plain_force,
            "smaller flow area should raise specific force at fixed Q"
        );
    }

    #[test]
    fn conveyance_derivative_reflects_ineffective_clipping() {
        let xs = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 10.0, 10.0, 30.0, 30.0, 40.0, 40.0],
            y: vec![5.0, 0.0, 0.0, 5.0, 0.0, 5.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![false, false, false, false, true, true, true, true]),
            blocked_obstructions: None,
            ineffective_flow_areas: Some(
                IneffectiveFlowAreas::from_block_pairs(&[30.0], &[3.0], &[], &[]).unwrap(),
            ),
            guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
        };
        let table = xs.generate_lookup_table(50);
        let wsel = 2.0;
        let static_dk = {
            let dy = 0.01;
            let k_plus = table.interpolate(wsel + dy).conveyance;
            let k_minus = table.interpolate(wsel - dy).conveyance;
            (k_plus - k_minus) / (2.0 * dy)
        };
        let dynamic_dk =
            super::conveyance_derivative_at_elevation(&table, Some(&xs), wsel, None, None, 0.01);
        assert!(
            dynamic_dk.abs() < static_dk.abs(),
            "ineffective clipping should reduce conveyance sensitivity below activation"
        );
    }

    #[test]
    fn ineffective_merge_or_combines_blocks_for_any_match() {
        let a = IneffectiveFlowAreas::from_block_pairs(&[20.0], &[3.0], &[], &[]).unwrap();
        let b = IneffectiveFlowAreas::from_block_pairs(&[30.0], &[3.5], &[], &[]).unwrap();
        let merged = a.merge_or(&b);
        let xs = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 10.0, 10.0, 20.0, 20.0, 30.0, 30.0, 40.0, 40.0],
            y: vec![5.0, 0.0, 0.0, 5.0, 0.0, 5.0, 0.0, 5.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![
                false, false, false, false, true, true, true, true, true, true,
            ]),
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
        };
        let row_a = xs.compute_properties_at_elevation_with_ineffective(2.5, Some(&a));
        let row_merged = xs.compute_properties_at_elevation_with_ineffective(2.5, Some(&merged));
        assert!(row_merged.active_area <= row_a.active_area);
    }

    #[test]
    fn test_ineffective_flow_blocks_left_overbank_until_activation() {
        // Channel 0–10 m, left overbank 10–30 m (all at elev 0), right overbank 30–40 m.
        let xs = CrossSection {
            station: 100.0,
            x: vec![0.0, 0.0, 10.0, 10.0, 30.0, 30.0, 40.0, 40.0],
            y: vec![5.0, 0.0, 0.0, 5.0, 0.0, 5.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![false, false, false, false, true, true, true, true]),
            blocked_obstructions: None,
        ineffective_flow_areas: None,
        guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
        };
        let ineffective =
            IneffectiveFlowAreas::from_block_pairs(&[30.0], &[3.0], &[], &[]).unwrap();

        let row_low = xs.compute_properties_at_elevation_with_ineffective(2.0, Some(&ineffective));
        let row_full_low = xs.compute_properties_at_elevation(2.0);
        assert!(row_low.active_area < row_full_low.area);
        assert!((row_low.area - row_full_low.area).abs() < 1e-3);

        let row_high = xs.compute_properties_at_elevation_with_ineffective(3.5, Some(&ineffective));
        let row_full_high = xs.compute_properties_at_elevation(3.5);
        assert!((row_high.active_area - row_full_high.area).abs() < 1e-2);
    }

    #[test]
    fn test_blocked_obstruction_reduces_flow_area_below_crest() {
        let base = CrossSection {
            station: 100.0,
            x: vec![0.0, 0.0, 10.0, 10.0, 20.0, 20.0],
            y: vec![5.0, 0.0, 0.0, 5.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            blocked_obstructions: None,
        ineffective_flow_areas: None,
        guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
        };
        let blocked = CrossSection {
            blocked_obstructions: Some(vec![BlockedObstruction {
                stations: vec![12.0, 18.0],
                elevations: vec![2.0, 2.0],
            }]),
            ..base.clone()
        };
        let row_open = base.compute_properties_at_elevation(2.5);
        let row_blocked = blocked.compute_properties_at_elevation(2.5);
        assert!(row_blocked.area < row_open.area);
        assert!(row_blocked.active_area < row_open.active_area);
        assert!(
            (row_open.area - row_blocked.area - 1.0).abs() < 1e-3,
            "obstruction 12–18 m @ elev 2.0 rises above the sloping bed only from x=16 to 18 (1.0 m²), removed {}",
            row_open.area - row_blocked.area
        );
    }

    #[test]
    fn blocked_obstruction_leaves_neighbouring_bed_unchanged() {
        let block = |a: f64, b: f64, top: f64| BlockedObstruction {
            stations: vec![a, b],
            elevations: vec![top, top],
        };
        let area = |blocks: Vec<BlockedObstruction>| {
            CrossSection {
                station: 0.0,
                x: vec![0.0, 0.0, 30.0, 30.0],
                y: vec![8.0, 0.0, 0.0, 8.0],
                n_stations: vec![0.0],
                n_values: vec![0.03],
                unit_system: UnitSystem::Metric,
                is_overbank: None,
                coeff_contraction: None,
                coeff_expansion: None,
                blocked_obstructions: Some(blocks),
                ineffective_flow_areas: None,
                guide_banks: None,
            }
            .compute_properties_at_elevation(2.5)
            .area
        };
        // Overtopped block mid-channel: 30×2.5 − 10×2.
        let mid = area(vec![block(10.0, 20.0, 2.0)]);
        assert!((mid - 55.0).abs() < 1e-3, "mid-channel block area {mid}");
        // Fill on both sides above the water: only the 10 m opening conveys.
        let sides = area(vec![block(0.0, 10.0, 5.0), block(20.0, 30.0, 5.0)]);
        assert!((sides - 25.0).abs() < 1e-3, "side fill area {sides}");
    }

    #[test]
    fn test_blocked_obstruction_overtopping_restores_area() {
        let xs = CrossSection {
            station: 100.0,
            x: vec![0.0, 0.0, 10.0, 10.0, 20.0, 20.0],
            y: vec![5.0, 0.0, 0.0, 5.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            blocked_obstructions: Some(vec![BlockedObstruction {
                stations: vec![12.0, 18.0],
                elevations: vec![2.0, 2.0],
            }]),
            ineffective_flow_areas: None,
        guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
        };
        let row_low = xs.compute_properties_at_elevation(2.5);
        let row_high = xs.compute_properties_at_elevation(3.5);
        assert!(row_high.area > row_low.area);
        assert!(row_high.active_area > row_low.active_area);
    }

    #[test]
    fn geometry_modifier_semantics_blocked_vs_ineffective() {
        // Right overbank 30–40 m. At WSEL 2.5, compare plain / ineffective / blocked.
        let base = CrossSection {
            station: 100.0,
            x: vec![0.0, 0.0, 10.0, 10.0, 30.0, 30.0, 40.0, 40.0],
            y: vec![5.0, 0.0, 0.0, 5.0, 0.0, 5.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![false, false, false, false, true, true, true, true]),
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
        };
        let blocked = CrossSection {
            blocked_obstructions: Some(vec![BlockedObstruction {
                stations: vec![30.0, 40.0],
                elevations: vec![3.0, 3.0],
            }]),
            ..base.clone()
        };
        let ineffective =
            IneffectiveFlowAreas::from_block_pairs(&[], &[], &[30.0], &[3.0]).unwrap();
        let wsel = 2.5;
        let row_plain = base.compute_properties_at_elevation(wsel);
        let row_ineff = base.compute_properties_at_elevation_with_ineffective(wsel, Some(&ineffective));
        let row_blocked = blocked.compute_properties_at_elevation(wsel);

        // Plain: no clipping.
        assert!((row_plain.area - row_plain.active_area).abs() < 1e-3);

        // Ineffective: ponds storage, clips conveyance only.
        assert!((row_ineff.area - row_plain.area).abs() < 1e-2, "ineffective retains storage");
        assert!(row_ineff.active_area < row_ineff.area);
        assert!(row_ineff.conveyance < row_plain.conveyance);

        // Blocked: removes both storage and conveyance below crest.
        assert!(row_blocked.area < row_plain.area);
        assert!(row_blocked.active_area < row_plain.active_area);
        assert!((row_blocked.area - row_blocked.active_area).abs() < 1e-2);
        assert!(
            row_blocked.area < row_ineff.area,
            "blocked should remove more storage than ineffective ponding"
        );

        // Bridge ineffective resolves to the same `IneffectiveFlowAreas` model.
        let bridge_equiv = IneffectiveFlowAreas::from_block_pairs(&[], &[], &[30.0], &[3.0]).unwrap();
        let row_bridge = base.compute_properties_at_elevation_with_ineffective(wsel, Some(&bridge_equiv));
        assert!((row_bridge.area - row_ineff.area).abs() < 1e-6);
        assert!((row_bridge.active_area - row_ineff.active_area).abs() < 1e-6);
    }

    #[test]
    fn guide_banks_reduce_active_area_outside_guided_channel() {
        use crate::geometry::{GuideBankToe, GuideBanks};
        let xs = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 20.0, 20.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
        };
        let guide_banks = GuideBanks {
            left_toe: Some(GuideBankToe {
                station: 5.0,
                elevation: 0.0,
            }),
            right_toe: Some(GuideBankToe {
                station: 15.0,
                elevation: 0.0,
            }),
            ..Default::default()
        };
        let plain = xs.compute_properties_at_elevation(3.0);
        let guided = xs
            .to_metric()
            .compute_properties_at_elevation_with_modifiers(3.0, None, None, Some(&guide_banks), None, None);
        assert!((plain.area - 60.0).abs() < 0.1);
        assert!((guided.active_area - 30.0).abs() < 0.1);
        assert!(guided.active_area < plain.area);
    }

    #[test]
    fn test_trapezoidal_channel_us_units() {
        // Trapezoidal channel in US Customary units:
        // Bottom width = 20 ft, side slopes 2:1 (H:V)
        // Bottom elevation = 10 ft.
        // At WSEL = 15 ft (depth = 5 ft):
        // Area = (20 + 2 * side_slope * depth) * depth / 2 ? No, standard formula: Area = (W + side_slope * depth) * depth
        // Area = (20 + 2 * 5) * 5 = 150 ft^2.
        // In metric:
        // Bottom width = 20 * 0.3048 = 6.096 m
        // Depth = 5 * 0.3048 = 1.524 m
        // side slope = 2.0 (so width increases by 2 * 1.524 on each side, or top width = 6.096 + 2 * 2 * 1.524 = 12.192 m)
        // Area = (6.096 + 2.0 * 1.524) * 1.524 = 13.9354 m^2.
        // 150 ft^2 in m^2 = 150 * 0.3048^2 = 13.9354 m^2 (matches!).
        let xs = CrossSection {
            station: 50.0,
            x: vec![0.0, 20.0, 40.0, 60.0], // 10 ft wall down, bottom, wall up (representing 2:1 slope)
            y: vec![20.0, 10.0, 10.0, 20.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            blocked_obstructions: None,
        ineffective_flow_areas: None,
        guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
        };

        let table = xs.generate_lookup_table(50);
        
        // Query at WSEL = 15 ft (which is 15 * FT_TO_M = 4.572 m)
        let row = table.interpolate(15.0 * FT_TO_M);
        
        let expected_area_m2 = 150.0 * FT_TO_M * FT_TO_M;
        let expected_perimeter_m = (20.0 + 2.0 * (5.0f64.powi(2) + 10.0f64.powi(2)).sqrt()) * FT_TO_M;
        let expected_top_width_m = 40.0 * FT_TO_M; // at y=15, width is 20 + 2 * 2 * 5 = 40 ft.
        
        assert!((row.area - expected_area_m2).abs() < 5e-3, "Area: expected {}, got {}", expected_area_m2, row.area);
        assert!((row.perimeter - expected_perimeter_m).abs() < 1e-4, "Perimeter: expected {}, got {}", expected_perimeter_m, row.perimeter);
        assert!((row.top_width - expected_top_width_m).abs() < 1e-4, "Top width: expected {}, got {}", expected_top_width_m, row.top_width);
    }

    #[test]
    fn ineffective_area_inside_a_section_covers_only_its_own_width() {
        let channel = |areas: &str| -> CrossSection {
            serde_json::from_str(&format!(
                r#"{{"station":0,"x":[0,0,100,100],"y":[10,0,0,10],"n_stations":[0],"n_values":[0.03],"unit_system":"Metric","ineffective_flow_areas":{areas}}}"#
            ))
            .unwrap()
        };
        let row = |xs: &CrossSection, z: f64| {
            xs.compute_properties_at_elevation_with_ineffective(z, xs.ineffective_flow_areas.as_ref())
        };
        let inside = channel(r#"{"left_blocks":[{"start":30,"station":50,"elevation":4}],"right_blocks":[]}"#);
        assert!((row(&inside, 3.0).area - 300.0).abs() < 1e-6);
        assert!((row(&inside, 3.0).active_area - 240.0).abs() < 1e-6);
        assert!((row(&inside, 5.0).active_area - 500.0).abs() < 1e-6);
        let permanent = channel(r#"{"left_blocks":[{"start":30,"station":50,"elevation":4,"permanent":true}],"right_blocks":[]}"#);
        assert!((row(&permanent, 5.0).active_area - 420.0).abs() < 1e-6);
        // Other units keep the same share of the section.
        let areas = inside.ineffective_flow_areas.as_ref().unwrap();
        let feet = areas.convert_units(UnitSystem::Metric, UnitSystem::USCustomary);
        assert!((feet.left_blocks[0].start.unwrap() - 30.0 / FT_TO_M).abs() < 1e-9);
    }

    #[test]
    fn permanent_ineffective_water_never_flows() {
        let mut xs = CrossSection {
            x: vec![0.0, 0.0, 10.0, 10.0, 30.0, 30.0],
            y: vec![10.0, 2.0, 2.0, 0.0, 0.0, 10.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            ..Default::default()
        };
        // The block edge lies inside the second ground segment.
        let areas = |permanent| IneffectiveFlowAreas {
            left_blocks: vec![IneffectiveBlock { station: 20.0, elevation: 5.0, start: None, permanent }],
            right_blocks: vec![],
        };
        let row = |xs: &CrossSection, z: f64| {
            xs.compute_properties_at_elevation_with_ineffective(z, xs.ineffective_flow_areas.as_ref())
        };
        for permanent in [false, true] {
            xs.ineffective_flow_areas = Some(areas(permanent));
            assert!((row(&xs, 4.0).active_area - 40.0).abs() < 1e-9);
            assert!((row(&xs, 4.0).area - 100.0).abs() < 1e-9);
        }
        // Above the block: 10 x 6 m on the right, plus the top metre over 20 m on the left.
        let permanent = row(&xs, 6.0);
        assert!((permanent.active_area - 80.0).abs() < 1e-9);
        xs.ineffective_flow_areas = Some(areas(false));
        let normal = row(&xs, 6.0);
        assert!((normal.active_area - 160.0).abs() < 1e-9);
        assert!(permanent.conveyance < normal.conveyance);
    }

    #[test]
    fn survey_edge_walls_increase_perimeter_above_berm() {
        let xs = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![8.0, 0.0, 0.0, 8.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
        };
        let table = xs.generate_lookup_table(30);
        let below = table.interpolate(3.0);
        let above = table.interpolate(9.0);
        assert!(above.perimeter > below.perimeter + 1.5);
        assert!((above.top_width - below.top_width).abs() < 1e-3);
    }

    #[test]
    fn survey_edge_walls_subdivided_assign_to_channel_and_overbanks() {
        let xs = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 10.0, 10.0, 30.0, 30.0, 40.0, 40.0],
            y: vec![8.0, 0.0, 0.0, 8.0, 0.0, 8.0, 0.0, 8.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![
                false, false, false, false, true, true, true, true,
            ]),
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
        };
        let table = xs.generate_lookup_table(40);
        let below = table.interpolate(3.0);
        let above = table.interpolate(9.0);
        assert!(above.perimeter > below.perimeter);
        assert!(above.area > below.area);
    }

    #[test]
    fn geometry_table_extrapolation_scales_conveyance_above_survey() {
        let xs = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![5.0, 0.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
        };
        let table = xs.generate_lookup_table(20);
        let last = table.rows.last().expect("lookup table");
        let above = table.interpolate(last.elevation + 2.0);
        assert!(above.area > last.area);
        assert!(above.perimeter > last.perimeter + 3.5);
        assert!(
            above.conveyance > last.conveyance,
            "conveyance should grow above survey top, not freeze"
        );
    }

    #[test]
    fn geometry_table_extrapolation_handles_degenerate_last_row() {
        let table = GeometryTable {
            above: vec![],
            levee_left: None,
            levee_right: None,
            bank_min: None,
            rows: vec![GeometryRow {
                elevation: 1.0,
                area: 0.0,
                perimeter: 0.0,
                top_width: 5.0,
                conveyance: 12.0,
                channel_area: 0.0,
                active_area: 0.0,
                active_channel_area: 0.0,
                alpha: 1.0,
                beta: 1.0,
                conveyance_left: 0.0,
                conveyance_right: 0.0,
            }],
        };
        let above = table.interpolate(3.0);
        assert!((above.conveyance - 12.0).abs() < 1e-9);
        assert!((above.area - 10.0).abs() < 1e-9);
    }

    #[test]
    fn test_levee_active_flow_subtraction() {
        // A simple cross section representing a channel with overbanks:
        // Left Overbank (0.0 to 3.0), Main Channel (3.0 to 7.0), Right Overbank (7.0 to 10.0)
        // Elev: Left OB (6.0), Channel Bottom (2.0), Right OB (6.0)
        // We configure:
        // Left Levee at station 3.0, Elevation 8.0 (so WSEL <= 8.0 blocks the LOB)
        // Right Levee at station 7.0, Elevation 8.0 (so WSEL <= 8.0 blocks the ROB)
        let xs = CrossSection {
            station: 100.0,
            x: vec![0.0, 3.0, 3.0, 7.0, 7.0, 10.0],
            y: vec![6.0, 6.0, 2.0, 2.0, 6.0, 6.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![true, true, false, false, true, true]),
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
        };

        // 1. Water Level below levee (WSEL = 7.0)
        // Since WSEL (7.0) <= Levee Elev (8.0), the overbanks outside x = 3.0 and x = 7.0 must be INACTIVE.
        // Active area should only be in the channel: (7.0 - 3.0) * (7.0 - 2.0) = 4.0 * 5.0 = 20.0 m2.
        // Active top width: 4.0 m.
        let row_below = xs.compute_properties_at_elevation_with_levees(7.0, Some((3.0, Some(8.0))), Some((7.0, Some(8.0))));
        assert!((row_below.active_area - 20.0).abs() < 1e-3, "Expected active area 20.0, got {}", row_below.active_area);
        assert!((row_below.top_width - 4.0).abs() < 1e-3, "Expected active top width 4.0, got {}", row_below.top_width);

        // 2. Water Level above levee overtopping (WSEL = 9.0)
        // Since WSEL (9.0) > Levee Elev (8.0), the entire cross-section is active.
        // Channel Area: 4.0 * (9.0 - 2.0) = 28.0 m2.
        // Left Overbank Area: 3.0 * (9.0 - 6.0) = 9.0 m2.
        // Right Overbank Area: 3.0 * (9.0 - 6.0) = 9.0 m2.
        // Total Active Area: 28.0 + 9.0 + 9.0 = 46.0 m2.
        let row_above = xs.compute_properties_at_elevation_with_levees(9.0, Some((3.0, Some(8.0))), Some((7.0, Some(8.0))));
        assert!((row_above.active_area - 46.0).abs() < 1e-3, "Expected overtopped area 46.0, got {}", row_above.active_area);

        // 3. Auto-Elevation defaulting test (Levee height = None)
        // If levee height is None, it defaults to the ground elevation at the levee station.
        // Left levee station is at x = 3.0 where ground elevation y = 6.0.
        // So left levee default elevation is 6.0.
        // Right levee station is at x = 7.0 where ground elevation y = 6.0.
        // So right levee default elevation is 6.0.
        // At WSEL = 7.0, WSEL (7.0) > Default Levee Elev (6.0), so they should be overtopped and active!
        // Total Area = 4.0 * (7.0 - 2.0) [channel] + 3.0 * (7.0 - 6.0) [left ob] + 3.0 * (7.0 - 6.0) [right ob] = 20.0 + 3.0 + 3.0 = 26.0 m2.
        let row_default = xs.compute_properties_at_elevation_with_levees(7.0, Some((3.0, None)), Some((7.0, None)));
        assert!((row_default.active_area - 26.0).abs() < 1e-3, "Expected defaulted overtopped area 26.0, got {}", row_default.active_area);
    }

    #[test]
    fn peak_jump_brackets_below_peak_without_smearing() {
        // Two left-overbank sub-channels separated by an interior ridge peaking at y = 3.0 m.
        // At elev == 3.0 m the pools already touch and merge into one panel (dropping conveyance),
        // so the lookup table must insert a row at `3.0 - JUMP_WIDTH` to keep the unmerged
        // conveyance intact right up to the peak.
        let xs = CrossSection {
            station: 0.0,
            x: vec![0.0, 10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0],
            y: vec![6.0, 1.0, 3.0, 0.5, 4.0, 0.0, 0.0, 6.0],
            n_stations: vec![0.0, 40.0],
            n_values: vec![0.08, 0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![true, true, true, true, false, false, false, true]),
            ..Default::default()
        };
        let table = xs.generate_lookup_table(40);
        let z_peak = 3.0;
        let below = z_peak - 0.01;
        let exact_below = xs.compute_properties_at_elevation(below);
        let interp_below = table.interpolate(below);
        assert!(
            (interp_below.conveyance - exact_below.conveyance).abs() / exact_below.conveyance < 1e-3,
            "smeared peak jump below z_peak: interp K={} vs exact K={}",
            interp_below.conveyance,
            exact_below.conveyance
        );
        let jump = table
            .jump_interval_at(z_peak - 0.5 * JUMP_WIDTH)
            .expect("expected jump interval strictly below peak");
        assert!((jump.0 - (z_peak - JUMP_WIDTH)).abs() < 1e-9);
        assert!((jump.1 - z_peak).abs() < 1e-9);
    }

    #[test]
    fn channel_min_elevation_ignores_lower_overbank_depression() {
        // LOB depression reaches 1.0 m while main channel bed sits at 2.0 m.
        let xs = CrossSection {
            station: 0.0,
            x: vec![0.0, 10.0, 20.0, 30.0, 40.0, 50.0, 60.0],
            y: vec![6.0, 1.0, 5.0, 2.0, 2.0, 5.0, 6.0],
            n_stations: vec![0.0, 20.0, 50.0],
            n_values: vec![0.08, 0.035, 0.08],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![true, true, false, false, false, false, true]),
            ..Default::default()
        };
        assert_eq!(xs.channel_min_elevation(), Some(2.0));
    }

    #[test]
    fn shallow_trapezoid_table_stays_accurate_for_low_depths() {
        // 50 ft deep trapezoidal channel (b = 20 ft, 2H:1V, n = 0.035) with default 100 slices:
        // geometric shallow refinement keeps interpolated conveyance within 0.25% of exact
        // Manning values at shallow depths (1.425 ft and 2.845 ft).
        let xs = CrossSection {
            station: 0.0,
            x: vec![0.0, 100.0, 120.0, 220.0],
            y: vec![150.0, 100.0, 100.0, 150.0],
            n_stations: vec![0.0],
            n_values: vec![0.035],
            unit_system: UnitSystem::USCustomary,
            is_overbank: Some(vec![false, false, false, false]),
            ..Default::default()
        };
        let table = xs.generate_lookup_table(100);
        let xs_m = xs.to_metric();
        for depth_ft in [0.75, 1.425, 2.845] {
            let elev_m = (100.0 + depth_ft) * FT_TO_M;
            let exact = xs_m.compute_properties_at_elevation(elev_m);
            let interp = table.interpolate(elev_m);
            let rel_a = (interp.area - exact.area).abs() / exact.area;
            let rel_k = (interp.conveyance - exact.conveyance).abs() / exact.conveyance;
            assert!(
                rel_a < 0.0025 && rel_k < 0.0025,
                "depth {depth_ft} ft: rel_a={rel_a:.5}, rel_k={rel_k:.5}"
            );
        }
    }

    #[test]
    fn vertical_bank_walls_use_wetted_side_manning_n() {
        // Rectangular channel (b = 10 m, h = 2 m, n = 0.025) with overbanks (n_lob = 0.08,
        // n_rob = 0.065) and vertical bank walls at x = 20 m and x = 30 m.
        // At depth 1.5 m (in-channel): A = 15 m^2, P = 13 m, R = 15/13 m,
        // K = (1/0.025) * 15 * (15/13)^(2/3). Both vertical walls must use n_ch = 0.025.
        let xs = CrossSection {
            station: 0.0,
            x: vec![0.0, 20.0, 20.0, 30.0, 30.0, 50.0],
            y: vec![5.0, 2.0, 0.0, 0.0, 2.0, 5.0],
            n_stations: vec![0.0, 20.0, 30.0],
            n_values: vec![0.08, 0.025, 0.065],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![true, false, false, false, false, true]),
            ..Default::default()
        };
        let row = xs.compute_properties_at_elevation(1.5);
        let expected_a: f64 = 15.0;
        let expected_p: f64 = 13.0;
        let expected_k = (1.0 / 0.025) * expected_a * (expected_a / expected_p).powf(2.0 / 3.0);
        assert!((row.area - expected_a).abs() < 1e-9);
        assert!((row.perimeter - expected_p).abs() < 1e-9);
        assert!(
            (row.conveyance - expected_k).abs() / expected_k < 1e-9,
            "got K={}, expected K={}",
            row.conveyance,
            expected_k
        );
        assert_eq!(row.conveyance_left, 0.0);
        assert_eq!(row.conveyance_right, 0.0);
    }

    #[test]
    fn permanent_ineffective_exact_trigger_elevation_has_no_nan() {
        // Regression for G02: when an HTab row lands exactly on a permanent ineffective trigger
        // elevation (in USCustomary converted to metric), floating-point cancellation in
        // `seg_area - idle` must never produce negative active area or NaN conveyance.
        let xs = CrossSection {
            station: 4000.0,
            x: vec![0.0, 14.0, 114.0, 120.0, 160.0, 166.0, 266.0, 280.0],
            y: vec![38.0, 19.5, 18.0, 12.0, 12.0, 18.0, 19.5, 38.0],
            n_stations: vec![0.0, 114.0, 166.0],
            n_values: vec![0.08, 0.03, 0.06],
            unit_system: UnitSystem::USCustomary,
            is_overbank: Some(vec![true, true, false, false, false, false, true, true]),
            ineffective_flow_areas: Some(IneffectiveFlowAreas {
                left_blocks: vec![
                    IneffectiveBlock { station: 114.0, elevation: 24.0, permanent: true, start: None },
                    IneffectiveBlock { station: 280.0, elevation: 24.0, permanent: true, start: Some(166.0) },
                ],
                right_blocks: vec![],
            }),
            ..Default::default()
        }
        .to_metric();
        let trig_m = 24.0 * FT_TO_M;
        for eps in [-1e-15, 0.0, 1e-15] {
            let (row, zones) = xs.properties_and_zones(
                trig_m + eps,
                xs.ineffective_flow_areas.as_ref(),
                None,
                None,
                None,
                None,
            );
            assert!(row.conveyance.is_finite() && row.conveyance > 0.0);
            assert!(zones.conveyance.iter().all(|k| k.is_finite() && *k >= 0.0));
            assert!(zones.active.iter().all(|a| a.is_finite() && *a >= 0.0));
            assert!(zones.conveyance[0] < 1e-12);
            assert!(zones.conveyance[2] < 1e-12);
        }
    }
}

