/**
 * STREAM-1D WASM API types (snake_case; matches Rust/Python JSON).
 * Copy into the web app. Version history: `docs/reference/api_changelog.md`.
 * Modifier semantics: `docs/reference/equations.md` §H0. Densified-node inheritance: §H1.
 */

export type UnitSystem = 'USCustomary' | 'Metric';

/** See equations.md §H0. */
export interface BlockedObstruction {
  stations: number[];
  elevations: number[];
}

/** One ineffective-flow block (reach lateral `station`, activation `elevation`). */
export interface IneffectiveBlock {
  station: number;
  elevation: number;
  /** Left blocks only: other edge of an area inside the section, which then covers `start` to `station`. */
  start?: number;
  /** When true, the water below `elevation` never carries flow, even after the water rises above it. */
  permanent?: boolean;
}

/** Normal ineffective flow (OR across blocks). See equations.md §H0. */
export interface IneffectiveFlowAreas {
  left_blocks: IneffectiveBlock[];
  right_blocks: IneffectiveBlock[];
}

/** One guide-bank polyline on an approach or departure cut (reach lateral coordinates). */
export interface GuideBankPolyline {
  stations: number[];
  elevations: number[];
}

/** Simplified left or right guide-bank toe (station + elevation). */
export interface GuideBankToe {
  station: number;
  elevation: number;
}

/** Guide banks on approach/departure cuts (reach `x`). */
export interface GuideBanks {
  left_polylines?: GuideBankPolyline[];
  right_polylines?: GuideBankPolyline[];
  left_toe?: GuideBankToe;
  right_toe?: GuideBankToe;
}

export interface CrossSection {
  station: number;
  x: number[];
  y: number[];
  n_stations: number[];
  n_values: number[];
  unit_system: UnitSystem;
  is_overbank?: boolean[];
  /** Permanent fill. See equations.md §H0. */
  blocked_obstructions?: BlockedObstruction[];
  /** Normal ineffective flow (alias `ineffective_areas`). See equations.md §H0. */
  ineffective_flow_areas?: IneffectiveFlowAreas;
  ineffective_areas?: IneffectiveFlowAreas;
  /** Guide banks on approach / departure cuts (reach lateral `x`). */
  guide_banks?: GuideBanks;
  /** Contraction coefficient at this XS (HEC-RAS Exp/Cntr second value). */
  coeff_contraction?: number;
  /** Expansion coefficient at this XS (HEC-RAS Exp/Cntr first value). */
  coeff_expansion?: number;
}

/** Culvert shape codes passed in `culvert_shape_types`. */
export enum CulvertShapeType {
  Circular = 0,
  Box = 1,
  Arch = 2,
  ConspanArch = 3,
  PipeArch = 4,
  Elliptical = 5,
  Horseshoe = 6,
}

/**
 * FHWA inlet nomograph codes (`culvert_inlet_types`).
 * Use `0` for legacy Ke-threshold behavior (backward compatible).
 */
export enum CulvertInletType {
  LegacyKeThreshold = 0,
  CircularSquareHeadwall = 1,
  CircularGrooveEnd = 2,
  CircularBeveled45 = 3,
  CircularProjecting = 4,
  BoxSquareEdge = 10,
  BoxFlaredWingwalls = 11,
  BoxBeveledTop = 12,
  ArchProjecting = 20,
  ArchSmoothEntry = 21,
}

export type CulvertControlType = 'inlet' | 'outlet' | 'overtopping';

/**
 * Parallel arrays — index `i` describes the culvert at `culvert_stations[i]`.
 * Omit a Tier 1 array entirely or leave index unset to use engine defaults.
 */
export interface CulvertArrays {
  culvert_stations?: number[];
  culvert_shape_types?: number[];
  culvert_spans?: number[];
  culvert_rises?: number[];
  culvert_roughness_ns?: number[];
  culvert_lengths?: number[];
  culvert_entrance_loss_coeffs?: number[];
  culvert_exit_loss_coeffs?: number[];
  culvert_barrels?: number[];
  culvert_roughness_n_bottoms?: number[];
  culvert_depth_bottom_ns?: number[];
  culvert_depth_blockeds?: number[];
  /** Tier 1 — explicit FHWA inlet type per culvert */
  culvert_inlet_types?: number[];
  /** Tier 1 — optional upstream invert elevation (defaults to adjacent section bed) */
  culvert_z_ups?: number[];
  /** Tier 1 — optional downstream invert elevation */
  culvert_z_downs?: number[];
  /** Tier 1 — roadway crest for overtopping weir (omit for barrel-only) */
  culvert_crest_elevs?: number[];
  /** Tier 1 — weir Cd (default 2.6 US / 1.44 metric when 0 or omitted) */
  culvert_weir_coeffs?: number[];
  /** Tier 1 — weir length (default span × num_barrels when 0 or omitted) */
  culvert_weir_lengths?: number[];
  /** Skew angle in degrees from normal to flow (0 = perpendicular) */
  culvert_skew_angles?: number[];
  /** Open barrels (≤ culvert_barrels); omit to use all barrels */
  culvert_active_barrels?: number[];
  /** Per-barrel span/diameter — `culvert_barrel_spans[i][j]` for culvert i, barrel j */
  culvert_barrel_spans?: number[][];
  /** Per-barrel rise — `culvert_barrel_rises[i][j]` for culvert i, barrel j */
  culvert_barrel_rises?: number[][];
  /** Upstream bounding cross-section station per culvert (computational reach station). */
  culvert_approach_reach_stations?: number[];
  /** Downstream bounding cross-section station per culvert. */
  culvert_departure_reach_stations?: number[];
  culvert_custom_shape_tbl_ys?: number[][];
  culvert_custom_shape_tbl_areas?: number[][];
  culvert_custom_shape_tbl_perimeters?: number[][];
  culvert_custom_shape_tbl_top_widths?: number[][];
}

export interface BridgeArrays {
  bridge_stations?: number[];
  bridge_low_chords?: number[];
  bridge_high_chords?: number[];
  bridge_pier_widths?: number[];
  bridge_num_piers?: number[];
  /**
   * Pier nose shape per bridge for Yarnell K and momentum C_D.
   * 0 square, 1 semicircular, 2 twin-cylinder w/ diaphragm, 3 triangular 90°,
   * 4 twin-cylinder w/o diaphragm, 5 ten-pile trestle, 6–8 elliptical 2:1/4:1/8:1,
   * 9–11 triangular 30°/60°/120° (API v29).
   */
  bridge_pier_shapes?: number[];
  bridge_weir_coeffs?: number[];
  bridge_orifice_coeffs?: number[];
  /** Total horizontal width blocked by left + right abutments (per bridge). */
  bridge_abutment_block_widths?: number[];
  /** Left abutment width per bridge (perpendicular to flow). With right widths, overrides legacy total. */
  bridge_abutment_left_widths?: number[];
  bridge_abutment_right_widths?: number[];
  /** Outer-face station in opening coordinates (default: opening left/right edge). */
  bridge_abutment_left_stations?: number[];
  bridge_abutment_right_stations?: number[];
  /** Constant top elevation per bridge (omit for full-height abutment). */
  bridge_abutment_left_top_elevations?: number[];
  bridge_abutment_right_top_elevations?: number[];
  /** Piecewise top profile per bridge `[bridge][point]` (≥ 2 points). */
  bridge_abutment_left_top_profile_stations?: number[][];
  bridge_abutment_left_top_profile_elevations?: number[][];
  bridge_abutment_right_top_profile_stations?: number[][];
  bridge_abutment_right_top_profile_elevations?: number[][];
  /**
   * 1 = HEC-RAS four-section method (default): the bridge is solved between the cross sections
   * on each side of it, and deck, pier and abutment stations are cross-section stations.
   * 0 = legacy STREAM-1D opening method (deprecated opt-in; emits a warning). See equations.md §A2.
   */
  bridge_computation_methods?: number[];
  /** Four-section method: distance from the upstream cross section to the deck (default: centred). */
  bridge_upstream_distances?: number[];
  /** Four-section method: deck on the downstream face (default: the upstream deck). */
  bridge_deck_stations_downstream?: number[][];
  bridge_deck_low_elevations_downstream?: number[][];
  bridge_deck_high_elevations_downstream?: number[][];
  /** Four-section method: pier drag coefficient for momentum and pier K for Yarnell (default: from the pier shape). */
  bridge_pier_drag_coeffs?: number[];
  bridge_yarnell_coeffs?: number[];
  /** Four-section method: lowest water level that can flow over the road (0 = the lowest high chord). */
  bridge_min_weir_elevations?: number[];
  /**
   * Low-flow method: 0 = auto, 1 = Yarnell, 2 = momentum, 3 = energy, 4 = WSPRO.
   * Four-section method only: 5 = highest of energy and momentum, 6 = highest of energy and
   * Yarnell, 4 = WSPRO, 5..11 = highest energy over energy plus ticked subset of
   * momentum (+1), Yarnell (+2), and WSPRO (+4).
   */
  bridge_low_flow_methods?: number[];
  /** High-flow method: 0 = pressure/weir, 1 = energy. */
  bridge_high_flow_methods?: number[];
  /** Include channel friction in bridge momentum balance (default true). */
  bridge_momentum_add_friction?: boolean[];
  /** Include bed weight in bridge momentum balance (default true). */
  bridge_momentum_add_weight?: boolean[];
  /**
   * Pressure flow trigger criterion per bridge (HEC-RAS "Use EG for Pressure Criteria"):
   * `true` (default) compares the controlling low-flow upstream energy grade line against the
   * maximum upstream low chord; `false` compares the upstream water surface elevation. Weir
   * overtopping checks always use upstream energy.
   */
  bridge_pressure_flow_use_energy?: boolean[];
  /**
   * Reach length through each bridge for friction (user units) when BU/BD faces coincide (legacy).
   * When explicit BU/BD `CrossSection.station` values differ, friction uses their spacing
   * (summing interior cuts); this field does not override a shorter face spacing.
   */
  bridge_lengths?: number[];
  /**
   * HEC-RAS bridge friction weighting per bridge (energy / WSPRO / Class B energy path only).
   * **Omit or `0` (default):** opening friction only (BU→BD), matching HEC-RAS when approach/departure
   * friction weighting is not enabled.
   * **`1`:** three segments — approach→BU + BU→BD + BD→departure — using approach/departure cuts
   * (`bridge_approach_cross_sections`, `bridge_departure_cross_sections`, or nearest reach nodes).
   */
  bridge_friction_weighting?: number[];
  /**
   * Override approach friction reach length per bridge (user units). `0` = auto from
   * `|station(approach) − station(BU)|`. Only used when `bridge_friction_weighting[b] === 1`.
   */
  bridge_approach_friction_lengths?: number[];
  /**
   * Override departure friction reach length per bridge (user units). `0` = auto from
   * `|station(BD) − station(departure)|`. Only used when `bridge_friction_weighting[b] === 1`.
   */
  bridge_departure_friction_lengths?: number[];
  /**
   * Net opening area / conveyance multiplier per bridge (0–1]. Omit or `1.0` = no extra blockage.
   * See `bridge_extensions.md` § Ice / debris.
   */
  bridge_opening_blockage_factors?: number[];
  /** Floating pier debris total width per bridge `[bridge][pier]` (opening coordinates). */
  bridge_pier_debris_widths?: number[][];
  /** Floating pier debris height below WSEL per bridge `[bridge][pier]` (user units). */
  bridge_pier_debris_heights?: number[][];
  /** Constant ice thickness through opening per bridge (user units). Requires `bridge_ice_modes[b] === 1`. */
  bridge_ice_thicknesses?: number[];
  /** Ice mode per bridge: `0` = none, `1` = constant thickness, `2` = reserved. */
  bridge_ice_modes?: number[];
  /** Roadway ice lowering weir crest per bridge (user units). */
  bridge_deck_ice_thicknesses?: number[];
  /** WSPRO contracted-opening discharge coefficient C per bridge (typical 0.7-0.9; 0 = auto from tables). */
  bridge_wspro_coeffs?: number[];
  /** WSPRO abutment opening type per bridge (1..4). */
  bridge_wspro_abutment_types?: number[];
  /** WSPRO embankment side slope H:V per bridge (default 1.0). */
  bridge_wspro_embankment_slopes?: number[];
  /** WSPRO approach cross-section centroid station per bridge (user units). */
  bridge_wspro_approach_centroids?: number[];
  /** WSPRO continuous piers (true) vs pile bents (false, default). */
  bridge_wspro_piers_continuous?: boolean[];
  /** WSPRO geometric mean friction slope flag per bridge (default true). */
  bridge_wspro_use_geom_mean_sf?: boolean[];
  /** WSPRO left/right embankment top elevations per bridge (user units). */
  bridge_wspro_top_elevations_left?: number[];
  bridge_wspro_top_elevations_right?: number[];
  /** WSPRO left/right abutment toe elevations per bridge (user units). */
  bridge_wspro_toe_elevations_left?: number[];
  bridge_wspro_toe_elevations_right?: number[];
  /** WSPRO abutment width L (flow direction) per bridge (user units). */
  bridge_wspro_abutment_widths?: (number | null)[];
  /** WSPRO Type 4 wingwall angle per bridge (degrees, 30-60). */
  bridge_wspro_wingwall_angles?: (number | null)[];
  /** Bridge roadway weir shape per bridge: 0 = broad-crested (default), 1 = ogee. */
  bridge_weir_shapes?: number[];
  /** Sluice-gate pressure coefficient when only upstream is submerged. 0 = auto (HEC-RAS Y3/Z). */
  bridge_pressure_flow_coeffs_inlet?: number[];
  /** Max weir submergence ratio before switching to energy method (default 0.98). */
  bridge_max_weir_submergence?: number[];
  /** Deck profile stations across opening per bridge `[bridge][point]`. */
  bridge_deck_stations?: number[][];
  /** Low chord elevation at each deck station `[bridge][point]`. */
  bridge_deck_low_elevations?: number[][];
  /** High chord elevation at each deck station `[bridge][point]`. */
  bridge_deck_high_elevations?: number[][];
  /** Bridge ineffective (opening `s`). Same hydraulics as §H0. Flat array = one block per bridge. */
  bridge_ineffective_left_stations?: number[] | number[][];
  /** Activation elevations for left ineffective blocks per bridge `[bridge][block]`. */
  bridge_ineffective_left_elevations?: number[] | number[][];
  /** Right ineffective-flow stations per bridge `[bridge][block]`. */
  bridge_ineffective_right_stations?: number[] | number[][];
  /** Activation elevations for right ineffective blocks per bridge `[bridge][block]`. */
  bridge_ineffective_right_elevations?: number[] | number[][];
  /** Upstream-face ineffective blocks (fall back to legacy shared fields). */
  bridge_ineffective_left_stations_upstream?: number[] | number[][];
  bridge_ineffective_left_elevations_upstream?: number[] | number[][];
  bridge_ineffective_right_stations_upstream?: number[] | number[][];
  bridge_ineffective_right_elevations_upstream?: number[] | number[][];
  /** Downstream-face ineffective blocks (fall back to legacy shared fields). */
  bridge_ineffective_left_stations_downstream?: number[] | number[][];
  bridge_ineffective_left_elevations_downstream?: number[] | number[][];
  bridge_ineffective_right_stations_downstream?: number[] | number[][];
  bridge_ineffective_right_elevations_downstream?: number[] | number[][];
  /** Skew from normal to flow, degrees per bridge (0–59°). */
  bridge_skew_angles?: number[];
  /** Per-pier skew angle relative to flow direction, degrees `[bridge][pier]` (0–59°). */
  bridge_pier_skew_angles?: number[][];
  /** Pier centerline stations across opening per bridge `[bridge][pier]`. */
  bridge_pier_stations?: number[][];
  /** Four-section bridges: the same piers at the downstream face, where their stations differ. */
  bridge_pier_stations_downstream?: number[][];
  /** Pier top width (perpendicular to flow) per bridge `[bridge][pier]` — linear taper with `bridge_pier_bottom_widths`. */
  bridge_pier_top_widths?: number[][];
  bridge_pier_bottom_widths?: number[][];
  /** Piecewise pier width profile per bridge `[bridge][pier][point]` (absolute elevation + width). */
  bridge_pier_width_elevations?: number[][][];
  bridge_pier_width_values?: number[][][];
  /** Optional cap/base elevations for top/bottom pair (omit when using width profile). */
  bridge_pier_top_elevations?: number[][];
  bridge_pier_base_elevations?: number[][];
  /** Footing shorthand per bridge `[bridge][pier]` — top of pile cap / bottom of shaft. */
  bridge_pier_footing_top_elevations?: number[][];
  bridge_pier_footing_widths?: number[][];
  bridge_pier_footing_bottom_elevations?: number[][];
  /** Upstream nosing length (flow-normal) per bridge `[bridge][pier]`. */
  bridge_pier_nosing_lengths?: number[][];
  bridge_pier_nosing_widths?: number[][];
  /** HEC-RAS BU (bridge upstream face) cross section per bridge. */
  bridge_upstream_cross_sections?: (CrossSection | null)[];
  /** HEC-RAS BD (bridge downstream face) cross section per bridge. */
  bridge_downstream_cross_sections?: (CrossSection | null)[];
  /** Optional interior bridge cuts per bridge `[bridge][section]`, US → DS. */
  bridge_internal_cross_sections?: CrossSection[][];
  /** Reach XS lateral `x` at bridge opening station 0 per bridge (explicit anchor). */
  bridge_opening_reach_station_origins?: (number | null)[];
  /**
   * Opening ↔ reach anchor mode per bridge: 0 = BU left `min(x)`, 1 = reach river station,
   * 2 = explicit lateral `x` (requires `bridge_opening_reach_station_origins`).
   */
  bridge_opening_anchor_modes?: number[];
  /** Longitudinal reach river station (user units) for anchor mode 1 per bridge. */
  bridge_opening_anchor_reach_stations?: (number | null)[];
  /** Explicit approach (upstream) cross section per bridge — HEC-RAS section 4 equivalent. */
  bridge_approach_cross_sections?: (CrossSection | null)[];
  /** Explicit departure (exit) cross section per bridge. */
  bridge_departure_cross_sections?: (CrossSection | null)[];
  /** Reach river station of approach cut when explicit section omitted. */
  bridge_approach_reach_stations?: (number | null)[];
  /** Reach river station of departure cut when explicit section omitted. */
  bridge_departure_reach_stations?: (number | null)[];
  /** Guide banks on approach cut when not on `CrossSection.guide_banks`. */
  bridge_approach_guide_banks?: (GuideBanks | null)[];
  /** Guide banks on departure cut when not on `CrossSection.guide_banks`. */
  bridge_departure_guide_banks?: (GuideBanks | null)[];
  /**
   * Unified roadway embankment per bridge (API v26). Composes deck, abutment, ineffective,
   * and embankment blocked tops from grade profiles. See `equations.md` §G2.
   */
  bridge_roadway_embankments?: (BridgeRoadwayEmbankment | null)[];
}

/** Opening frame: s=0 at left deck edge. */
export interface EmbankmentPolyline {
  stations: number[];
  elevations: number[];
}

export interface BridgeDeckInput {
  stations: number[];
  low_elevations: number[];
  high_elevations: number[];
}

export interface IneffectiveBlockPoint {
  station: number;
  elevation: number;
}

export interface RoadwayAbutmentInput {
  outer_station?: number;
  width: number;
  top_elevation?: number;
  top_profile?: EmbankmentPolyline;
}

export interface RoadwayEmbankmentSide {
  /** Grade line drives ineffective activation and blocked top when derived (default). */
  embankment_profile?: EmbankmentPolyline;
  ineffective_blocks?: IneffectiveBlockPoint[];
  abutment?: RoadwayAbutmentInput;
  derive_ineffective?: boolean;
  derive_blocked?: boolean;
}

export interface BridgeIneffectiveFaceOverride {
  left_blocks?: IneffectiveBlockPoint[];
  right_blocks?: IneffectiveBlockPoint[];
}

export interface BridgeRoadwayEmbankment {
  deck: BridgeDeckInput;
  left?: RoadwayEmbankmentSide;
  right?: RoadwayEmbankmentSide;
  ineffective_faces?: {
    upstream?: BridgeIneffectiveFaceOverride;
    downstream?: BridgeIneffectiveFaceOverride;
  };
  derive_ineffective?: boolean;
}

/** Equal gates in an inline structure, all open by the same height. */
export interface GateGroup {
  /** 0 = sluice (default), 1 = radial, 2 = overflow gate, open at the top. */
  gate_type?: number;
  /** Lateral structures: position along the crest. */
  station?: number;
  width: number;
  /** Sill elevation; for an overflow gate, its top as it is set. */
  invert: number;
  /** Opening height; 0 is closed. */
  opening?: number;
  /** Number of open gates, default 1. */
  count?: number;
  /** Free flow, default 0.6. */
  discharge_coeff?: number;
  /** Submerged flow, default 0.8. */
  orifice_coeff?: number;
  /** Radial gates: trunnion height above the sill, and the exponents (defaults 0, 1 and 0.5). */
  trunnion_height?: number;
  trunnion_exponent?: number;
  opening_exponent?: number;
  head_exponent?: number;
  /** Sill while the water does not touch the gate; default 2.6 (US) or 1.44 (metric). */
  weir_coeff?: number;
  /** 0 = broad-crested (default), 1 = ogee, 2 = sharp-crested. */
  weir_shape?: number;
  design_head?: number;
}

/** A weir, gates or both along the side of a river. */
export interface LateralStructure {
  /** Station of the cross section just upstream of the structure. */
  upstream_station: number;
  /** Distance from that section to the start of the structure. */
  distance?: number;
  /** Reach lengths along which it lies: 0 = left overbank, 1 = channel (default), 2 = right overbank. */
  side?: number;
  /** Crest positions from upstream to downstream (any origin) and elevations; optional with gates. */
  weir_stations?: number[];
  weir_elevations?: number[];
  /** Default 2.0 (US) or 1.1 (metric). */
  weir_coeff?: number;
  /** 0 = broad-crested (default), 1 = ogee, 2 = sharp-crested. */
  weir_shape?: number;
  design_head?: number;
  /** Use the energy level of the river instead of its water level. */
  use_energy?: boolean;
  gates?: GateGroup[];
  /** Water level on the other side, such as that of a storage area. None: it falls freely. */
  tailwater?: number | null;
}

export interface LateralFlow {
  q_weir: number;
  q_gates: number;
  /** Flow between every two sections that the structure passes, from upstream to downstream. */
  q_segments: number[];
  wsel_upstream: number;
  wsel_downstream: number;
}

/** A reach that joins another one. Its level at the mouth comes from the junction. */
export interface Tributary {
  reach: SteadyInputs;
  /** Station of the cross section it joins, the first one below the junction. */
  junction_station: number;
  /** 0 = same water level (default), 1 = energy, 2 = momentum. */
  junction_method?: number;
  junction_length?: number;
  angle?: number;
  main_angle?: number;
}

export interface SteadyInputs extends CulvertArrays, BridgeArrays {
  cross_sections: CrossSection[];
  flow_rate: number;
  /** Discharge at each cross section, in `cross_sections` order. Overrides `flow_rate`. */
  flow_rates?: number[];
  num_slices?: number;
  coeff_contraction?: number;
  coeff_expansion?: number;
  /** 0 = subcritical, 1 = supercritical, 2 = mixed */
  regime?: number;
  downstream_wsel?: number;
  upstream_wsel?: number;
  max_spacing?: number;
  /**
   * Reach modifier inheritance on `max_spacing` interior nodes: 0 = none (default),
   * 1 = upstream, 2 = downstream, 3 = nearest. See `equations.md` §H1.
   */
  densify_reach_modifier_policy?: number;
  downstream_bc_type?: number;
  downstream_bc_slope?: number;
  downstream_bc_rating_q?: number[];
  downstream_bc_rating_wsel?: number[];
  upstream_bc_type?: number;
  upstream_bc_slope?: number;
  upstream_bc_rating_q?: number[];
  upstream_bc_rating_wsel?: number[];
  tributary_cross_sections?: CrossSection[];
  tributary_flow_rate?: number;
  junction_main_station?: number;
  /** 0 = same water level in all reaches at the junction (default), 1 = HEC-RAS energy method, 2 = HEC-RAS momentum method. */
  junction_method?: number;
  /** Energy and momentum methods: distance from the last tributary section to the junction section. */
  junction_tributary_length?: number;
  /** Momentum method: angles (degrees) of the tributary and of the main river to the flow below the junction. */
  junction_tributary_angle?: number;
  junction_main_angle?: number;
  /** Any number of reaches that join this one; use these or the single `tributary_*` reach above. */
  tributaries?: Tributary[];
  /** Weirs and gates along the side of the river. */
  lateral_structures?: LateralStructure[];
  /** Whether the flow through lateral structures leaves the river (default true); when false it is only reported. */
  lateral_flow_removed?: boolean;
  /** Roadway profile stations per culvert (optional). */
  culvert_roadway_stations?: number[][];
  /** Roadway profile elevations per culvert (optional). */
  culvert_roadway_elevations?: number[][];
  /** FHWA HDS-5 chart number per culvert (optional). */
  culvert_chart_numbers?: number[];
  /** FHWA HDS-5 scale number per culvert (optional). */
  culvert_scale_numbers?: number[];
  /** Tapered inlet type per culvert (0 = None, 1 = Side-Tapered, 2 = Slope-Tapered) (optional). */
  culvert_tapered_types?: number[];
  /** Tapered inlet face span/width per culvert (optional). */
  culvert_tapered_face_spans?: number[];
  /** Tapered inlet face rise/height per culvert (optional). */
  culvert_tapered_face_rises?: number[];
  /** Tapered inlet vertical drop (fall) from face/crest to throat per culvert (optional). */
  culvert_tapered_falls?: number[];
  /** Tapered inlet crest weir length for overtopping crest control per culvert (optional). */
  culvert_tapered_crest_weir_lengths?: number[];
  /** Tapered inlet crest discharge coefficient per culvert (optional). */
  culvert_tapered_crest_weir_coeffs?: number[];
  /** Tapered inlet face control FHWA HDS-5 chart number per culvert (optional). */
  culvert_tapered_face_chart_numbers?: number[];
  /** Tapered inlet face control FHWA HDS-5 scale number per culvert (optional). */
  culvert_tapered_face_scale_numbers?: number[];
  /** Tapered inlet throat control FHWA HDS-5 chart number per culvert (optional). */
  culvert_tapered_throat_chart_numbers?: number[];
  /** Tapered inlet throat control FHWA HDS-5 scale number per culvert (optional). */
  culvert_tapered_throat_scale_numbers?: number[];
  /** Inline structure stations (optional) */
  inline_structure_stations?: number[];
  /** Inline structure width/length (optional, in feet/meters) */
  inline_structure_lengths?: number[];
  /** Inline structure crest elevations (optional, in feet/meters) */
  inline_structure_crest_elevs?: number[];
  /** Inline structure weir discharge coefficients (optional) */
  inline_structure_weir_coeffs?: number[];
  /** Inline structure weir lengths (optional, in feet/meters) */
  inline_structure_weir_lengths?: number[];
  /** Upstream bounding cross-section river station per inline structure (optional) */
  inline_structure_approach_reach_stations?: number[];
  /** Downstream bounding cross-section river station per inline structure (optional) */
  inline_structure_departure_reach_stations?: number[];
  /** Roadway profile stations per inline structure (optional). */
  inline_structure_roadway_stations?: number[][];
  /** Roadway profile elevations per inline structure (optional). */
  inline_structure_roadway_elevations?: number[][];
  /** Gate groups `[structure][group]`. A structure with gates and a weir length of 0 has no weir. */
  inline_structure_gates?: GateGroup[][];
  /** Crest shape: 0 = broad-crested (default), 1 = ogee, 2 = sharp-crested. */
  inline_structure_weir_shapes?: number[];
  /** Ogee crests: the head for which the weir coefficient holds. */
  inline_structure_design_heads?: number[];
  /** True when the crest profile uses the horizontal positions of the section upstream; ground above it then closes it. */
  inline_structure_crest_on_section?: boolean[];
  /** Deck vent left station per bridge `[bridge][vent]` (opening `s` frame). */
  bridge_deck_vent_left_stations?: number[][];
  bridge_deck_vent_right_stations?: number[][];
  bridge_deck_vent_stations?: number[][];
  bridge_deck_vent_widths?: number[][];
  bridge_deck_vent_invert_elevations?: number[][];
  bridge_deck_vent_soffit_elevations?: number[][];
  bridge_deck_vent_discharge_coefficients?: number[][];
  bridge_deck_vent_types?: number[][];
  /** Left levee stations per cross section (optional, in user units) */
  levee_left_stations?: number[];
  /** Left levee elevations per cross section (optional, in user units) */
  levee_left_elevations?: number[];
  /** Right levee stations per cross section (optional, in user units) */
  levee_right_stations?: number[];
  /** Right levee elevations per cross section (optional, in user units) */
  levee_right_elevations?: number[];
  /** Left overbank distance from each cross section to the next one downstream (user units, `cross_sections` order). The channel distance is the station difference. Missing, zero or negative values use the channel distance. */
  reach_lengths_left?: number[];
  /** Right overbank distance from each cross section to the next one downstream. */
  reach_lengths_right?: number[];
  /** Friction slope averaging between sections: 0 = average conveyance (default), 1 = average friction slope, 2 = geometric mean, 3 = harmonic mean, 4 = program selected (HEC-RAS automatic). */
  friction_slope_method?: number;
  /** Critical depth search method: 0 = HEC-RAS parabolic search with secant fallback (default), 1 = global minimum energy table scan, 2 = HEC-RAS Multiple Critical Depth Search (Secant Critical Depth). */
  critical_depth_method?: number;
  /** Water surface calculation tolerance (`Std Step Tol`, in user units; default 0.01 ft). */
  std_step_tol?: number;
  /** Critical depth calculation tolerance (`Critical Tol`, in user units; default 0.01 ft). */
  critical_tol?: number;
  /** Maximum number of standard-step trial levels per section (`Num of Std Step Trials`; default 20, max 500). */
  max_std_step_trials?: number;
  /** Maximum water surface error tolerance for minimum-error acceptance (`Max Error Tol`, in user units; default 0.30 ft). */
  max_error_tol?: number;
  /** Always calculate critical depth at every cross section (`Calc Critical at every XS`; default false). */
  calc_critical_always?: boolean;
}

/** Non-fatal issues from `validateSteadyInputs` (parse errors still throw). */
export interface SteadyValidationResult {
  warnings: string[];
}

export interface SteadyResult {
  wsel: number[];
  critical_wsel: number[];
  velocity: number[];
  /** Wetted area including ineffective flow areas. `velocity` uses the active area only. */
  area: number[];
  froude: number[];
  top_width: number[];
  eg_slope: number[];
  tributary_wsel?: number[];
  tributary_velocity?: number[];
  tributary_froude?: number[];
  /** Results of every reach in `tributaries`, in the same order. */
  tributaries?: SteadyResult[];
  /** Flow out of the river through every lateral structure; negative where water enters. */
  lateral_structures?: LateralFlow[];
  /** Flow at each cross section after the lateral structures (only with `lateral_structures`). */
  section_flow_rates?: number[];
  /** Four-section bridges only, aligned with `bridge_stations`: flow type and flow over the road. */
  bridge_flow_types?: string[];
  bridge_q_weirs?: number[];
  /** Tier 1 — aligned with `culvert_stations`; omitted when no culverts modeled */
  culvert_control_types?: CulvertControlType[];
  /** Tier 2a — inlet-control headwater per culvert */
  culvert_wsel_inlet?: number[];
  culvert_wsel_outlet?: number[];
  culvert_q_barrels?: number[];
  culvert_q_weirs?: number[];
  culvert_barrel_depths?: number[];
  culvert_barrel_velocities?: number[];
  culvert_barrel_froude?: number[];
  /** Conditions that make parts of the profile approximate. Empty for a clean solution. */
  warnings: string[];
  /** Solved upstream water surface elevation per inline structure (user units). */
  inline_structure_wsel_inlet?: number[];
  /** Solved downstream water surface elevation per inline structure (user units). */
  inline_structure_wsel_outlet?: number[];
  /** Solved weir discharge per inline structure (user units). */
  inline_structure_q_weirs?: number[];
  /** Flow through the gates (only with `inline_structure_gates`). */
  inline_structure_q_gates?: number[];
}

/** Inputs for `computeCulvertRatingCurve` — `q` in culvert fields is ignored. */
export interface CulvertRatingCurveInputs {
  q_values: number[];
  q?: number;
  tw_wsel: number;
  units: UnitSystem;
  shape_type: number;
  inlet_type?: number;
  span: number;
  rise: number;
  roughness_n: number;
  length: number;
  entrance_loss_coeff: number;
  exit_loss_coeff: number;
  z_down: number;
  z_up: number;
  manning_n_bottom?: number;
  depth_bottom_n?: number;
  depth_blocked?: number;
  ds_velocity?: number;
  us_velocity?: number;
  crest_elev?: number;
  weir_coeff?: number;
  weir_length?: number;
  num_barrels?: number;
  active_barrels?: number;
  skew_deg?: number;
  barrel_spans?: number[];
  barrel_rises?: number[];
  custom_shape_tbl_y?: number[];
  custom_shape_tbl_area?: number[];
  custom_shape_tbl_perimeter?: number[];
  custom_shape_tbl_top_width?: number[];
}

export interface CulvertRatingCurveResult {
  q: number[];
  wsel: number[];
  control_types: CulvertControlType[];
  wsel_inlet: number[];
  wsel_outlet: number[];
  q_barrel: number[];
  q_weir: number[];
  barrel_depth: number[];
  barrel_velocity: number[];
  barrel_froude: number[];
}

/**
 * Inputs for `computeBridgeRatingCurve` — `q` is ignored; fields mirror standalone bridge solve params.
 * **Reverse flow (v31):** negative `q_values` supported; `tw_wsel_reverse` for BU TW when `Q < 0`.
 * `Q = 0` samples are skipped. See `bridge_extensions.md`.
 * **Ice / debris (v32):** `opening_blockage_factor`, `pier_debris_widths`, `pier_debris_heights`,
 * `ice_thickness`, `ice_mode`, `deck_ice_thickness` — see `bridge_extensions.md`.
 */
export interface BridgeRatingCurveInputs {
  q_values: number[];
  q?: number;
  low_chord: number;
  high_chord: number;
  z_down: number;
  z_up: number;
  /** Tailwater at BD when `q_values > 0` (user units). */
  tw_wsel: number;
  /** Tailwater at BU when `q_values < 0`. Omit to reuse `tw_wsel`. */
  tw_wsel_reverse?: number;
  units: UnitSystem;
  pier_width?: number;
  num_piers?: number;
  /** Same codes as `bridge_pier_shapes` (0–11, API v29). */
  pier_shape_type?: number;
  weir_coeff?: number;
  orifice_coeff?: number;
  abutment_block_width?: number;
  abutment_left_width?: number;
  abutment_right_width?: number;
  abutment_left_station?: number;
  abutment_right_station?: number;
  abutment_left_top_elevation?: number;
  abutment_right_top_elevation?: number;
  abutment_left_top_profile_stations?: number[];
  abutment_left_top_profile_elevations?: number[];
  abutment_right_top_profile_stations?: number[];
  abutment_right_top_profile_elevations?: number[];
  low_flow_method?: number;
  /** High-flow method: 0 = pressure/weir, 1 = energy. */
  high_flow_method?: number;
  length?: number;
  /**
   * Friction weighting for `computeBridgeRatingCurve`: omit/`0` = opening only (HEC-RAS default),
   * `1` = approach + opening + departure segments.
   */
  friction_weighting?: number;
  /** Approach segment length override (user units). `0` = auto from approach/BU river stations. */
  approach_friction_length?: number;
  /** Departure segment length override (user units). `0` = auto from BD/departure river stations. */
  departure_friction_length?: number;
  /** Net opening area multiplier (0–1]. Omit or `1.0` = no extra blockage. */
  opening_blockage_factor?: number;
  pier_debris_widths?: number[];
  pier_debris_heights?: number[];
  ice_thickness?: number;
  /** `0` = none, `1` = constant thickness, `2` = reserved. */
  ice_mode?: number;
  deck_ice_thickness?: number;
  wspro_coeff?: number;
  coeff_contraction?: number;
  coeff_expansion?: number;
  pressure_coeff_inlet?: number;
  max_weir_submergence?: number;
  /** Pressure flow trigger criterion: `true` (default) = upstream energy grade line; `false` = upstream water surface elevation. */
  pressure_flow_use_energy?: boolean;
  skew_deg?: number;
  pier_stations?: number[];
  /** Tapered pier widths per pier (rating curve / standalone solve; no `bridge_` prefix). */
  pier_top_widths?: number[];
  pier_bottom_widths?: number[];
  pier_width_elevations?: number[][];
  pier_width_values?: number[][];
  pier_top_elevations?: number[];
  pier_base_elevations?: number[];
  pier_footing_top_elevations?: number[];
  pier_footing_widths?: number[];
  pier_footing_bottom_elevations?: number[];
  pier_nosing_lengths?: number[];
  pier_nosing_widths?: number[];
  deck_stations?: number[];
  deck_low_elevations?: number[];
  deck_high_elevations?: number[];
  ineffective_left_station?: number;
  ineffective_left_elevation?: number;
  ineffective_right_station?: number;
  ineffective_right_elevation?: number;
  /** Multi-block left ineffective stations (falls back to scalar `ineffective_left_station`). */
  ineffective_left_stations?: number[];
  ineffective_left_elevations?: number[];
  ineffective_right_stations?: number[];
  ineffective_right_elevations?: number[];
  ineffective_left_station_upstream?: number;
  ineffective_left_elevation_upstream?: number;
  ineffective_right_station_upstream?: number;
  ineffective_right_elevation_upstream?: number;
  ineffective_left_stations_upstream?: number[];
  ineffective_left_elevations_upstream?: number[];
  ineffective_right_stations_upstream?: number[];
  ineffective_right_elevations_upstream?: number[];
  ineffective_left_station_downstream?: number;
  ineffective_left_elevation_downstream?: number;
  ineffective_right_station_downstream?: number;
  ineffective_right_elevation_downstream?: number;
  ineffective_left_stations_downstream?: number[];
  ineffective_left_elevations_downstream?: number[];
  ineffective_right_stations_downstream?: number[];
  ineffective_right_elevations_downstream?: number[];
  channel_width?: number;
  manning_n?: number;
  num_slices?: number;
  xs_up?: CrossSection;
  xs_down?: CrossSection;
  /** Reach XS lateral `x` at bridge opening station 0. */
  opening_reach_station_origin?: number;
  /** Optional interior bridge cuts (US → DS); stored for future multi-segment hydraulics. */
  xs_internal?: CrossSection[];
  /** Unified roadway embankment (API v26). See `equations.md` §G2. */
  roadway_embankment?: BridgeRoadwayEmbankment;
}

export interface BridgeRatingCurveResult {
  q: number[];
  /** Upstream headwater (same role as culvert rating `wsel`). */
  wsel: number[];
  wsel_down: number[];
  flow_regimes: BridgeFlowRegime[];
  head_losses: number[];
}



export type BridgeFlowRegime = 'low_a' | 'low_b' | 'low_c' | 'pressure' | 'weir' | 'energy';

export interface WasmEnumEntry {
  code: number;
  name: string;
  description: string;
}

/** A flow or water level that changes with time. The first and last values hold before and after. */
export interface Hydrograph {
  /** 0 = flow, 1 = water level. */
  kind: 0 | 1;
  /** Seconds from the start, increasing. */
  times: number[];
  values: number[];
}

export interface LateralInflow {
  /** 0 = the main river, then the reaches that join it, as in `upstream`. */
  reach?: number;
  /** Enters just below the section at this station. */
  station: number;
  /** Spread evenly from `station` down to this one. */
  downstream_station?: number;
  times: number[];
  /** Negative values take water out. */
  flows: number[];
}

/** A pond with one level, filled and drained through lateral structures. */
export interface StorageArea {
  initial_wsel: number;
  elevations: number[];
  /** Volume (cubic feet or cubic metres) at each elevation. */
  volumes: number[];
  /** Lateral structures that lead to it: [reach, index in its `lateral_structures`]. */
  lateral_structures?: [number, number][];
  inflow?: Hydrograph;
}

export interface UnsteadyInputs {
  /** The river with its structures. Its steady profile is the initial state: for its own flows, or for
   * the hydrographs at time zero if `flow_rate` is 0. */
  reach: SteadyInputs;
  /** Seconds. */
  time_step: number;
  duration: number;
  /** Seconds; default: every time step. */
  output_interval?: number;
  /** For the main river, then every reach in `tributaries`, each followed by its own tributaries. */
  upstream: Hydrograph[];
  /** Default: the downstream boundary of `reach`. */
  downstream?: Hydrograph;
  lateral_inflows?: LateralInflow[];
  storage_areas?: StorageArea[];
  /** Weight of the new time level, 0.5 to 1 (default 1). */
  theta?: number;
  /** Reduces the inertia terms near critical flow, for rivers that are partly supercritical. */
  mixed_flow?: boolean;
  /** 0 = average conveyance, 1 = average friction slope (default), 2 = geometric, 3 = harmonic. */
  friction_slope_method?: 0 | 1 | 2 | 3;
  /** Height between the rows of the section property tables (default: 250 rows). */
  table_increment?: number;
}

/** Rows are output times, columns the sections as given. */
export interface UnsteadyReach {
  wsel: number[][];
  flow: number[][];
  velocity: number[][];
  /** Highest values over all time steps and when they occur (s). */
  max_wsel: number[];
  max_wsel_time: number[];
  max_flow: number[];
  max_flow_time: number[];
  /** Flow out of the river through each lateral structure. */
  lateral_flow?: number[][];
}

export interface UnsteadyResult {
  times: number[];
  /** In the order of `upstream`. */
  reaches: UnsteadyReach[];
  storage_area_wsel?: number[][];
  volume_in: number;
  volume_out: number;
  volume_stored: number;
  volume_error_percent: number;
  /** False if the simulation had to stop early; the results end there. */
  completed: boolean;
  warnings: string[];
}

export interface WasmApiMetadata {
  engine_version: string;
  api_version: number;
  entry_points: string[];
  field_naming: string;
  culvert_shape_types: WasmEnumEntry[];
  culvert_inlet_types: WasmEnumEntry[];
  culvert_control_types: CulvertControlType[];
  culvert_tier1_fields: {
    inputs: string[];
    outputs: string[];
  };
  culvert_tier2a_fields: {
    steady_outputs: string[];
    rating_curve_entry_point: string;
  };
  culvert_geometry_fields: {
    inputs: string[];
  };
  bridge_fields: {
    inputs: string[];
    flow_regimes: BridgeFlowRegime[];
    rating_curve_entry_point: string;
    /** Flattened keys for `computeBridgeRatingCurve` (not `bridge_*` prefixed). */
    rating_curve_inputs: string[];
    rating_curve_outputs: string[];
  };

}

/** Module exports from `pkg/stream1d.js` after `wasm-pack build --target web` */
export interface Streams1dWasmModule {
  default: (url?: string | URL) => Promise<unknown>;
  getEngineVersion: () => string;
  getWasmApiMetadata: () => WasmApiMetadata;
  validateSteadyInputs: (inputs: SteadyInputs) => SteadyValidationResult;
  solveSteady: (inputs: SteadyInputs) => SteadyResult;
  solveUnsteady: (inputs: UnsteadyInputs) => UnsteadyResult;
  computeCulvertRatingCurve: (inputs: CulvertRatingCurveInputs) => CulvertRatingCurveResult;
  computeBridgeRatingCurve: (inputs: BridgeRatingCurveInputs) => BridgeRatingCurveResult;
}
