use crate::geometry::{
    flow_area_for_row, geometry_row_at_elevation, section_needs_dynamic_geometry,
    specific_force_at_elevation, CrossSection, DensifyReachModifierPolicy, GeometryRow,
    GeometryTable, IneffectiveFlowAreas,
};
use crate::utils::{UnitSystem, CFS_TO_CMS, FT_TO_M, G_METRIC};

/// Input parameters for the steady-state solver.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct SteadyInputs {
    /// Cross-sections defining the river reach.
    pub cross_sections: Vec<CrossSection>,
    /// Flow rate (in cfs if unit_system is USCustomary, cms if Metric).
    pub flow_rate: f64,
    /// Cross-section specific flow rates (matching cross_sections 1-to-1).
    #[serde(default)]
    pub flow_rates: Option<Vec<f64>>,
    /// Number of uniform vertical intervals to slice cross-sections (default 100).
    pub num_slices: Option<usize>,
    /// Contraction loss coefficient (default 0.1).
    pub coeff_contraction: Option<f64>,
    /// Expansion loss coefficient (default 0.3).
    pub coeff_expansion: Option<f64>,
    /// Flow regime (0 = Subcritical, 1 = Supercritical, 2 = Mixed).
    pub regime: u8,
    /// Downstream WSEL boundary condition (optional, in user units).
    pub downstream_wsel: Option<f64>,
    /// Upstream WSEL boundary condition (optional, in user units).
    pub upstream_wsel: Option<f64>,
    /// Maximum distance between adjacent sections before automatic interpolation (optional, in user units).
    pub max_spacing: Option<f64>,
    /// Reach modifier inheritance on `max_spacing` interior nodes: 0=none, 1=upstream, 2=downstream, 3=nearest.
    #[serde(default)]
    pub densify_reach_modifier_policy: Option<u8>,
    /// Culvert stations (optional)
    #[serde(default)]
    pub culvert_stations: Option<Vec<f64>>,
    /// Culvert shape types (optional, 0 = Circular, 1 = Box, 2 = Arch)
    #[serde(default)]
    pub culvert_shape_types: Option<Vec<i32>>,
    /// Culvert spans/diameters (optional, in feet/meters)
    #[serde(default)]
    pub culvert_spans: Option<Vec<f64>>,
    /// Culvert rises (optional, in feet/meters)
    #[serde(default)]
    pub culvert_rises: Option<Vec<f64>>,
    /// Culvert Manning's n roughness coefficients (optional)
    #[serde(default)]
    pub culvert_roughness_ns: Option<Vec<f64>>,
    /// Culvert lengths (optional, in feet/meters)
    #[serde(default)]
    pub culvert_lengths: Option<Vec<f64>>,
    /// Culvert entrance loss coefficients Ke (optional)
    #[serde(default)]
    pub culvert_entrance_loss_coeffs: Option<Vec<f64>>,
    /// Culvert exit loss coefficients Kx (optional)
    #[serde(default)]
    pub culvert_exit_loss_coeffs: Option<Vec<f64>>,
    /// Culvert number of barrels (optional)
    #[serde(default)]
    pub culvert_barrels: Option<Vec<i32>>,
    /// Culvert Manning's n roughness coefficients for bottom/sediment (optional)
    #[serde(default)]
    pub culvert_roughness_n_bottoms: Option<Vec<f64>>,
    /// Culvert depths to use bottom roughness n (optional, in feet/meters)
    #[serde(default)]
    pub culvert_depth_bottom_ns: Option<Vec<f64>>,
    /// Culvert depths blocked/filled with sediment (optional, in feet/meters)
    #[serde(default)]
    pub culvert_depth_blockeds: Option<Vec<f64>>,
    /// FHWA inlet type per culvert (0 = legacy Ke threshold; see culvert solver docs).
    #[serde(default)]
    pub culvert_inlet_types: Option<Vec<i32>>,
    /// Optional upstream culvert invert elevation per culvert (defaults to adjacent section bed).
    #[serde(default)]
    pub culvert_z_ups: Option<Vec<f64>>,
    /// Optional downstream culvert invert elevation per culvert (defaults to adjacent section bed).
    #[serde(default)]
    pub culvert_z_downs: Option<Vec<f64>>,
    /// Roadway/embankment crest elevation for overtopping weir per culvert (optional).
    #[serde(default)]
    pub culvert_crest_elevs: Option<Vec<f64>>,
    /// Weir discharge coefficient per culvert (default 2.6 US / 1.44 metric).
    #[serde(default)]
    pub culvert_weir_coeffs: Option<Vec<f64>>,
    /// Effective weir length per culvert (default span × num_barrels).
    #[serde(default)]
    pub culvert_weir_lengths: Option<Vec<f64>>,
    /// Barrel skew angle in degrees from normal to flow (0 = no skew), per culvert.
    #[serde(default)]
    pub culvert_skew_angles: Option<Vec<f64>>,
    /// Open barrels per culvert (≤ `culvert_barrels`). Omit to use all barrels.
    #[serde(default)]
    pub culvert_active_barrels: Option<Vec<i32>>,
    /// Per-barrel span/diameter per culvert (length = open barrels). Omit entries to use `culvert_spans`.
    #[serde(default)]
    pub culvert_barrel_spans: Option<Vec<Vec<f64>>>,
    /// Per-barrel rise per culvert (length = open barrels). Omit entries to use `culvert_rises`.
    #[serde(default)]
    pub culvert_barrel_rises: Option<Vec<Vec<f64>>>,
    /// Upstream bounding cross-section river station per culvert (HEC-RAS inline structure reach).
    #[serde(default)]
    pub culvert_approach_reach_stations: Option<Vec<f64>>,
    /// Downstream bounding cross-section river station per culvert.
    #[serde(default)]
    pub culvert_departure_reach_stations: Option<Vec<f64>>,
    /// Custom shape table Y-values per culvert
    #[serde(default)]
    pub culvert_custom_shape_tbl_ys: Option<Vec<Vec<f64>>>,
    /// Custom shape table Area-values per culvert
    #[serde(default)]
    pub culvert_custom_shape_tbl_areas: Option<Vec<Vec<f64>>>,
    /// Custom shape table Perimeter-values per culvert
    #[serde(default)]
    pub culvert_custom_shape_tbl_perimeters: Option<Vec<Vec<f64>>>,
    /// Custom shape table Top Width-values per culvert
    #[serde(default)]
    pub culvert_custom_shape_tbl_top_widths: Option<Vec<Vec<f64>>>,
    /// Roadway profile stations per culvert (optional).
    #[serde(default)]
    pub culvert_roadway_stations: Option<Vec<Vec<f64>>>,
    /// Roadway profile elevations per culvert (optional).
    #[serde(default)]
    pub culvert_roadway_elevations: Option<Vec<Vec<f64>>>,
    /// FHWA HDS-5 chart number per culvert (optional).
    #[serde(default)]
    pub culvert_chart_numbers: Option<Vec<i32>>,
    /// FHWA HDS-5 scale number per culvert (optional).
    #[serde(default)]
    pub culvert_scale_numbers: Option<Vec<i32>>,
    /// Tapered inlet type per culvert (0 = None, 1 = Side-Tapered, 2 = Slope-Tapered) (optional).
    #[serde(default)]
    pub culvert_tapered_types: Option<Vec<i32>>,
    /// Tapered inlet face span/width per culvert (optional).
    #[serde(default)]
    pub culvert_tapered_face_spans: Option<Vec<f64>>,
    /// Tapered inlet face rise/height per culvert (optional).
    #[serde(default)]
    pub culvert_tapered_face_rises: Option<Vec<f64>>,
    /// Tapered inlet vertical drop (fall) from face/crest to throat per culvert (optional).
    #[serde(default)]
    pub culvert_tapered_falls: Option<Vec<f64>>,
    /// Tapered inlet crest weir length for overtopping crest control per culvert (optional).
    #[serde(default)]
    pub culvert_tapered_crest_weir_lengths: Option<Vec<f64>>,
    /// Tapered inlet crest discharge coefficient per culvert (optional).
    #[serde(default)]
    pub culvert_tapered_crest_weir_coeffs: Option<Vec<f64>>,
    /// Tapered inlet face control FHWA HDS-5 chart number per culvert (optional).
    #[serde(default)]
    pub culvert_tapered_face_chart_numbers: Option<Vec<i32>>,
    /// Tapered inlet face control FHWA HDS-5 scale number per culvert (optional).
    #[serde(default)]
    pub culvert_tapered_face_scale_numbers: Option<Vec<i32>>,
    /// Tapered inlet throat control FHWA HDS-5 chart number per culvert (optional).
    #[serde(default)]
    pub culvert_tapered_throat_chart_numbers: Option<Vec<i32>>,
    /// Tapered inlet throat control FHWA HDS-5 scale number per culvert (optional).
    #[serde(default)]
    pub culvert_tapered_throat_scale_numbers: Option<Vec<i32>>,


    /// Inline structure stations (optional)
    #[serde(default)]
    pub inline_structure_stations: Option<Vec<f64>>,
    /// Inline structure width/length (optional, in feet/meters)
    #[serde(default)]
    pub inline_structure_lengths: Option<Vec<f64>>,
    /// Inline structure crest elevations (optional, in feet/meters)
    #[serde(default)]
    pub inline_structure_crest_elevs: Option<Vec<f64>>,
    /// Inline structure weir discharge coefficients (optional)
    #[serde(default)]
    pub inline_structure_weir_coeffs: Option<Vec<f64>>,
    /// Inline structure weir lengths (optional, in feet/meters)
    #[serde(default)]
    pub inline_structure_weir_lengths: Option<Vec<f64>>,
    /// Upstream bounding cross-section river station per inline structure (optional)
    #[serde(default)]
    pub inline_structure_approach_reach_stations: Option<Vec<f64>>,
    /// Downstream bounding cross-section river station per inline structure (optional)
    #[serde(default)]
    pub inline_structure_departure_reach_stations: Option<Vec<f64>>,
    /// Roadway profile stations per inline structure (optional).
    #[serde(default)]
    pub inline_structure_roadway_stations: Option<Vec<Vec<f64>>>,
    /// Roadway profile elevations per inline structure (optional).
    #[serde(default)]
    pub inline_structure_roadway_elevations: Option<Vec<Vec<f64>>>,
    /// Gate groups per inline structure (optional). A structure with gates and a weir length of 0
    /// has no weir.
    #[serde(default)]
    pub inline_structure_gates: Option<Vec<Vec<crate::solvers::gates::GateGroup>>>,
    /// Crest shape per inline structure: 0 = broad-crested (default), 1 = ogee, 2 = sharp-crested.
    #[serde(default)]
    pub inline_structure_weir_shapes: Option<Vec<i32>>,
    /// Ogee crests: the head for which the weir coefficient holds.
    #[serde(default)]
    pub inline_structure_design_heads: Option<Vec<f64>>,
    /// True when the crest profile uses the horizontal positions of the cross section upstream.
    /// Ground above the crest then closes it, as in HEC-RAS.
    #[serde(default)]
    pub inline_structure_crest_on_section: Option<Vec<bool>>,

    /// Stations where bridges are located (in user units, e.g. feet or meters)
    #[serde(default)]
    pub bridge_stations: Option<Vec<f64>>,
    /// Elevation of the lowest point of the bridge deck at each bridge
    #[serde(default)]
    pub bridge_low_chords: Option<Vec<f64>>,
    /// Elevation of the top of the roadway deck at each bridge
    #[serde(default)]
    pub bridge_high_chords: Option<Vec<f64>>,
    /// Thickness/width of a single pier at each bridge
    #[serde(default)]
    pub bridge_pier_widths: Option<Vec<f64>>,
    /// Number of piers at each bridge
    #[serde(default)]
    pub bridge_num_piers: Option<Vec<i32>>,
    /// Pier shape classification (0 = Square, 1 = Semicircular, 2 = Twin Cylinders, 3 = Sharp/Triangular)
    #[serde(default)]
    pub bridge_pier_shapes: Option<Vec<i32>>,
    /// Weir discharge coefficient Cw for overtopping flow (e.g., default 2.6 US, 1.44 Metric)
    #[serde(default)]
    pub bridge_weir_coeffs: Option<Vec<f64>>,
    /// Orifice discharge coefficient Cd for pressure flow (e.g., default 0.5 or 0.6)
    #[serde(default)]
    pub bridge_orifice_coeffs: Option<Vec<f64>>,
    /// Total horizontal width blocked by left + right abutments at each bridge (perpendicular to flow).
    #[serde(default)]
    pub bridge_abutment_block_widths: Option<Vec<f64>>,
    /// Left abutment width per bridge (perpendicular to flow). With right widths, overrides legacy total.
    #[serde(default)]
    pub bridge_abutment_left_widths: Option<Vec<f64>>,
    #[serde(default)]
    pub bridge_abutment_right_widths: Option<Vec<f64>>,
    /// Outer-face station in opening coordinates (default: opening left/right edge).
    #[serde(default)]
    pub bridge_abutment_left_stations: Option<Vec<f64>>,
    #[serde(default)]
    pub bridge_abutment_right_stations: Option<Vec<f64>>,
    /// Constant top elevation per bridge (omit for full-height abutment).
    #[serde(default)]
    pub bridge_abutment_left_top_elevations: Option<Vec<f64>>,
    #[serde(default)]
    pub bridge_abutment_right_top_elevations: Option<Vec<f64>>,
    /// Piecewise top profile per bridge `[bridge][point]` (≥ 2 points).
    #[serde(default)]
    pub bridge_abutment_left_top_profile_stations: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    pub bridge_abutment_left_top_profile_elevations: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    pub bridge_abutment_right_top_profile_stations: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    pub bridge_abutment_right_top_profile_elevations: Option<Vec<Vec<f64>>>,
    /// Low-flow method per bridge: 0 = auto, 1 = Yarnell, 2 = momentum, 3 = energy, 4 = WSPRO.
    #[serde(default)]
    pub bridge_low_flow_methods: Option<Vec<i32>>,
    /// High-flow method per bridge: 0 = pressure/weir, 1 = energy.
    #[serde(default)]
    pub bridge_high_flow_methods: Option<Vec<i32>>,
    /// Pressure flow trigger criterion per bridge: true = upstream energy grade line (default),
    /// false = upstream water surface elevation (HEC-RAS "Use EG for Pressure Criteria").
    #[serde(default)]
    pub bridge_pressure_flow_use_energy: Option<Vec<bool>>,
    /// Include the channel friction force term in bridge momentum calculations (`Add Friction` in
    /// HEC-RAS; defaults to true when omitted).
    #[serde(default)]
    pub bridge_momentum_add_friction: Option<Vec<bool>>,
    /// Include the channel bed weight term in bridge momentum calculations (`Add Weight` in HEC-RAS;
    /// defaults to true when omitted).
    #[serde(default)]
    pub bridge_momentum_add_weight: Option<Vec<bool>>,
    /// Reach length through each bridge for friction (user units). 0 uses interval spacing.
    #[serde(default)]
    pub bridge_lengths: Option<Vec<f64>>,
    /// Friction weighting per bridge: 0 = opening only (default), 1 = HEC-RAS approach + opening + departure.
    #[serde(default)]
    pub bridge_friction_weighting: Option<Vec<i32>>,
    /// Override approach friction length per bridge (user units). 0 = auto from river stations.
    #[serde(default)]
    pub bridge_approach_friction_lengths: Option<Vec<f64>>,
    /// Override departure friction length per bridge (user units). 0 = auto from river stations.
    #[serde(default)]
    pub bridge_departure_friction_lengths: Option<Vec<f64>>,
    /// Net opening area multiplier per bridge (0–1]. Omit or `1.0` = no extra blockage.
    #[serde(default)]
    pub bridge_opening_blockage_factors: Option<Vec<f64>>,
    /// Floating pier debris total width per bridge `[bridge][pier]` (opening coordinates).
    #[serde(default)]
    pub bridge_pier_debris_widths: Option<Vec<Vec<f64>>>,
    /// Floating pier debris height below WSEL per bridge `[bridge][pier]`.
    #[serde(default)]
    pub bridge_pier_debris_heights: Option<Vec<Vec<f64>>>,
    /// Constant ice thickness through opening per bridge (user units).
    #[serde(default)]
    pub bridge_ice_thicknesses: Option<Vec<f64>>,
    /// Ice mode per bridge: `0` = none, `1` = constant thickness, `2` = reserved.
    #[serde(default)]
    pub bridge_ice_modes: Option<Vec<i32>>,
    /// Roadway ice lowering weir crest per bridge (user units).
    #[serde(default)]
    pub bridge_deck_ice_thicknesses: Option<Vec<f64>>,
    /// Bridge computation per bridge: 1 = HEC-RAS four-section method between the cross sections
    /// above and below the bridge (default when omitted), 0 = legacy single-interval opening
    /// method (deprecated opt-in; emits a warning). With 1, deck and pier stations are
    /// cross-section stations.
    #[serde(default)]
    pub bridge_computation_methods: Option<Vec<i32>>,
    /// Distance from the cross section above the bridge to the upstream deck face (method 1).
    #[serde(default)]
    pub bridge_upstream_distances: Option<Vec<f64>>,
    /// Deck outline on the downstream face `[bridge][point]` (method 1). Defaults to the upstream one.
    #[serde(default)]
    pub bridge_deck_stations_downstream: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    pub bridge_deck_low_elevations_downstream: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    pub bridge_deck_high_elevations_downstream: Option<Vec<Vec<f64>>>,
    /// Pier drag coefficient for the momentum method (method 1). Defaults from the pier shape.
    #[serde(default)]
    pub bridge_pier_drag_coeffs: Option<Vec<f64>>,
    /// Yarnell pier shape coefficient K (method 1). Defaults from the pier shape.
    #[serde(default)]
    pub bridge_yarnell_coeffs: Option<Vec<f64>>,
    /// Lowest elevation of flow over the road (method 1). 0 uses the lowest high chord.
    #[serde(default)]
    pub bridge_min_weir_elevations: Option<Vec<f64>>,
    /// WSPRO contracted-opening discharge coefficient C per bridge (typical 0.7-0.9).
    /// Omit or pass 0 to compute C from the HEC-RAS Appendix D WSPRO tables.
    #[serde(default)]
    pub bridge_wspro_coeffs: Option<Vec<f64>>,
    /// WSPRO abutment opening type per bridge: 1 (vertical), 2 (sloping emb / vertical abut),
    /// 3 (sloping emb & spill-through abut), 4 (sloping emb / vertical abut / wingwalls).
    #[serde(default)]
    pub bridge_wspro_abutment_types: Option<Vec<i32>>,
    /// WSPRO embankment side slope H:V per bridge (e.g., 1.0, 1.5, 2.0; default 1.0).
    #[serde(default)]
    pub bridge_wspro_embankment_slopes: Option<Vec<f64>>,
    /// WSPRO approach cross-section centroid station aligned with bridge center (user units).
    #[serde(default)]
    pub bridge_wspro_approach_centroids: Option<Vec<Option<f64>>>,
    /// WSPRO continuous piers (true, Table D-19) vs pile bents (false, Table D-20; default false).
    #[serde(default)]
    pub bridge_wspro_piers_continuous: Option<Vec<bool>>,
    /// WSPRO geometric mean friction slope flag per bridge (default true).
    #[serde(default)]
    pub bridge_wspro_use_geom_mean_sf: Option<Vec<bool>>,
    /// WSPRO left/right embankment top elevations per bridge (user units; default from deck).
    #[serde(default)]
    pub bridge_wspro_top_elevations_left: Option<Vec<Option<f64>>>,
    #[serde(default)]
    pub bridge_wspro_top_elevations_right: Option<Vec<Option<f64>>>,
    /// WSPRO left/right abutment toe elevations per bridge (user units; default from abutments).
    #[serde(default)]
    pub bridge_wspro_toe_elevations_left: Option<Vec<Option<f64>>>,
    #[serde(default)]
    pub bridge_wspro_toe_elevations_right: Option<Vec<Option<f64>>>,
    /// WSPRO abutment width along flow per bridge (user units; default deck width).
    #[serde(default)]
    pub bridge_wspro_abutment_widths: Option<Vec<Option<f64>>>,
    /// WSPRO Type 4 wingwall angle in degrees per bridge.
    #[serde(default)]
    pub bridge_wspro_wingwall_angles: Option<Vec<Option<f64>>>,
    /// Bridge roadway weir shape per bridge: 0 = broad-crested (default), 1 = ogee.
    #[serde(default)]
    pub bridge_weir_shapes: Option<Vec<i32>>,
    /// Sluice-gate pressure coefficient when only upstream is submerged. 0 = auto (HEC-RAS Y3/Z).
    #[serde(default)]
    pub bridge_pressure_flow_coeffs_inlet: Option<Vec<f64>>,
    /// Max weir submergence ratio before switching to energy method (default 0.98).
    #[serde(default)]
    pub bridge_max_weir_submergence: Option<Vec<f64>>,
    /// Deck profile stations across opening per bridge `[bridge][point]` (user units).
    #[serde(default)]
    pub bridge_deck_stations: Option<Vec<Vec<f64>>>,
    /// Low chord elevation at each deck station `[bridge][point]`.
    #[serde(default)]
    pub bridge_deck_low_elevations: Option<Vec<Vec<f64>>>,
    /// High chord elevation at each deck station `[bridge][point]`.
    #[serde(default)]
    pub bridge_deck_high_elevations: Option<Vec<Vec<f64>>>,
    /// Bridge ineffective stations (`s` frame). See `docs/reference/equations.md` §H0.
    #[serde(
        default,
        deserialize_with = "crate::geometry::ineffective_serde::deserialize_bridge_block_arrays",
        serialize_with = "crate::geometry::ineffective_serde::serialize_bridge_block_arrays"
    )]
    pub bridge_ineffective_left_stations: Option<Vec<Vec<f64>>>,
    /// Activation elevations for left ineffective blocks per bridge `[bridge][block]`.
    #[serde(
        default,
        deserialize_with = "crate::geometry::ineffective_serde::deserialize_bridge_block_arrays",
        serialize_with = "crate::geometry::ineffective_serde::serialize_bridge_block_arrays"
    )]
    pub bridge_ineffective_left_elevations: Option<Vec<Vec<f64>>>,
    /// Right ineffective-flow stations per bridge `[bridge][block]`.
    #[serde(
        default,
        deserialize_with = "crate::geometry::ineffective_serde::deserialize_bridge_block_arrays",
        serialize_with = "crate::geometry::ineffective_serde::serialize_bridge_block_arrays"
    )]
    pub bridge_ineffective_right_stations: Option<Vec<Vec<f64>>>,
    /// Activation elevations for right ineffective blocks per bridge `[bridge][block]`.
    #[serde(
        default,
        deserialize_with = "crate::geometry::ineffective_serde::deserialize_bridge_block_arrays",
        serialize_with = "crate::geometry::ineffective_serde::serialize_bridge_block_arrays"
    )]
    pub bridge_ineffective_right_elevations: Option<Vec<Vec<f64>>>,
    /// Upstream-face left ineffective stations (falls back to `bridge_ineffective_left_stations`).
    #[serde(
        default,
        deserialize_with = "crate::geometry::ineffective_serde::deserialize_bridge_block_arrays",
        serialize_with = "crate::geometry::ineffective_serde::serialize_bridge_block_arrays"
    )]
    pub bridge_ineffective_left_stations_upstream: Option<Vec<Vec<f64>>>,
    /// Upstream-face left ineffective elevations (falls back to `bridge_ineffective_left_elevations`).
    #[serde(
        default,
        deserialize_with = "crate::geometry::ineffective_serde::deserialize_bridge_block_arrays",
        serialize_with = "crate::geometry::ineffective_serde::serialize_bridge_block_arrays"
    )]
    pub bridge_ineffective_left_elevations_upstream: Option<Vec<Vec<f64>>>,
    #[serde(
        default,
        deserialize_with = "crate::geometry::ineffective_serde::deserialize_bridge_block_arrays",
        serialize_with = "crate::geometry::ineffective_serde::serialize_bridge_block_arrays"
    )]
    pub bridge_ineffective_right_stations_upstream: Option<Vec<Vec<f64>>>,
    #[serde(
        default,
        deserialize_with = "crate::geometry::ineffective_serde::deserialize_bridge_block_arrays",
        serialize_with = "crate::geometry::ineffective_serde::serialize_bridge_block_arrays"
    )]
    pub bridge_ineffective_right_elevations_upstream: Option<Vec<Vec<f64>>>,
    /// Downstream-face ineffective blocks (each falls back to legacy shared fields).
    #[serde(
        default,
        deserialize_with = "crate::geometry::ineffective_serde::deserialize_bridge_block_arrays",
        serialize_with = "crate::geometry::ineffective_serde::serialize_bridge_block_arrays"
    )]
    pub bridge_ineffective_left_stations_downstream: Option<Vec<Vec<f64>>>,
    #[serde(
        default,
        deserialize_with = "crate::geometry::ineffective_serde::deserialize_bridge_block_arrays",
        serialize_with = "crate::geometry::ineffective_serde::serialize_bridge_block_arrays"
    )]
    pub bridge_ineffective_left_elevations_downstream: Option<Vec<Vec<f64>>>,
    #[serde(
        default,
        deserialize_with = "crate::geometry::ineffective_serde::deserialize_bridge_block_arrays",
        serialize_with = "crate::geometry::ineffective_serde::serialize_bridge_block_arrays"
    )]
    pub bridge_ineffective_right_stations_downstream: Option<Vec<Vec<f64>>>,
    #[serde(
        default,
        deserialize_with = "crate::geometry::ineffective_serde::deserialize_bridge_block_arrays",
        serialize_with = "crate::geometry::ineffective_serde::serialize_bridge_block_arrays"
    )]
    pub bridge_ineffective_right_elevations_downstream: Option<Vec<Vec<f64>>>,
    /// Bridge skew from normal to flow, degrees per bridge (0–59°).
    #[serde(default)]
    pub bridge_skew_angles: Option<Vec<f64>>,
    /// Per-pier skew angle relative to flow direction, degrees `[bridge][pier]` (0–59°).
    /// Four-section bridges project pier width as `w * cos(theta) + L_deck * sin(theta)` (HEC-RAS Ch. 5).
    #[serde(default)]
    pub bridge_pier_skew_angles: Option<Vec<Vec<f64>>>,
    /// Pier centerline stations across opening per bridge `[bridge][pier]` (deck station frame).
    #[serde(default)]
    pub bridge_pier_stations: Option<Vec<Vec<f64>>>,
    /// Four-section bridges: the same piers at the downstream face, where their stations differ.
    #[serde(default)]
    pub bridge_pier_stations_downstream: Option<Vec<Vec<f64>>>,
    /// Pier top width (perpendicular to flow) per bridge `[bridge][pier]` — linear taper with `bridge_pier_bottom_widths`.
    #[serde(default)]
    pub bridge_pier_top_widths: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    pub bridge_pier_bottom_widths: Option<Vec<Vec<f64>>>,
    /// Piecewise pier width profile elevations per bridge `[bridge][pier][point]` (absolute elevation, strictly increasing).
    #[serde(default)]
    pub bridge_pier_width_elevations: Option<Vec<Vec<Vec<f64>>>>,
    #[serde(default)]
    pub bridge_pier_width_values: Option<Vec<Vec<Vec<f64>>>>,
    /// Optional cap/base elevations for top/bottom pair (omit when using width profile).
    #[serde(default)]
    pub bridge_pier_top_elevations: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    pub bridge_pier_base_elevations: Option<Vec<Vec<f64>>>,
    /// Footing top elevation per bridge `[bridge][pier]` (bottom of shaft / top of pile cap).
    #[serde(default)]
    pub bridge_pier_footing_top_elevations: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    pub bridge_pier_footing_widths: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    pub bridge_pier_footing_bottom_elevations: Option<Vec<Vec<f64>>>,
    /// Upstream nosing length per bridge `[bridge][pier]` (perpendicular to flow).
    #[serde(default)]
    pub bridge_pier_nosing_lengths: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    pub bridge_pier_nosing_widths: Option<Vec<Vec<f64>>>,
    /// Deck vent left station per bridge `[bridge][vent]` (opening `s` frame).
    #[serde(default)]
    pub bridge_deck_vent_left_stations: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    pub bridge_deck_vent_right_stations: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    pub bridge_deck_vent_stations: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    pub bridge_deck_vent_widths: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    pub bridge_deck_vent_invert_elevations: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    pub bridge_deck_vent_soffit_elevations: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    pub bridge_deck_vent_discharge_coefficients: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    pub bridge_deck_vent_types: Option<Vec<Vec<i32>>>,
    /// HEC-RAS BU (bridge upstream face) cross section per bridge. Overrides reach US geometry.
    #[serde(default)]
    pub bridge_upstream_cross_sections: Option<Vec<Option<CrossSection>>>,
    /// HEC-RAS BD (bridge downstream face) cross section per bridge.
    #[serde(default)]
    pub bridge_downstream_cross_sections: Option<Vec<Option<CrossSection>>>,
    /// Optional interior bridge cuts per bridge `[bridge][section]`, ordered US → DS.
    #[serde(default)]
    pub bridge_internal_cross_sections: Option<Vec<Vec<CrossSection>>>,
    /// Reach XS lateral `x` at bridge opening station 0 per bridge.
    #[serde(default)]
    pub bridge_opening_reach_station_origins: Option<Vec<Option<f64>>>,
    /// Opening ↔ reach anchor mode per bridge: 0 = BU left `x`, 1 = reach river station, 2 = explicit lateral `x`.
    #[serde(default)]
    pub bridge_opening_anchor_modes: Option<Vec<i32>>,
    /// Longitudinal reach river station (user units) for anchor mode 1 per bridge.
    #[serde(default)]
    pub bridge_opening_anchor_reach_stations: Option<Vec<Option<f64>>>,
    /// Explicit approach (upstream) cross section per bridge — HEC-RAS section 4 equivalent.
    #[serde(default)]
    pub bridge_approach_cross_sections: Option<Vec<Option<crate::geometry::CrossSection>>>,
    /// Explicit departure (downstream exit) cross section per bridge.
    #[serde(default)]
    pub bridge_departure_cross_sections: Option<Vec<Option<crate::geometry::CrossSection>>>,
    /// Reach river station of approach cut when `bridge_approach_cross_sections` is omitted.
    #[serde(default)]
    pub bridge_approach_reach_stations: Option<Vec<Option<f64>>>,
    /// Reach river station of departure cut when `bridge_departure_cross_sections` is omitted.
    #[serde(default)]
    pub bridge_departure_reach_stations: Option<Vec<Option<f64>>>,
    /// Guide banks on approach cut (reach lateral `x`); used when not on `CrossSection.guide_banks`.
    #[serde(default)]
    pub bridge_approach_guide_banks: Option<Vec<Option<crate::geometry::GuideBanks>>>,
    /// Guide banks on departure cut (reach lateral `x`).
    #[serde(default)]
    pub bridge_departure_guide_banks: Option<Vec<Option<crate::geometry::GuideBanks>>>,
    /// Unified roadway embankment per bridge (API v26). Composes deck, abutment, ineffective, blocked.
    #[serde(default)]
    pub bridge_roadway_embankments:
        Option<Vec<Option<crate::solvers::bridge_roadway_compose::BridgeRoadwayEmbankment>>>,
    /// Opening-frame embankment blocked tops composed from `bridge_roadway_embankments` (runtime).
    #[serde(default, skip_serializing)]
    pub(crate) bridge_composed_embankment_blocked:
        Option<Vec<Option<crate::solvers::bridge_roadway_compose::ComposedEmbankmentBlocked>>>,

    /// Speeds up the many solutions of the same structures in an unsteady simulation (runtime).
    #[serde(skip)]
    pub(crate) structure_memory: Option<std::sync::Arc<crate::solvers::memory::StructureMemory>>,

    /// Downstream boundary condition type (0 = Known WSEL, 1 = Critical Depth, 2 = Normal Depth, 3 = Rating Curve)
    #[serde(default)]
    pub downstream_bc_type: Option<i32>,
    /// Downstream friction slope for normal depth boundary condition
    #[serde(default)]
    pub downstream_bc_slope: Option<f64>,
    /// Downstream rating curve flows
    #[serde(default)]
    pub downstream_bc_rating_q: Option<Vec<f64>>,
    /// Downstream rating curve water surface elevations
    #[serde(default)]
    pub downstream_bc_rating_wsel: Option<Vec<f64>>,

    /// Upstream boundary condition type (0 = Known WSEL, 1 = Critical Depth, 2 = Normal Depth, 3 = Rating Curve)
    #[serde(default)]
    pub upstream_bc_type: Option<i32>,
    /// Upstream friction slope for normal depth boundary condition
    #[serde(default)]
    pub upstream_bc_slope: Option<f64>,
    /// Upstream rating curve flows
    #[serde(default)]
    pub upstream_bc_rating_q: Option<Vec<f64>>,
    /// Upstream rating curve water surface elevations
    #[serde(default)]
    pub upstream_bc_rating_wsel: Option<Vec<f64>>,

    /// Left levee stations per cross section (optional, in user units)
    #[serde(default)]
    pub levee_left_stations: Option<Vec<f64>>,
    /// Left levee elevations per cross section (optional, in user units)
    #[serde(default)]
    pub levee_left_elevations: Option<Vec<f64>>,
    /// Right levee stations per cross section (optional, in user units)
    #[serde(default)]
    pub levee_right_stations: Option<Vec<f64>>,
    /// Right levee elevations per cross section (optional, in user units)
    #[serde(default)]
    pub levee_right_elevations: Option<Vec<f64>>,

    /// Left overbank distance from each cross section to the next one downstream (user units,
    /// `cross_sections` order). The channel distance is the station difference. Missing, zero or
    /// negative values use the channel distance.
    #[serde(default)]
    pub reach_lengths_left: Option<Vec<f64>>,
    /// Right overbank distance from each cross section to the next one downstream.
    #[serde(default)]
    pub reach_lengths_right: Option<Vec<f64>>,
    /// Friction slope averaging between sections: 0 = average conveyance (default),
    /// 1 = average friction slope, 2 = geometric mean, 3 = harmonic mean,
    /// 4 = program selected (HEC-RAS automatic choice by flow regime and friction slope trend).
    #[serde(default)]
    pub friction_slope_method: Option<u8>,
    /// Critical depth search method: 0 = HEC-RAS parabolic search (`CRIT_PAR`) with automatic
    /// fallback to global minimum energy scan (default), 1 = global minimum energy table scan,
    /// 2 = HEC-RAS Multiple Critical Depth Search (`CRIT_SEC`, `Secant Critical Depth`).
    #[serde(default)]
    pub critical_depth_method: Option<u8>,
    /// Water surface calculation tolerance (`Std Step Tol`, in user units; default 0.01 ft).
    #[serde(default)]
    pub std_step_tol: Option<f64>,
    /// Critical depth calculation tolerance (`Critical Tol`, in user units; default 0.01 ft).
    #[serde(default)]
    pub critical_tol: Option<f64>,
    /// Maximum number of standard step trials (`Num of Std Step Trials`; default 20).
    #[serde(default)]
    pub max_std_step_trials: Option<usize>,
    /// Maximum difference tolerance for minimum-error acceptance (`Max Error Tol`, in user units;
    /// default 0.30 ft).
    #[serde(default)]
    pub max_error_tol: Option<f64>,
    /// Whether HEC-RAS's `Calc Critical at every XS` plan option is enabled (default false).
    /// When enabled, critical depth is known before `STD_REAL` begins and subcritical Trial 0
    /// enforces the `ws_crit + 0.05 * yc` floor unconditionally.
    #[serde(default)]
    pub calc_critical_always: Option<bool>,

    /// Optional tributary reach joining the main channel (steady subcritical today).
    #[serde(default)]
    pub tributary_cross_sections: Option<Vec<CrossSection>>,
    /// Tributary inflow (same units as `flow_rate`) added at the junction.
    #[serde(default)]
    pub tributary_flow_rate: Option<f64>,
    /// Main-channel station where the tributary mouth connects (must match a main cross-section).
    #[serde(default)]
    pub junction_main_station: Option<f64>,
    /// Junction method: 0 = the same water level in all three reaches (default), 1 = the HEC-RAS
    /// energy method, with friction, contraction and expansion losses across the junction,
    /// 2 = the HEC-RAS momentum method.
    #[serde(default)]
    pub junction_method: Option<i32>,
    /// Distance from the tributary's last section to the junction section, for the energy and
    /// momentum methods. The main-stem distance is the station difference.
    #[serde(default)]
    pub junction_tributary_length: Option<f64>,
    /// Angles (degrees) of the tributary and of the main river above the junction to the flow
    /// below it, for the momentum method.
    #[serde(default)]
    pub junction_tributary_angle: Option<f64>,
    #[serde(default)]
    pub junction_main_angle: Option<f64>,

    /// Any number of reaches that join this one. Use these or the single `tributary_*` reach above.
    #[serde(default)]
    pub tributaries: Option<Vec<Tributary>>,

    /// Weirs and gates along the side of the river.
    #[serde(default)]
    pub lateral_structures: Option<Vec<crate::solvers::lateral::LateralStructure>>,
    /// Whether the flow through lateral structures leaves the river (default true). When false it
    /// is only reported.
    #[serde(default)]
    pub lateral_flow_removed: Option<bool>,
}

/// A reach that joins another one at a cross section of that reach.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Tributary {
    /// The reach with its own sections, flows, structures and `tributaries`. Its level at the
    /// mouth comes from the junction, so its downstream boundary is not used.
    pub reach: Box<SteadyInputs>,
    /// Station of the cross section it joins, the first one below the junction.
    pub junction_station: f64,
    /// 0 = same water level, 1 = energy, 2 = momentum. Reaches that join at the same station use
    /// the method of the first one.
    #[serde(default)]
    pub junction_method: i32,
    /// Distance from the last section of the reach to the junction section.
    #[serde(default)]
    pub junction_length: f64,
    /// Angle (degrees) between this reach and the flow below the junction (momentum method).
    #[serde(default)]
    pub angle: f64,
    /// The same angle for the river above the junction.
    #[serde(default)]
    pub main_angle: f64,
}

/// Output results from the steady-state solver.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SteadyResult {
    /// Solved water surface elevations (WSEL) at each cross-section (in user units).
    pub wsel: Vec<f64>,
    /// Critical depth elevations (y_c + z_min) at each cross-section (in user units).
    pub critical_wsel: Vec<f64>,
    /// Velocity values at each cross-section (in user units, ft/s or m/s).
    pub velocity: Vec<f64>,
    /// Flow areas at each cross-section (in user units, ft^2 or m^2).
    pub area: Vec<f64>,
    /// Froude numbers at each cross-section.
    pub froude: Vec<f64>,
    /// Top width of flow at each cross-section (in user units).
    pub top_width: Vec<f64>,
    /// Energy grade line friction slope (dimensionless) at each cross-section.
    pub eg_slope: Vec<f64>,
    /// Conditions that make parts of the profile approximate. Empty for a clean solution.
    #[serde(default)]
    pub warnings: Vec<String>,
    /// Flow type per bridge solved with the four-section method: `low_a`, `low_b`, `low_c`,
    /// `pressure`, `weir` or `energy`. Empty for other bridges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bridge_flow_types: Option<Vec<String>>,
    /// Flow over the road per bridge solved with the four-section method (user units).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bridge_q_weirs: Option<Vec<f64>>,
    /// Tributary reach WSEL at each tributary cross-section (if a junction was modeled).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tributary_wsel: Option<Vec<f64>>,
    /// Tributary reach velocity at each tributary cross-section.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tributary_velocity: Option<Vec<f64>>,
    /// Tributary reach Froude number at each tributary cross-section.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tributary_froude: Option<Vec<f64>>,
    /// Results of every reach in `tributaries`, in the same order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tributaries: Option<Vec<SteadyResult>>,
    /// Flow through every one of `lateral_structures`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lateral_structures: Option<Vec<crate::solvers::lateral::LateralFlow>>,
    /// Flow at each cross section after the lateral structures (only with `lateral_structures`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section_flow_rates: Option<Vec<f64>>,
    /// Controlling mechanism per culvert: `"inlet"`, `"outlet"`, or `"overtopping"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub culvert_control_types: Option<Vec<String>>,
    /// Tier 2a — inlet-control headwater per culvert (user units).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub culvert_wsel_inlet: Option<Vec<f64>>,
    /// Tier 2a — outlet-control headwater per culvert (user units).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub culvert_wsel_outlet: Option<Vec<f64>>,
    /// Tier 2a — barrel discharge per culvert (user units).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub culvert_q_barrels: Option<Vec<f64>>,
    /// Tier 2a — weir discharge when overtopping per culvert (user units).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub culvert_q_weirs: Option<Vec<f64>>,
    /// Tier 2a — flow depth in barrel at downstream end (user units).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub culvert_barrel_depths: Option<Vec<f64>>,
    /// Tier 2a — mean barrel velocity (user units).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub culvert_barrel_velocities: Option<Vec<f64>>,
    /// Tier 2a — barrel Froude number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub culvert_barrel_froude: Option<Vec<f64>>,
    /// Solved upstream water surface elevation per inline structure (user units).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inline_structure_wsel_inlet: Option<Vec<f64>>,
    /// Solved downstream water surface elevation per inline structure (user units).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inline_structure_wsel_outlet: Option<Vec<f64>>,
    /// Solved weir discharge per inline structure (user units).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inline_structure_q_weirs: Option<Vec<f64>>,
    /// Flow through the gates per inline structure (user units).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inline_structure_q_gates: Option<Vec<f64>>,
}

impl GeometryTable {
    /// Calculates momentum force (Specific Force) SF = beta * Q^2 / (g * A) + A * y_bar
    pub fn calculate_specific_force(&self, elev: f64, q: f64) -> f64 {
        let row = self.interpolate(elev);
        if row.area < 1e-6 {
            return f64::INFINITY;
        }
        let area_moment = self.calculate_area_moment(elev);
        (row.beta * q * q) / (G_METRIC * row.area) + area_moment
    }
}

/// Critical depth search method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CriticalDepthMethod {
    /// HEC-RAS default: 3-point parabolic search (`CRIT_PAR`) with automatic fallback to
    /// global minimum energy search when parabolic search fails to converge.
    Parabolic,
    /// Global minimum specific energy scan over the geometry lookup table.
    GlobalMin,
    /// HEC-RAS Multiple Critical Depth Search (`CRIT_SEC`, `Secant Critical Depth` plan option).
    Secant,
}

impl CriticalDepthMethod {
    fn from_option(value: Option<u8>) -> Self {
        match value.unwrap_or(0) {
            1 => Self::GlobalMin,
            2 => Self::Secant,
            _ => Self::Parabolic,
        }
    }
}

/// HEC-RAS parabolic critical-depth search (`CRIT_PAR`, Hydraulic Reference Manual Ch. 2).
///
/// Evaluates specific energy `E(w) = w + α(w) Q² / (2 g A_flow(w)²)` on a 3-point equally spaced
/// stencil `(w1, w1 + h, w1 + 2h)` and steps to the fitted parabola's minimum with 70% relaxation
/// toward `w1` whenever energy rises. Returns `Some(yc)` (depth above `z_min`) on convergence or
/// `None` when it fails to converge so the caller falls back to `minimum_energy_depth`.
fn parabolic_critical_depth(
    energy: impl Fn(f64) -> f64,
    z_min: f64,
    start_depth: f64,
    crit_tol_m: f64,
) -> Option<f64> {
    // HEC-RAS default Critical Tol = 0.01 ft (0.003048 m).
    // Level-6 CRIT_PAR logs (both default 0.01 ft and tight 0.0001 ft plans) show energy tol
    // X = max(crit_tol, 0.01 ft), WSEL tol Y = 2 * crit_tol, and starting offset delta0 = 0.01 ft.
    let crit_tol_m = if crit_tol_m.is_finite() && crit_tol_m > 0.0 {
        crit_tol_m
    } else {
        0.01 * FT_TO_M
    };
    let energy_tol_m = crit_tol_m.max(0.01 * FT_TO_M);
    let wsel_tol_m = 2.0 * crit_tol_m;
    let delta0_m = 0.01 * FT_TO_M;
    let min_htinc_m = crit_tol_m.min(0.01 * FT_TO_M);
    // Allow extra evaluations when Critical Tol is tightened below the 0.01 ft default.
    let max_ntry: usize = if crit_tol_m < 0.005 * FT_TO_M { 80 } else { 60 };
    // Cap on consecutive 70% relaxation sub-steps per outer parabolic iteration
    // (CRITCREK.LOG RS 3 uses 7 evaluations IPAR 5..11 and sits on the 0.01 ft energy edge;
    // 20 avoids prematurely aborting borderline double-precision convergence).
    const MAX_DAMP_STEPS: usize = 20;

    if !start_depth.is_finite() || start_depth <= 1e-6 {
        return None;
    }

    let min_wsel = z_min + delta0_m;
    let mut w1 = z_min + start_depth + delta0_m;
    let mut e1 = energy(w1);
    if !e1.is_finite() {
        return None;
    }

    let mut ntry: usize = 2; // matches HEC-RAS CRIT_PAR log NTRY=2 at initial evaluation
    while ntry < max_ntry {
        // Level-6 CRIT_PAR log uses HTINC = 0.05 * (WSEL1 - z_min - 0.01 ft) at each new
        // 3-point stencil (IPAR=3). Clamp below to min_htinc_m so the stencil never collapses.
        let htinc = (0.05 * (w1 - min_wsel)).max(min_htinc_m);
        let e2 = energy(w1 + htinc);
        let e3 = energy(w1 + 2.0 * htinc);
        ntry += 2;
        if !e2.is_finite() || !e3.is_finite() {
            return None;
        }

        let d1 = e2 - e1;
        let d2 = e3 - e2;
        let dd = d2 - d1;

        // Convex upward (dd > 0): parabolic vertex at u = 0.5 - d1 / dd, clamped to [-10, +10]
        // (verified against CRITCREK.LOG RS 1 NTRY 20 and RS 4 NTRY 5 where u clamps at +10).
        // Concave down or flat (dd <= 0): step +/-10 * htinc along -sign(d1)
        // (verified against RS 2 NTRY 8, RS 3 NTRY 14, RS 7 NTRY 20).
        let u = if dd > 1e-12 {
            (0.5 - d1 / dd).clamp(-10.0, 10.0)
        } else if d1 < 0.0 {
            10.0
        } else {
            -10.0
        };

        let mut w_new = (w1 + u * htinc).max(min_wsel);
        let mut accepted = false;
        let mut damp_steps = 0;

        while ntry < max_ntry && damp_steps <= MAX_DAMP_STEPS {
            let mut e_new = energy(w_new);
            ntry += 1;
            if !e_new.is_finite() {
                return None;
            }

            // Converged when |W_new - W1| < 2*crit_tol (Y) and |E_new - E1| < energy_tol (X),
            // verified on Critical Creek (0.01 ft) and A00/A16 tight (0.0001 ft) logs.
            // Reject and fall back to CRIT_SEC when velocity head exceeds HEC_CRIT_PAR_MAX_HV_FT.
            if (w_new - w1).abs() < wsel_tol_m && (e_new - e1).abs() < energy_tol_m {
                if e_new - w_new > HEC_CRIT_PAR_MAX_HV_M {
                    return None;
                }
                return Some((w_new - z_min).max(0.0));
            }

            if e_new <= e1 {
                // If a damped upward overshoot step lands right past a conveyance-drop ridge
                // (within wsel_tol_m) where energy jumped up by > energy_tol_m, step back onto
                // the lower-energy side of the ridge instead of entering a higher-energy pocket.
                if damp_steps > 0 && w_new > w1 + wsel_tol_m {
                    let w_back = w_new - wsel_tol_m;
                    let e_back = energy(w_back);
                    if e_back.is_finite() && e_back < e_new - energy_tol_m {
                        w_new = w_back;
                        e_new = e_back;
                    }
                }
                w1 = w_new;
                e1 = e_new;
                accepted = true;
                break;
            }

            // Energy rose above EG1: damp 70% back toward WSEL1 (IPAR = 6, 7, ...).
            w_new = (w_new + 0.7 * (w1 - w_new)).max(min_wsel);
            damp_steps += 1;
        }

        if !accepted {
            return None;
        }
    }

    None
}

/// Depth of minimum specific energy `y + αQ²/(2gA²)`, or `None` when it is not inside the table.
///
/// Overbanks make α change with depth and can give several local minima; this scans the table
/// elevations for the global minimum energy (used as fallback when `CRIT_PAR` fails to converge,
/// or when `critical_depth_method == 1`), evaluating exact section properties when `xs_metric` is
/// available.
fn minimum_energy_depth(
    table: &GeometryTable,
    xs_metric: Option<&CrossSection>,
    q: f64,
) -> Option<f64> {
    let energy = |elev: f64| {
        let row = geometry_row_at_elevation(table, xs_metric, elev, None, None);
        let area = flow_area_for_row(&row);
        if area < 1e-6 {
            return f64::INFINITY;
        }
        elev + row.alpha * (q / area).powi(2) / (2.0 * G_METRIC)
    };
    let rows: Vec<&GeometryRow> = table.rows.iter().chain(&table.above).collect();
    let best = (0..rows.len())
        .min_by(|&a, &b| energy(rows[a].elevation).total_cmp(&energy(rows[b].elevation)))?;
    if best == 0 || best + 1 == rows.len() {
        return None;
    }
    let (mut low, mut high) = (rows[best - 1].elevation, rows[best + 1].elevation);
    for _ in 0..50 {
        let third = (high - low) / 3.0;
        if energy(low + third) < energy(high - third) {
            high -= third;
        } else {
            low += third;
        }
    }
    Some(0.5 * (low + high) - rows[0].elevation)
}

/// Depth of critical flow via HEC-RAS's slice/secant method (`CRIT_SEC`, Hydraulic Reference
/// Manual Ch. 2).
///
/// Slices each elevation segment (partitioned at active levee crest and non-permanent ineffective
/// trigger elevations) into uniform ~25-slice intervals matching HEC-RAS's secant table so
/// sub-slice geometry ripples cannot create spurious minima, and returns the first
/// (lowest-elevation) valid local minimum. At each discontinuity break `zl`, HEC-RAS's `CRIT_SEC`
/// evaluates the 0.01 ft secant cliff offset `dw = h * s2 / (s2 - s1)` (`h = 0.01 ft`,
/// `s1 = (E(zl + h) - E(zl-)) / h`, `s2 = (E(zl + 2h) - E(zl + h)) / h`), filtering out cliff
/// minima within `4 * crit_tol` of `zl` as break artifacts unless no valid minimum exists
/// anywhere in the section (verified against HEC-RAS 7.0.2 level-6 logs across `Critical Tol`
/// 0.0001..0.00021 ft). Falls back to the lowest-energy cliff minimum or [`minimum_energy_depth`].
fn smooth_minimum_energy_depth(
    table: &GeometryTable,
    xs_metric: Option<&CrossSection>,
    q: f64,
    crit_tol_m: f64,
    unobstructed_40: bool,
) -> Option<f64> {
    let energy = |elev: f64| {
        let row = geometry_row_at_elevation(table, xs_metric, elev, None, None);
        let area = flow_area_for_row(&row);
        if area < 1e-6 {
            return f64::INFINITY;
        }
        elev + row.alpha * (q / area).powi(2) / (2.0 * G_METRIC)
    };
    let rows: Vec<&GeometryRow> = table.rows.iter().chain(&table.above).collect();
    if rows.len() < 3 {
        return minimum_energy_depth(table, xs_metric, q);
    }
    let z_min = rows[0].elevation;
    let z_survey_max = table
        .rows
        .last()
        .map_or(rows[rows.len() - 1].elevation, |r| r.elevation);
    let z_max = rows[rows.len() - 1].elevation;
    let eps = 0.005 * FT_TO_M;

    // Build continuous elevation regions split only at true discontinuities (active levee crests,
    // non-permanent ineffective triggers, and the survey top), matching HEC-RAS's CRIT_SEC slice
    // table: lower zone zt = z_min + 1.5 * (max(z_LB, z_RB) - z_min), 35 slices below zt (or
    // floor(35 * (zl - z_min) / (zt - z_min)) when a break zl lies below zt), and a 0.20 * h_zone
    // threshold for splitting a segment at zt.
    let bank_max_elev = xs_metric
        .and_then(|xs| xs.max_bank_elevation())
        .or(table.bank_min)
        .filter(|&b| b.is_finite() && b > z_min + 0.5 && b < z_survey_max - 0.5);
    let bank_min_elev = xs_metric
        .and_then(|xs| xs.min_bank_elevation())
        .or(table.bank_min)
        .filter(|&b| b.is_finite() && b > z_min + 0.5 && b < z_survey_max - 0.5);
    let chan_zone_top = bank_max_elev
        .map(|b| z_min + 1.5 * (b - z_min))
        .filter(|&z| z > z_min + 4.0 * eps && z < z_survey_max - 4.0 * eps);

    let mut breaks: Vec<f64> = [table.levee_left, table.levee_right]
        .into_iter()
        .flatten()
        .filter_map(|(x, z)| z.or_else(|| xs_metric.and_then(|xs| xs.ground_elevation_at(x))))
        .filter(|&z| z.is_finite() && z > z_min + 4.0 * eps && z < z_survey_max - 4.0 * eps)
        .collect();
    if let Some(xs) = xs_metric {
        if let Some(ref ineff) = xs.ineffective_flow_areas {
            breaks.extend(
                ineff
                    .non_permanent_elevations()
                    .filter(|&z| z.is_finite() && z > z_min + 4.0 * eps && z < z_survey_max - 4.0 * eps),
            );
        }
    }
    breaks.sort_by(f64::total_cmp);
    breaks.dedup_by(|a, b| (*a - *b).abs() < 4.0 * eps);

    let push_uniform = |grid: &mut Vec<f64>, a: f64, b: f64, n: usize| {
        if n == 0 || b - a <= 1e-6 {
            return;
        }
        let start = if grid.is_empty() { 0 } else { 1 };
        let step = (b - a) / n as f64;
        for k in start..=n {
            grid.push((a + k as f64 * step).min(b));
        }
    };

    let has_breaks = !breaks.is_empty();
    let mut regions: Vec<(Vec<f64>, Option<f64>)> = Vec::new();
    let mut lo = z_min + eps;
    for (idx, zl) in breaks.into_iter().enumerate() {
        let mut grid = Vec::new();
        let hi = zl - eps;
        if hi > lo + 2.0 * eps {
            if idx == 0 {
                if let Some(zt) = chan_zone_top {
                    let h_zone = zt - z_min;
                    if zl < zt {
                        let n = (35.0 * (zl - z_min) / h_zone).floor().clamp(2.0, 35.0) as usize;
                        push_uniform(&mut grid, lo, hi, n);
                    } else if zl - zt >= 0.20 * h_zone {
                        push_uniform(&mut grid, lo, zt, 35);
                        push_uniform(&mut grid, zt, hi, 15);
                    } else {
                        push_uniform(&mut grid, lo, hi, 35);
                    }
                } else {
                    push_uniform(&mut grid, lo, hi, 24);
                }
            } else {
                push_uniform(&mut grid, lo, hi, 15);
            }
        }
        regions.push((grid, Some(zl)));
        lo = zl + eps;
    }
    if z_survey_max > lo + 2.0 * eps {
        let mut grid = Vec::new();
        if unobstructed_40 && !has_breaks {
            // Level-6 Secant Critical Depth (CRIT_SEC) logs without levee/ineff breaks slice
            // [z_min, z_t] into 40 intervals and [z_t, z_survey_max] into 40 intervals (or 40
            // across the full section when no interior bank zone exists).
            if let Some(zt) = chan_zone_top.filter(|&z| z > lo + 2.0 * eps && z < z_survey_max - 2.0 * eps) {
                push_uniform(&mut grid, lo, zt, 40);
                push_uniform(&mut grid, zt, z_survey_max, 40);
            } else {
                push_uniform(&mut grid, lo, z_survey_max, 40);
            }
        } else {
            let zone_split = chan_zone_top
                .or(bank_min_elev)
                .filter(|&b| b > lo + 0.5 && b < z_survey_max - 0.5);
            if let Some(bt) = zone_split {
                push_uniform(&mut grid, lo, bt, 20);
                push_uniform(&mut grid, bt, z_survey_max, 15);
            } else {
                push_uniform(&mut grid, lo, z_survey_max, 25);
            }
        }
        regions.push((grid, None));
        lo = z_survey_max;
    }
    if z_max > lo + 2.0 * eps {
        let mut grid = Vec::new();
        push_uniform(&mut grid, lo, z_max, 25);
        regions.push((grid, None));
    }

    let cliff_h = 0.01 * FT_TO_M;
    let cliff_tol = 4.0 * crit_tol_m;
    let multi_min_energy_margin = HEC_CRIT_SEC_MULTI_MIN_MARGIN_M;
    let levee_cliff_barrier_max = HEC_CRIT_SEC_LEVEE_CLIFF_BARRIER_M;
    let mut valid_minima: Vec<(f64, f64, Option<f64>)> = Vec::new();
    let mut cliff_fallback: Option<(f64, f64)> = None;

    for (grid, break_after) in regions {
        if grid.len() >= 3 {
            let samples: Vec<(f64, f64)> = grid.into_iter().map(|w| (w, energy(w))).collect();
            let refine_interval = |mut low: f64, mut high: f64| {
                for _ in 0..60 {
                    let third = (high - low) / 3.0;
                    if energy(low + third) < energy(high - third) {
                        high -= third;
                    } else {
                        low += third;
                    }
                }
                0.5 * (low + high)
            };
            // Check for a smooth local minimum inside the first sub-interval (e.g. just above a
            // levee crest where the true minimum lies within one slice of the levee elevation).
            if samples[0].1.is_finite()
                && samples[1].1.is_finite()
                && samples[0].1 < samples[1].1
            {
                let w_min = refine_interval(samples[0].0, samples[1].0);
                let e_min = energy(w_min);
                if w_min > samples[0].0 + 1e-4 && e_min < samples[0].1 {
                    valid_minima.push((w_min, e_min, None));
                }
            }
            for k in 1..samples.len() - 1 {
                let e_prev = samples[k - 1].1;
                let e_curr = samples[k].1;
                let e_next = samples[k + 1].1;
                if e_curr.is_finite()
                    && e_prev.is_finite()
                    && e_next.is_finite()
                    && e_curr <= e_prev
                    && e_curr < e_next
                {
                    // Follow HEC-RAS CRIT_SEC's local downhill basin from `samples[k]` so a
                    // secondary micro-dip across a local inflection inside `[k-1, k+1]` (such as
                    // Wailupe .54* where slice 27 at 31.063 slopes downhill to 31.0929) does not
                    // jump backward to an unrelated sub-slice dip.
                    let w_k = samples[k].0;
                    let half_step = (0.5 * crit_tol_m)
                        .min(0.25 * (samples[k + 1].0 - w_k).min(w_k - samples[k - 1].0));
                    let (ref_lo, ref_hi) = if half_step > 1e-7 {
                        let e_r = energy(w_k + half_step);
                        let e_l = energy(w_k - half_step);
                        if e_r.is_finite() && e_r < e_curr {
                            (w_k, samples[k + 1].0)
                        } else if e_l.is_finite() && e_l < e_curr {
                            (samples[k - 1].0, w_k)
                        } else {
                            (samples[k - 1].0, samples[k + 1].0)
                        }
                    } else {
                        (samples[k - 1].0, samples[k + 1].0)
                    };
                    let w_min = refine_interval(ref_lo, ref_hi);
                    let e_min = energy(w_min);
                    if e_min.is_finite() {
                        valid_minima.push((w_min, e_min, None));
                    }
                }
            }
        }
        if let Some(zl) = break_after {
            let e0 = energy(zl - 1e-7);
            let e_plus = energy(zl + 1e-7);
            let e1 = energy(zl + cliff_h);
            let e2 = energy(zl + 2.0 * cliff_h);
            let has_levee = table.levee_left.is_some() || table.levee_right.is_some();
            if has_levee
                && e_plus.is_finite()
                && e1.is_finite()
                && e2.is_finite()
                && e1 < e_plus
                && e1 < e2
                && (e2 - e1) > 0.05 * FT_TO_M
            {
                // Smooth local minimum within 2*cliff_h above a levee crest followed by a sharp
                // floodplain-bench energy jump (e.g. Wailupe 0.51 at 1.5x P3 where EG dips to
                // 29.905 at 28.000 before jumping +0.46 ft to 30.367 at 28.010).
                let mut low = zl + 1e-7;
                let mut high = zl + 2.0 * cliff_h;
                for _ in 0..40 {
                    let third = (high - low) / 3.0;
                    if energy(low + third) < energy(high - third) {
                        high -= third;
                    } else {
                        low += third;
                    }
                }
                let w_cand = 0.5 * (low + high);
                let e_cand = energy(w_cand);
                if e_cand.is_finite() {
                    valid_minima.push((w_cand, e_cand, None));
                }
            } else if e0.is_finite()
                && e_plus.is_finite()
                && e1.is_finite()
                && e2.is_finite()
                && e_plus < e0
                && e_plus < e1
                && e1 < e2
            {
                let s1 = (e1 - e0) / cliff_h;
                let s2 = (e2 - e1) / cliff_h;
                if s1 < 0.0 && s2 > 0.0 {
                    let dw = cliff_h * s2 / (s2 - s1);
                    let w_cand = zl + dw;
                    let e_cand = energy(w_cand);
                    let activates_dry_overbank = {
                        let row_lo = geometry_row_at_elevation(table, xs_metric, zl - 1e-7, None, None);
                        let row_hi = geometry_row_at_elevation(table, xs_metric, zl + 1e-7, None, None);
                        (row_lo.conveyance_left <= 1e-9 && row_hi.conveyance_left > 1e-9)
                            || (row_lo.conveyance_right <= 1e-9 && row_hi.conveyance_right > 1e-9)
                    };
                    if e_cand.is_finite() {
                        if dw > cliff_tol {
                            valid_minima.push((w_cand, e_cand, None));
                        } else if activates_dry_overbank {
                            valid_minima.push((w_cand, e_cand, Some(e0)));
                        } else if cliff_fallback.is_none_or(|(_, best_e)| e_cand < best_e) {
                            cliff_fallback = Some((w_cand, e_cand));
                        }
                    }
                }
            }
        }
    }
    if let Some(&(mut best_w, mut best_e, _)) = valid_minima.first() {
        // HEC-RAS CRIT_SEC retains the lowest-elevation valid minimum unless a higher valid
        // minimum reduces total energy by more than 1.0 ft (and for dry-overbank levee cliffs,
        // the energy barrier up to the crest does not exceed 0.50 ft).
        for &(w, e, barrier_e0) in &valid_minima[1..] {
            let barrier_ok = barrier_e0.is_none_or(|e0| e0 - best_e < levee_cliff_barrier_max);
            if barrier_ok && e < best_e - multi_min_energy_margin {
                best_w = w;
                best_e = e;
            }
        }
        return Some(best_w - z_min);
    }
    if let Some((w_cliff, _)) = cliff_fallback {
        return Some(w_cliff - z_min);
    }
    minimum_energy_depth(table, xs_metric, q)
}

/// HEC-RAS `CRIT_PAR` flow-based floor on bank height used to cap the carried starting depth
/// (`0.9 * max(bank_height, floor(Q))`), driven by `HEC_CRIT_PAR_BANK_FLOOR_TABLE`.
fn crit_par_bank_floor_m(q_cms: f64) -> f64 {
    let q_cfs = q_cms.abs() / CFS_TO_CMS;
    let floor_ft = HEC_CRIT_PAR_BANK_FLOOR_TABLE
        .iter()
        .find(|&&(q_max, _)| q_cfs <= q_max)
        .map_or(HEC_CRIT_PAR_BANK_FLOOR_MAX_FT, |&(_, floor)| floor);
    floor_ft * FT_TO_M
}

/// Solves critical depth (yc) relative to bottom elevation with optional exact cross-section
/// geometry, critical-depth search method, and downstream-boundary starting-depth state.
///
/// Returns `(yc, next_carry_depth)`, where `next_carry_depth` is the depth carried into the next
/// upstream section's `CRIT_PAR` start (matching HEC-RAS's `CRITWS`, where each interior section
/// starts at `min(prev_yc_channel, 0.9 * bank_height)` when `CRIT_PAR` converged at the previous
/// section, or retains the previous starting depth when `CRIT_PAR` fell back to `CRIT_SEC`).
///
/// `xs_metric` (if provided) must already be in metric units.
fn solve_critical_depth_with_options(
    xs_metric: Option<&CrossSection>,
    table: &GeometryTable,
    q: f64,
    method: CriticalDepthMethod,
    is_downstream_boundary: bool,
    prev_carry_depth: Option<f64>,
    crit_tol_m: f64,
    parabolic_all_sections: bool,
) -> (f64, Option<f64>) {
    if table.rows.is_empty() || q.abs() <= 1e-9 {
        return (0.0, prev_carry_depth);
    }
    let y_min = table.rows[0].elevation;
    let y_max = table.rows[table.rows.len() - 1].elevation;
    let ch_min = xs_metric
        .and_then(|xs| xs.channel_min_elevation())
        .filter(|&c| c.is_finite() && c >= y_min)
        .unwrap_or(y_min);
    let has_levee = table.levee_left.is_some() || table.levee_right.is_some();
    let has_nonperm_ineff = xs_metric.is_some_and(|xs| {
        xs.ineffective_flow_areas
            .as_ref()
            .is_some_and(|i| i.has_non_permanent())
    });
    // Per HEC-RAS Ch. 2 and Level-6 logs (Wailupe, A08, A09), sections with levees or
    // non-permanent ineffective areas bypass parabolic CRIT_PAR and use slice/secant
    // critical-depth search; blocked-obstruction-only and permanent-ineffective-only sections
    // stay on CRIT_PAR.
    let force_secant = has_levee || has_nonperm_ineff;
    let needs_dynamic = xs_metric.is_some_and(|xs| section_needs_dynamic_geometry(xs, None));
    // With alpha = 1 and no clipped area, minimum energy is the exact Froude condition solved below.
    // Steady profile runs with HEC-RAS Parabolic Critical Depth still execute CRIT_PAR on all
    // sections (verified on level-6 lad_A02_critical logs, where CRIT_PAR's forward 3-point stencil
    // stops 0.027 ft below the exact Froude root at Q = 7000 cfs).
    let needs_energy_min = needs_dynamic
        || has_levee
        || table
            .rows
            .iter()
            .any(|row| row.alpha > 1.0 + 1e-9 || row.active_area + 1e-6 < row.area);

    let mut next_carry = prev_carry_depth;
    let mut crit_par_failed = false;
    if method == CriticalDepthMethod::Secant {
        if let Some(depth) = smooth_minimum_energy_depth(table, xs_metric, q, crit_tol_m, true) {
            let yc_ch = ((y_min + depth) - ch_min).max(0.0);
            return (depth, Some(yc_ch));
        }
    }
    if method == CriticalDepthMethod::Parabolic && !force_secant && (parabolic_all_sections || needs_energy_min) {
        // HEC-RAS seeds CRIT_PAR from min(z_LB, z_RB); fall back to table top when no
        // overbank subdivision is defined or banks sit at/below bed.
        let bank_min = xs_metric
            .and_then(|xs| xs.min_bank_elevation())
            .or(table.bank_min)
            .filter(|&b| b > y_min + 1e-6)
            .unwrap_or(y_max);
        let bank_height = (bank_min - y_min).max(0.0);
        // Level-6 logs (Critical Creek, A00..A12) use 0.2 * bank_height at the downstream boundary
        // XS (STRWSE) and clamp the carried depth to [0.2 * bank_height, 0.9 * max(bank_height,
        // floor(Q))] at interior sections (BCKWTR). Whenever the resulting starting depth is
        // <= 1.0 ft (e.g. bank_height <= 5.0 ft with no deeper carried depth), HEC-RAS seeds
        // CRIT_PAR at the section midpoint 0.5 * (y_min + 0.01 ft + y_max).
        let floor_d = 0.2 * bank_height;
        let raw_start_depth = if is_downstream_boundary {
            floor_d
        } else {
            let cap = 0.9 * bank_height.max(crit_par_bank_floor_m(q));
            match prev_carry_depth {
                Some(prev) if prev > 1e-6 => prev.max(floor_d).min(cap),
                _ => cap,
            }
        };
        let midpoint_depth = 0.5 * (y_max - y_min - 0.01 * FT_TO_M);
        let start_depth = if raw_start_depth <= 1.0 * FT_TO_M + 1e-9 && midpoint_depth > raw_start_depth {
            midpoint_depth
        } else {
            raw_start_depth
        };
        let energy = |elev: f64| {
            let row = geometry_row_at_elevation(table, xs_metric, elev, None, None);
            let area = flow_area_for_row(&row);
            if area < 1e-6 {
                return f64::INFINITY;
            }
            elev + row.alpha * (q / area).powi(2) / (2.0 * G_METRIC)
        };
        if let Some(depth) = parabolic_critical_depth(energy, y_min, start_depth, crit_tol_m) {
            let yc_ch = ((y_min + depth) - ch_min).max(0.0);
            return (depth, Some(yc_ch));
        }
        // Parabolic search did not converge: automatically fall back to HEC-RAS CRIT_SEC
        // (with 1.0 ft multi-minimum energy margin) and keep start_depth as the carried depth
        // for the next section.
        crit_par_failed = true;
        next_carry = Some(start_depth);
    }

    if needs_energy_min {
        let fallback_depth = if force_secant {
            smooth_minimum_energy_depth(table, xs_metric, q, crit_tol_m, false)
        } else if crit_par_failed {
            smooth_minimum_energy_depth(table, xs_metric, q, crit_tol_m, true)
        } else {
            minimum_energy_depth(table, xs_metric, q)
        };
        if let Some(depth) = fallback_depth {
            if force_secant {
                let yc_ch = ((y_min + depth) - ch_min).max(0.0);
                next_carry = Some(yc_ch);
            }
            return (depth, next_carry);
        }
    }

    let survey_depth = (y_max - y_min).max(1.0);

    let mut low = 0.0;
    // Allow searching up to 3× the survey depth above the survey top so that
    // critical depth can be found even when Q exceeds the surveyed section limits.
    let mut high = (survey_depth * 4.0).max(10.0);
    let mut best_yc = 0.0;

    for _ in 0..60 {
        let mid = 0.5 * (low + high);
        let elev = y_min + mid;
        let row = geometry_row_at_elevation(table, xs_metric, elev, None, None);

        if row.area < 1e-6 {
            low = mid;
            continue;
        }

        // Fr^2 = Q^2 * T / (g * A^3)
        let fr_sq = (q * q * row.top_width) / (G_METRIC * row.area.powi(3));
        let f_val = 1.0 - fr_sq;

        if f_val.abs() < 1e-6 {
            best_yc = mid;
            break;
        }

        if f_val < 0.0 {
            // Supercritical (depth too small)
            low = mid;
        } else {
            // Subcritical (depth too big)
            high = mid;
        }
        best_yc = mid;
    }
    let yc_ch = ((y_min + best_yc) - ch_min).max(0.0);
    (best_yc, Some(yc_ch))
}

/// Solves critical depth (yc) relative to bottom elevation for a cross section lookup table.
pub fn solve_critical_depth_table(table: &GeometryTable, q: f64) -> f64 {
    solve_critical_depth_with_options(
        None,
        table,
        q,
        CriticalDepthMethod::Parabolic,
        false,
        None,
        HEC_STD_STEP_TOL,
        false,
    )
    .0
}

/// Solves critical depth (yc) relative to bottom elevation for a cross section.
pub fn solve_critical_depth(xs: &CrossSection, table: &GeometryTable, q: f64) -> f64 {
    let xs_metric = xs.to_metric();
    solve_critical_depth_with_options(
        Some(&xs_metric),
        table,
        q,
        CriticalDepthMethod::Parabolic,
        false,
        None,
        HEC_STD_STEP_TOL,
        false,
    )
    .0
}

/// Solves normal depth (yn) using exact section properties when `xs_metric` is provided.
/// Matches HEC-RAS `STRWSE` normal depth: brackets `[w_crit, y_max]` (or `[y_min, w_crit]` when
/// `K(w_crit) > target_k`), bisects until `|K(mid) - target_k| / target_k <= 0.5`, then refines
/// with regula falsi until `|K(w) - target_k| / target_k <= 0.001`.
/// Returns absolute WSEL in metric.
fn solve_normal_depth(
    xs_metric: Option<&CrossSection>,
    table: &GeometryTable,
    q: f64,
    slope: f64,
    critical_wsel: Option<f64>,
) -> f64 {
    if table.rows.is_empty() {
        return 0.0;
    }
    let y_min = table.rows[0].elevation;
    let y_max = table.rows[table.rows.len() - 1].elevation;
    if q.abs() <= 1e-12 {
        return y_min;
    }
    let slope_val = if slope <= 0.0 { 0.01 } else { slope };
    let target_k = q.abs() / slope_val.sqrt();
    let survey_depth = (y_max - y_min).max(1.0);
    let k_at = |elev: f64| geometry_row_at_elevation(table, xs_metric, elev, None, None).conveyance;

    let (mut lo, mut klo, mut hi, mut khi) = match critical_wsel {
        Some(wc) if wc.is_finite() && wc > y_min => {
            let kc = k_at(wc);
            if (kc - target_k).abs() <= 0.001 * target_k {
                return wc;
            }
            if kc < target_k {
                let l = wc;
                let kl = kc;
                let mut h = y_max;
                let mut kh = k_at(h);
                if h <= l || kh < target_k {
                    // When normal depth overtops the survey top (K(y_max) < target_k or
                    // w_crit >= y_max), HEC-RAS STRWSE keeps lo = w_crit and expands hi from
                    // w_crit + (w_crit - y_min) by doubling the span until K(hi) >= target_k.
                    let mut span = (wc - y_min).max(0.1 * survey_depth);
                    for _ in 0..30 {
                        h = wc + span;
                        kh = k_at(h);
                        if kh >= target_k {
                            break;
                        }
                        span *= 2.0;
                    }
                }
                (l, kl, h, kh)
            } else {
                (y_min, k_at(y_min), wc, kc)
            }
        }
        _ => {
            let mut l = y_min;
            let mut kl = k_at(l);
            let mut h = y_max;
            let mut kh = k_at(h);
            for _ in 0..30 {
                if kh >= target_k {
                    break;
                }
                l = h;
                kl = kh;
                h += survey_depth;
                kh = k_at(h);
            }
            (l, kl, h, kh)
        }
    };

    // Bisection phase: shrink bracket until midpoint conveyance is within 50% of target_k.
    for _ in 0..50 {
        let mid = 0.5 * (lo + hi);
        let km = k_at(mid);
        let rel = (km - target_k).abs() / target_k;
        if rel <= 0.001 {
            return mid;
        }
        if (hi - lo).abs() < 1e-9 {
            break;
        }
        if km < target_k {
            lo = mid;
            klo = km;
        } else {
            hi = mid;
            khi = km;
        }
        if rel <= 0.5 {
            break;
        }
    }

    // Regula falsi phase: linear interpolation in K until within 0.1% of target_k.
    // On strongly convex compound sections (where hi sits on a wide overbank with K(hi) >> target_k),
    // plain regula falsi can update only one endpoint repeatedly without shrinking the bracket;
    // break stagnation with a bisection step whenever the same side repeats 4 times in a row.
    let mut last_side: i8 = 0;
    let mut same_side_streak: usize = 0;
    for _ in 0..100 {
        let w = if same_side_streak >= 4 {
            same_side_streak = 0;
            0.5 * (lo + hi)
        } else if (khi - klo).abs() > 1e-12 {
            let cand = lo + (target_k - klo) / (khi - klo) * (hi - lo);
            if cand > lo && cand < hi {
                cand
            } else {
                0.5 * (lo + hi)
            }
        } else {
            0.5 * (lo + hi)
        };
        let kw = k_at(w);
        if (kw - target_k).abs() <= 0.001 * target_k {
            return w;
        }
        if (hi - lo).abs() < 1e-9 {
            break;
        }
        let side: i8 = if kw < target_k {
            lo = w;
            klo = kw;
            -1
        } else {
            hi = w;
            khi = kw;
            1
        };
        if side == last_side {
            same_side_streak += 1;
        } else {
            last_side = side;
            same_side_streak = 1;
        }
    }
    let mid = 0.5 * (lo + hi);
    if (klo - target_k).abs() <= 0.001 * target_k {
        return lo;
    }
    if (khi - target_k).abs() <= 0.001 * target_k {
        return hi;
    }
    if (k_at(mid) - target_k).abs() <= 0.001 * target_k {
        return mid;
    }
    // HEC-RAS STRWSE defaults to critical depth (WENT CRITICAL? T) when normal depth cannot
    // converge within 0.1% of target conveyance, e.g. when target K falls inside a conveyance
    // jump at a non-permanent ineffective trigger elevation.
    if let Some(wc) = critical_wsel.filter(|wc| wc.is_finite() && *wc > y_min) {
        return wc;
    }
    mid
}

/// Solves normal depth (yn) for a given cross section lookup table.
/// Returns absolute WSEL in metric.
pub fn solve_normal_depth_table(table: &GeometryTable, q: f64, slope: f64) -> f64 {
    solve_normal_depth(None, table, q, slope, None)
}

/// Interpolates stage-discharge coordinates to find boundary WSEL at flow rate Q (in user units).
/// Returns WSEL in user units, or None if coordinates are empty/invalid.
pub fn interpolate_rating_curve(q: f64, rating_q: &[f64], rating_wsel: &[f64]) -> Option<f64> {
    if rating_q.is_empty() || rating_wsel.is_empty() {
        return None;
    }
    // A curve of flow amounts also serves water that runs against the stations.
    let q = if rating_q.iter().all(|&r| r >= 0.0) { q.abs() } else { q };
    let n = rating_q.len().min(rating_wsel.len());
    if n == 0 {
        return None;
    }
    if n == 1 {
        return Some(rating_wsel[0]);
    }

    // Zip and sort by flow rate Q
    let mut pairs: Vec<(f64, f64)> = rating_q
        .iter()
        .zip(rating_wsel.iter())
        .take(n)
        .map(|(&qi, &wi)| (qi, wi))
        .collect();
    pairs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());

    // Clamp to nearest if out of bounds
    if q <= pairs[0].0 {
        return Some(pairs[0].1);
    }
    if q >= pairs[n - 1].0 {
        return Some(pairs[n - 1].1);
    }

    // Find interval and interpolate
    for i in 0..n - 1 {
        let q1 = pairs[i].0;
        let w1 = pairs[i].1;
        let q2 = pairs[i + 1].0;
        let w2 = pairs[i + 1].1;
        if q >= q1 && q <= q2 {
            let dq = q2 - q1;
            if dq.abs() < 1e-9 {
                return Some(w1);
            }
            let t = (q - q1) / dq;
            return Some(w1 + t * (w2 - w1));
        }
    }

    Some(pairs[0].1)
}

fn step_flow_area(
    row: &GeometryRow,
    use_channel: bool,
    ineffective: Option<&IneffectiveFlowAreas>,
) -> f64 {
    let has_ineffective =
        ineffective.filter(|i| i.is_configured()).is_some() || row.active_area + 1e-6 < row.area;
    if use_channel && row.channel_area > 1e-6 {
        if has_ineffective {
            row.active_channel_area
        } else {
            row.channel_area
        }
    } else {
        flow_area_for_row(row)
    }
}

/// Velocity distribution factor that goes with [`step_flow_area`]: one where the channel alone is
/// taken to carry the flow.
fn step_alpha(row: &GeometryRow, use_channel: bool) -> f64 {
    if use_channel && row.channel_area > 1e-6 { 1.0 } else { row.alpha }
}

/// Section next to a culvert or inline weir, with `channel_area` set to the active area divided
/// by `sqrt(alpha)` so its velocity head is `alpha * (Q / A_active)^2 / 2g`, matching HEC-RAS.
pub(crate) fn culvert_face_row(table: &GeometryTable, xs: Option<&CrossSection>, elev: f64) -> GeometryRow {
    full_section_face_row(table, xs, elev)
}

/// Full-section bounding face (e.g. upstream/downstream of an inline weir/gate structure),
/// using total active flow area divided by `sqrt(alpha)` so velocity head matches
/// `alpha * (Q / A_active)^2 / 2g`.
pub(crate) fn full_section_face_row(
    table: &GeometryTable,
    xs: Option<&CrossSection>,
    elev: f64,
) -> GeometryRow {
    let mut row = interpolate_step_row(table, xs, None, elev);
    row.channel_area = flow_area_for_row(&row) / row.alpha.max(1.0).sqrt();
    row
}

fn interpolate_step_row(
    table: &GeometryTable,
    xs: Option<&CrossSection>,
    ineffective: Option<&IneffectiveFlowAreas>,
    elev: f64,
) -> GeometryRow {
    geometry_row_at_elevation(table, xs, elev, ineffective, None)
}

/// Averaging method for the friction slope between two sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FrictionSlopeMethod {
    #[default]
    AverageConveyance,
    AverageSlope,
    GeometricMean,
    HarmonicMean,
    /// HEC-RAS "Program Selects Appropriate Method" (plan `Friction Slope Method= 0`):
    /// average friction slope when current section Sf > preceding section Sf (M1/S1/S2),
    /// harmonic mean in subcritical flow when Sf <= preceding (M2), and geometric mean
    /// in supercritical flow when Sf <= preceding (S3/M3).
    ProgramSelected,
}

impl FrictionSlopeMethod {
    pub fn from_option(v: Option<u8>) -> Self {
        match v {
            Some(1) => Self::AverageSlope,
            Some(2) => Self::GeometricMean,
            Some(3) => Self::HarmonicMean,
            Some(4) => Self::ProgramSelected,
            _ => Self::AverageConveyance,
        }
    }

    /// Representative friction slope between preceding section `(q1, k1)` and current section
    /// `(q2, k2)`, or `None` when there is no conveyance to average.
    pub(crate) fn slope(
        self,
        q1: f64,
        k1: f64,
        q2: f64,
        k2: f64,
        is_subcritical: bool,
    ) -> Option<f64> {
        if 0.5 * (k1 + k2) < 1e-9 {
            return None;
        }
        if self == Self::AverageConveyance {
            return Some((0.5 * (q1 + q2) / (0.5 * (k1 + k2))).powi(2));
        }
        if k1 < 1e-9 || k2 < 1e-9 {
            return None;
        }
        let (s1, s2) = ((q1 / k1).powi(2), (q2 / k2).powi(2));
        let chosen = match self {
            Self::ProgramSelected => {
                if s2 > s1 {
                    Self::AverageSlope
                } else if is_subcritical {
                    Self::HarmonicMean
                } else {
                    Self::GeometricMean
                }
            }
            other => other,
        };
        Some(match chosen {
            Self::AverageSlope => 0.5 * (s1 + s2),
            Self::GeometricMean => (s1 * s2).sqrt(),
            _ if s1 + s2 > 0.0 => 2.0 * s1 * s2 / (s1 + s2),
            _ => 0.0,
        })
    }
}

/// Distances, loss coefficients and friction averaging for the reach between two sections.
#[derive(Debug, Clone, Copy)]
pub struct StepReach {
    pub length_channel: f64,
    pub length_left: f64,
    pub length_right: f64,
    pub contraction: f64,
    pub expansion: f64,
    pub friction: FrictionSlopeMethod,
}

impl StepReach {
    /// Reach length weighted by the average discharge in the left overbank, channel and right
    /// overbank of the two sections.
    fn weighted_length(&self, q1: f64, row1: &GeometryRow, q2: f64, row2: &GeometryRow) -> f64 {
        if self.length_left == self.length_channel && self.length_right == self.length_channel {
            return self.length_channel;
        }
        let zone_flow = |zone: fn(&GeometryRow) -> f64| {
            [(q1, row1), (q2, row2)]
                .iter()
                .filter(|(_, row)| row.conveyance > 1e-9)
                .map(|(q, row)| q * zone(row) / row.conveyance)
                .sum::<f64>()
        };
        let total = zone_flow(|row| row.conveyance);
        if total <= 1e-12 {
            return self.length_channel;
        }
        let left = zone_flow(|row| row.conveyance_left) / total;
        let right = zone_flow(|row| row.conveyance_right) / total;
        left * self.length_left
            + right * self.length_right
            + (1.0 - left - right) * self.length_channel
    }
}

/// [`solve_step_varying_flow`] with the same discharge at both sections, equal overbank and
/// channel lengths, and loss coefficients taken from the upstream section when it has them.
pub fn solve_step(
    table1: &GeometryTable,
    xs1: Option<&CrossSection>,
    ineffective1: Option<&IneffectiveFlowAreas>,
    y1: f64, // WSEL 1
    table2: &GeometryTable,
    xs2: Option<&CrossSection>,
    ineffective2: Option<&IneffectiveFlowAreas>,
    z2_min: f64,
    yc2: f64,
    q: f64,
    length: f64,
    default_contraction: f64,
    default_expansion: f64,
    is_subcritical: bool,
    use_channel1: bool,
    use_channel2: bool,
) -> Option<f64> {
    let upstream = if is_subcritical { xs2 } else { xs1 };
    solve_step_varying_flow(
        table1,
        xs1,
        ineffective1,
        y1,
        table2,
        xs2,
        ineffective2,
        z2_min,
        yc2,
        q,
        q,
        &StepReach {
            length_channel: length,
            length_left: length,
            length_right: length,
            contraction: crate::geometry::ec_loss_coefficient(
                true,
                upstream,
                default_contraction,
                default_expansion,
            ),
            expansion: crate::geometry::ec_loss_coefficient(
                false,
                upstream,
                default_contraction,
                default_expansion,
            ),
            friction: FrictionSlopeMethod::default(),
        },
        is_subcritical,
        use_channel1,
        use_channel2,
    )
}

/// HEC-RAS "Water surface calculation tolerance" (`Std Step Tol`, default 0.01 ft = 0.003048 m).
const HEC_STD_STEP_TOL: f64 = 0.01 * FT_TO_M;

/// HEC-RAS default maximum number of standard step trials (`Num of Std Step Trials`, default 20).
const HEC_DEFAULT_MAX_TRIALS: usize = 20;

/// HEC-RAS "Maximum difference tolerance" (`Max Error Tol`, default 0.30 ft = 0.09144 m).
///
/// HEC-RAS Hydraulic Reference Manual, Chapter 2, "Computation Procedure"
/// (<https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/latest/theoretical-basis-for-one-dimensional-and-two-dimensional-hydrodynamic-calculations/1d-steady-flow-water-surface-profiles/computation-procedure>):
///
/// > "The program is constrained by a maximum number of iterations (the default is 20) for
/// > balancing the water surface. While the program is iterating, it keeps track of the water
/// > surface that produces the minimum amount of error between the assumed and computed values.
/// > This water surface is called the minimum error water surface. If the maximum number of
/// > iterations is reached before a balanced water surface is achieved, the program will then
/// > calculate critical depth (if this has not already been done). The program then checks to
/// > see if the error associated with the minimum error water surface is within a predefined
/// > tolerance (the default is 0.3 ft or 0.1 m). If the minimum error water surface has an
/// > associated error less than the predefined tolerance, and this water surface is on the
/// > correct side of critical depth, then the program will use this water surface as the final
/// > answer and set a warning message that it has done so. If the minimum error water surface
/// > has an associated error that is greater than the predefined tolerance, or it is on the
/// > wrong side of critical depth, the program will use critical depth as the final answer for
/// > the cross section and set a warning message that it has done so."
// ============================================================================
// Centralized HEC-RAS 7.0.2 CRIT_PAR / CRIT_SEC / WSCHECK / STD_REAL Constants
// (Audit M-3: every log-derived threshold documented in feet with its source
// level-6 log evidence and converted to SI meters in one place.)
// ============================================================================

/// `CRIT_PAR` velocity-head rejection threshold (15.0 ft): level-6 logs (`lad_A12_rectangular` P6
/// and velocity-head sweep) show HEC-RAS rejects `CRIT_PAR` and falls back to `CRIT_SEC` when
/// critical velocity head exceeds 15.0 ft (`14.916 ft` converges; `15.052 ft` falls back).
const HEC_CRIT_PAR_MAX_HV_FT: f64 = 15.0;
const HEC_CRIT_PAR_MAX_HV_M: f64 = HEC_CRIT_PAR_MAX_HV_FT * FT_TO_M;

/// `CRIT_PAR` flow-based bank-height floor breakpoints `(Q_max_cfs, floor_ft)` used to cap the
/// carried starting depth `0.9 * max(bank_height, floor(Q))`, verified against level-6 `CRIT_PAR`
/// logs across `lad_A05_drawdown_vary` / `A12` / `A16` at 1k, 10k, 50k, 100k, and 500k cfs.
const HEC_CRIT_PAR_BANK_FLOOR_TABLE: &[(f64, f64)] = &[
    (1_000.0, 1.5),
    (10_000.0, 2.5),
    (50_000.0, 5.0),
    (100_000.0, 12.5),
    (500_000.0, 25.0),
];
/// `CRIT_PAR` bank-height floor (ft) above `500,000 cfs`.
const HEC_CRIT_PAR_BANK_FLOOR_MAX_FT: f64 = 100.0;

/// `CRIT_SEC` multi-minimum energy reduction margin (1.0 ft): HEC-RAS retains the lowest-elevation
/// valid minimum unless a higher valid minimum lowers total energy by > 1.0 ft (`lad_A12_two_minima`
/// sweep: `Q=2640` `dE=0.996 ft` stays on lower min; `Q=2660` `dE=1.042 ft` switches to upper min).
const HEC_CRIT_SEC_MULTI_MIN_MARGIN_FT: f64 = 1.0;
const HEC_CRIT_SEC_MULTI_MIN_MARGIN_M: f64 = HEC_CRIT_SEC_MULTI_MIN_MARGIN_FT * FT_TO_M;

/// `CRIT_SEC` dry-overbank levee-crest cliff energy barrier cap (0.50 ft): verified on depressed-
/// overbank levee sweeps (`0.457 ft` switches to levee crest; `0.498 ft` stays on confined min).
const HEC_CRIT_SEC_LEVEE_CLIFF_BARRIER_FT: f64 = 0.50;
const HEC_CRIT_SEC_LEVEE_CLIFF_BARRIER_M: f64 = HEC_CRIT_SEC_LEVEE_CLIFF_BARRIER_FT * FT_TO_M;

/// `STD_REAL` secant denominator guard (0.01 ft): verified in both default (`0.01 ft`) and tight
/// (`0.0001 ft`) HEC-RAS 7.0.2 level-6 logs; falls back to 70% damping when `|de| < 0.01 ft` for `iter < 10`.
const HEC_SECANT_DE_GUARD_FT: f64 = 0.01;
const HEC_SECANT_DE_GUARD_M: f64 = HEC_SECANT_DE_GUARD_FT * FT_TO_M;

/// `WSCHECK` default maximum error tolerance (0.30 ft) and subcritical minimum-error clearance
/// above critical depth (`ws_comp > ws_crit + max_error_tol`; HEC-RAS Hydraulic Reference Manual Ch. 2).
const HEC_MAX_ERROR_TOL_FT: f64 = 0.30;
const HEC_MAX_ERROR_TOL: f64 = HEC_MAX_ERROR_TOL_FT * FT_TO_M;

/// HEC-RAS 7.0.2 supercritical WSCHECK limit on minimum-error acceptance (0.10 ft):
/// across all 31 supercritical N=20 events in the 12 Critical Creek Level-6 logs (plus mx_q75
/// RS 7.8), all 18 events with error <= 0.0842 ft keep ws_comp (proven by logged supercritical
/// momentum matching SF(ws_comp)), while all 14 events with error >= 0.1016 ft default to
/// critical depth (logged supercritical momentum matching SF(ws_crit)).
const HEC_SUPER_MIN_ERROR_TOL_FT: f64 = 0.10;
const HEC_SUPER_MIN_ERROR_TOL: f64 = HEC_SUPER_MIN_ERROR_TOL_FT * FT_TO_M;

/// Half-width (m) used to probe on both sides of a discontinuity in `solve_step_varying_flow`,
/// wider than `geometry::processor::JUMP_WIDTH` (`1e-6 m`) so both samples sit strictly outside
/// the linearly interpolated jump ramp.
const JUMP_PROBE: f64 = 2.0 * crate::geometry::processor::JUMP_WIDTH;

/// Steady-flow calculation tolerances and trial limit (internal SI meters), matching HEC-RAS
/// plan settings (`Std Step Tol`, `Critical Tol`, `Num of Std Step Trials`, `Max Error Tol`).
#[derive(Debug, Clone, Copy)]
struct StepTolerances {
    std_step_tol: f64,
    critical_tol: f64,
    max_trials: usize,
    max_error_tol: f64,
    super_min_error_tol: f64,
    calc_critical_always: bool,
    panel_overbanks1: bool,
}

impl Default for StepTolerances {
    fn default() -> Self {
        Self {
            std_step_tol: HEC_STD_STEP_TOL,
            critical_tol: HEC_STD_STEP_TOL,
            max_trials: HEC_DEFAULT_MAX_TRIALS,
            max_error_tol: HEC_MAX_ERROR_TOL,
            super_min_error_tol: HEC_SUPER_MIN_ERROR_TOL,
            calc_critical_always: false,
            panel_overbanks1: false,
        }
    }
}

impl StepTolerances {
    fn with_panel_overbanks1(mut self, panel_overbanks1: bool) -> Self {
        self.panel_overbanks1 = panel_overbanks1;
        self
    }

    fn from_inputs(inputs: &SteadyInputs, unit_system: UnitSystem) -> Self {
        let scale = if unit_system == UnitSystem::USCustomary {
            FT_TO_M
        } else {
            1.0
        };
        let positive_m = |opt: Option<f64>, default_m: f64| -> f64 {
            match opt {
                Some(v) if v.is_finite() && v > 0.0 => v * scale,
                _ => default_m,
            }
        };
        let max_error_tol = positive_m(inputs.max_error_tol, HEC_MAX_ERROR_TOL);
        Self {
            std_step_tol: positive_m(inputs.std_step_tol, HEC_STD_STEP_TOL),
            critical_tol: positive_m(inputs.critical_tol, HEC_STD_STEP_TOL),
            max_trials: inputs
                .max_std_step_trials
                .filter(|&n| n >= 1)
                .map(|n| n.min(500))
                .unwrap_or(HEC_DEFAULT_MAX_TRIALS),
            max_error_tol,
            super_min_error_tol: HEC_SUPER_MIN_ERROR_TOL.min(max_error_tol),
            calc_critical_always: inputs.calc_critical_always.unwrap_or(false),
            panel_overbanks1: false,
        }
    }
}

/// Convergence outcome of a single standard step, corresponding to HEC-RAS's `Std Stp Case`:
/// - `Balanced`: `Std Stp Case = 1` (energy equation balanced within tolerance)
/// - `MinimumError`: `Std Stp Case = 2` (minimum-error water surface within `max_error_tol`
///   on the valid side of critical depth was assumed)
/// - `CriticalDepth`: `Std Stp Case = 3` (critical depth assumed)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StandardStepCase {
    Balanced,
    MinimumError,
    CriticalDepth,
}

#[derive(Debug, Clone, Copy)]
struct StepOutcome {
    wsel: f64,
    case: StandardStepCase,
    sf: Option<f64>,
    err: f64,
}

/// Steps from section 1 (known WSEL) to section 2 (unknown WSEL) using the Standard Step Method.
///
/// Each velocity head uses the discharge at its own section. Subcritical steps run against the
/// flow (section 2 is upstream); supercritical steps run with it.
pub fn solve_step_varying_flow(
    table1: &GeometryTable,
    xs1: Option<&CrossSection>,
    ineffective1: Option<&IneffectiveFlowAreas>,
    y1: f64, // WSEL 1
    table2: &GeometryTable,
    xs2: Option<&CrossSection>,
    ineffective2: Option<&IneffectiveFlowAreas>,
    z2_min: f64,
    yc2: f64,
    q1: f64, // discharge magnitude at section 1
    q2: f64, // discharge magnitude at section 2
    reach: &StepReach,
    is_subcritical: bool,
    use_channel1: bool,
    use_channel2: bool,
) -> Option<f64> {
    solve_step_varying_flow_outcome(
        table1,
        xs1,
        ineffective1,
        y1,
        table2,
        xs2,
        ineffective2,
        z2_min,
        yc2,
        q1,
        q2,
        reach,
        is_subcritical,
        use_channel1,
        use_channel2,
    )
    .map(|outcome| outcome.wsel)
}

#[allow(clippy::too_many_arguments)]
fn solve_step_varying_flow_outcome(
    table1: &GeometryTable,
    xs1: Option<&CrossSection>,
    ineffective1: Option<&IneffectiveFlowAreas>,
    y1: f64,
    table2: &GeometryTable,
    xs2: Option<&CrossSection>,
    ineffective2: Option<&IneffectiveFlowAreas>,
    z2_min: f64,
    yc2: f64,
    q1: f64,
    q2: f64,
    reach: &StepReach,
    is_subcritical: bool,
    use_channel1: bool,
    use_channel2: bool,
) -> Option<StepOutcome> {
    solve_step_varying_flow_outcome_with_options(
        table1,
        xs1,
        ineffective1,
        y1,
        table2,
        xs2,
        ineffective2,
        z2_min,
        yc2,
        q1,
        q2,
        reach,
        is_subcritical,
        use_channel1,
        use_channel2,
        None,
        StepTolerances::default(),
    )
}

#[allow(clippy::too_many_arguments)]
fn solve_step_varying_flow_outcome_with_options(
    table1: &GeometryTable,
    xs1: Option<&CrossSection>,
    ineffective1: Option<&IneffectiveFlowAreas>,
    y1: f64, // WSEL 1
    table2: &GeometryTable,
    xs2: Option<&CrossSection>,
    ineffective2: Option<&IneffectiveFlowAreas>,
    z2_min: f64,
    yc2: f64,
    q1: f64, // discharge magnitude at section 1
    q2: f64, // discharge magnitude at section 2
    reach: &StepReach,
    is_subcritical: bool,
    use_channel1: bool,
    use_channel2: bool,
    prev_sf: Option<f64>,
    tols: StepTolerances,
) -> Option<StepOutcome> {
    let mut row1 = interpolate_step_row(table1, xs1, ineffective1, y1);
    if tols.panel_overbanks1 {
        if let Some(panel) = xs1.and_then(|xs| {
            crate::solvers::bridge::wspro::wspro_section_data(xs, y1, true)
        }) {
            row1.conveyance = panel.conveyance;
            row1.conveyance_left = panel.zone_k[0];
            row1.conveyance_right = panel.zone_k[2];
            row1.alpha = panel.alpha;
            row1.beta = panel.beta;
            row1.area = panel.area;
            row1.active_area = panel.area;
        }
    }
    let a1 = step_flow_area(&row1, use_channel1, ineffective1);
    if a1 < 1e-6 {
        return None;
    }
    let h1 = step_alpha(&row1, use_channel1) * (q1 * q1) / (2.0 * G_METRIC * a1 * a1);

    // Evaluate HEC-RAS error = WS_computed - WS_assumed and reach friction slope at trial `y2`.
    let eval_step_with = |tbl_opt: &GeometryTable,
                          xs_opt: Option<&CrossSection>,
                          ineff_opt: Option<&IneffectiveFlowAreas>,
                          left_confined: bool,
                          right_confined: bool,
                          y2: f64|
     -> Option<(f64, f64)> {
        let row2 = if left_confined && right_confined {
            interpolate_step_row(tbl_opt, xs_opt, ineff_opt, y2)
        } else {
            crate::geometry::processor::geometry_row_at_elevation_with_confinement(
                tbl_opt,
                xs_opt,
                y2,
                ineff_opt,
                None,
                left_confined,
                right_confined,
            )
        };
        let a2 = step_flow_area(&row2, use_channel2, ineff_opt);
        if a2 < 1e-6 {
            return None;
        }
        let h2 = step_alpha(&row2, use_channel2) * (q2 * q2) / (2.0 * G_METRIC * a2 * a2);
        let sf = reach
            .friction
            .slope(q1, row1.conveyance, q2, row2.conveyance, is_subcritical)?;
        let hf = reach.weighted_length(q1, &row1, q2, &row2) * sf;
        let (hv_upstream, hv_downstream) = if is_subcritical { (h2, h1) } else { (h1, h2) };
        let c_ec = if hv_downstream > hv_upstream {
            reach.contraction
        } else {
            reach.expansion
        };
        let ho = c_ec * (h2 - h1).abs();
        let eg_req = if is_subcritical {
            y1 + h1 + hf + ho
        } else {
            y1 + h1 - hf - ho
        };
        let ws_calc = eg_req - h2;
        Some((ws_calc - y2, sf))
    };
    let eval_step = |y2: f64| eval_step_with(table2, xs2, ineffective2, true, true, y2);

    let ws_crit = z2_min + yc2;
    let z1_min = table1.rows.first().map_or(z2_min, |r| r.elevation);
    let d_prev = (y1 - z1_min).max(0.0);

    let has_ineff_override = ineffective2.is_some_and(|i| i.is_configured());
    // Audit M-2: subcritical floor must never drop below `ws_crit` onto the supercritical branch
    // even when a legacy bridge ineffective-area override is active (`y1.max(ws_crit)` prevents
    // dropping below critical depth on bed rises while preserving legacy contraction overrides).
    let subcritical_floor = if has_ineff_override {
        y1.max(ws_crit).max(z2_min + 1e-5)
    } else {
        ws_crit
    };

    // HEC-RAS WSCHECK fallback for a minimum-error trial `(y_trial, err_trial)` where
    // `err_trial = WS_computed - y_trial`, so `ws_comp = y_trial + err_trial`.
    let minimum_error_fallback = |y_trial: f64,
                                  err_trial: f64,
                                  comp_eval: Option<(f64, f64)>,
                                  crit_eval: Option<(f64, f64)>,
                                  fallback_sf: Option<f64>,
                                  ws_crit_local: f64,
                                  lower_bound_local: f64|
     -> StepOutcome {
        let ws_comp = y_trial + err_trial;
        let abs_err = err_trial.abs();
        let sf_out = comp_eval.map(|(_, sf)| sf).or(fallback_sf);
        if abs_err <= tols.std_step_tol
            && comp_eval.is_some_and(|(ec, _)| ec.abs() <= tols.std_step_tol)
        {
            let on_valid_side = if is_subcritical {
                ws_comp >= lower_bound_local - 1e-6
            } else {
                ws_comp <= ws_crit_local + 1e-6 && ws_comp > z2_min + 1e-5
            };
            if on_valid_side {
                return StepOutcome {
                    wsel: ws_comp,
                    case: StandardStepCase::Balanced,
                    sf: sf_out,
                    err: abs_err,
                };
            }
        }
        let accepted_min_err = if is_subcritical {
            abs_err <= tols.max_error_tol && ws_comp > ws_crit_local + tols.max_error_tol
        } else {
            abs_err <= tols.super_min_error_tol && ws_comp <= ws_crit_local && ws_comp > z2_min + 1e-5
        };
        if accepted_min_err {
            StepOutcome {
                wsel: ws_comp,
                case: StandardStepCase::MinimumError,
                sf: fallback_sf.or_else(|| comp_eval.map(|(_, sf)| sf)),
                err: abs_err,
            }
        } else {
            let crit_sf = if is_subcritical {
                crit_eval.map(|(_, sf)| sf).or(fallback_sf)
            } else {
                fallback_sf.or_else(|| crit_eval.map(|(_, sf)| sf))
            };
            StepOutcome {
                wsel: ws_crit_local,
                case: StandardStepCase::CriticalDepth,
                sf: crit_sf,
                err: abs_err,
            }
        }
    };

    // Subcritical flow with a levee: if a solution brackets below the lowest active levee crest
    // (`err(low) >= 0 >= err(z_lev - eps)`), cap the primary pass below the levee.
    let mut sub_levee_cap: Option<f64> = None;
    if is_subcritical {
        let floor_err = eval_step(subcritical_floor.max(z2_min + 1e-5)).map(|(e, _)| e);
        if floor_err.is_some_and(|e| e >= 0.0) {
            let lowest_levee = [table2.levee_left, table2.levee_right]
                .into_iter()
                .flatten()
                .filter_map(|(x, z)| z.or_else(|| xs2.and_then(|xs| xs.ground_elevation_at(x))))
                .filter(|&z| z > subcritical_floor + JUMP_PROBE)
                .reduce(f64::min);
            if let Some(z_lev) = lowest_levee {
                let below_lev = z_lev - JUMP_PROBE;
                if eval_step(below_lev).is_some_and(|(e, _)| e <= 0.0) {
                    sub_levee_cap = Some(below_lev);
                }
            }
        }
    }

    // HEC-RAS STD_REAL trial sequence: Trial 0 initial estimate, Trial 1 damped 70% step (capped
    // at 0.14 * d_prev), then secant (falling back to 70% when |de| < 0.01 ft for iter < 10, with
    // 0.7x damping on same-sign reversals, bracket bisection on overshoot, subcritical +0.20/+0.40
    // yc probes above critical depth, and supercritical midpoint approach to ws_crit).
    let run_std_real_with = |tbl_opt: &GeometryTable,
                             xs_opt: Option<&CrossSection>,
                             ineff_opt: Option<&IneffectiveFlowAreas>,
                             left_confined: bool,
                             right_confined: bool,
                             w_start: f64,
                             lower_bound: f64,
                             upper_bound: Option<f64>,
                             ws_crit_b: f64|
     -> Option<StepOutcome> {
        let eval_branch =
            |y2: f64| eval_step_with(tbl_opt, xs_opt, ineff_opt, left_confined, right_confined, y2);
        let yc_b = (ws_crit_b - z2_min).max(0.0);
        // Hardcoded 0.01 ft secant denominator guard verified in both default (0.01 ft) and tight
        // (0.0001 ft) HEC-RAS 7.0.2 level-6 logs.
        const SECANT_DE_GUARD: f64 = HEC_SECANT_DE_GUARD_M;

        let mut w = w_start;
        let mut prev_trial: Option<(f64, f64)> = None;
        let mut best: Option<(f64, f64, f64)> = None;
        let mut last_sf: Option<f64> = None;
        let mut neg_bracket: Option<(f64, f64)> = None;
        let mut pos_bracket: Option<(f64, f64)> = None;
        let mut crit_hits: usize = 0;
        let mut sup_crit_hits: usize = 0;
        let mut probe_stage: u8 = 0;

        for iter in 0..=tols.max_trials {
            // Ensure the trial elevation has wet area (e.g. V-bed, or ineffective/blocked zone
            // covering the entire width below a trigger elevation).
            let eval = match eval_branch(w) {
                Some(v) => Some(v),
                None => {
                    let mut w_wet = w;
                    let mut found = None;
                    let max_bumps = if is_subcritical { 400 } else { 12 };
                    for _ in 0..max_bumps {
                        if is_subcritical {
                            w_wet += 0.05;
                        } else {
                            let d = (w_wet - z2_min).max(1e-5);
                            w_wet = (z2_min + d * 10.0).min(ws_crit_b - 1e-5);
                        }
                        if let Some(v) = eval_branch(w_wet) {
                            w = w_wet;
                            found = Some(v);
                            break;
                        }
                    }
                    found
                }
            };
            let Some((err, sf)) = eval else {
                break;
            };
            last_sf = Some(sf);

            let ws_comp = w + err;
            if ws_comp > z2_min + 1e-5 || best.is_none() {
                if best.is_none_or(|b| err.abs() < b.1.abs()) {
                    best = Some((w, err, sf));
                }
            }
            if is_subcritical {
                // Subcritical residual decreases with WSEL: err > 0 is lower bound, err < 0 is upper bound.
                if err > 0.0 && pos_bracket.is_none_or(|b| w > b.0) {
                    pos_bracket = Some((w, err));
                } else if err < 0.0 && neg_bracket.is_none_or(|b| w < b.0) {
                    neg_bracket = Some((w, err));
                }
            } else {
                // Supercritical residual increases with WSEL: err < 0 is lower bound, err > 0 is upper bound.
                if err < 0.0 && neg_bracket.is_none_or(|b| w > b.0) {
                    neg_bracket = Some((w, err));
                } else if err > 0.0 && pos_bracket.is_none_or(|b| w < b.0) {
                    pos_bracket = Some((w, err));
                }
            }

            // Stopping check: |WS_calc - WS_assumed| <= std_step_tol.
            if err.abs() <= tols.std_step_tol {
                if !is_subcritical {
                    // Supercritical stops immediately and reports WS_assumed, provided the
                    // trial is strictly below critical depth (or computed WSEL <= ws_crit_b).
                    if (w < ws_crit_b - 1e-5 || ws_comp <= ws_crit_b + 1e-6)
                        && w <= ws_crit_b + 1e-6
                        && w > z2_min + 1e-5
                    {
                        return Some(StepOutcome {
                            wsel: w,
                            case: StandardStepCase::Balanced,
                            sf: Some(sf),
                            err: err.abs(),
                        });
                    }
                } else if ws_comp >= lower_bound - 1e-6
                    && upper_bound.is_none_or(|u| ws_comp <= u + 1e-6)
                {
                    // Subcritical performs one final evaluation at WS_calc and reports WS_calc.
                    match eval_branch(ws_comp) {
                        Some((err_f, sf_f)) if err_f.abs() <= tols.std_step_tol => {
                            return Some(StepOutcome {
                                wsel: ws_comp,
                                case: StandardStepCase::Balanced,
                                sf: Some(sf_f),
                                err: err_f.abs(),
                            });
                        }
                        Some((err_f, sf_f)) => {
                            // Discontinuity jump between w and ws_comp: do not accept yet.
                            if ws_comp + err_f > z2_min + 1e-5
                                && best.is_none_or(|b| err_f.abs() < b.1.abs())
                            {
                                best = Some((ws_comp, err_f, sf_f));
                            }
                            prev_trial = Some((w, err));
                            w = ws_comp;
                            continue;
                        }
                        None => {
                            return Some(StepOutcome {
                                wsel: ws_comp,
                                case: StandardStepCase::Balanced,
                                sf: Some(sf),
                                err: err.abs(),
                            });
                        }
                    }
                }
            }

            if iter == tols.max_trials {
                break;
            }

            // Subcritical critical-depth probes (+0.20*yc and +0.40*yc) after hitting the floor
            // twice with negative error, matching STD_REAL logs before defaulting to critical.
            if is_subcritical && !has_ineff_override {
                if probe_stage == 0 && (w - lower_bound).abs() <= 1e-5 && err < 0.0 {
                    crit_hits += 1;
                    if crit_hits >= 2 {
                        // HEC-RAS checks ws_crit + std_step_tol when |err| <= std_step_tol at
                        // ws_crit (verified in hold_1_3 RS 11.4 and mx_q50 RS 6.5 logs).
                        if err.abs() <= tols.std_step_tol {
                            let w_bump = lower_bound + tols.std_step_tol;
                            if upper_bound.is_none_or(|u| w_bump <= u + 1e-6) {
                                if let Some((err_b, sf_b)) = eval_branch(w_bump) {
                                    if err_b.abs() <= tols.std_step_tol {
                                        return Some(StepOutcome {
                                            wsel: w_bump,
                                            case: StandardStepCase::Balanced,
                                            sf: Some(sf_b),
                                            err: err_b.abs(),
                                        });
                                    }
                                }
                            }
                        }
                        probe_stage = 1;
                        prev_trial = None;
                        let delta = (0.20 * yc_b).max(0.2 * FT_TO_M);
                        w = lower_bound + delta;
                        if let Some(cap) = upper_bound {
                            w = w.min(cap);
                        }
                        continue;
                    }
                } else if probe_stage == 1 {
                    if err >= 0.0 {
                        probe_stage = 3;
                    } else {
                        probe_stage = 2;
                        prev_trial = None;
                        let delta = (0.40 * yc_b).max(0.4 * FT_TO_M);
                        w = lower_bound + delta;
                        if let Some(cap) = upper_bound {
                            w = w.min(cap);
                        }
                        continue;
                    }
                } else if probe_stage == 2 {
                    if err >= 0.0 {
                        probe_stage = 3;
                    } else {
                        return Some(StepOutcome {
                            wsel: ws_crit_b,
                            case: StandardStepCase::CriticalDepth,
                            sf: eval_branch(ws_crit_b).map(|(_, sf)| sf),
                            err: err.abs(),
                        });
                    }
                }
            } else if is_subcritical && has_ineff_override && (w - lower_bound).abs() <= 1e-5 && err < 0.0 {
                // Legacy bridge ineffective-override floor at y1: accept y1 when nearly balanced.
                if err.abs() < 0.05 {
                    return Some(StepOutcome {
                        wsel: w,
                        case: StandardStepCase::Balanced,
                        sf: Some(sf),
                        err: err.abs(),
                    });
                }
            }

            let valid_bracket = match (neg_bracket, pos_bracket) {
                (Some((wn, _)), Some((wp, _))) if is_subcritical && wp < wn => Some((wp, wn)),
                (Some((wn, _)), Some((wp, _))) if !is_subcritical && wn < wp => Some((wn, wp)),
                _ => None,
            };

            // Supercritical below-bed computed WSEL (`ws_comp < z2_min`, physically impossible
            // negative depth): HEC-RAS discards the blow-up secant slope and resets secant
            // history. On the first downward excursions (iter <= 3) it backs up 70% toward the
            // previous trial (verified in CRITCREK.LOG and WAILUPE.LOG RS .475714* Pass 2 I=3);
            // for iter > 3 it bisects the bracket when bracketed (WAILUPE.LOG Pass 3 I=4) or
            // climbs upward by 10% of current depth when unbracketed.
            if !is_subcritical && iter < 10 && ws_comp < z2_min {
                let w_next = if iter <= 3 && prev_trial.is_some_and(|(w_p, _)| w < w_p) {
                    let (w_p, _) = prev_trial.unwrap();
                    w + 0.7 * (w_p - w)
                } else if let Some((b_lo, b_hi)) = valid_bracket {
                    0.5 * (b_lo + b_hi)
                } else {
                    (w + 0.10 * (w - z2_min)).min(ws_crit_b)
                };
                prev_trial = None;
                w = w_next.clamp(z2_min + 1e-5, ws_crit_b);
                continue;
            }

            // Supercritical divergence escape (iter < 10, unbracketed):
            // when |err| grows to >= 4x the best trial so far with the same sign, HEC-RAS
            // rejects the diverging step:
            // - err > 0: jump downward to 70% of the damped depth above bed (even when |de| < 0.01
            //   ft, verified to 0.0006 ft in WAILUPE w0_75 P3 RS 1.09* iter 8->9: 103.0806 vs
            //   103.08, plus .203333, .195).
            // - err < 0 (requires |de| >= 0.01 ft): halfway between the clamped secant target and
            //   `ws_crit` (preserving secant history) when iter == 9 or w_sec >= ws_crit, else
            //   halfway between `best_w` and `ws_crit` (verified to 0.001 ft in WAILUPE w0_75/w1_2
            //   .821667* and w1_5 0.89).
            if !is_subcritical
                && iter < 10
                && (neg_bracket.is_none() || pos_bracket.is_none())
            {
                if let Some((best_w, best_err, _)) = best {
                    if err * best_err > 0.0 && err.abs() >= 4.0 * best_err.abs() {
                        if err > 0.0 {
                            prev_trial = None;
                            let w_damped = w + 0.7 * err;
                            w = (z2_min + 0.70 * (w_damped - z2_min)).max(z2_min + 1e-5);
                            continue;
                        } else if let Some((w_p, err_p)) = prev_trial {
                            if (err - err_p).abs() >= SECANT_DE_GUARD {
                                let w_sec = w - err * (w - w_p) / (err - err_p);
                                if iter == 9 || w_sec >= ws_crit_b {
                                    let w_clamped = w_sec.clamp(z2_min + 1e-5, ws_crit_b);
                                    prev_trial = Some((w, err));
                                    w = 0.5 * (w_clamped + ws_crit_b);
                                } else {
                                    prev_trial = None;
                                    w = 0.5 * (best_w + ws_crit_b);
                                }
                                continue;
                            }
                        }
                    }
                }
            }

            // Supercritical iter >= 10 escape when unbracketed with err <= 0:
            // At iter == 10 jump halfway between the minimum-error trial so far (`best_w`) and
            // `ws_crit`. At iter > 10, keep bisecting toward `ws_crit` when the step stalled
            // (|de| < 0.01 ft or error worsened, e.g. w0_75 0.45), but let normal secant run when
            // error moved meaningfully toward 0 (verified in WAILUPE w0_9 P3 RS 1.04 iter 10->11).
            if !is_subcritical
                && err <= 0.0
                && (neg_bracket.is_none() || pos_bracket.is_none())
                && iter >= 10
            {
                if iter > 10 && (w - ws_crit_b).abs() <= 1e-5 {
                    break;
                }
                let secant_improving = iter > 10
                    && prev_trial.is_some_and(|(_, err_p)| {
                        (err - err_p).abs() >= SECANT_DE_GUARD && err > err_p
                    });
                if !secant_improving {
                    let base_w = if iter == 10 {
                        best.map_or(w, |b| b.0).max(w).min(ws_crit_b)
                    } else {
                        w
                    };
                    prev_trial = Some((w, err));
                    w = 0.5 * (base_w + ws_crit_b);
                    continue;
                }
            }

            // Compute next trial step: 70% on Trial 0 (or after reset), secant thereafter.
            // In supercritical, after the iter == 10 jump brackets the root, HEC-RAS alternates
            // bisection on even trials (iter = 12, 14, ...) and secant on odd trials (13, 15, ...).
            let dw = if !is_subcritical
                && iter >= 12
                && iter % 2 == 0
                && valid_bracket.is_some()
            {
                let (b_lo, b_hi) = valid_bracket.unwrap();
                0.5 * (b_lo + b_hi) - w
            } else if let Some((w_p, err_p)) = prev_trial {
                let dw_prev = w - w_p;
                let de = err - err_p;
                let de_min = if iter < 10
                    || (valid_bracket.is_none() && (iter == 10 || is_subcritical))
                {
                    SECANT_DE_GUARD
                } else {
                    1e-7
                };
                let mut step = if is_subcritical
                    && iter >= 11
                    && valid_bracket.is_none()
                    && ws_comp < lower_bound
                    && dw_prev * de > 0.0
                {
                    // Computed WSEL dropped below critical depth across a levee/hump with
                    // wrong-sign secant slope (verified in WAILUPE.LOG RS .433333* I=11 -> 20.55):
                    // step downward toward critical depth instead of bouncing back upward.
                    0.5 * (lower_bound - w)
                } else {
                    let base = if de.abs() >= de_min && dw_prev.abs() >= 1e-9 {
                        -err * dw_prev / de
                    } else {
                        0.7 * err
                    };
                    if is_subcritical && iter >= 10 && valid_bracket.is_none() {
                        // HEC-RAS Phase 2 subcritical probe (iter >= 10, unbracketed):
                        // add err.signum() * 0.10 ft to the normal step (0.7*err when
                        // |de| < 0.01 ft, secant when |de| >= 0.01 ft), verified to <=0.005 ft
                        // across WAILUPE.LOG RS .595/.6*, .322857*, .433333*, 0.09, and 1.175.
                        base + err.signum() * (0.10 * FT_TO_M)
                    } else {
                        base
                    }
                };
                // If a sign-change bracket is known and the step jumps outside it, bisect.
                // At the Phase 1 -> Phase 2 handoff (iter == 10 in supercritical), HEC-RAS takes
                // the secant step before starting bracketed alternation at iter >= 11 (verified in
                // WAILUPE.LOG RS .475714* I=10 -> 23.88).
                if is_subcritical || iter != 10 {
                    if let Some((b_lo, b_hi)) = valid_bracket {
                        let cand = w + step;
                        if (b_hi - b_lo) > 1e-9 && (cand <= b_lo || cand >= b_hi) {
                            step = 0.5 * (b_lo + b_hi) - w;
                        }
                    }
                }
                let max_jump = (2.0 * d_prev).max(5.0);
                if step.abs() > max_jump {
                    step = step.signum() * max_jump;
                }
                step
            } else {
                let mut step = 0.7 * err;
                if iter == 0 && d_prev > 1e-6 {
                    let max_step = 0.14 * d_prev;
                    step = step.clamp(-max_step, max_step);
                }
                step
            };

            let mut w_next = w + dw;
            if is_subcritical {
                if w_next < lower_bound {
                    w_next = lower_bound;
                }
                if let Some(cap) = upper_bound {
                    if w_next > cap {
                        w_next = cap;
                    }
                }
            } else {
                if w_next >= ws_crit_b {
                    if iter <= 10 && (w - ws_crit_b).abs() <= 1e-5 {
                        sup_crit_hits += 1;
                        if sup_crit_hits <= 4 {
                            // Probe progressively below ws_crit (ws_crit + std_step_tol - 0.05*k*yc,
                            // k=1..4), verified across WAILUPE and CRITCREK level-6 logs to 0.0001 ft.
                            let probe_d = if yc_b > 1e-6 { yc_b } else { d_prev };
                            w_next = (ws_crit_b + tols.std_step_tol
                                - 0.05 * (sup_crit_hits as f64) * probe_d)
                                .max(z2_min + 1e-5);
                        } else {
                            w_next = ws_crit_b;
                        }
                    } else {
                        w_next = ws_crit_b;
                    }
                }
                // Supercritical iter == 10 escape when err > 0 and unbracketed: reduce trial
                // depth by 30% (verified across 13 WAILUPE P1/P2 sections, including 0.70*0.95*yc
                // when iter == 10 probed from ws_crit).
                if iter == 10
                    && err > 0.0
                    && (neg_bracket.is_none() || pos_bracket.is_none())
                {
                    w_next = (z2_min + 0.70 * (w_next - z2_min)).max(z2_min + 1e-5);
                }
                if w_next <= z2_min + 1e-5 {
                    // HEC-RAS clamps below-bed supercritical trials to halfway between bed and
                    // critical depth (verified in WAILUPE.LOG RS .58 I=3 and RS .475714* I=3/4).
                    w_next = (0.5 * (ws_crit_b + z2_min)).max(z2_min + 1e-5);
                }
            }

            prev_trial = Some((w, err));
            w = w_next;
        }

        let (best_w, best_err, best_sf) = best?;
        let ws_comp = best_w + best_err;
        Some(minimum_error_fallback(
            best_w,
            best_err,
            eval_branch(ws_comp),
            eval_branch(ws_crit_b),
            last_sf.or(Some(best_sf)),
            ws_crit_b,
            lower_bound,
        ))
    };
    let run_std_real = |w_start: f64, lower_bound: f64, upper_bound: Option<f64>| -> Option<StepOutcome> {
        run_std_real_with(
            table2,
            xs2,
            ineffective2,
            true,
            true,
            w_start,
            lower_bound,
            upper_bound,
            ws_crit,
        )
    };

    // Initial Trial 0 water surface elevation (HEC-RAS Ch. 2 / level-6 STD_REAL logs):
    // max(projected depth, projected friction slope), adjusted relative to critical depth.
    let depth_proj = z2_min + d_prev;
    let sf_proj = prev_sf.map(|sf| {
        let sign = if is_subcritical { 1.0 } else { -1.0 };
        y1 + sign * sf * reach.length_channel
    });
    let w0 = if is_subcritical {
        let mut w = sf_proj.map_or(depth_proj, |sp| depth_proj.max(sp));
        if !has_ineff_override && yc2 > 0.0 && (tols.calc_critical_always || depth_proj <= ws_crit) {
            w = w.max(ws_crit + 0.05 * yc2);
        }
        w = w.max(subcritical_floor);
        if let Some(cap) = sub_levee_cap {
            w = w.min(cap);
        }
        w
    } else {
        let mut w = sf_proj.map_or(depth_proj, |sp| depth_proj.max(sp));
        if w >= ws_crit - 1e-5 || w <= z2_min + 1e-5 {
            w = ws_crit - 0.10 * yc2;
        }
        w.clamp(z2_min + 1e-5, (ws_crit - 1e-5).max(z2_min + 1e-5))
    };

    let mut primary = run_std_real(w0, subcritical_floor, sub_levee_cap)?;

    // HEC-RAS STDSTPBR retries from ws_crit + 0.05*yc when the primary subcritical pass on a
    // leveed section finishes at max_trials (MinimumError), verified in WAILUPE P2 RS 0.28.
    let has_levee = table2.levee_left.is_some() || table2.levee_right.is_some();
    if is_subcritical
        && has_levee
        && !has_ineff_override
        && primary.case == StandardStepCase::MinimumError
        && yc2 > 0.0
    {
        let mut w_retry = (ws_crit + 0.05 * yc2).max(subcritical_floor);
        if let Some(cap) = sub_levee_cap {
            w_retry = w_retry.min(cap);
        }
        if (w_retry - w0).abs() > 1e-4 {
            if let Some(retry) = run_std_real(w_retry, subcritical_floor, sub_levee_cap) {
                if matches!(
                    retry.case,
                    StandardStepCase::Balanced | StandardStepCase::MinimumError
                ) {
                    primary = retry;
                }
            }
        }
    }

    // Subcritical flow with non-permanent ineffective flow areas or levees (HEC-RAS STDSTPBR):
    // partition the subcritical range at each non-permanent trigger or levee crest and solve every
    // bracketed branch. When multiple valid subcritical solutions exist, HEC-RAS selects the one
    // minimizing the change in main-channel velocity head |V_ch^2/(2g) - V_ch_dn^2/(2g)| (and on
    // the topmost branch above all non-permanent triggers, also adopts the top branch when its
    // final balance error is smaller than the lower branch's).
    if is_subcritical {
        let ineff_opt = ineffective2
            .filter(|i| i.is_configured())
            .or_else(|| xs2.and_then(|xs| xs.ineffective_flow_areas.as_ref()));
        let mut triggers: Vec<f64> =
            crate::solvers::bridge::wspro::non_permanent_ineff_triggers(ineff_opt)
                .into_iter()
                .filter(|&z| z > subcritical_floor + JUMP_PROBE)
                .collect();
        for lev in [table2.levee_left, table2.levee_right].into_iter().flatten() {
            if let Some(z_lev) = lev.1.or_else(|| xs2.and_then(|xs| xs.ground_elevation_at(lev.0))) {
                if z_lev > subcritical_floor + JUMP_PROBE {
                    triggers.push(z_lev);
                }
            }
        }
        triggers.sort_by(|a, b| a.total_cmp(b));
        triggers.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        if !triggers.is_empty() {
            let channel_hv = |row: &GeometryRow, q: f64, use_ch: bool, ineff: Option<&IneffectiveFlowAreas>| -> f64 {
                if !use_ch && row.active_channel_area > 1e-6 && row.conveyance > 1e-9 {
                    let k_ch = (row.conveyance - row.conveyance_left - row.conveyance_right).max(0.0);
                    let v_ch = (q * k_ch / row.conveyance) / row.active_channel_area;
                    v_ch * v_ch / (2.0 * G_METRIC)
                } else {
                    let area = step_flow_area(row, use_ch, ineff);
                    if area > 1e-6 {
                        let v = q / area;
                        v * v / (2.0 * G_METRIC)
                    } else {
                        f64::INFINITY
                    }
                }
            };
            const BRANCH_EPS: f64 = 1e-6;
            let hv_ch_dn = channel_hv(&row1, q1, use_channel1, ineffective1);
            let n_branches = triggers.len() + 1;
            let can_lock_branch = xs2.is_some();
            let mut candidates: Vec<(usize, StepOutcome)> = Vec::new();
            let mut prev_branch_sf: Option<f64> = prev_sf;
            for b in 0..n_branches {
                let lo_b = if b == 0 {
                    subcritical_floor
                } else {
                    triggers[b - 1] + BRANCH_EPS
                };
                let hi_b = if b < triggers.len() {
                    Some(triggers[b] - BRANCH_EPS)
                } else {
                    None
                };
                if hi_b.is_some_and(|u| u <= lo_b) {
                    continue;
                }
                // Check whether a subcritical root is bracketed inside [lo_b, hi_b].
                let lo_ok = eval_step(lo_b).is_some_and(|(e, _)| e >= -tols.std_step_tol);
                let hi_ok = hi_b.is_none_or(|u| {
                    eval_step(u).is_some_and(|(e, _)| e <= tols.std_step_tol)
                });
                if !lo_ok || !hi_ok {
                    continue;
                }
                let start_b = if can_lock_branch {
                    let sf_p = prev_branch_sf.map(|sf| y1 + sf * reach.length_channel);
                    let mut ws0 = sf_p.map_or(depth_proj, |sp| depth_proj.max(sp));
                    if !has_ineff_override
                        && yc2 > 0.0
                        && (tols.calc_critical_always || depth_proj <= ws_crit)
                    {
                        ws0 = ws0.max(ws_crit + 0.05 * yc2);
                    }
                    ws0.max(subcritical_floor)
                } else {
                    w0.clamp(lo_b, hi_b.unwrap_or(f64::INFINITY))
                };
                let solved = if can_lock_branch {
                    let ref_wsel = hi_b.map_or(lo_b + 1e-3, |u| 0.5 * (lo_b + u));
                    let mut xs_locked = xs2.unwrap().clone();
                    if let Some(ref mut ineff) = xs_locked.ineffective_flow_areas {
                        *ineff = ineff.locked_for_branch(ref_wsel);
                    }
                    let ineff_locked = ineffective2.map(|i| i.locked_for_branch(ref_wsel));
                    let lock_levee =
                        |lev: Option<(f64, Option<f64>)>| -> (Option<(f64, Option<f64>)>, bool) {
                            match lev {
                                Some((sta, top)) => {
                                    let z = top.or_else(|| xs_locked.ground_elevation_at(sta));
                                    if z.is_some_and(|zl| ref_wsel <= zl) {
                                        (Some((sta, Some(1e9))), true)
                                    } else {
                                        // Overtopped branch: disable landward cutoff at all trial
                                        // elevations while keeping the physical vertical levee
                                        // wall (verified in A09 and WAILUPE level-6 STDSTPBR logs).
                                        (Some((sta, top)), false)
                                    }
                                }
                                None => (None, true),
                            }
                        };
                    let (lev_l, conf_l) = lock_levee(table2.levee_left);
                    let (lev_r, conf_r) = lock_levee(table2.levee_right);
                    if lev_l == table2.levee_left && lev_r == table2.levee_right {
                        run_std_real_with(
                            table2,
                            Some(&xs_locked),
                            ineff_locked.as_ref(),
                            conf_l,
                            conf_r,
                            start_b,
                            subcritical_floor,
                            None,
                            ws_crit,
                        )
                    } else {
                        let tbl_locked = GeometryTable {
                            rows: table2.rows.clone(),
                            above: Vec::new(),
                            levee_left: lev_l,
                            levee_right: lev_r,
                            bank_min: table2.bank_min,
                        };
                        run_std_real_with(
                            &tbl_locked,
                            Some(&xs_locked),
                            ineff_locked.as_ref(),
                            conf_l,
                            conf_r,
                            start_b,
                            subcritical_floor,
                            None,
                            ws_crit,
                        )
                    }
                } else if primary.case == StandardStepCase::Balanced
                    && primary.wsel >= lo_b - 1e-6
                    && hi_b.is_none_or(|u| primary.wsel <= u + 1e-6)
                {
                    Some(primary)
                } else {
                    run_std_real(start_b, lo_b, hi_b)
                };
                if let Some(cand) = solved {
                    if let Some(sf) = cand.sf {
                        prev_branch_sf = Some(sf);
                    }
                    if cand.case == StandardStepCase::Balanced
                        && cand.wsel >= lo_b - tols.std_step_tol.max(1e-5)
                        && hi_b.is_none_or(|u| cand.wsel <= u + tols.std_step_tol.max(1e-5))
                    {
                        candidates.push((b, cand));
                    }
                }
            }
            if !candidates.is_empty() {
                // HEC-RAS STDSTPBR compares |err_top| <= |err_best| in 32-bit float on the topmost
                // branch above all non-permanent triggers; below ~1e-5 m (0.00003 ft, ~4 ULPs of
                // f32 at 100 ft) both residuals tie at 0 in f32 and <= selects the top branch.
                const TOP_ERR_TIE_M: f64 = 1e-5;
                let mut best = candidates[0];
                let mut best_dhv = (channel_hv(
                    &interpolate_step_row(table2, xs2, ineffective2, best.1.wsel),
                    q2,
                    use_channel2,
                    ineffective2,
                ) - hv_ch_dn)
                    .abs();
                for &cand in &candidates[1..] {
                    let cand_dhv = (channel_hv(
                        &interpolate_step_row(table2, xs2, ineffective2, cand.1.wsel),
                        q2,
                        use_channel2,
                        ineffective2,
                    ) - hv_ch_dn)
                        .abs();
                    let is_top_branch = cand.0 == n_branches - 1;
                    let top_err_wins = is_top_branch
                        && (cand.1.err <= best.1.err
                            || cand.1.err.max(best.1.err) <= TOP_ERR_TIE_M);
                    if cand_dhv < best_dhv || top_err_wins {
                        best = cand;
                        best_dhv = cand_dhv;
                    }
                }
                return Some(best.1);
            }
        }
    } else if has_levee && xs2.is_some() {
        // Supercritical STDSTPBR for leveed sections (verified in WAILUPE.LOG RS .484286* to 0.45):
        // test each levee-partitioned branch below ws_crit (levees above ref_wsel locked ON, below
        // unconfined with the physical vertical wall kept). If no branch yields a valid balanced
        // root inside its elevation range, fall back to the primary unlocked STD_REAL result.
        let mut triggers: Vec<f64> = Vec::new();
        for lev in [table2.levee_left, table2.levee_right].into_iter().flatten() {
            if let Some(z_lev) = lev.1.or_else(|| xs2.and_then(|xs| xs.ground_elevation_at(lev.0))) {
                if z_lev > z2_min + JUMP_PROBE && z_lev < ws_crit - JUMP_PROBE {
                    triggers.push(z_lev);
                }
            }
        }
        triggers.sort_by(|a, b| a.total_cmp(b));
        triggers.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        if !triggers.is_empty() {
            const BRANCH_EPS: f64 = 1e-6;
            let n_branches = triggers.len() + 1;
            let mut prev_branch_sf: Option<f64> = prev_sf;
            let mut candidates: Vec<StepOutcome> = Vec::new();
            let mut min_err_candidates: Vec<StepOutcome> = Vec::new();
            for b in 0..n_branches {
                let lo_b = if b == 0 {
                    z2_min + 1e-5
                } else {
                    triggers[b - 1] + BRANCH_EPS
                };
                let hi_b = if b < triggers.len() {
                    triggers[b] - BRANCH_EPS
                } else {
                    ws_crit
                };
                if hi_b <= lo_b {
                    continue;
                }
                let ref_wsel = 0.5 * (lo_b + hi_b);
                let lock_levee = |lev: Option<(f64, Option<f64>)>| -> (Option<(f64, Option<f64>)>, bool) {
                    match lev {
                        Some((sta, top)) => {
                            let z = top.or_else(|| xs2.and_then(|xs| xs.ground_elevation_at(sta)));
                            if z.is_some_and(|zl| ref_wsel <= zl) {
                                (Some((sta, Some(1e9))), true)
                            } else {
                                // Overtopped branch: disable landward cutoff while keeping the
                                // physical vertical levee wall (verified in WAILUPE.LOG .475714*
                                // Branch 2 WP_L).
                                (Some((sta, top)), false)
                            }
                        }
                        None => (None, true),
                    }
                };
                let (lev_l, conf_l) = lock_levee(table2.levee_left);
                let (lev_r, conf_r) = lock_levee(table2.levee_right);
                let tbl_locked = GeometryTable {
                    rows: table2.rows.clone(),
                    above: Vec::new(),
                    levee_left: lev_l,
                    levee_right: lev_r,
                    bank_min: table2.bank_min,
                };
                let yc_b = if tbl_locked.levee_left == table2.levee_left
                    && tbl_locked.levee_right == table2.levee_right
                {
                    yc2
                } else {
                    solve_critical_depth_with_options(
                        xs2,
                        &tbl_locked,
                        q2,
                        CriticalDepthMethod::Parabolic,
                        false,
                        None,
                        tols.critical_tol,
                        false,
                    )
                    .0
                };
                let ws_crit_b = z2_min + yc_b;
                let w_b = {
                    let sf_p = prev_branch_sf.map(|sf| y1 - sf * reach.length_channel);
                    let mut ws0 = sf_p.map_or(depth_proj, |sp| depth_proj.max(sp));
                    if ws0 >= ws_crit_b - 1e-5 || ws0 <= z2_min + 1e-5 {
                        ws0 = ws_crit_b - 0.10 * yc_b;
                    }
                    ws0.clamp(z2_min + 1e-5, (ws_crit_b - 1e-5).max(z2_min + 1e-5))
                };
                if let Some(cand) = run_std_real_with(
                    &tbl_locked,
                    xs2,
                    ineffective2,
                    conf_l,
                    conf_r,
                    w_b,
                    subcritical_floor,
                    None,
                    ws_crit_b,
                ) {
                    if let Some(sf) = cand.sf {
                        prev_branch_sf = Some(sf);
                    }
                    if cand.case == StandardStepCase::Balanced
                        && cand.wsel >= lo_b - tols.std_step_tol.max(1e-5)
                        && cand.wsel <= hi_b + tols.std_step_tol.max(1e-5)
                    {
                        candidates.push(cand);
                    } else if cand.case == StandardStepCase::MinimumError
                        && cand.wsel >= lo_b - tols.std_step_tol.max(1e-5)
                        && cand.wsel <= hi_b + tols.std_step_tol.max(1e-5)
                    {
                        min_err_candidates.push(cand);
                    }
                }
            }
            if !candidates.is_empty() {
                return Some(candidates[0]);
            }
            if let Some(best_min_err) = min_err_candidates
                .into_iter()
                .min_by(|a, b| a.err.total_cmp(&b.err))
            {
                return Some(best_min_err);
            }
        }
    }

    Some(primary)
}

pub(crate) fn bridge_reach_fields(
    inputs: &SteadyInputs,
) -> crate::solvers::bridge::reach_coupling::BridgeReachFields<'_> {
    crate::solvers::bridge::reach_coupling::BridgeReachFields {
        low_chords: &inputs.bridge_low_chords,
        high_chords: &inputs.bridge_high_chords,
        deck_stations: &inputs.bridge_deck_stations,
        deck_low_elevations: &inputs.bridge_deck_low_elevations,
        deck_high_elevations: &inputs.bridge_deck_high_elevations,
        ineffective_left_stations: &inputs.bridge_ineffective_left_stations,
        ineffective_left_elevations: &inputs.bridge_ineffective_left_elevations,
        ineffective_right_stations: &inputs.bridge_ineffective_right_stations,
        ineffective_right_elevations: &inputs.bridge_ineffective_right_elevations,
        ineffective_left_stations_upstream: &inputs.bridge_ineffective_left_stations_upstream,
        ineffective_left_elevations_upstream: &inputs.bridge_ineffective_left_elevations_upstream,
        ineffective_right_stations_upstream: &inputs.bridge_ineffective_right_stations_upstream,
        ineffective_right_elevations_upstream: &inputs.bridge_ineffective_right_elevations_upstream,
        ineffective_left_stations_downstream: &inputs.bridge_ineffective_left_stations_downstream,
        ineffective_left_elevations_downstream: &inputs
            .bridge_ineffective_left_elevations_downstream,
        ineffective_right_stations_downstream: &inputs.bridge_ineffective_right_stations_downstream,
        ineffective_right_elevations_downstream: &inputs
            .bridge_ineffective_right_elevations_downstream,
        abutment_block_widths: &inputs.bridge_abutment_block_widths,
        abutment_left_widths: &inputs.bridge_abutment_left_widths,
        abutment_right_widths: &inputs.bridge_abutment_right_widths,
        abutment_left_stations: &inputs.bridge_abutment_left_stations,
        abutment_right_stations: &inputs.bridge_abutment_right_stations,
        abutment_left_top_elevations: &inputs.bridge_abutment_left_top_elevations,
        abutment_right_top_elevations: &inputs.bridge_abutment_right_top_elevations,
        abutment_left_top_profile_stations: &inputs.bridge_abutment_left_top_profile_stations,
        abutment_left_top_profile_elevations: &inputs.bridge_abutment_left_top_profile_elevations,
        abutment_right_top_profile_stations: &inputs.bridge_abutment_right_top_profile_stations,
        abutment_right_top_profile_elevations: &inputs.bridge_abutment_right_top_profile_elevations,
        low_flow_methods: &inputs.bridge_low_flow_methods,
        high_flow_methods: &inputs.bridge_high_flow_methods,
        pressure_flow_use_energy: &inputs.bridge_pressure_flow_use_energy,
        lengths: &inputs.bridge_lengths,
        friction_weighting: &inputs.bridge_friction_weighting,
        approach_friction_lengths: &inputs.bridge_approach_friction_lengths,
        departure_friction_lengths: &inputs.bridge_departure_friction_lengths,
        opening_blockage_factors: &inputs.bridge_opening_blockage_factors,
        pier_debris_widths: &inputs.bridge_pier_debris_widths,
        pier_debris_heights: &inputs.bridge_pier_debris_heights,
        ice_thicknesses: &inputs.bridge_ice_thicknesses,
        ice_modes: &inputs.bridge_ice_modes,
        deck_ice_thicknesses: &inputs.bridge_deck_ice_thicknesses,
        wspro_coeffs: &inputs.bridge_wspro_coeffs,
        pressure_flow_coeffs_inlet: &inputs.bridge_pressure_flow_coeffs_inlet,
        max_weir_submergence: &inputs.bridge_max_weir_submergence,
        coeff_contraction: inputs.coeff_contraction,
        coeff_expansion: inputs.coeff_expansion,
        skew_angles: &inputs.bridge_skew_angles,
        pier_stations: &inputs.bridge_pier_stations,
        pier_top_widths: &inputs.bridge_pier_top_widths,
        pier_bottom_widths: &inputs.bridge_pier_bottom_widths,
        pier_width_elevations: &inputs.bridge_pier_width_elevations,
        pier_width_values: &inputs.bridge_pier_width_values,
        pier_top_elevations: &inputs.bridge_pier_top_elevations,
        pier_base_elevations: &inputs.bridge_pier_base_elevations,
        pier_footing_top_elevations: &inputs.bridge_pier_footing_top_elevations,
        pier_footing_widths: &inputs.bridge_pier_footing_widths,
        pier_footing_bottom_elevations: &inputs.bridge_pier_footing_bottom_elevations,
        pier_nosing_lengths: &inputs.bridge_pier_nosing_lengths,
        pier_nosing_widths: &inputs.bridge_pier_nosing_widths,
        deck_vent_left_stations: &inputs.bridge_deck_vent_left_stations,
        deck_vent_right_stations: &inputs.bridge_deck_vent_right_stations,
        deck_vent_stations: &inputs.bridge_deck_vent_stations,
        deck_vent_widths: &inputs.bridge_deck_vent_widths,
        deck_vent_invert_elevations: &inputs.bridge_deck_vent_invert_elevations,
        deck_vent_soffit_elevations: &inputs.bridge_deck_vent_soffit_elevations,
        deck_vent_discharge_coefficients: &inputs.bridge_deck_vent_discharge_coefficients,
        deck_vent_types: &inputs.bridge_deck_vent_types,
        composed_embankment_blocked: &inputs.bridge_composed_embankment_blocked,
    }
}

fn bridge_deck_profile_for(
    inputs: &SteadyInputs,
    b_idx: usize,
    raw_units: UnitSystem,
) -> Option<crate::solvers::bridge::BridgeDeckProfile> {
    crate::solvers::bridge::reach_coupling::deck_profile_for(
        &bridge_reach_fields(inputs),
        b_idx,
        raw_units,
    )
}

pub fn bridge_ineffective_upstream_for(
    inputs: &SteadyInputs,
    b_idx: usize,
) -> Option<IneffectiveFlowAreas> {
    crate::solvers::bridge::reach_coupling::ineffective_upstream_for(
        &bridge_reach_fields(inputs),
        b_idx,
    )
}

pub fn bridge_ineffective_downstream_for(
    inputs: &SteadyInputs,
    b_idx: usize,
) -> Option<IneffectiveFlowAreas> {
    crate::solvers::bridge::reach_coupling::ineffective_downstream_for(
        &bridge_reach_fields(inputs),
        b_idx,
    )
}

fn bridge_face_geometry_for(
    inputs: &SteadyInputs,
    b_idx: usize,
    i: usize,
    raw_units: UnitSystem,
    num_slices: usize,
    densified_stations: &[f64],
    densified_tables: &[GeometryTable],
    densified_xs: &[Option<CrossSection>],
    densified_z_mins: &[f64],
    interval_length_m: f64,
) -> crate::solvers::bridge_interior::BridgeFaceSolveGeometry {
    let fields = bridge_reach_fields(inputs);
    let interior = crate::solvers::bridge_interior::interior_from_steady(inputs, b_idx);
    let anchor_reach_xs = interior.opening_anchor_reach_station.and_then(|st| {
        crate::solvers::bridge_interior::cross_section_at_reach_station(
            densified_stations,
            densified_xs,
            st,
            raw_units,
        )
    });
    crate::solvers::bridge::reach_coupling::face_geometry_for(
        crate::solvers::bridge::reach_coupling::BridgeFaceGeometryRequest {
            fields: &fields,
            interior: &interior,
            b_idx,
            i,
            raw_units,
            num_slices,
            densified_stations,
            densified_tables,
            densified_xs,
            densified_z_mins,
            interval_length_m,
            anchor_reach_xs: anchor_reach_xs.as_ref(),
        },
    )
}

fn bridge_coupling_for(
    inputs: &SteadyInputs,
    b_idx: usize,
) -> crate::solvers::bridge::BridgeCouplingParams {
    crate::solvers::bridge::reach_coupling::coupling_for(&bridge_reach_fields(inputs), b_idx)
}

/// Returns true when bridge `b_idx` specifies an opening-method-only geometry feature that
/// `FourSectionBridge` does not model (deck vents, unified roadway embankment profiles, explicit
/// BU/BD internal cross sections, or scalar left/right abutment block widths without sloping
/// abutment elevation profiles).
fn bridge_has_opening_only_features(inputs: &SteadyInputs, b_idx: usize) -> bool {
    let has_vents = inputs
        .bridge_deck_vent_widths
        .as_ref()
        .and_then(|v| v.get(b_idx))
        .is_some_and(|v| !v.is_empty())
        || inputs
            .bridge_deck_vent_left_stations
            .as_ref()
            .and_then(|v| v.get(b_idx))
            .is_some_and(|v| !v.is_empty());
    let has_embankment = inputs
        .bridge_roadway_embankments
        .as_ref()
        .and_then(|v| v.get(b_idx))
        .is_some_and(Option::is_some);
    let has_explicit_cuts = inputs
        .bridge_upstream_cross_sections
        .as_ref()
        .and_then(|v| v.get(b_idx))
        .is_some_and(Option::is_some)
        || inputs
            .bridge_downstream_cross_sections
            .as_ref()
            .and_then(|v| v.get(b_idx))
            .is_some_and(Option::is_some);
    let has_profile_abut = inputs
        .bridge_abutment_left_top_profile_stations
        .as_ref()
        .and_then(|v| v.get(b_idx))
        .is_some_and(|v| v.len() >= 2)
        || inputs
            .bridge_abutment_right_top_profile_stations
            .as_ref()
            .and_then(|v| v.get(b_idx))
            .is_some_and(|v| v.len() >= 2);
    let has_scalar_abut = !has_profile_abut
        && (inputs
            .bridge_abutment_left_widths
            .as_ref()
            .and_then(|v| v.get(b_idx))
            .is_some_and(|&w| w > 0.0)
            || inputs
                .bridge_abutment_right_widths
                .as_ref()
                .and_then(|v| v.get(b_idx))
                .is_some_and(|&w| w > 0.0)
            || inputs
                .bridge_abutment_block_widths
                .as_ref()
                .and_then(|v| v.get(b_idx))
                .is_some_and(|&w| w > 0.0));
    has_vents || has_embankment || has_explicit_cuts || has_scalar_abut
}

/// Whether bridge `b_idx` uses the HEC-RAS four-section method (default unless explicitly opted
/// into the legacy single-interval opening method `0`, or omitted while specifying opening-only
/// features such as deck vents, embankment profiles, explicit cuts, or scalar abutment widths).
pub(crate) fn bridge_uses_four_sections(inputs: &SteadyInputs, b_idx: usize) -> bool {
    match inputs
        .bridge_computation_methods
        .as_ref()
        .and_then(|v| v.get(b_idx))
        .copied()
    {
        Some(0) => false,
        Some(_) => true,
        None => !bridge_has_opening_only_features(inputs, b_idx),
    }
}

/// Bridge `b_idx` between two metric cross sections, listed in the direction of flow.
fn four_section_bridge<'a>(
    inputs: &SteadyInputs,
    b_idx: usize,
    units: UnitSystem,
    upstream: crate::solvers::bridge::four_section::ReachSection<'a>,
    downstream: crate::solvers::bridge::four_section::ReachSection<'a>,
    reach: &StepReach,
    reversed: bool,
) -> crate::solvers::bridge::four_section::FourSectionBridge<'a> {
    use crate::solvers::bridge::four_section::{
        FaceDeck, FacePier, FourSectionBridge, LowFlowChoice,
    };
    fn pick<T: Clone>(values: &Option<Vec<T>>, i: usize) -> Option<T> {
        values.as_ref().and_then(|v| v.get(i)).cloned()
    }
    let scale = if units == UnitSystem::USCustomary { FT_TO_M } else { 1.0 };
    let metric = |v: Vec<f64>| v.into_iter().map(|x| x * scale).collect::<Vec<f64>>();
    let deck = |stations: Option<Vec<f64>>, low: Option<Vec<f64>>, high: Option<Vec<f64>>| {
        let deck = FaceDeck {
            stations: metric(stations?),
            low: metric(low?),
            high: metric(high?),
        };
        let n = deck.stations.len();
        (n >= 2 && deck.low.len() == n && deck.high.len() == n).then_some(deck)
    };
    let mut deck_up = deck(
        pick(&inputs.bridge_deck_stations, b_idx),
        pick(&inputs.bridge_deck_low_elevations, b_idx),
        pick(&inputs.bridge_deck_high_elevations, b_idx),
    )
    .unwrap_or_else(|| {
        let (low, high) = (
            pick(&inputs.bridge_low_chords, b_idx).unwrap_or(0.0) * scale,
            pick(&inputs.bridge_high_chords, b_idx).unwrap_or(0.0) * scale,
        );
        let ends = |xs: &CrossSection| (xs.x[0], xs.x[xs.x.len() - 1]);
        let ((a, b), (c, d)) = (ends(upstream.xs), ends(downstream.xs));
        FaceDeck {
            stations: vec![a.min(c), b.max(d)],
            low: vec![low; 2],
            high: vec![high; 2],
        }
    });
    let mut deck_down = deck(
        pick(&inputs.bridge_deck_stations_downstream, b_idx),
        pick(&inputs.bridge_deck_low_elevations_downstream, b_idx),
        pick(&inputs.bridge_deck_high_elevations_downstream, b_idx),
    )
    .unwrap_or_else(|| deck_up.clone());

    let width = pick(&inputs.bridge_pier_widths, b_idx).unwrap_or(0.0);
    let piers_at = |stations: Vec<f64>| -> Vec<FacePier> {
        stations
        .into_iter()
        .enumerate()
        .map(|(i, station)| {
            let profile = |v: &Option<Vec<Vec<Vec<f64>>>>| {
                pick(v, b_idx).and_then(|p| p.get(i).cloned()).unwrap_or_default()
            };
            let (elevations, widths) = (
                profile(&inputs.bridge_pier_width_elevations),
                profile(&inputs.bridge_pier_width_values),
            );
            let (elevations, widths) = if elevations.is_empty() || elevations.len() != widths.len() {
                (vec![-1e6, 1e6], vec![width; 2])
            } else {
                (elevations, widths)
            };
            FacePier {
                station: station * scale,
                elevations: metric(elevations),
                widths: metric(widths),
            }
        })
        .collect()
    };
    let mut raw_pier_stations = pick(&inputs.bridge_pier_stations, b_idx).unwrap_or_default();
    if raw_pier_stations.is_empty() && width > 0.0 {
        let n_piers = pick(&inputs.bridge_num_piers, b_idx).unwrap_or(0).max(0) as usize;
        if n_piers > 0 {
            let (span_l, span_r) = upstream
                .xs
                .is_overbank
                .as_ref()
                .filter(|f| f.len() == upstream.xs.x.len())
                .and_then(|flags| {
                    let first = flags.iter().position(|&f| !f)?;
                    let last = flags.iter().rposition(|&f| !f)?;
                    Some((upstream.xs.x[first] / scale, upstream.xs.x[last] / scale))
                })
                .unwrap_or((
                    upstream.xs.x[0] / scale,
                    upstream.xs.x[upstream.xs.x.len() - 1] / scale,
                ));
            raw_pier_stations = (1..=n_piers)
                .map(|k| span_l + (span_r - span_l) * (k as f64) / ((n_piers + 1) as f64))
                .collect();
        }
    }
    let mut piers = piers_at(raw_pier_stations);
    let mut piers_down = pick(&inputs.bridge_pier_stations_downstream, b_idx)
        .filter(|s| s.len() == piers.len() && !s.is_empty())
        .map(piers_at);

    let mut abutments: Vec<_> = [
        (
            &inputs.bridge_abutment_left_top_profile_stations,
            &inputs.bridge_abutment_left_top_profile_elevations,
        ),
        (
            &inputs.bridge_abutment_right_top_profile_stations,
            &inputs.bridge_abutment_right_top_profile_elevations,
        ),
    ]
    .into_iter()
    .filter_map(|(stations, elevations)| {
        let (stations, elevations) = (pick(stations, b_idx)?, pick(elevations, b_idx)?);
        (stations.len() >= 2 && stations.len() == elevations.len()).then(|| {
            crate::geometry::BlockedObstruction {
                stations: metric(stations),
                elevations: metric(elevations),
            }
        })
    })
    .collect();

    let total = reach.length_channel;
    let opening = (pick(&inputs.bridge_lengths, b_idx).unwrap_or(0.0) * scale).clamp(0.0, total);
    let before = pick(&inputs.bridge_upstream_distances, b_idx)
        .map_or(0.5 * (total - opening), |d| d * scale)
        .clamp(0.0, total - opening);
    let mut lengths = [before, opening, total - opening - before];

    // HEC-RAS Ch. 5 Bridge Skew: project deck, abutment, and pier stations perpendicular to flow
    // by cos(theta_deck) around the opening center, keeping valley-wall embankment tie-ins intact,
    // and project skewed pier widths as w_eff = w * cos(theta_pier) + L_deck * sin(theta_pier).
    let deck_skew_deg = pick(&inputs.bridge_skew_angles, b_idx)
        .unwrap_or(0.0)
        .abs()
        .min(59.0);
    if deck_skew_deg > 1e-6 && deck_up.stations.len() >= 2 {
        let cos_d = deck_skew_deg.to_radians().cos();
        let low_min = deck_up.low.iter().copied().fold(f64::INFINITY, f64::min);
        let low_max = deck_up.low.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let (open_l, open_r) = if low_max > low_min + 1e-6 {
            let mut ol = f64::INFINITY;
            let mut or_ = f64::NEG_INFINITY;
            for (&x, &lo) in deck_up.stations.iter().zip(&deck_up.low) {
                if lo > low_min + 1e-6 {
                    ol = ol.min(x);
                    or_ = or_.max(x);
                }
            }
            (ol, or_)
        } else {
            (deck_up.stations[0], deck_up.stations[deck_up.stations.len() - 1])
        };
        let x_ref = 0.5 * (open_l + open_r);
        let scale_x = |x: f64| x_ref + (x - x_ref) * cos_d;
        let bed_min = upstream
            .xs
            .y
            .iter()
            .chain(&downstream.xs.y)
            .copied()
            .fold(f64::INFINITY, f64::min);
        let skew_deck = |d: &mut FaceDeck, xs: &CrossSection| {
            let orig_first = d.stations[0];
            let orig_last = d.stations[d.stations.len() - 1];
            for x in &mut d.stations {
                *x = scale_x(*x);
            }
            let xs_min = xs.x[0];
            let xs_max = xs.x[xs.x.len() - 1];
            let z_emb = if bed_min.is_finite() { bed_min - 1.0 } else { -1e6 };
            if orig_first <= xs_min + 1e-6 && d.stations[0] > xs_min + 1e-6 {
                let first_s = d.stations[0];
                let first_hi = d.high[0];
                let first_lo = d.low[0];
                if first_lo <= low_min + 1e-6 && low_max > low_min + 1e-6 {
                    d.stations.insert(0, xs_min);
                    d.high.insert(0, first_hi);
                    d.low.insert(0, first_lo);
                } else {
                    d.stations.insert(0, first_s);
                    d.high.insert(0, first_hi);
                    d.low.insert(0, z_emb);
                    d.stations.insert(0, xs_min);
                    d.high.insert(0, first_hi);
                    d.low.insert(0, z_emb);
                }
            }
            if orig_last >= xs_max - 1e-6 && d.stations[d.stations.len() - 1] < xs_max - 1e-6 {
                let last_s = d.stations[d.stations.len() - 1];
                let last_hi = d.high[d.high.len() - 1];
                let last_lo = d.low[d.low.len() - 1];
                if last_lo <= low_min + 1e-6 && low_max > low_min + 1e-6 {
                    d.stations.push(xs_max);
                    d.high.push(last_hi);
                    d.low.push(last_lo);
                } else {
                    d.stations.push(last_s);
                    d.high.push(last_hi);
                    d.low.push(z_emb);
                    d.stations.push(xs_max);
                    d.high.push(last_hi);
                    d.low.push(z_emb);
                }
            }
        };
        skew_deck(&mut deck_up, upstream.xs);
        skew_deck(&mut deck_down, downstream.xs);
        for ab in &mut abutments {
            for x in &mut ab.stations {
                *x = scale_x(*x);
            }
        }
        for p in &mut piers {
            p.station = scale_x(p.station);
        }
        if let Some(down) = &mut piers_down {
            for p in down {
                p.station = scale_x(p.station);
            }
        }
    }

    if let Some(pier_skews) = pick(&inputs.bridge_pier_skew_angles, b_idx) {
        let apply_pier_skews = |list: &mut [FacePier]| {
            for (p, &ang) in list.iter_mut().zip(&pier_skews) {
                let deg = ang.abs().min(59.0);
                if deg > 1e-6 {
                    let rad = deg.to_radians();
                    let (sin_p, cos_p) = rad.sin_cos();
                    for w in &mut p.widths {
                        if *w > 0.0 {
                            *w = *w * cos_p + opening * sin_p;
                        }
                    }
                }
            }
        };
        apply_pier_skews(&mut piers);
        if let Some(down) = &mut piers_down {
            apply_pier_skews(down);
        }
    }

    if reversed {
        std::mem::swap(&mut deck_up, &mut deck_down);
        if let Some(down) = &mut piers_down {
            std::mem::swap(&mut piers, down);
        }
        lengths.reverse();
    }
    let shape = crate::solvers::bridge::PierShape::from_i32(
        pick(&inputs.bridge_pier_shapes, b_idx).unwrap_or(0),
    );
    let positive = |v: &Option<Vec<f64>>| pick(v, b_idx).filter(|&x| x > 0.0);
    let weir = positive(&inputs.bridge_weir_coeffs);
    let wspro_default_type = if !abutments.is_empty() { 3 } else { 1 };
    let wspro = crate::solvers::bridge::wspro::WsproParams {
        user_coeff: positive(&inputs.bridge_wspro_coeffs),
        abutment_type: pick(&inputs.bridge_wspro_abutment_types, b_idx)
            .filter(|&t| (1..=4).contains(&t))
            .unwrap_or(wspro_default_type),
        embankment_slope: pick(&inputs.bridge_wspro_embankment_slopes, b_idx)
            .filter(|&x| x.is_finite() && x >= 0.0)
            .unwrap_or(1.0),
        top_left: pick(&inputs.bridge_wspro_top_elevations_left, b_idx)
            .flatten()
            .filter(|z| z.is_finite())
            .map(|z| z * scale),
        top_right: pick(&inputs.bridge_wspro_top_elevations_right, b_idx)
            .flatten()
            .filter(|z| z.is_finite())
            .map(|z| z * scale),
        toe_left: pick(&inputs.bridge_wspro_toe_elevations_left, b_idx)
            .flatten()
            .filter(|z| z.is_finite())
            .map(|z| z * scale),
        toe_right: pick(&inputs.bridge_wspro_toe_elevations_right, b_idx)
            .flatten()
            .filter(|z| z.is_finite())
            .map(|z| z * scale),
        abut_width: pick(&inputs.bridge_wspro_abutment_widths, b_idx)
            .flatten()
            .filter(|w| w.is_finite() && *w > 0.0)
            .map(|w| w * scale),
        wingwall_angle: pick(&inputs.bridge_wspro_wingwall_angles, b_idx)
            .flatten()
            .filter(|a| a.is_finite() && *a > 0.0),
        approach_centroid: pick(&inputs.bridge_wspro_approach_centroids, b_idx)
            .flatten()
            .filter(|x| x.is_finite())
            .map(|x| x * scale),
        piers_continuous: pick(&inputs.bridge_wspro_piers_continuous, b_idx).unwrap_or(false),
        use_geom_mean_sf: pick(&inputs.bridge_wspro_use_geom_mean_sf, b_idx).unwrap_or(true),
    };
    FourSectionBridge {
        upstream,
        downstream,
        deck_up,
        deck_down,
        piers,
        piers_down,
        abutments,
        lengths,
        contraction: reach.contraction,
        expansion: reach.expansion,
        friction: reach.friction,
        memory: inputs.structure_memory.clone().map(|m| (m, 2 * b_idx + usize::from(reversed))),
        low_flow: match pick(&inputs.bridge_low_flow_methods, b_idx).unwrap_or(0) {
            1 => LowFlowChoice::Yarnell,
            2 => LowFlowChoice::Momentum,
            4 => LowFlowChoice::Wspro,
            5 => LowFlowChoice::Highest { momentum: true, yarnell: false, wspro: false },
            6 => LowFlowChoice::Highest { momentum: false, yarnell: true, wspro: false },
            7 => LowFlowChoice::Highest { momentum: true, yarnell: true, wspro: false },
            8 => LowFlowChoice::Highest { momentum: false, yarnell: false, wspro: true },
            9 => LowFlowChoice::Highest { momentum: true, yarnell: false, wspro: true },
            10 => LowFlowChoice::Highest { momentum: false, yarnell: true, wspro: true },
            11 => LowFlowChoice::Highest { momentum: true, yarnell: true, wspro: true },
            _ => LowFlowChoice::Energy,
        },
        high_flow_energy: pick(&inputs.bridge_high_flow_methods, b_idx) == Some(1),
        pressure_flow_use_energy: pick(&inputs.bridge_pressure_flow_use_energy, b_idx).unwrap_or(true),
        momentum_add_friction: pick(&inputs.bridge_momentum_add_friction, b_idx).unwrap_or(true),
        momentum_add_weight: pick(&inputs.bridge_momentum_add_weight, b_idx).unwrap_or(true),
        drag_coeff: positive(&inputs.bridge_pier_drag_coeffs)
            .unwrap_or_else(|| shape.drag_coefficient()),
        yarnell_k: positive(&inputs.bridge_yarnell_coeffs)
            .unwrap_or_else(|| shape.yarnell_coefficient()),
        inlet_coeff: pick(&inputs.bridge_pressure_flow_coeffs_inlet, b_idx).unwrap_or(0.0),
        orifice_coeff: positive(&inputs.bridge_orifice_coeffs).unwrap_or(0.8),
        weir_coeff: if units == UnitSystem::USCustomary {
            weir.unwrap_or(2.6) * FT_TO_M.sqrt()
        } else {
            weir.unwrap_or(1.44)
        },
        max_submergence: positive(&inputs.bridge_max_weir_submergence).unwrap_or(0.98),
        min_weir_elevation: pick(&inputs.bridge_min_weir_elevations, b_idx)
            .filter(|&z| z != 0.0)
            .map(|z| z * scale),
        wspro,
        wspro_exit: None,
        wspro_approach: None,
        std_step_tol: inputs
            .std_step_tol
            .filter(|&v| v.is_finite() && v > 0.0)
            .map(|v| v * scale)
            .unwrap_or(HEC_STD_STEP_TOL),
        critical_levels: Default::default(),
        root_fallback: Default::default(),
    }
}

/// Read-only diagnostic helper: builds the exact [`FourSectionBridge`] used by [`solve_steady`]
/// for `bridge_idx` (when no densification splits its interval) and passes it to `f`.
pub fn with_four_section_bridge<R>(
    inputs: &SteadyInputs,
    bridge_idx: usize,
    f: impl FnOnce(&crate::solvers::bridge::four_section::FourSectionBridge<'_>) -> R,
) -> Option<R> {
    let inputs = crate::solvers::bridge_roadway_compose::composed_steady_inputs(inputs);
    let raw_units = inputs
        .cross_sections
        .first()
        .map(|xs| xs.unit_system)
        .unwrap_or(UnitSystem::Metric);
    let scale = if raw_units == UnitSystem::USCustomary { FT_TO_M } else { 1.0 };
    let num_slices = inputs.num_slices.unwrap_or(100).max(2);
    let c_contraction = inputs
        .coeff_contraction
        .unwrap_or(crate::geometry::DEFAULT_COEFF_CONTRACTION);
    let c_expansion = inputs
        .coeff_expansion
        .unwrap_or(crate::geometry::DEFAULT_COEFF_EXPANSION);
    let mut xs_with_indices: Vec<(usize, CrossSection)> = inputs
        .cross_sections
        .iter()
        .enumerate()
        .map(|(idx, xs)| (idx, xs.to_metric()))
        .collect();
    xs_with_indices.sort_by(|a, b| b.1.station.partial_cmp(&a.1.station).unwrap());
    let bs = inputs.bridge_stations.as_ref()?.get(bridge_idx).copied()? * scale;
    let i = xs_with_indices
        .windows(2)
        .position(|w| w[0].1.station >= bs && w[1].1.station <= bs)?;
    let make_table = |(orig_idx, xs): &(usize, CrossSection)| {
        let levee = |stations: &Option<Vec<f64>>, elevations: &Option<Vec<f64>>| {
            let at = |v: &Option<Vec<f64>>| v.as_ref().and_then(|v| v.get(*orig_idx)).copied().unwrap_or(0.0);
            let (station, elevation) = (at(stations), at(elevations));
            (station != 0.0 || elevation != 0.0)
                .then(|| (station * scale, (elevation != 0.0).then_some(elevation * scale)))
        };
        let left_levee = levee(&inputs.levee_left_stations, &inputs.levee_left_elevations);
        let right_levee = levee(&inputs.levee_right_stations, &inputs.levee_right_elevations);
        xs.generate_lookup_table_with_levees(num_slices, left_levee, right_levee)
    };
    let table_up = make_table(&xs_with_indices[i]);
    let table_down = make_table(&xs_with_indices[i + 1]);
    let length = xs_with_indices[i].1.station - xs_with_indices[i + 1].1.station;
    let reach = StepReach {
        length_channel: length,
        length_left: length,
        length_right: length,
        contraction: xs_with_indices[i].1.coeff_contraction.unwrap_or(c_contraction),
        expansion: xs_with_indices[i].1.coeff_expansion.unwrap_or(c_expansion),
        friction: FrictionSlopeMethod::from_option(inputs.friction_slope_method),
    };
    let upstream = crate::solvers::bridge::four_section::ReachSection {
        table: &table_up,
        xs: &xs_with_indices[i].1,
    };
    let downstream = crate::solvers::bridge::four_section::ReachSection {
        table: &table_down,
        xs: &xs_with_indices[i + 1].1,
    };
    let bridge = four_section_bridge(&inputs, bridge_idx, raw_units, upstream, downstream, &reach, false);
    Some(f(&bridge))
}

/// Checks the inputs and solves them, or says what is wrong with them.
pub fn try_solve_steady(inputs: &SteadyInputs) -> Result<SteadyResult, String> {
    crate::solvers::input_check::check_steady_inputs(inputs).map_err(|errors| errors.join("\n"))?;
    Ok(solve_steady(inputs))
}

/// Runs the steady-state water surface profile solver.
///
/// The inputs are not checked: ones that `check_steady_inputs` refuses can panic or give
/// meaningless levels. Use [`try_solve_steady`] for data from outside.
pub fn solve_steady(inputs: &SteadyInputs) -> SteadyResult {
    let inputs = crate::solvers::bridge_roadway_compose::composed_steady_inputs(inputs);
    let mut result = if crate::solvers::lateral::has_lateral(&inputs) {
        crate::solvers::lateral::solve_with_lateral_structures(&inputs)
    } else if crate::solvers::junction::has_junction(&inputs) {
        crate::solvers::junction::solve_steady_junction(&inputs)
    } else {
        solve_steady_single_reach(&inputs)
    };
    result.warnings.extend(crate::solvers::input_check::unused_input_warnings(&inputs));
    result
}

/// Single-reach steady solver (no tributary junction).
pub fn solve_steady_single_reach(inputs: &SteadyInputs) -> SteadyResult {
    let raw_units = inputs
        .cross_sections
        .first()
        .map(|xs| xs.unit_system)
        .unwrap_or(UnitSystem::Metric);
    let q = if raw_units == UnitSystem::USCustomary {
        inputs.flow_rate * crate::utils::CFS_TO_CMS
    } else {
        inputs.flow_rate
    };
    let flow_reverses = q < -1e-12;

    let num_slices = inputs.num_slices.unwrap_or(100).max(2);
    let c_contraction = inputs
        .coeff_contraction
        .unwrap_or(crate::geometry::DEFAULT_COEFF_CONTRACTION);
    let c_expansion = inputs
        .coeff_expansion
        .unwrap_or(crate::geometry::DEFAULT_COEFF_EXPANSION);

    // Convert all cross sections to metric internally, zipping with their original index
    let mut xs_with_indices: Vec<(usize, CrossSection)> = inputs.cross_sections.iter()
        .enumerate()
        .map(|(idx, xs)| (idx, xs.to_metric()))
        .collect();

    // Sort descending by station (upstream to downstream)
    // Upstream has larger station numbers, index 0 is most upstream.
    xs_with_indices.sort_by(|a, b| b.1.station.partial_cmp(&a.1.station).unwrap());
    let m = xs_with_indices.len();

    let q_sorted: Vec<f64> = xs_with_indices
        .iter()
        .map(|(orig_idx, _)| {
            let flow_val = inputs
                .flow_rates
                .as_ref()
                .and_then(|qs| qs.get(*orig_idx))
                .copied()
                .unwrap_or(inputs.flow_rate);
            if raw_units == UnitSystem::USCustomary {
                flow_val * crate::utils::CFS_TO_CMS
            } else {
                flow_val
            }
        })
        .collect();

    let xs_list: Vec<CrossSection> = xs_with_indices.iter().map(|(_, xs)| xs.clone()).collect();

    // Generate geometry tables using original indices to lookup levee settings
    let make_table = |(orig_idx, xs): &(usize, CrossSection)| {
        let levee = |stations: &Option<Vec<f64>>, elevations: &Option<Vec<f64>>| {
            // Zero stands for "not given": a section without a levee has both at zero, and a
            // levee without its own elevation takes the ground there.
            let at = |v: &Option<Vec<f64>>| v.as_ref().and_then(|v| v.get(*orig_idx)).copied().unwrap_or(0.0);
            let (station, elevation) = (at(stations), at(elevations));
            let scale = if raw_units == UnitSystem::USCustomary { FT_TO_M } else { 1.0 };
            (station != 0.0 || elevation != 0.0)
                .then(|| (station * scale, (elevation != 0.0).then_some(elevation * scale)))
        };
        let left_levee = levee(&inputs.levee_left_stations, &inputs.levee_left_elevations);
        let right_levee = levee(&inputs.levee_right_stations, &inputs.levee_right_elevations);

        xs.generate_lookup_table_with_levees(num_slices, left_levee, right_levee)
    };
    let make_tables = || xs_with_indices.iter().map(make_table).collect::<Vec<GeometryTable>>();
    let memory = inputs.structure_memory.as_deref();
    let tables = memory.map_or_else(make_tables, |m| m.tables(make_tables));

    let z_mins: Vec<f64> = xs_list.iter().map(|xs| xs.y.iter().cloned().fold(f64::INFINITY, f64::min)).collect();


    // DENSIFICATION STEP: Automatic Reach Interpolation
    let max_sp = inputs.max_spacing.map(|sp| {
        if raw_units == UnitSystem::USCustomary {
            sp * FT_TO_M
        } else {
            sp
        }
    });
    let densify_policy =
        DensifyReachModifierPolicy::from_option(inputs.densify_reach_modifier_policy);

    let mut densified_tables = Vec::new();
    let mut densified_z_mins = Vec::new();
    let mut densified_stations = Vec::new();
    let mut densified_xs: Vec<Option<CrossSection>> = Vec::new();
    let mut original_to_densified = Vec::new();

    for i in 0..m {
        let current_idx = densified_tables.len();
        original_to_densified.push(current_idx);

        densified_tables.push(tables[i].clone());
        densified_z_mins.push(z_mins[i]);
        densified_stations.push(xs_list[i].station);
        densified_xs.push(Some(xs_list[i].clone()));

        if i < m - 1 {
            let dx = xs_list[i].station - xs_list[i + 1].station;
            if let Some(limit) = max_sp {
                // A culvert without its own bounding stations joins the two sections around it.
                let (above, below) = (xs_list[i].station, xs_list[i + 1].station);
                let holds_culvert = inputs.culvert_stations.iter().flatten().enumerate().any(|(c, &s)| {
                    let s = if raw_units == UnitSystem::USCustomary { s * FT_TO_M } else { s };
                    s < above
                        && s > below
                        && !crate::solvers::culvert_reach_layout::culvert_has_explicit_bounds_steady(inputs, c)
                });
                if limit > 0.0 && dx > limit && !holds_culvert {
                    let num_spaces = (dx / limit).ceil() as usize;
                    let ds = dx / num_spaces as f64;
                    for k in 1..num_spaces {
                        let t = k as f64 / num_spaces as f64;
                        let s_interp = xs_list[i].station - k as f64 * ds;

                        let (t_interp, z_interp, mut xs_opt) = crate::geometry::densify_interior_node(
                            &xs_list[i],
                            &xs_list[i + 1],
                            &tables[i],
                            z_mins[i],
                            &tables[i + 1],
                            z_mins[i + 1],
                            s_interp,
                            t,
                            num_slices,
                            densify_policy,
                        );
                        if xs_opt.is_none()
                            && xs_list[i].blocked_obstructions.is_none()
                            && xs_list[i + 1].blocked_obstructions.is_none()
                            && tables[i].levee_left.is_none()
                            && tables[i].levee_right.is_none()
                            && tables[i + 1].levee_left.is_none()
                            && tables[i + 1].levee_right.is_none()
                            && xs_list[i].x == xs_list[i + 1].x
                        {
                            xs_opt = Some(crate::geometry::interpolate_cross_section(
                                &xs_list[i],
                                &xs_list[i + 1],
                                t,
                                s_interp,
                            ));
                        }

                        densified_tables.push(t_interp);
                        densified_z_mins.push(z_interp);
                        densified_stations.push(s_interp);
                        densified_xs.push(xs_opt);
                    }
                }
            }
        }
    }

    let _bridge_face_intervals = crate::solvers::bridge_interior::apply_bridge_reach_layout_steady(
        inputs,
        raw_units,
        num_slices,
        &mut densified_stations,
        &mut densified_tables,
        &mut densified_z_mins,
        &mut densified_xs,
    );
    let _culvert_face_intervals =
        crate::solvers::culvert_reach_layout::apply_culvert_reach_layout_steady(
            inputs,
            raw_units,
            num_slices,
            &mut densified_stations,
            &mut densified_tables,
            &mut densified_z_mins,
            &mut densified_xs,
        );
    let _inline_structure_face_intervals =
        crate::solvers::inline_structure_reach_layout::apply_inline_structure_reach_layout_steady(
            inputs,
            raw_units,
            num_slices,
            &mut densified_stations,
            &mut densified_tables,
            &mut densified_z_mins,
            &mut densified_xs,
        );
    let original_stations: Vec<f64> = xs_list.iter().map(|xs| xs.station).collect();
    let covered_sections = crate::solvers::bridge_interior::refresh_original_to_densified(
        &original_stations,
        &densified_stations,
        &mut original_to_densified,
    );

    // Re-resolve the bridge, culvert, and inline structure face intervals on the final post-layout stations vector.
    // This is critical because layouts may remove internal nodes inside structure intervals, changing their indices.
    let bridge_face_intervals = crate::solvers::bridge_interior::re_resolve_bridge_intervals(
        inputs,
        raw_units,
        &densified_stations,
    );
    let culvert_face_intervals = crate::solvers::culvert_reach_layout::re_resolve_culvert_intervals(
        inputs,
        raw_units,
        &densified_stations,
    );
    let inline_structure_face_intervals =
        crate::solvers::inline_structure_reach_layout::re_resolve_inline_structure_intervals(
            inputs,
            raw_units,
            &densified_stations,
        );

    let bridge_at_interval: std::collections::HashMap<usize, usize> = bridge_face_intervals
        .iter()
        .enumerate()
        .filter_map(|(b_idx, interval)| interval.map(|i| (i, b_idx)))
        .collect();
    let mut culvert_at_interval: std::collections::HashMap<usize, Vec<usize>> =
        std::collections::HashMap::new();
    for (i, c_idx) in
        crate::solvers::culvert_reach_layout::culvert_intervals_from_faces(&culvert_face_intervals)
    {
        culvert_at_interval.entry(i).or_default().push(c_idx);
    }
    let inline_structure_at_interval: std::collections::HashMap<usize, usize> =
        crate::solvers::inline_structure_reach_layout::inline_structure_intervals_from_faces(
            &inline_structure_face_intervals,
        )
        .into_iter()
        .collect();

    let layout_warnings = {
        let user = |s: f64| if raw_units == UnitSystem::USCustomary { s / FT_TO_M } else { s };
        let mut warnings: Vec<String> = covered_sections
            .iter()
            .map(|&s| {
                format!(
                    "The cross section at station {:.2} is inside a structure and was left out; it shows the results of the nearest section.",
                    user(s)
                )
            })
            .collect();
        let (first, last) = (user(xs_list[0].station), user(xs_list[m - 1].station));
        let placed = [
            ("Bridge", &inputs.bridge_stations, &bridge_face_intervals),
            ("Culvert", &inputs.culvert_stations, &culvert_face_intervals),
            ("Inline weir", &inputs.inline_structure_stations, &inline_structure_face_intervals),
        ];
        // The kind and station of the structure that is modeled in each interval.
        let mut taken: std::collections::HashMap<usize, (&str, f64)> = std::collections::HashMap::new();
        for (kind, stations, intervals) in placed {
            let found = stations.iter().flatten().zip(intervals).enumerate();
            for (k, (&s, interval)) in found {
                let Some(i) = *interval else {
                    if s < first && s > last {
                        warnings.push(format!(
                            "{kind} at station {s:.2} could not be placed between two cross sections and was left out."
                        ));
                    }
                    continue;
                };
                // Of several bridges or weirs in one gap, the last one is modeled.
                let kept = kind == "Culvert" || intervals.iter().rposition(|other| *other == Some(i)) == Some(k);
                match taken.get(&i) {
                    Some(&(other, at)) if other != kind => warnings.push(format!(
                        "{kind} at station {s:.2} was left out: the {} at station {at:.2} is between the same two cross sections.",
                        other.to_lowercase()
                    )),
                    _ if !kept => warnings.push(format!(
                        "{kind} at station {s:.2} was left out: another one is between the same two cross sections."
                    )),
                    _ => {
                        taken.insert(i, (kind, s));
                    }
                }
            }
        }
        warnings
    };

    const STATION_TOL: f64 = 1e-4;
    let mut densified_q = Vec::with_capacity(densified_stations.len());
    for &s in &densified_stations {
        // The flow of a section runs to the next one that the water reaches.
        let from = if flow_reverses {
            xs_list.iter().position(|xs| xs.station <= s + STATION_TOL).unwrap_or(m - 1)
        } else {
            xs_list.iter().rposition(|xs| xs.station >= s - STATION_TOL).unwrap_or(0)
        };
        densified_q.push(q_sorted[from]);
    }

    let dm = densified_tables.len();

    // Overbank lengths and loss coefficients belong to the reach below a cross section, so every
    // node down to the next section uses that section's values.
    let friction = FrictionSlopeMethod::from_option(inputs.friction_slope_method);
    let section_above = |s: f64| {
        xs_list
            .iter()
            .rposition(|xs| xs.station >= s - STATION_TOL)
            .unwrap_or(0)
    };
    let length_ratio = |lengths: &Option<Vec<f64>>, sorted: usize| {
        if sorted + 1 >= m {
            return 1.0;
        }
        let channel = xs_list[sorted].station - xs_list[sorted + 1].station;
        lengths
            .as_ref()
            .and_then(|v| v.get(xs_with_indices[sorted].0))
            .map(|&l| if raw_units == UnitSystem::USCustomary { l * FT_TO_M } else { l })
            .filter(|&l| l > 0.0 && channel > 1e-9)
            .map_or(1.0, |l| l / channel)
    };
    let step_reaches: Vec<StepReach> = (0..dm.saturating_sub(1))
        .map(|i| {
            let above = section_above(densified_stations[i]);
            let length = densified_stations[i] - densified_stations[i + 1];
            let source = densified_xs[i]
                .as_ref()
                .filter(|xs| xs.coeff_contraction.is_some() || xs.coeff_expansion.is_some())
                .unwrap_or(&xs_list[above]);
            StepReach {
                length_channel: length,
                length_left: length * length_ratio(&inputs.reach_lengths_left, above),
                length_right: length * length_ratio(&inputs.reach_lengths_right, above),
                contraction: source.coeff_contraction.unwrap_or(c_contraction),
                expansion: source.coeff_expansion.unwrap_or(c_expansion),
                friction,
            }
        })
        .collect();
    let step_reach = |i: usize| step_reaches[i];
    // HEC-RAS reads contraction/expansion coefficients from the cross section being computed
    // (`target` = `xs2`: upstream section `i` in subcritical flow, downstream section `i + 1` in
    // supercritical flow), while reach lengths always belong to interval `i`.
    let step_reach_to = |interval: usize, target: usize| -> StepReach {
        let mut r = step_reaches[interval];
        if let Some(xs) = densified_xs[target]
            .as_ref()
            .filter(|xs| xs.coeff_contraction.is_some() || xs.coeff_expansion.is_some())
        {
            r.contraction = xs.coeff_contraction.unwrap_or(c_contraction);
            r.expansion = xs.coeff_expansion.unwrap_or(c_expansion);
        }
        r
    };
    let mut unbalanced_nodes = std::collections::BTreeSet::new();
    let mut min_error_nodes = std::collections::BTreeSet::new();

    let step_tols = StepTolerances::from_inputs(inputs, raw_units);

    // Calculate critical depths and elevations in the subcritical sweep order (downstream to
    // upstream for Q > 0; upstream to downstream for Q < 0) so CRIT_PAR carries the previous
    // section's channel critical depth as its starting guess, matching HEC-RAS.
    let crit_method = CriticalDepthMethod::from_option(inputs.critical_depth_method);
    let find_critical = || -> Vec<f64> {
        let mut ycs = vec![0.0; dm];
        let mut carry_depth: Option<f64> = None;
        let order: Box<dyn Iterator<Item = usize>> = if flow_reverses {
            Box::new(0..dm)
        } else {
            Box::new((0..dm).rev())
        };
        for (step_k, idx) in order.enumerate() {
            let q_local_mag = densified_q[idx].abs();
            let is_downstream_boundary = step_k == 0;
            let (yc, next_carry) = solve_critical_depth_with_options(
                densified_xs[idx].as_ref(),
                &densified_tables[idx],
                q_local_mag,
                crit_method,
                is_downstream_boundary,
                carry_depth,
                step_tols.critical_tol,
                true,
            );
            ycs[idx] = yc;
            carry_depth = next_carry;
        }
        ycs
    };
    let ycs = memory.map_or_else(find_critical, |m| m.critical_depths(&densified_q, find_critical));
    let critical_wsels: Vec<f64> = densified_z_mins
        .iter()
        .zip(&ycs)
        .map(|(&z, &yc)| z + yc)
        .collect();

    let regime = inputs.regime; // 0=Subcritical, 1=Supercritical, 2=Mixed
    // During the supercritical pass, HEC-RAS calls CRITWS again marching in the downstream
    // direction, carrying the channel critical depth from the previous upstream section.
    let sup_ycs: Vec<f64> = if regime != 0 && crit_method == CriticalDepthMethod::Parabolic {
        let mut sycs = vec![0.0; dm];
        let mut carry_depth: Option<f64> = None;
        let order: Box<dyn Iterator<Item = usize>> = if flow_reverses {
            Box::new((0..dm).rev())
        } else {
            Box::new(0..dm)
        };
        for idx in order {
            let q_local_mag = densified_q[idx].abs();
            let (yc, next_carry) = solve_critical_depth_with_options(
                densified_xs[idx].as_ref(),
                &densified_tables[idx],
                q_local_mag,
                crit_method,
                false,
                carry_depth,
                step_tols.critical_tol,
                true,
            );
            sycs[idx] = yc;
            carry_depth = next_carry;
        }
        sycs
    } else {
        ycs.clone()
    };
    let sup_critical_wsels: Vec<f64> = densified_z_mins
        .iter()
        .zip(&sup_ycs)
        .map(|(&z, &yc)| z + yc)
        .collect();
    let mut wsel_metric = vec![0.0; dm];

    // Boundary conditions in metric
    let ds_bc_type = inputs.downstream_bc_type.unwrap_or(0);
    let ds_wsel_metric = match ds_bc_type {
        1 => Some(critical_wsels[dm - 1]),
        2 => {
            let slope = inputs.downstream_bc_slope.unwrap_or(0.01);
            let q_local = densified_q[dm - 1];
            Some(solve_normal_depth(
                densified_xs[dm - 1].as_ref(),
                &densified_tables[dm - 1],
                q_local,
                slope,
                Some(critical_wsels[dm - 1]),
            ))
        }
        3 => {
            if let (Some(rq), Some(rw)) = (
                &inputs.downstream_bc_rating_q,
                &inputs.downstream_bc_rating_wsel,
            ) {
                let q_local_user = if raw_units == UnitSystem::USCustomary {
                    densified_q[dm - 1] / CFS_TO_CMS
                } else {
                    densified_q[dm - 1]
                };
                interpolate_rating_curve(q_local_user, rq, rw).map(|w| {
                    if raw_units == UnitSystem::USCustomary {
                        w * FT_TO_M
                    } else {
                        w
                    }
                })
            } else {
                None
            }
        }
        _ => inputs.downstream_wsel.map(|w| {
            if raw_units == UnitSystem::USCustomary {
                w * FT_TO_M
            } else {
                w
            }
        }),
    }
    .unwrap_or(critical_wsels[dm - 1]);

    let us_bc_type = inputs.upstream_bc_type.unwrap_or(0);
    let us_wsel_metric = match us_bc_type {
        1 => Some(critical_wsels[0]),
        2 => {
            let slope = inputs.upstream_bc_slope.unwrap_or(0.01);
            let q_local = densified_q[0];
            Some(solve_normal_depth(
                densified_xs[0].as_ref(),
                &densified_tables[0],
                q_local,
                slope,
                Some(sup_critical_wsels[0]),
            ))
        }
        3 => {
            if let (Some(rq), Some(rw)) = (
                &inputs.upstream_bc_rating_q,
                &inputs.upstream_bc_rating_wsel,
            ) {
                let q_local_user = if raw_units == UnitSystem::USCustomary {
                    densified_q[0] / CFS_TO_CMS
                } else {
                    densified_q[0]
                };
                interpolate_rating_curve(q_local_user, rq, rw).map(|w| {
                    if raw_units == UnitSystem::USCustomary {
                        w * FT_TO_M
                    } else {
                        w
                    }
                })
            } else {
                None
            }
        }
        _ => inputs.upstream_wsel.map(|w| {
            if raw_units == UnitSystem::USCustomary {
                w * FT_TO_M
            } else {
                w
            }
        }),
    }
    .unwrap_or(critical_wsels[0]);

    let culvert_count = inputs.culvert_stations.as_ref().map(|s| s.len());
    let mut sub_culverts = vec![None; culvert_count.unwrap_or(0)];
    let mut super_culverts = sub_culverts.clone();
    let inline_structure_count = inputs.inline_structure_stations.as_ref().map(|s| s.len());
    let mut sub_weirs = vec![None; inline_structure_count.unwrap_or(0)];
    let mut super_weirs = sub_weirs.clone();
    let face = |k: usize| crate::solvers::crossing::Face {
        table: &densified_tables[k],
        xs: densified_xs[k].as_ref(),
        bed: densified_z_mins[k],
        critical: critical_wsels[k],
        full_section: false,
    };
    // Fast water leaves a bridge at critical depth at most, and without gaining energy.
    let below_bridge = |inlet: usize, outlet: usize, level: f64, solved_user: f64| {
        let solved = if raw_units == UnitSystem::USCustomary { solved_user * FT_TO_M } else { solved_user };
        let energy = face(inlet).energy(level, densified_q[inlet].abs());
        let lowest = face(outlet).fast_level_for_energy(energy, densified_q[outlet].abs());
        solved.clamp(lowest, critical_wsels[outlet])
    };
    let culverts = |i: usize, indices: &[usize]| {
        let q = densified_q[if flow_reverses { i + 1 } else { i }].abs();
        crate::solvers::crossing::CulvertCrossing::new(
            inputs, indices, raw_units, face(i), face(i + 1), q, flow_reverses,
        )
    };
    let weir = |i: usize, is_idx: usize| {
        let (inlet, outlet) = if flow_reverses { (i + 1, i) } else { (i, i + 1) };
        crate::solvers::crossing::WeirCrossing::new(
            inputs, is_idx, raw_units, face(inlet), face(outlet), densified_q[inlet].abs(),
        )
    };

    let bridge_count = inputs.bridge_stations.as_ref().map_or(0, |s| s.len());
    let uses_four_sections = (0..bridge_count).any(|b| bridge_uses_four_sections(inputs, b));
    let mut sub_bridge_results = vec![None; bridge_count];
    let mut super_bridge_results = vec![None; bridge_count];
    let has_structure_at = |intv: usize| {
        bridge_at_interval.contains_key(&intv)
            || culvert_at_interval.contains_key(&intv)
            || inline_structure_at_interval.contains_key(&intv)
    };
    // Solves a four-section bridge across interval `i` from the level at its known end.
    let solve_four_sections = |i: usize, b_idx: usize, known: f64, exit_wsel: Option<f64>, known_is_downstream: bool| {
        use crate::solvers::bridge::four_section::{ReachSection, WsproNeighbor};
        let section = |k: usize| ReachSection {
            table: &densified_tables[k],
            xs: densified_xs[k].as_ref().unwrap_or(&xs_list[section_above(densified_stations[k])]),
        };
        let (up, down) = if flow_reverses { (i + 1, i) } else { (i, i + 1) };
        let mut bridge = four_section_bridge(
            inputs, b_idx, raw_units, section(up), section(down), &step_reach(i), flow_reverses,
        );
        if known_is_downstream {
            if !flow_reverses {
                if let Some(ws_ex) = exit_wsel {
                    if i + 2 < dm && !has_structure_at(i + 1) {
                        let r = step_reach(i + 1);
                        bridge.wspro_exit = Some((
                            WsproNeighbor {
                                section: section(i + 2),
                                lengths: [r.length_left, r.length_channel, r.length_right],
                                critical: critical_wsels[i + 2],
                            },
                            ws_ex,
                        ));
                    }
                }
                if i > 0 && !has_structure_at(i - 1) {
                    let r = step_reach(i - 1);
                    bridge.wspro_approach = Some(WsproNeighbor {
                        section: section(i - 1),
                        lengths: [r.length_left, r.length_channel, r.length_right],
                        critical: critical_wsels[i - 1],
                    });
                }
            } else {
                if let Some(ws_ex) = exit_wsel {
                    if i > 0 && !has_structure_at(i - 1) {
                        let r = step_reach(i - 1);
                        bridge.wspro_exit = Some((
                            WsproNeighbor {
                                section: section(i - 1),
                                lengths: [r.length_left, r.length_channel, r.length_right],
                                critical: critical_wsels[i - 1],
                            },
                            ws_ex,
                        ));
                    }
                }
                if i + 2 < dm && !has_structure_at(i + 1) {
                    let r = step_reach(i + 1);
                    bridge.wspro_approach = Some(WsproNeighbor {
                        section: section(i + 2),
                        lengths: [r.length_left, r.length_channel, r.length_right],
                        critical: critical_wsels[i + 2],
                    });
                }
            }
        }
        let q = densified_q[up].abs();
        let (crit_two, crit_three) = if known_is_downstream {
            (critical_wsels[up], critical_wsels[down])
        } else {
            (sup_critical_wsels[up], sup_critical_wsels[down])
        };
        bridge.seed_critical(crate::solvers::bridge::four_section::Section::Two, q, crit_two);
        bridge.seed_critical(crate::solvers::bridge::four_section::Section::Three, q, crit_three);
        if known_is_downstream {
            bridge.solve_upstream_with_mixed(known, q, regime == 2)
        } else {
            bridge.solve_downstream(known, q)
        }
    };

    let mut structure_adjacent_indices = std::collections::HashSet::new();
    let mut structure_ineffective: std::collections::HashMap<usize, IneffectiveFlowAreas> =
        std::collections::HashMap::new();
    if let Some(ref _c_stations) = inputs.culvert_stations {
        // Beside a culvert only the channel is taken to carry flow, unless the section says which
        // part does through its own ineffective areas.
        let describes_flow_area = |i: &usize| {
            densified_xs[*i].as_ref().is_some_and(|xs| {
                xs.ineffective_flow_areas.as_ref().is_some_and(|a| a.is_configured())
            })
        };
        for (&i, _) in culvert_at_interval.iter() {
            structure_adjacent_indices
                .extend([i, i + 1].into_iter().filter(|j| !describes_flow_area(j)));
        }
    }
    // Bounding sections of an inline weir/gate structure are full cross sections (not
    // channel-only bridge faces), so do not add them to `structure_adjacent_indices`.
    for (b_idx, interval) in bridge_face_intervals.iter().enumerate() {
        let Some(j) = *interval else { continue };
        // Sections around a four-section bridge are full cross sections, not bridge faces.
        if bridge_uses_four_sections(inputs, b_idx) {
            continue;
        }
        structure_adjacent_indices.insert(j);
        structure_adjacent_indices.insert(j + 1);
        let interior = crate::solvers::bridge_interior::interior_from_steady(inputs, b_idx);
        let opening_origin = crate::solvers::bridge_interior::resolve_opening_reach_station_origin(
            interior.opening_reach_station_origin,
            interior.opening_anchor_mode,
            interior.bu.as_ref(),
            None,
            densified_xs[j].as_ref(),
        );
        if let Some(ineff) = bridge_ineffective_upstream_for(inputs, b_idx).map(|ineff| {
            let metric = if raw_units == UnitSystem::USCustomary {
                ineff.to_metric(UnitSystem::USCustomary)
            } else {
                ineff
            };
            match opening_origin {
                Some(origin) => {
                    crate::solvers::bridge_interior::remap_ineffective_opening_to_reach(
                        Some(metric.clone()),
                        origin,
                    )
                    .unwrap_or(metric)
                }
                None => metric,
            }
        }) {
            structure_ineffective.insert(j, ineff);
        }
        if let Some(ineff) = bridge_ineffective_downstream_for(inputs, b_idx).map(|ineff| {
            let metric = if raw_units == UnitSystem::USCustomary {
                ineff.to_metric(UnitSystem::USCustomary)
            } else {
                ineff
            };
            match opening_origin {
                Some(origin) => {
                    crate::solvers::bridge_interior::remap_ineffective_opening_to_reach(
                        Some(metric.clone()),
                        origin,
                    )
                    .unwrap_or(metric)
                }
                None => metric,
            }
        }) {
            structure_ineffective.insert(j + 1, ineff);
        }
    }

    // SWEEP 1: SUBCRITICAL (Downstream to Upstream for Q>0; Upstream to Downstream for Q<0)
    let mut sub_wsel = vec![0.0; dm];
    // Per HEC-RAS Ch. 2 and Ch. 4, only balanced subcritical answers are valid for mixed-flow
    // specific-force comparison; critical-depth and minimum-error fallbacks are not valid solutions.
    let mut sub_valid = vec![true; dm];
    let mut last_sub_sf: Option<f64> = None;
    if regime == 0 || regime == 2 {
        if !flow_reverses {
            sub_wsel[dm - 1] = ds_wsel_metric;
            if sub_wsel[dm - 1] < critical_wsels[dm - 1] {
                sub_wsel[dm - 1] = critical_wsels[dm - 1];
            }
            if ds_bc_type == 1 || sub_wsel[dm - 1] <= critical_wsels[dm - 1] + 1e-6 {
                sub_valid[dm - 1] = false;
            }

            let mut wspro_approach_override: Option<(usize, f64)> = None;
            let mut wspro_approach_indices: std::collections::HashSet<usize> =
                std::collections::HashSet::new();
            let mut sub_prev_sf: Option<f64> = None;
            for i in (0..dm - 1).rev() {
                if let Some((target, ws_app)) = wspro_approach_override {
                    if target == i {
                        wspro_approach_override = None;
                        sub_wsel[i] = ws_app;
                        sub_valid[i] = ws_app > critical_wsels[i] + 1e-6;
                        wspro_approach_indices.insert(i);
                        sub_prev_sf = None;
                        continue;
                    }
                }
                let q_local = densified_q[i];
                let q_local_user = if raw_units == UnitSystem::USCustomary { q_local / CFS_TO_CMS } else { q_local };
                let length = densified_stations[i] - densified_stations[i + 1];

                let bridge_idx = bridge_at_interval.get(&i).copied();

                let culvert_indices = culvert_at_interval.get(&i);

                if let Some(b_idx) = bridge_idx.filter(|&b| bridge_uses_four_sections(inputs, b)) {
                    let exit_wsel = (i + 2 < dm && !has_structure_at(i + 1)).then(|| sub_wsel[i + 2]);
                    let result = solve_four_sections(i, b_idx, sub_wsel[i + 1], exit_wsel, true);
                    if let Some(ws_ds) = result.wsel_downstream {
                        sub_wsel[i + 1] = ws_ds;
                        sub_valid[i + 1] = ws_ds > critical_wsels[i + 1] + 1e-6;
                    }
                    sub_wsel[i] = result.wsel;
                    // A four-section bridge always establishes a subcritical control at its
                    // upstream bounding section for MIX_CHCK specific-force comparison.
                    sub_valid[i] = true;
                    // In HEC-RAS 7.0.2, whenever WSPRO is configured on a bridge, Section 4
                    // (approach XS `i - 1`) retains panel-subdivided overbank conveyance for the
                    // upstream standard step even when high-flow Energy wins over WSPRO.
                    let bridge_has_wspro = matches!(
                        inputs.bridge_low_flow_methods.as_ref().and_then(|v| v.get(b_idx)).copied(),
                        Some(4 | 8 | 9 | 10 | 11)
                    );
                    if bridge_has_wspro && i > 0 && !has_structure_at(i - 1) {
                        wspro_approach_indices.insert(i - 1);
                    }
                    if let Some(ws_app) = result.wsel_approach {
                        if i > 0 && !has_structure_at(i - 1) {
                            wspro_approach_override = Some((i - 1, ws_app));
                        }
                    }
                    sub_bridge_results[b_idx] = Some(result);
                    sub_prev_sf = None;
                } else if let Some(b_idx) = bridge_idx {
                    let low_chord = inputs
                        .bridge_low_chords
                        .as_ref()
                        .and_then(|v| v.get(b_idx))
                        .copied()
                        .unwrap_or(0.0);
                    let high_chord = inputs
                        .bridge_high_chords
                        .as_ref()
                        .and_then(|v| v.get(b_idx))
                        .copied()
                        .unwrap_or(0.0);
                    let pier_width = inputs
                        .bridge_pier_widths
                        .as_ref()
                        .and_then(|v| v.get(b_idx))
                        .copied()
                        .unwrap_or(0.0);
                    let num_piers = inputs
                        .bridge_num_piers
                        .as_ref()
                        .and_then(|v| v.get(b_idx))
                        .copied()
                        .unwrap_or(0);
                    let pier_shape = inputs
                        .bridge_pier_shapes
                        .as_ref()
                        .and_then(|v| v.get(b_idx))
                        .copied()
                        .unwrap_or(0);
                    let weir_coeff = inputs
                        .bridge_weir_coeffs
                        .as_ref()
                        .and_then(|v| v.get(b_idx))
                        .copied()
                        .unwrap_or(if raw_units == UnitSystem::USCustomary {
                            2.6
                        } else {
                            1.44
                        });
                    let orifice_coeff = inputs
                        .bridge_orifice_coeffs
                        .as_ref()
                        .and_then(|v| v.get(b_idx))
                        .copied()
                        .unwrap_or(0.5);
                    let coupling = bridge_coupling_for(inputs, b_idx);
                    let deck = bridge_deck_profile_for(inputs, b_idx, raw_units);
                    let deck_ref = deck.as_ref();

                    let tw_wsel_user = if raw_units == UnitSystem::USCustomary {
                        sub_wsel[i + 1] / FT_TO_M
                    } else {
                        sub_wsel[i + 1]
                    };

                    let face_geo = bridge_face_geometry_for(
                        inputs,
                        b_idx,
                        i,
                        raw_units,
                        num_slices,
                        &densified_stations,
                        &densified_tables,
                        &densified_xs,
                        &densified_z_mins,
                        length,
                    );
                    let coupled = crate::solvers::bridge::solve_bridge_coupled(
                        q_local_user,
                        low_chord,
                        high_chord,
                        pier_width,
                        num_piers,
                        pier_shape,
                        weir_coeff,
                        orifice_coeff,
                        face_geo.z_down_user,
                        face_geo.z_up_user,
                        tw_wsel_user,
                        raw_units,
                        &face_geo.table_up,
                        &face_geo.table_down,
                        &coupling,
                        length,
                        deck_ref,
                        Some(&face_geo.sections),
                    );

                    sub_wsel[i] = if raw_units == UnitSystem::USCustomary {
                        coupled.wsel_up * FT_TO_M
                    } else {
                        coupled.wsel_up
                    };
                    sub_valid[i] = sub_wsel[i] > critical_wsels[i] + 1e-6;
                    sub_prev_sf = None;
                } else if let Some(c_indices) = culvert_indices {
                    let (level, results) = culverts(i, c_indices).solve_inlet(sub_wsel[i + 1]);
                    sub_wsel[i] = level;
                    sub_valid[i] = sub_wsel[i] > critical_wsels[i] + 1e-6;
                    for (&c_idx, result) in c_indices.iter().zip(results) {
                        sub_culverts[c_idx] = Some(result);
                    }
                    sub_prev_sf = None;
                } else if let Some(&is_idx) = inline_structure_at_interval.get(&i) {
                    let (level, result) = weir(i, is_idx).solve_inlet(sub_wsel[i + 1], raw_units);
                    sub_wsel[i] = level;
                    sub_valid[i] = sub_wsel[i] > critical_wsels[i] + 1e-6;
                    sub_weirs[is_idx] = Some(result);
                    sub_prev_sf = None;
                } else {
                    sub_wsel[i] = solve_step_varying_flow_outcome_with_options(
                        &densified_tables[i + 1],
                        densified_xs[i + 1].as_ref(),
                        structure_ineffective.get(&(i + 1)),
                        sub_wsel[i + 1],
                        &densified_tables[i],
                        densified_xs[i].as_ref(),
                        structure_ineffective.get(&i),
                        densified_z_mins[i],
                        ycs[i],
                        densified_q[i + 1].abs(),
                        densified_q[i].abs(),
                        &step_reach(i),
                        true,
                        structure_adjacent_indices.contains(&(i + 1)),
                        structure_adjacent_indices.contains(&i),
                        sub_prev_sf,
                        step_tols
                            .with_panel_overbanks1(wspro_approach_indices.contains(&(i + 1))),
                    )
                    .map(|outcome| {
                        if outcome.case == StandardStepCase::MinimumError {
                            min_error_nodes.insert(i);
                        }
                        sub_valid[i] = outcome.case != StandardStepCase::CriticalDepth;
                        sub_prev_sf = outcome.sf;
                        outcome.wsel
                    })
                    .unwrap_or_else(|| {
                        unbalanced_nodes.insert(i);
                        sub_valid[i] = false;
                        sub_prev_sf = None;
                        // solve_step failed — typically because the upstream XS needs a WSE
                        // above its geometry table maximum (e.g. survey is too short for the flow).
                        // Fallback: extrapolate the upstream WSE from the downstream EGL using
                        // the average friction slope rather than snapping to critical depth.
                        //
                        // EGL_ds = y_ds + Q²/(2g·A_ds²)
                        // EGL_us ≈ EGL_ds + S_f · L   (subcritical: us energy > ds energy)
                        // y_us   = EGL_us − Q²/(2g·A_us²)
                        //
                        // We seed A_us from the downstream area as a first approximation
                        // (iterate once to improve), which is conservative but smooth.
                        let ds_row = interpolate_step_row(
                            &densified_tables[i + 1],
                            densified_xs[i + 1].as_ref(),
                            structure_ineffective.get(&(i + 1)),
                            sub_wsel[i + 1],
                        );
                        // Nothing conveys downstream, so there is no slope to extend.
                        if ds_row.conveyance < 1e-6 {
                            return critical_wsels[i];
                        }
                        let ds_area = ds_row.area.max(1e-6);
                        let q_ds = densified_q[i + 1].abs();
                        let hv_ds = (q_ds * q_ds) / (2.0 * G_METRIC * ds_area * ds_area);
                        let egl_ds = sub_wsel[i + 1] + hv_ds;

                        // Estimate friction slope from downstream conveyance
                        let k_ds = ds_row.conveyance.max(1e-9);
                        let sf = (0.5 * (q_local.abs() + q_ds) / k_ds).powi(2);
                        let egl_us = egl_ds + sf * length;

                        // First-pass upstream WSE (assume same velocity head as DS)
                        let y_us_guess = (egl_us - hv_ds).max(densified_z_mins[i] + ycs[i]);

                        // One refinement: use upstream area at y_us_guess
                        let us_row = interpolate_step_row(
                            &densified_tables[i],
                            densified_xs[i].as_ref(),
                            structure_ineffective.get(&i),
                            y_us_guess,
                        );
                        let us_area = us_row.area.max(1e-6);
                        let hv_us = (q_local.abs() * q_local.abs()) / (2.0 * G_METRIC * us_area * us_area);
                        let y_us = (egl_us - hv_us).max(densified_z_mins[i] + ycs[i]);

                        y_us
                    });
                }
            }
            last_sub_sf = sub_prev_sf;
        }

        if flow_reverses {
            sub_wsel[0] = us_wsel_metric;
            if sub_wsel[0] < critical_wsels[0] {
                sub_wsel[0] = critical_wsels[0];
            }
            if us_bc_type == 1 || sub_wsel[0] <= critical_wsels[0] + 1e-6 {
                sub_valid[0] = false;
            }

            let mut wspro_approach_override: Option<(usize, f64)> = None;
            let mut wspro_approach_indices: std::collections::HashSet<usize> =
                std::collections::HashSet::new();
            let mut sub_prev_sf: Option<f64> = None;
            for i in 0..dm - 1 {
                if let Some((target, ws_app)) = wspro_approach_override {
                    if target == i + 1 {
                        wspro_approach_override = None;
                        sub_wsel[i + 1] = ws_app;
                        sub_valid[i + 1] = ws_app > critical_wsels[i + 1] + 1e-6;
                        wspro_approach_indices.insert(i + 1);
                        sub_prev_sf = None;
                        continue;
                    }
                }
                let q_local = densified_q[i];
                let q_local_user = if raw_units == UnitSystem::USCustomary { q_local / CFS_TO_CMS } else { q_local };
                let length = densified_stations[i] - densified_stations[i + 1];
                let bridge_idx = bridge_at_interval.get(&i).copied();

                if let Some(b_idx) = bridge_idx.filter(|&b| bridge_uses_four_sections(inputs, b)) {
                    let exit_wsel = (i > 0 && !has_structure_at(i - 1)).then(|| sub_wsel[i - 1]);
                    let result = solve_four_sections(i, b_idx, sub_wsel[i], exit_wsel, true);
                    if let Some(ws_ds) = result.wsel_downstream {
                        sub_wsel[i] = ws_ds;
                        sub_valid[i] = ws_ds > critical_wsels[i] + 1e-6;
                    }
                    sub_wsel[i + 1] = result.wsel;
                    sub_valid[i + 1] = true;
                    let bridge_has_wspro = matches!(
                        inputs.bridge_low_flow_methods.as_ref().and_then(|v| v.get(b_idx)).copied(),
                        Some(4 | 8 | 9 | 10 | 11)
                    );
                    if bridge_has_wspro && i + 2 < dm && !has_structure_at(i + 1) {
                        wspro_approach_indices.insert(i + 2);
                    }
                    if let Some(ws_app) = result.wsel_approach {
                        if i + 2 < dm && !has_structure_at(i + 1) {
                            wspro_approach_override = Some((i + 2, ws_app));
                        }
                    }
                    sub_bridge_results[b_idx] = Some(result);
                    sub_prev_sf = None;
                } else if let Some(b_idx) = bridge_idx {
                    let low_chord = inputs
                        .bridge_low_chords
                        .as_ref()
                        .and_then(|v| v.get(b_idx))
                        .copied()
                        .unwrap_or(0.0);
                    let high_chord = inputs
                        .bridge_high_chords
                        .as_ref()
                        .and_then(|v| v.get(b_idx))
                        .copied()
                        .unwrap_or(0.0);
                    let pier_width = inputs
                        .bridge_pier_widths
                        .as_ref()
                        .and_then(|v| v.get(b_idx))
                        .copied()
                        .unwrap_or(0.0);
                    let num_piers = inputs
                        .bridge_num_piers
                        .as_ref()
                        .and_then(|v| v.get(b_idx))
                        .copied()
                        .unwrap_or(0);
                    let pier_shape = inputs
                        .bridge_pier_shapes
                        .as_ref()
                        .and_then(|v| v.get(b_idx))
                        .copied()
                        .unwrap_or(0);
                    let weir_coeff = inputs
                        .bridge_weir_coeffs
                        .as_ref()
                        .and_then(|v| v.get(b_idx))
                        .copied()
                        .unwrap_or(if raw_units == UnitSystem::USCustomary {
                            2.6
                        } else {
                            1.44
                        });
                    let orifice_coeff = inputs
                        .bridge_orifice_coeffs
                        .as_ref()
                        .and_then(|v| v.get(b_idx))
                        .copied()
                        .unwrap_or(0.5);
                    let coupling = bridge_coupling_for(inputs, b_idx);
                    let deck = bridge_deck_profile_for(inputs, b_idx, raw_units);
                    let deck_ref = deck.as_ref();
                    let tw_wsel_user = if raw_units == UnitSystem::USCustomary {
                        sub_wsel[i] / FT_TO_M
                    } else {
                        sub_wsel[i]
                    };
                    let face_geo = bridge_face_geometry_for(
                        inputs,
                        b_idx,
                        i,
                        raw_units,
                        num_slices,
                        &densified_stations,
                        &densified_tables,
                        &densified_xs,
                        &densified_z_mins,
                        length,
                    );
                    let coupled = crate::solvers::bridge::solve_bridge_coupled(
                        q_local_user,
                        low_chord,
                        high_chord,
                        pier_width,
                        num_piers,
                        pier_shape,
                        weir_coeff,
                        orifice_coeff,
                        face_geo.z_down_user,
                        face_geo.z_up_user,
                        tw_wsel_user,
                        raw_units,
                        &face_geo.table_up,
                        &face_geo.table_down,
                        &coupling,
                        length,
                        deck_ref,
                        Some(&face_geo.sections),
                    );
                    sub_wsel[i + 1] = if raw_units == UnitSystem::USCustomary {
                        coupled.wsel_down * FT_TO_M
                    } else {
                        coupled.wsel_down
                    };
                    sub_valid[i + 1] = sub_wsel[i + 1] > critical_wsels[i + 1] + 1e-6;
                    sub_prev_sf = None;
                } else if let Some(c_indices) = culvert_at_interval.get(&i) {
                    let (level, results) = culverts(i, c_indices).solve_inlet(sub_wsel[i]);
                    sub_wsel[i + 1] = level;
                    sub_valid[i + 1] = sub_wsel[i + 1] > critical_wsels[i + 1] + 1e-6;
                    for (&c_idx, result) in c_indices.iter().zip(results) {
                        sub_culverts[c_idx] = Some(result);
                    }
                    sub_prev_sf = None;
                } else if let Some(&is_idx) = inline_structure_at_interval.get(&i) {
                    let (level, result) = weir(i, is_idx).solve_inlet(sub_wsel[i], raw_units);
                    sub_wsel[i + 1] = level;
                    sub_valid[i + 1] = sub_wsel[i + 1] > critical_wsels[i + 1] + 1e-6;
                    sub_weirs[is_idx] = Some(result);
                    sub_prev_sf = None;
                } else {
                    sub_wsel[i + 1] = solve_step_varying_flow_outcome_with_options(
                        &densified_tables[i],
                        densified_xs[i].as_ref(),
                        structure_ineffective.get(&i),
                        sub_wsel[i],
                        &densified_tables[i + 1],
                        densified_xs[i + 1].as_ref(),
                        structure_ineffective.get(&(i + 1)),
                        densified_z_mins[i + 1],
                        ycs[i + 1],
                        densified_q[i].abs(),
                        densified_q[i + 1].abs(),
                        &step_reach_to(i, i + 1),
                        true,
                        structure_adjacent_indices.contains(&i),
                        structure_adjacent_indices.contains(&(i + 1)),
                        sub_prev_sf,
                        step_tols
                            .with_panel_overbanks1(wspro_approach_indices.contains(&i)),
                    )
                    .map(|outcome| {
                        if outcome.case == StandardStepCase::MinimumError {
                            min_error_nodes.insert(i + 1);
                        }
                        sub_valid[i + 1] = outcome.case != StandardStepCase::CriticalDepth;
                        sub_prev_sf = outcome.sf;
                        outcome.wsel
                    })
                    .unwrap_or_else(|| {
                        unbalanced_nodes.insert(i + 1);
                        sub_valid[i + 1] = false;
                        sub_prev_sf = None;
                        critical_wsels[i + 1]
                    });
                }
            }
            last_sub_sf = sub_prev_sf;
        }
    }

    let solve_legacy_bridge_tailwater =
        |interval: usize, b_idx: usize, q_user: f64, length: f64, head_metric: f64| -> f64 {
            let low_chord = inputs
                .bridge_low_chords
                .as_ref()
                .and_then(|v| v.get(b_idx))
                .copied()
                .unwrap_or(0.0);
            let high_chord = inputs
                .bridge_high_chords
                .as_ref()
                .and_then(|v| v.get(b_idx))
                .copied()
                .unwrap_or(0.0);
            let pier_width = inputs
                .bridge_pier_widths
                .as_ref()
                .and_then(|v| v.get(b_idx))
                .copied()
                .unwrap_or(0.0);
            let num_piers = inputs
                .bridge_num_piers
                .as_ref()
                .and_then(|v| v.get(b_idx))
                .copied()
                .unwrap_or(0);
            let pier_shape = inputs
                .bridge_pier_shapes
                .as_ref()
                .and_then(|v| v.get(b_idx))
                .copied()
                .unwrap_or(0);
            let weir_coeff = inputs
                .bridge_weir_coeffs
                .as_ref()
                .and_then(|v| v.get(b_idx))
                .copied()
                .unwrap_or(if raw_units == UnitSystem::USCustomary {
                    2.6
                } else {
                    1.44
                });
            let orifice_coeff = inputs
                .bridge_orifice_coeffs
                .as_ref()
                .and_then(|v| v.get(b_idx))
                .copied()
                .unwrap_or(0.5);
            let coupling = bridge_coupling_for(inputs, b_idx);
            let deck = bridge_deck_profile_for(inputs, b_idx, raw_units);
            let hw_wsel_user = if raw_units == UnitSystem::USCustomary {
                head_metric / FT_TO_M
            } else {
                head_metric
            };
            let face_geo = bridge_face_geometry_for(
                inputs,
                b_idx,
                interval,
                raw_units,
                num_slices,
                &densified_stations,
                &densified_tables,
                &densified_xs,
                &densified_z_mins,
                length,
            );
            crate::solvers::bridge::solve_bridge_tailwater(
                q_user,
                low_chord,
                high_chord,
                pier_width,
                num_piers,
                pier_shape,
                weir_coeff,
                orifice_coeff,
                face_geo.z_down_user,
                face_geo.z_up_user,
                hw_wsel_user,
                raw_units,
                &face_geo.table_up,
                &face_geo.table_down,
                &coupling,
                length,
                deck.as_ref(),
                Some(&face_geo.sections),
            )
        };

    // SWEEP 2: SUPERCRITICAL (regime 1 only; regime 2 runs coupled MIX_NEXT / MIX_CHCK below)
    let mut super_wsel = vec![0.0; dm];
    let sub_unbalanced_nodes = std::mem::take(&mut unbalanced_nodes);
    let sub_min_error_nodes = std::mem::take(&mut min_error_nodes);
    if regime == 1 {
        if !flow_reverses {
            super_wsel[0] = us_wsel_metric;
            if super_wsel[0] > sup_critical_wsels[0] {
                super_wsel[0] = sup_critical_wsels[0];
            }

            let mut sup_prev_sf: Option<f64> = None;
            for i in 0..dm - 1 {
                let q_local = densified_q[i];
                let q_local_user = if raw_units == UnitSystem::USCustomary { q_local / CFS_TO_CMS } else { q_local };
                let length = densified_stations[i] - densified_stations[i + 1];

                let bridge_idx = bridge_at_interval.get(&i).copied();

                let culvert_indices = culvert_at_interval.get(&i);

                if let Some(c_indices) = culvert_indices {
                    let (level, results) = culverts(i, c_indices).solve_outlet(super_wsel[i]);
                    super_wsel[i + 1] = level;
                    for (&c_idx, result) in c_indices.iter().zip(results) {
                        super_culverts[c_idx] = Some(result);
                    }
                    sup_prev_sf = None;
                } else if let Some(b_idx) = bridge_idx.filter(|&b| bridge_uses_four_sections(inputs, b)) {
                    let result = solve_four_sections(i, b_idx, super_wsel[i], None, false);
                    super_wsel[i + 1] = result.wsel;
                    super_bridge_results[b_idx] = Some(result);
                    sup_prev_sf = None;
                } else if let Some(b_idx) = bridge_idx {
                    let tw_wsel_user = solve_legacy_bridge_tailwater(i, b_idx, q_local_user, length, super_wsel[i]);
                    super_wsel[i + 1] = below_bridge(i, i + 1, super_wsel[i], tw_wsel_user);
                    sup_prev_sf = None;
                } else if let Some(&is_idx) = inline_structure_at_interval.get(&i) {
                    let (level, result) = weir(i, is_idx).solve_outlet(super_wsel[i], raw_units);
                    super_wsel[i + 1] = level;
                    super_weirs[is_idx] = Some(result);
                    sup_prev_sf = None;
                } else {
                    super_wsel[i + 1] = solve_step_varying_flow_outcome_with_options(
                        &densified_tables[i],
                        densified_xs[i].as_ref(),
                        structure_ineffective.get(&i),
                        super_wsel[i],
                        &densified_tables[i + 1],
                        densified_xs[i + 1].as_ref(),
                        structure_ineffective.get(&(i + 1)),
                        densified_z_mins[i + 1],
                        sup_ycs[i + 1],
                        densified_q[i].abs(),
                        densified_q[i + 1].abs(),
                        &step_reach_to(i, i + 1),
                        false,
                        structure_adjacent_indices.contains(&i),
                        structure_adjacent_indices.contains(&(i + 1)),
                        sup_prev_sf,
                        step_tols,
                    )
                    .map(|outcome| {
                        if outcome.case == StandardStepCase::MinimumError {
                            min_error_nodes.insert(i + 1);
                        }
                        sup_prev_sf = outcome.sf;
                        outcome.wsel
                    })
                    .unwrap_or_else(|| {
                        unbalanced_nodes.insert(i + 1);
                        sup_prev_sf = None;
                        sup_critical_wsels[i + 1]
                    });
                }
            }
        }

        if flow_reverses {
            super_wsel[dm - 1] = ds_wsel_metric;
            if super_wsel[dm - 1] > sup_critical_wsels[dm - 1] {
                super_wsel[dm - 1] = sup_critical_wsels[dm - 1];
            }

            let mut rev_sup_prev_sf: Option<f64> = None;
            for i in (0..dm - 1).rev() {
                let q_local = densified_q[i];
                let q_local_user = if raw_units == UnitSystem::USCustomary { q_local / CFS_TO_CMS } else { q_local };
                let length = densified_stations[i] - densified_stations[i + 1];
                let bridge_idx = bridge_at_interval.get(&i).copied();

                if let Some(b_idx) = bridge_idx.filter(|&b| bridge_uses_four_sections(inputs, b)) {
                    let result = solve_four_sections(i, b_idx, super_wsel[i + 1], None, false);
                    super_wsel[i] = result.wsel;
                    super_bridge_results[b_idx] = Some(result);
                    rev_sup_prev_sf = None;
                } else if let Some(b_idx) = bridge_idx {
                    let tw_wsel_user = solve_legacy_bridge_tailwater(i, b_idx, q_local_user, length, super_wsel[i + 1]);
                    super_wsel[i] = below_bridge(i + 1, i, super_wsel[i + 1], tw_wsel_user);
                    rev_sup_prev_sf = None;
                } else if let Some(c_indices) = culvert_at_interval.get(&i) {
                    let (level, results) = culverts(i, c_indices).solve_outlet(super_wsel[i + 1]);
                    super_wsel[i] = level;
                    for (&c_idx, result) in c_indices.iter().zip(results) {
                        super_culverts[c_idx] = Some(result);
                    }
                    rev_sup_prev_sf = None;
                } else if let Some(&is_idx) = inline_structure_at_interval.get(&i) {
                    let (level, result) = weir(i, is_idx).solve_outlet(super_wsel[i + 1], raw_units);
                    super_wsel[i] = level;
                    super_weirs[is_idx] = Some(result);
                    rev_sup_prev_sf = None;
                } else {
                    super_wsel[i] = solve_step_varying_flow_outcome_with_options(
                        &densified_tables[i + 1],
                        densified_xs[i + 1].as_ref(),
                        structure_ineffective.get(&(i + 1)),
                        super_wsel[i + 1],
                        &densified_tables[i],
                        densified_xs[i].as_ref(),
                        structure_ineffective.get(&i),
                        densified_z_mins[i],
                        sup_ycs[i],
                        densified_q[i + 1].abs(),
                        densified_q[i].abs(),
                        &step_reach(i),
                        false,
                        structure_adjacent_indices.contains(&(i + 1)),
                        structure_adjacent_indices.contains(&i),
                        rev_sup_prev_sf,
                        step_tols,
                    )
                    .map(|outcome| {
                        if outcome.case == StandardStepCase::MinimumError {
                            min_error_nodes.insert(i);
                        }
                        rev_sup_prev_sf = outcome.sf;
                        outcome.wsel
                    })
                    .unwrap_or_else(|| {
                        unbalanced_nodes.insert(i);
                        rev_sup_prev_sf = None;
                        sup_critical_wsels[i]
                    });
                }
            }
        }
    }

    // REGIME SELECTION / MIXED REGIME SOLVING
    // Explicit record of whether each section's final level came from the subcritical sweep.
    let mut chose_subcritical = vec![regime != 1; dm];
    if regime == 0 {
        wsel_metric = sub_wsel.clone();
    } else if regime == 1 {
        wsel_metric = super_wsel.clone();
    } else {
        // Mixed flow regime (HEC-RAS Hydraulic Reference Manual Ch. 4: MIX_PROF / MIX_NEXT / MIX_CHCK).
        wsel_metric = sub_wsel.clone();
        let specific_force = |k: usize, w: f64| {
            specific_force_at_elevation(
                &densified_tables[k],
                densified_xs[k].as_ref(),
                w,
                densified_q[k].abs(),
                structure_ineffective.get(&k),
                None,
            )
        };
        let super_controls = |k: usize, w_sup: f64| -> bool {
            let yc_k = (sup_critical_wsels[k] - densified_z_mins[k]).max(0.0);
            let dry_threshold = 0.02_f64.min(0.1 * yc_k);
            let super_depth = w_sup - densified_z_mins[k];
            if !w_sup.is_finite() || super_depth < dry_threshold {
                return false;
            }
            if !sub_valid[k] {
                return true;
            }
            let sf_sub = specific_force(k, sub_wsel[k]);
            let sf_sup = specific_force(k, w_sup);
            sf_sup.is_finite() && (!sf_sub.is_finite() || sf_sup > sf_sub)
        };

        let (us_idx, us_bc) = if flow_reverses {
            (dm - 1, ds_wsel_metric)
        } else {
            (0, us_wsel_metric)
        };
        let mut in_super = false;
        let mut cur_super = 0.0;
        let mut mix_prev_sf: Option<f64> = None;

        if us_bc < sup_critical_wsels[us_idx] - 1e-6 {
            if super_controls(us_idx, us_bc) {
                wsel_metric[us_idx] = us_bc;
                chose_subcritical[us_idx] = false;
                in_super = true;
                cur_super = us_bc;
                if us_bc < sup_critical_wsels[us_idx] - step_tols.critical_tol {
                    mix_prev_sf = last_sub_sf;
                }
            }
        } else if !sub_valid[us_idx] {
            in_super = true;
            cur_super = sup_critical_wsels[us_idx];
        }

        for step in 0..dm.saturating_sub(1) {
            let (interval, inlet, outlet) = if flow_reverses {
                let i = dm - 2 - step;
                (i, i + 1, i)
            } else {
                (step, step, step + 1)
            };
            let q_inlet = densified_q[inlet];
            let q_inlet_user = if raw_units == UnitSystem::USCustomary {
                q_inlet / CFS_TO_CMS
            } else {
                q_inlet
            };
            let length = densified_stations[interval] - densified_stations[interval + 1];
            let bridge_idx = bridge_at_interval.get(&interval).copied();
            let culvert_indices = culvert_at_interval.get(&interval);
            let inline_idx = inline_structure_at_interval.get(&interval).copied();

            if let Some(c_indices) = culvert_indices {
                let head = wsel_metric[inlet];
                let (w_sup, results) = culverts(interval, c_indices).solve_outlet(head);
                for (&c_idx, result) in c_indices.iter().zip(results) {
                    super_culverts[c_idx] = Some(result);
                }
                if w_sup < critical_wsels[outlet] - 1e-6 && super_controls(outlet, w_sup) {
                    wsel_metric[outlet] = w_sup;
                    chose_subcritical[outlet] = false;
                    in_super = true;
                    cur_super = w_sup;
                } else if !sub_valid[outlet] {
                    wsel_metric[outlet] = critical_wsels[outlet];
                    chose_subcritical[outlet] = false;
                    in_super = true;
                    cur_super = critical_wsels[outlet];
                } else {
                    in_super = false;
                }
                mix_prev_sf = None;
            } else if let Some(b_idx) = bridge_idx.filter(|&b| bridge_uses_four_sections(inputs, b)) {
                if in_super {
                    let result = solve_four_sections(interval, b_idx, cur_super, None, false);
                    super_bridge_results[b_idx] = Some(result);
                    let w_sup = result.wsel;
                    // In HEC-RAS mixed flow (I_OPEN / B_D_SUP), the downstream bounding section
                    // only adopts the supercritical bridge exit if its specific force exceeds the
                    // subcritical pass's specific force at that section (even when the subcritical
                    // pass defaulted to critical depth, as on compound channels where critical
                    // depth carries more floodplain hydrostatic force than in-channel supercritical
                    // flow). When subcritical/critical force is larger and sub_valid is false,
                    // the section keeps its subcritical critical depth and downstream supercritical
                    // flow restarts from critical depth there (matching Wailupe Hind Drive .59*).
                    let bridge_exit_controls = if w_sup < sup_critical_wsels[outlet] - 1e-6 {
                        let yc_k = (sup_critical_wsels[outlet] - densified_z_mins[outlet]).max(0.0);
                        let dry_threshold = 0.02_f64.min(0.1 * yc_k);
                        if !w_sup.is_finite() || (w_sup - densified_z_mins[outlet]) < dry_threshold {
                            false
                        } else {
                            let sf_sub = specific_force(outlet, sub_wsel[outlet]);
                            let sf_sup = specific_force(outlet, w_sup);
                            sf_sup.is_finite() && (!sf_sub.is_finite() || sf_sup > sf_sub)
                        }
                    } else {
                        false
                    };
                    if bridge_exit_controls {
                        wsel_metric[outlet] = w_sup;
                        chose_subcritical[outlet] = false;
                        in_super = true;
                        cur_super = w_sup;
                    } else if !sub_valid[outlet] {
                        in_super = true;
                        cur_super = sup_critical_wsels[outlet];
                    } else {
                        in_super = false;
                    }
                } else if let Some(w_exit) =
                    sub_bridge_results[b_idx].and_then(|r| r.downstream_super_wsel)
                {
                    // Subcritical approach that passed through critical depth inside the bridge
                    // (B_D_S_MX) with supercritical momentum controlling at the downstream face.
                    wsel_metric[outlet] = w_exit;
                    chose_subcritical[outlet] = false;
                    in_super = true;
                    cur_super = w_exit;
                } else if !sub_valid[outlet] {
                    // MIX_NEXT: subcritical/pressure/weir bridge did not produce a supercritical
                    // exit, so restart supercritical flow from critical depth at the downstream XS
                    // while leaving the control section's own WSEL at its subcritical critical depth.
                    in_super = true;
                    cur_super = sup_critical_wsels[outlet];
                } else {
                    in_super = false;
                }
                mix_prev_sf = None;
            } else if let Some(b_idx) = bridge_idx {
                if in_super || !sub_valid[outlet] {
                    let head = wsel_metric[inlet];
                    let tw_wsel_user =
                        solve_legacy_bridge_tailwater(interval, b_idx, q_inlet_user, length, head);
                    let w_sup = below_bridge(inlet, outlet, head, tw_wsel_user);
                    if w_sup < critical_wsels[outlet] - 1e-6 && super_controls(outlet, w_sup) {
                        wsel_metric[outlet] = w_sup;
                        chose_subcritical[outlet] = false;
                        in_super = true;
                        cur_super = w_sup;
                    } else if !sub_valid[outlet] {
                        wsel_metric[outlet] = critical_wsels[outlet];
                        chose_subcritical[outlet] = false;
                        in_super = true;
                        cur_super = critical_wsels[outlet];
                    } else {
                        in_super = false;
                    }
                } else {
                    in_super = false;
                }
                mix_prev_sf = None;
            } else if let Some(is_idx) = inline_idx {
                let head = wsel_metric[inlet];
                let (w_sup, result) = weir(interval, is_idx).solve_outlet(head, raw_units);
                super_weirs[is_idx] = Some(result);
                if w_sup < critical_wsels[outlet] - 1e-6 && super_controls(outlet, w_sup) {
                    wsel_metric[outlet] = w_sup;
                    chose_subcritical[outlet] = false;
                    in_super = true;
                    cur_super = w_sup;
                } else if !sub_valid[outlet] {
                    wsel_metric[outlet] = critical_wsels[outlet];
                    chose_subcritical[outlet] = false;
                    in_super = true;
                    cur_super = critical_wsels[outlet];
                } else {
                    in_super = false;
                }
                mix_prev_sf = None;
            } else if !in_super {
                // MIX_NEXT: search downstream for the next section without a valid subcritical answer.
                // Keep the control section's WSEL at its subcritical critical depth while seeding
                // the downstream supercritical sweep with the supercritical-pass critical depth.
                // HEC-RAS carries the last supercritical F_SLOPE across MIX_NEXT restarts.
                if !sub_valid[outlet] {
                    in_super = true;
                    cur_super = sup_critical_wsels[outlet];
                }
            } else {
                match solve_step_varying_flow_outcome_with_options(
                    &densified_tables[inlet],
                    densified_xs[inlet].as_ref(),
                    structure_ineffective.get(&inlet),
                    cur_super,
                    &densified_tables[outlet],
                    densified_xs[outlet].as_ref(),
                    structure_ineffective.get(&outlet),
                    densified_z_mins[outlet],
                    sup_ycs[outlet],
                    densified_q[inlet].abs(),
                    densified_q[outlet].abs(),
                    &step_reach_to(interval, outlet),
                    false,
                    structure_adjacent_indices.contains(&inlet),
                    structure_adjacent_indices.contains(&outlet),
                    mix_prev_sf,
                    step_tols,
                ) {
                    Some(outcome) if outcome.case != StandardStepCase::CriticalDepth => {
                        if super_controls(outlet, outcome.wsel) {
                            if outcome.case == StandardStepCase::MinimumError {
                                min_error_nodes.insert(outlet);
                            }
                            wsel_metric[outlet] = outcome.wsel;
                            chose_subcritical[outlet] = false;
                            in_super = true;
                            cur_super = outcome.wsel;
                            mix_prev_sf = outcome.sf;
                        } else {
                            in_super = false;
                            if outcome.sf.is_some() {
                                mix_prev_sf = outcome.sf;
                            }
                        }
                    }
                    Some(outcome) => {
                        if outcome.sf.is_some() {
                            mix_prev_sf = outcome.sf;
                        }
                        if sub_valid[outlet] {
                            in_super = false;
                        } else {
                            wsel_metric[outlet] = sup_critical_wsels[outlet];
                            chose_subcritical[outlet] = false;
                            in_super = true;
                            cur_super = sup_critical_wsels[outlet];
                        }
                    }
                    None => {
                        mix_prev_sf = None;
                        if sub_valid[outlet] {
                            in_super = false;
                        } else {
                            unbalanced_nodes.insert(outlet);
                            wsel_metric[outlet] = sup_critical_wsels[outlet];
                            chose_subcritical[outlet] = false;
                            in_super = true;
                            cur_super = sup_critical_wsels[outlet];
                        }
                    }
                }
            }
        }
    }

    // Keep only the failed steps of the profile that was chosen at each section.
    let unbalanced_nodes: std::collections::BTreeSet<usize> = sub_unbalanced_nodes
        .into_iter()
        .filter(|&i| chose_subcritical[i])
        .chain(unbalanced_nodes.into_iter().filter(|&i| !chose_subcritical[i]))
        .collect();
    let min_error_nodes: std::collections::BTreeSet<usize> = sub_min_error_nodes
        .into_iter()
        .filter(|&i| chose_subcritical[i])
        .chain(min_error_nodes.into_iter().filter(|&i| !chose_subcritical[i]))
        .collect();

    let bridge_results: Vec<Option<crate::solvers::bridge::four_section::FourSectionResult>> =
        (0..bridge_count)
            .map(|b_idx| {
                let i = bridge_face_intervals.get(b_idx).copied().flatten()?;
                let solved = if flow_reverses { i + 1 } else { i };
                if chose_subcritical[solved] {
                    sub_bridge_results[b_idx]
                } else {
                    super_bridge_results[b_idx]
                }
            })
            .collect();

    // Report each structure from the profile chosen at its upstream section.
    for (&i, c_indices) in &culvert_at_interval {
        let inlet = if flow_reverses { i + 1 } else { i };
        if !chose_subcritical[inlet] {
            for &c_idx in c_indices {
                if let Some(r) = super_culverts[c_idx].take() {
                    sub_culverts[c_idx] = Some(r);
                }
            }
        }
    }
    for (&i, &is_idx) in &inline_structure_at_interval {
        let inlet = if flow_reverses { i + 1 } else { i };
        if !chose_subcritical[inlet] {
            if let Some(r) = super_weirs[is_idx] {
                sub_weirs[is_idx] = Some(r);
            }
        }
    }
    // A supercritical-only run never shows the deeper water a structure backs up.
    let mut structure_warnings = Vec::new();
    if regime == 1 {
        let length = |v: f64| if raw_units == UnitSystem::USCustomary { v * FT_TO_M } else { v };
        let mut check = |kind: &str, i: usize, station: f64, needed: f64| {
            let inlet = if flow_reverses { i + 1 } else { i };
            if length(needed) > wsel_metric[inlet] + 0.01 {
                structure_warnings.push(format!(
                    "{kind} at station {station:.2} backs water up to {needed:.2}, which a supercritical-only run cannot show; use mixed flow."
                ));
            }
        };
        for (&i, c_indices) in &culvert_at_interval {
            for &c in c_indices {
                if let (Some(r), Some(s)) = (&sub_culverts[c], inputs.culvert_stations.as_ref().and_then(|s| s.get(c))) {
                    check("Culvert", i, *s, r.wsel);
                }
            }
        }
        for (&i, &w) in &inline_structure_at_interval {
            if let (Some(r), Some(s)) = (&sub_weirs[w], inputs.inline_structure_stations.as_ref().and_then(|s| s.get(w))) {
                check("Inline weir", i, *s, r.needed);
            }
        }
    }
    for (&i, c_indices) in &culvert_at_interval {
        let inlet = if flow_reverses { i + 1 } else { i };
        let given = |v: &Option<Vec<f64>>, c: usize| v.as_ref().and_then(|v| v.get(c)).copied().unwrap_or(0.0) > 0.0;
        let road = c_indices.iter().any(|&c| {
            given(&inputs.culvert_weir_lengths, c)
                || inputs.culvert_roadway_stations.as_ref().and_then(|v| v.get(c)).is_some_and(|v| v.len() >= 2)
        });
        let top = densified_xs[inlet].as_ref().map_or(f64::INFINITY, |xs| {
            xs.y.first().copied().unwrap_or(f64::INFINITY).min(xs.y.last().copied().unwrap_or(f64::INFINITY))
        });
        if !road && wsel_metric[inlet] > top {
            if let Some(s) = c_indices.first().and_then(|&c| inputs.culvert_stations.as_ref()?.get(c)) {
                structure_warnings.push(format!(
                    "The culvert at station {s:.2} has no road to flow over, so all water was forced through it, above the top of the cross section."
                ));
            }
        }
    }
    let per_culvert = |value: fn(&crate::solvers::culvert::CulvertSolveResult) -> f64| {
        culvert_count.map(|_| sub_culverts.iter().map(|r| r.as_ref().map_or(0.0, value)).collect::<Vec<f64>>())
    };
    let per_weir = |value: fn(&crate::solvers::crossing::WeirResult) -> f64| {
        inline_structure_count.map(|_| sub_weirs.iter().map(|r| r.as_ref().map_or(0.0, value)).collect::<Vec<f64>>())
    };

    // POST-PROCESSING: Calculate outputs for original sections and convert back to user units

    let mut original_mapping = vec![0; m];
    for (orig_idx, orig_xs) in inputs.cross_sections.iter().enumerate() {
        let mut sorted_idx = 0;
        for (s_idx, s_xs) in xs_list.iter().enumerate() {
            if (s_xs.station
                - (orig_xs.station
                    * if raw_units == UnitSystem::USCustomary {
                        FT_TO_M
                    } else {
                        1.0
                    }))
            .abs()
                < 1e-4
            {
                sorted_idx = s_idx;
                break;
            }
        }
        original_mapping[orig_idx] = sorted_idx;
    }

    let mut out_wsel = vec![0.0; m];
    let mut out_yc = vec![0.0; m];
    let mut out_vel = vec![0.0; m];
    let mut out_area = vec![0.0; m];
    let mut out_fr = vec![0.0; m];
    let mut out_top_width = vec![0.0; m];
    let mut out_eg_slope = vec![0.0; m];

    for orig_idx in 0..m {
        let sorted_xs_idx = original_mapping[orig_idx];
        let sorted_idx = original_to_densified[sorted_xs_idx];

        let wsel_val = wsel_metric[sorted_idx];
        let yc_val = if chose_subcritical[sorted_idx] {
            critical_wsels[sorted_idx]
        } else {
            sup_critical_wsels[sorted_idx]
        };
        let table = &densified_tables[sorted_idx];
        let ineffective_override = structure_ineffective.get(&sorted_idx);
        let row = interpolate_step_row(
            table,
            densified_xs[sorted_idx].as_ref(),
            ineffective_override,
            wsel_val,
        );
        let flow_area = step_flow_area(
            &row,
            structure_adjacent_indices.contains(&sorted_idx),
            ineffective_override,
        );

        let q_section = densified_q[sorted_idx];
        let velocity = if flow_area > 1e-6 { q_section / flow_area } else { 0.0 };
        let froude = if flow_area > 1e-6 && row.top_width > 1e-6 {
            let d_hydraulic = flow_area / row.top_width;
            velocity / (G_METRIC * d_hydraulic).sqrt()
        } else {
            0.0
        };

        if raw_units == UnitSystem::USCustomary {
            out_wsel[orig_idx] = wsel_val / FT_TO_M;
            out_yc[orig_idx] = yc_val / FT_TO_M;
            out_vel[orig_idx] = velocity / FT_TO_M;
            out_area[orig_idx] = row.area / (FT_TO_M * FT_TO_M);
            out_top_width[orig_idx] = row.top_width / FT_TO_M;
        } else {
            out_wsel[orig_idx] = wsel_val;
            out_yc[orig_idx] = yc_val;
            out_vel[orig_idx] = velocity;
            out_area[orig_idx] = row.area;
            out_top_width[orig_idx] = row.top_width;
        }
        out_fr[orig_idx] = froude;

        let sf = if row.conveyance > 1e-6 {
            (q_section / row.conveyance).powi(2)
        } else {
            0.0
        };
        out_eg_slope[orig_idx] = sf;
    }

    let active_critical_wsels: Vec<f64> = (0..dm)
        .map(|d| {
            if chose_subcritical[d] {
                critical_wsels[d]
            } else {
                sup_critical_wsels[d]
            }
        })
        .collect();
    let mut warnings = layout_warnings;
    warnings.extend(structure_warnings);
    warnings.extend(bridge_method_warnings(inputs, &bridge_results));
    warnings.extend(profile_warnings(
        inputs,
        &xs_list,
        &original_to_densified,
        &wsel_metric,
        &active_critical_wsels,
        ds_wsel_metric,
        &unbalanced_nodes,
        &min_error_nodes,
        flow_reverses,
    ));

    SteadyResult {
        warnings,
        wsel: out_wsel,
        critical_wsel: out_yc,
        velocity: out_vel,
        area: out_area,
        froude: out_fr,
        top_width: out_top_width,
        eg_slope: out_eg_slope,
        bridge_flow_types: uses_four_sections.then(|| {
            bridge_results.iter().map(|r| r.map_or("", |r| r.regime).to_string()).collect()
        }),
        bridge_q_weirs: uses_four_sections.then(|| {
            let scale = if raw_units == UnitSystem::USCustomary { CFS_TO_CMS } else { 1.0 };
            bridge_results.iter().map(|r| r.map_or(0.0, |r| r.q_weir / scale)).collect()
        }),
        tributary_wsel: None,
        tributary_velocity: None,
        tributary_froude: None,
        tributaries: None,
        lateral_structures: None,
        section_flow_rates: None,
        culvert_control_types: culvert_count.map(|_| {
            sub_culverts
                .iter()
                .map(|r| r.as_ref().map_or(String::new(), |r| r.control_type.clone()))
                .collect()
        }),
        culvert_wsel_inlet: per_culvert(|r| r.wsel_inlet),
        culvert_wsel_outlet: per_culvert(|r| r.wsel_outlet),
        culvert_q_barrels: per_culvert(|r| r.q_barrel),
        culvert_q_weirs: per_culvert(|r| r.q_weir),
        culvert_barrel_depths: per_culvert(|r| r.barrel_depth),
        culvert_barrel_velocities: per_culvert(|r| r.barrel_velocity),
        culvert_barrel_froude: per_culvert(|r| r.barrel_froude),
        inline_structure_wsel_inlet: per_weir(|r| r.inlet),
        inline_structure_wsel_outlet: per_weir(|r| r.outlet),
        inline_structure_q_weirs: per_weir(|r| r.q),
        inline_structure_q_gates: inputs.inline_structure_gates.as_ref().and_then(|_| per_weir(|r| r.q_gates)),
    }
}

/// Warn whenever a bridge uses a different method than requested or an input has no effect in
/// the four-section bridge method.
fn bridge_method_warnings(
    inputs: &SteadyInputs,
    bridge_results: &[Option<crate::solvers::bridge::four_section::FourSectionResult>],
) -> Vec<String> {
    let Some(stations) = inputs.bridge_stations.as_ref() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (b_idx, &st) in stations.iter().enumerate() {
        let comp = inputs
            .bridge_computation_methods
            .as_ref()
            .and_then(|v| v.get(b_idx))
            .copied();
        if let Some(m) = comp {
            if m == 0 {
                out.push(format!(
                    "Bridge at station {st:.2}: legacy opening computation method (0) is deprecated and not verified by the HEC-RAS parity ladder; omit bridge_computation_methods or set 1 for the four-section method."
                ));
            } else if m != 1 {
                out.push(format!(
                    "Bridge at station {st:.2}: unknown computation method {m}; used four-section method."
                ));
            }
        }
        let low_m = inputs
            .bridge_low_flow_methods
            .as_ref()
            .and_then(|v| v.get(b_idx))
            .copied();
        let high_m = inputs
            .bridge_high_flow_methods
            .as_ref()
            .and_then(|v| v.get(b_idx))
            .copied();
        if let Some(m) = high_m {
            if m != 0 && m != 1 {
                out.push(format!(
                    "Bridge at station {st:.2}: unknown high-flow method {m}; used pressure and weir."
                ));
            }
        }
        if !bridge_uses_four_sections(inputs, b_idx) {
            if let Some(m) = low_m {
                if !(0..=4).contains(&m) {
                    out.push(format!(
                        "Bridge at station {st:.2}: low-flow method {m} is not supported by the opening method; used auto."
                    ));
                }
            }
            continue;
        }
        if let Some(m) = low_m {
            if m == 0 {
                out.push(format!(
                    "Bridge at station {st:.2}: auto low-flow method (0) is not used by the four-section method; used energy."
                ));
            } else if !(1..=11).contains(&m) {
                out.push(format!(
                    "Bridge at station {st:.2}: unknown low-flow method {m}; used energy."
                ));
            }
        }
        if let Some((requested, used)) = bridge_results
            .get(b_idx)
            .and_then(|r| r.as_ref())
            .and_then(|r| r.replaced_method)
        {
            out.push(format!(
                "Bridge at station {st:.2}: requested {requested} low-flow method could not be used; used {used}."
            ));
        }
        if let Some(msg) = bridge_results
            .get(b_idx)
            .and_then(|r| r.as_ref())
            .and_then(|r| r.root_fallback_warning)
        {
            out.push(format!("Bridge at station {st:.2}: {msg}."));
        }
        let has_debris = inputs
            .bridge_pier_debris_widths
            .as_ref()
            .and_then(|v| v.get(b_idx))
            .is_some_and(|ws| ws.iter().any(|&w| w > 1e-6))
            || inputs
                .bridge_pier_debris_heights
                .as_ref()
                .and_then(|v| v.get(b_idx))
                .is_some_and(|hs| hs.iter().any(|&h| h > 1e-6));
        if has_debris {
            out.push(format!(
                "Bridge at station {st:.2}: pier debris has no effect in the four-section method."
            ));
        }
        let has_ice = inputs
            .bridge_ice_thicknesses
            .as_ref()
            .and_then(|v| v.get(b_idx))
            .is_some_and(|&t| t > 1e-6)
            || inputs
                .bridge_ice_modes
                .as_ref()
                .and_then(|v| v.get(b_idx))
                .is_some_and(|&m| m != 0)
            || inputs
                .bridge_deck_ice_thicknesses
                .as_ref()
                .and_then(|v| v.get(b_idx))
                .is_some_and(|&t| t > 1e-6);
        if has_ice {
            out.push(format!(
                "Bridge at station {st:.2}: ice settings have no effect in the four-section method."
            ));
        }
        if inputs
            .bridge_weir_shapes
            .as_ref()
            .and_then(|v| v.get(b_idx))
            .is_some_and(|&s| s != 0)
        {
            out.push(format!(
                "Bridge at station {st:.2}: ogee roadway weir shape has no effect in the four-section method; used broad-crested weir."
            ));
        }
        if inputs
            .bridge_opening_blockage_factors
            .as_ref()
            .and_then(|v| v.get(b_idx))
            .is_some_and(|&f| f > 0.0 && f < 1.0 - 1e-6)
        {
            out.push(format!(
                "Bridge at station {st:.2}: opening blockage factor has no effect in the four-section method."
            ));
        }
    }
    out
}

/// Describe where the solved profile rests on an assumption instead of an energy balance.
#[allow(clippy::too_many_arguments)]
fn profile_warnings(
    inputs: &SteadyInputs,
    xs_list: &[CrossSection],
    original_to_densified: &[usize],
    wsel: &[f64],
    critical: &[f64],
    downstream_boundary: f64,
    unbalanced: &std::collections::BTreeSet<usize>,
    min_error_nodes: &std::collections::BTreeSet<usize>,
    flow_reverses: bool,
) -> Vec<String> {
    let us_units = inputs
        .cross_sections
        .first()
        .is_some_and(|xs| xs.unit_system == UnitSystem::USCustomary);
    let (scale, unit) = if us_units { (1.0 / FT_TO_M, "ft") } else { (1.0, "m") };
    let list = |stations: Vec<f64>| {
        let shown: Vec<String> = stations
            .iter()
            .take(10)
            .map(|s| format!("{:.2}", s * scale))
            .collect();
        match stations.len() {
            n if n > 10 => format!("{} and {} more", shown.join(", "), n - 10),
            _ => shown.join(", "),
        }
    };
    let sections_where = |test: &dyn Fn(usize, usize) -> bool| -> Vec<f64> {
        (0..xs_list.len())
            .filter(|&i| test(i, original_to_densified[i]))
            .map(|i| xs_list[i].station)
            .collect()
    };
    let last = wsel.len() - 1;
    let mut warnings = Vec::new();

    if inputs.regime != 1 && !flow_reverses && downstream_boundary < critical[last] - 1e-6 {
        warnings.push(format!(
            "Downstream water level {:.2} {unit} is below critical depth; critical depth ({:.2} {unit}) was used.",
            downstream_boundary * scale,
            critical[last] * scale
        ));
    }
    let invalid = sections_where(&|_, d| !wsel[d].is_finite());
    if !invalid.is_empty() {
        warnings.push(format!("No valid water level at station {}.", list(invalid)));
    }
    // A step can fail at an interpolated node; report it against the next section upstream.
    let failed = sections_where(&|i, d| {
        let end = original_to_densified.get(i + 1).copied().unwrap_or(last + 1);
        unbalanced.range(d..end).next().is_some()
    });
    if !failed.is_empty() {
        warnings.push(format!(
            "Energy could not be balanced at station {}; the water level there is an estimate.",
            list(failed)
        ));
    }
    // HEC-RAS Std Stp Case = 2 wording (Hydraulic Reference Manual, Ch. 2 / Steady Flow output):
    // "The energy equation could not be balanced within the specified number of iterations.
    //  The program selected the water surface that had the least amount of error between
    //  computed and assumed values."
    let min_error = sections_where(&|i, d| {
        let end = original_to_densified.get(i + 1).copied().unwrap_or(last + 1);
        min_error_nodes.range(d..end).next().is_some()
    });
    if !min_error.is_empty() {
        warnings.push(format!(
            "The energy equation could not be balanced at station {}; the minimum-error water surface was assumed.",
            list(min_error)
        ));
    }
    // HEC-RAS Std Stp Case = 3 wording:
    // "The energy equation could not be balanced within the specified number of iterations.
    //  The program used critical depth for the water surface and continued on with the
    //  calculations."
    // The sections whose level is given rather than computed.
    let (down, up) = if flow_reverses { (0, last) } else { (last, 0) };
    let starts = match inputs.regime {
        0 => vec![down],
        1 => vec![up],
        _ => vec![down, up],
    };
    let at_critical =
        sections_where(&|_, d| !starts.contains(&d) && (wsel[d] - critical[d]).abs() < 2e-5);
    if !at_critical.is_empty() {
        warnings.push(format!(
            "Water level defaulted to critical depth at station {}.",
            list(at_critical)
        ));
    }
    let overtopped = sections_where(&|i, d| {
        let y = &xs_list[i].y;
        match (y.first(), y.last()) {
            (Some(left), Some(right)) => wsel[d] > left.min(*right) + 1e-6,
            _ => false,
        }
    });
    if !overtopped.is_empty() {
        warnings.push(format!(
            "Water level is above the end of the cross section at station {}; vertical walls were assumed.",
            list(overtopped)
        ));
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_steady_critical_depth() {
        // Rectangular channel: bottom width = 10m. Q = 20 cms.
        // Analytical yc = (Q^2 / (g * B^2))^(1/3)
        // yc = (20^2 / (9.80665 * 10^2))^(1/3) = (400 / 980.665)^(1/3) = (0.407886)^0.33333 = 0.7416 m.
        let xs = CrossSection {
            station: 100.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![5.0, 0.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        let table = xs.generate_lookup_table(10);
        let yc = solve_critical_depth(&xs, &table, 20.0);
        assert!((yc - 0.7416).abs() < 1e-3, "yc was {}", yc);
    }

    #[test]
    fn test_steady_subcritical_profile() {
        // Set up 3 identical cross-sections spaced 100m apart.
        // Rectangular channel: width = 10m, Manning's n = 0.02.
        // Stationing: 200, 100, 0.
        // Slope = 0.001 (bottom elevations: 0.2m, 0.1m, 0.0m).
        // Flow rate Q = 15.0 cms.
        let xs200 = CrossSection {
            station: 200.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![5.0 + 0.2, 0.2, 0.2, 5.0 + 0.2],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs100 = CrossSection {
            station: 100.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![5.0 + 0.1, 0.1, 0.1, 5.0 + 0.1],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![5.0, 0.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        let inputs = SteadyInputs {
            cross_sections: vec![xs200, xs100, xs0],
            flow_rate: 15.0,
            num_slices: Some(50),
            coeff_contraction: None,
            coeff_expansion: None,
            regime: 0,                  // Subcritical
            downstream_wsel: Some(1.2), // high tailwater boundary, creating backwater
            upstream_wsel: None,
            max_spacing: None,
            culvert_stations: None,
            culvert_shape_types: None,
            culvert_spans: None,
            culvert_rises: None,
            culvert_roughness_ns: None,
            culvert_lengths: None,
            culvert_entrance_loss_coeffs: None,
            culvert_exit_loss_coeffs: None,
            ..Default::default()
        };

        let result = solve_steady(&inputs);

        // Assertions
        // At station 0 (index 2 in inputs, but solver handles mapping back to match inputs array ordering)
        assert_eq!(result.wsel[2], 1.2);
        // At station 100 (index 1), WSEL should be higher than at station 0 but slope is lower than bed slope
        // Because backwater curve is M1, water depth decreases as you go upstream (depth at 0 is 1.2, depth at 100 should be < 1.2 - 0.1 = 1.1)
        let depth0 = result.wsel[2] - 0.0;
        let depth100 = result.wsel[1] - 0.1;
        let depth200 = result.wsel[0] - 0.2;

        assert!(depth100 < depth0, "depth100={} depth0={}", depth100, depth0);
        assert!(
            depth200 < depth100,
            "depth200={} depth100={}",
            depth200,
            depth100
        );

        // Froude number should be < 1.0 (subcritical)
        for &fr in &result.froude {
            assert!(fr < 1.0, "Froude was {}", fr);
        }
    }

    #[test]
    fn test_steady_varying_flow_rates() {
        let xs200 = CrossSection {
            station: 200.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![5.0 + 0.2, 0.2, 0.2, 5.0 + 0.2],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs100 = CrossSection {
            station: 100.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![5.0 + 0.1, 0.1, 0.1, 5.0 + 0.1],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![5.0, 0.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        let inputs = SteadyInputs {
            cross_sections: vec![xs200, xs100, xs0],
            flow_rate: 15.0,
            flow_rates: Some(vec![5.0, 10.0, 15.0]), // 5 cms at 200, 10 cms at 100, 15 cms at 0
            num_slices: Some(50),
            regime: 0, // Subcritical
            downstream_wsel: Some(1.2),
            ..Default::default()
        };

        let result = solve_steady(&inputs);

        assert_eq!(result.wsel[2], 1.2);
        // Reported velocity must be each section's own discharge over its own area.
        for (i, q) in [5.0, 10.0, 15.0].into_iter().enumerate() {
            assert!((result.velocity[i] * result.area[i] - q).abs() < 1e-9);
        }
        // Energy balance for the 200 → 100 step, evaluated independently of the solver
        // (rectangular section, default contraction/expansion coefficients disabled below).
        let inputs = SteadyInputs {
            coeff_contraction: Some(0.0),
            coeff_expansion: Some(0.0),
            num_slices: Some(400),
            ..inputs
        };
        let result = solve_steady(&inputs);
        let section = |i: usize, z: f64, q: f64| {
            let depth = result.wsel[i] - z;
            let area = 10.0 * depth;
            let conveyance = area * (area / (10.0 + 2.0 * depth)).powf(2.0 / 3.0) / 0.02;
            let energy = result.wsel[i] + (q / area).powi(2) / (2.0 * G_METRIC);
            (energy, conveyance)
        };
        let sections = [section(0, 0.2, 5.0), section(1, 0.1, 10.0), section(2, 0.0, 15.0)];
        for (up, down, q_sum) in [(0, 1, 15.0), (1, 2, 25.0)] {
            let (e_up, k_up) = sections[up];
            let (e_down, k_down) = sections[down];
            let friction = 100.0 * (q_sum / (k_up + k_down) as f64).powi(2);
            assert!(
                (e_up - e_down - friction).abs() < 1e-3,
                "step {up}->{down}: energy drop {} vs friction {friction}",
                e_up - e_down
            );
        }
    }

    #[test]
    fn test_steady_reach_densification() {
        // Set up 2 cross-sections spaced 1000m apart.
        // Bed slope is 0.001 (z1 = 1.0m, z2 = 0.0m).
        // Rectangular channel: width = 10m.
        let xs1000 = CrossSection {
            station: 1000.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![6.0, 1.0, 1.0, 6.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![5.0, 0.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        // Run with a max spacing of 100.0m (which should create 9 intermediate cross sections, total 11 sections internally)
        let inputs = SteadyInputs {
            cross_sections: vec![xs1000, xs0],
            flow_rate: 15.0,
            num_slices: Some(50),
            coeff_contraction: None,
            coeff_expansion: None,
            regime: 0,                  // Subcritical
            downstream_wsel: Some(1.2), // tailwater depth = 1.2m
            upstream_wsel: None,
            max_spacing: Some(100.0),
            culvert_stations: None,
            culvert_shape_types: None,
            culvert_spans: None,
            culvert_rises: None,
            culvert_roughness_ns: None,
            culvert_lengths: None,
            culvert_entrance_loss_coeffs: None,
            culvert_exit_loss_coeffs: None,
            ..Default::default()
        };

        let result = solve_steady(&inputs);

        // Verification
        // The solver should converge successfully. Check that output size matches original input size (2)
        assert_eq!(result.wsel.len(), 2);
        // Downstream boundary condition is preserved
        assert_eq!(result.wsel[1], 1.2);
        // Upstream water surface elevation should be solved successfully and be greater than bed level (1.0m)
        assert!(result.wsel[0] > 1.0);
    }

    fn channel_with_blocked_obstruction(station: f64, z: f64) -> CrossSection {
        use crate::geometry::BlockedObstruction;

        let mut xs = metric_rect_channel(station, z);
        xs.blocked_obstructions = Some(vec![BlockedObstruction {
            stations: vec![3.0, 7.0],
            elevations: vec![1.5, 1.5],
        }]);
        xs.coeff_expansion = None;
        xs.coeff_contraction = None;
        xs
    }

    fn channel_with_reach_ineffective(station: f64, z: f64) -> CrossSection {
        use crate::geometry::IneffectiveFlowAreas;

        let mut xs = metric_rect_channel(station, z);
        xs.ineffective_flow_areas =
            Some(IneffectiveFlowAreas::from_block_pairs(&[], &[], &[9.0], &[2.5]).unwrap());
        xs.coeff_expansion = None;
        xs.coeff_contraction = None;
        xs
    }

    #[test]
    fn steady_blocked_densify_profile_matches_explicit_station_grid() {
        let sparse = SteadyInputs {
            cross_sections: vec![
                channel_with_blocked_obstruction(200.0, 0.1),
                channel_with_blocked_obstruction(0.0, 0.0),
            ],
            flow_rate: 15.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(1.8),
            max_spacing: Some(50.0),
            densify_reach_modifier_policy: Some(1),
            ..Default::default()
        };
        let dense = SteadyInputs {
            cross_sections: vec![
                channel_with_blocked_obstruction(200.0, 0.1),
                channel_with_blocked_obstruction(150.0, 0.075),
                channel_with_blocked_obstruction(100.0, 0.05),
                channel_with_blocked_obstruction(50.0, 0.025),
                channel_with_blocked_obstruction(0.0, 0.0),
            ],
            flow_rate: 15.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(1.8),
            max_spacing: None,
            densify_reach_modifier_policy: None,
            ..Default::default()
        };

        let wsel_sparse = solve_steady(&sparse).wsel;
        let wsel_dense = solve_steady(&dense).wsel;
        assert_eq!(wsel_sparse.len(), 2);
        assert_eq!(wsel_dense.len(), 5);
        assert!(
            (wsel_sparse[0] - wsel_dense[0]).abs() < 0.03,
            "upstream WSEL sparse {} vs explicit grid {}",
            wsel_sparse[0],
            wsel_dense[0]
        );
        assert!(
            (wsel_sparse[1] - wsel_dense[4]).abs() < 0.03,
            "downstream WSEL sparse {} vs explicit grid {}",
            wsel_sparse[1],
            wsel_dense[4]
        );
    }

    #[test]
    fn steady_ineffective_densify_profile_matches_explicit_station_grid() {
        let sparse = SteadyInputs {
            cross_sections: vec![
                channel_with_reach_ineffective(200.0, 0.1),
                channel_with_reach_ineffective(0.0, 0.0),
            ],
            flow_rate: 20.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(1.6),
            max_spacing: Some(50.0),
            densify_reach_modifier_policy: Some(1),
            ..Default::default()
        };
        let dense = SteadyInputs {
            cross_sections: vec![
                channel_with_reach_ineffective(200.0, 0.1),
                channel_with_reach_ineffective(150.0, 0.075),
                channel_with_reach_ineffective(100.0, 0.05),
                channel_with_reach_ineffective(50.0, 0.025),
                channel_with_reach_ineffective(0.0, 0.0),
            ],
            flow_rate: 20.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(1.6),
            max_spacing: None,
            densify_reach_modifier_policy: None,
            ..Default::default()
        };

        let wsel_sparse = solve_steady(&sparse).wsel;
        let wsel_dense = solve_steady(&dense).wsel;
        assert!(
            (wsel_sparse[0] - wsel_dense[0]).abs() < 0.03,
            "upstream ineffective profile sparse {} vs explicit {}",
            wsel_sparse[0],
            wsel_dense[0]
        );
        assert!(
            (wsel_sparse[1] - wsel_dense[4]).abs() < 0.03,
            "downstream ineffective profile sparse {} vs explicit {}",
            wsel_sparse[1],
            wsel_dense[4]
        );
    }

    #[test]
    fn steady_densify_downstream_policy_differs_from_upstream() {
        use crate::geometry::IneffectiveFlowAreas;

        let mut xs_us = metric_rect_channel(200.0, 0.1);
        xs_us.ineffective_flow_areas =
            Some(IneffectiveFlowAreas::from_block_pairs(&[], &[], &[9.0], &[3.5]).unwrap());
        let mut xs_ds = metric_rect_channel(0.0, 0.0);
        xs_ds.ineffective_flow_areas =
            Some(IneffectiveFlowAreas::from_block_pairs(&[], &[], &[2.0], &[3.5]).unwrap());
        let base = SteadyInputs {
            cross_sections: vec![xs_us, xs_ds],
            flow_rate: 20.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(1.6),
            max_spacing: Some(50.0),
            // Critical depth (2.17 m, 2 m wide) stays below the 3.5 m trigger: above it the energy is at
            // least 3.52 m, against 3.25 m, so the ineffective areas stay active.
            critical_depth_method: Some(1),
            ..Default::default()
        };
        let mut upstream_policy = base.clone();
        upstream_policy.densify_reach_modifier_policy = Some(1);
        let mut downstream_policy = base;
        downstream_policy.densify_reach_modifier_policy = Some(2);
        let w_up = solve_steady(&upstream_policy).wsel[0];
        let w_down = solve_steady(&downstream_policy).wsel[0];
        assert!(
            (w_up - w_down).abs() > 1e-4,
            "downstream policy should change profile: {w_up} vs {w_down}"
        );
    }

    #[test]
    fn steady_densify_crit_par_picks_first_local_minimum_with_ineffective_area() {
        use crate::geometry::IneffectiveFlowAreas;

        let mut xs_us = metric_rect_channel(200.0, 0.1);
        xs_us.ineffective_flow_areas =
            Some(IneffectiveFlowAreas::from_block_pairs(&[], &[], &[9.0], &[2.5]).unwrap());
        let mut xs_ds = metric_rect_channel(0.0, 0.0);
        xs_ds.ineffective_flow_areas =
            Some(IneffectiveFlowAreas::from_block_pairs(&[], &[], &[2.0], &[2.5]).unwrap());
        let result = solve_steady(&SteadyInputs {
            cross_sections: vec![xs_us, xs_ds],
            flow_rate: 20.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(1.6),
            max_spacing: Some(50.0),
            ..Default::default()
        });
        // CRIT_PAR starts below the 2.5 m ineffective trigger and picks the first local minimum
        // inside the 2.0 m active slot (y ≈ 2.168 m), matching HEC-RAS Chapter 2 behavior.
        assert!(
            (result.critical_wsel[1] - 2.168).abs() < 0.01,
            "expected CRIT_PAR first local minimum near 2.168 m, got {}",
            result.critical_wsel[1]
        );
        assert!(
            (result.wsel[1] - 2.168).abs() < 0.01,
            "downstream WSEL should default to CRIT_PAR critical depth near 2.168 m, got {}",
            result.wsel[1]
        );
    }

    #[test]
    fn steady_densify_nearest_policy_at_midpoint() {
        use crate::geometry::IneffectiveFlowAreas;

        let mut xs_us = metric_rect_channel(200.0, 0.1);
        xs_us.ineffective_flow_areas =
            Some(IneffectiveFlowAreas::from_block_pairs(&[], &[], &[9.0], &[2.5]).unwrap());
        let mut xs_ds = metric_rect_channel(0.0, 0.0);
        xs_ds.ineffective_flow_areas =
            Some(IneffectiveFlowAreas::from_block_pairs(&[], &[], &[2.0], &[2.5]).unwrap());
        let inputs = SteadyInputs {
            cross_sections: vec![xs_us, xs_ds],
            flow_rate: 20.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(1.6),
            max_spacing: Some(100.0),
            densify_reach_modifier_policy: Some(3),
            ..Default::default()
        };
        let result = solve_steady(&inputs);
        assert!(result.wsel[0].is_finite() && result.wsel[0] > 1.0);
    }

    #[test]
    fn steady_bridge_ineffective_with_opening_origin_and_layout() {
        let xs200 = metric_rect_channel(200.0, 0.1);
        let xs0 = metric_rect_channel(0.0, 0.0);
        let result = solve_steady(&SteadyInputs {
            cross_sections: vec![xs200, xs0],
            flow_rate: 15.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(1.5),
            max_spacing: Some(50.0),
            densify_reach_modifier_policy: Some(1),
            bridge_stations: Some(vec![100.0]),
            bridge_lengths: Some(vec![10.0]),
            bridge_low_chords: Some(vec![5.0]),
            bridge_high_chords: Some(vec![7.0]),
            bridge_weir_coeffs: Some(vec![1.44]),
            bridge_orifice_coeffs: Some(vec![0.5]),
            bridge_opening_reach_station_origins: Some(vec![Some(0.0)]),
            bridge_ineffective_left_stations_upstream: Some(vec![vec![5.0]]),
            bridge_ineffective_left_elevations_upstream: Some(vec![vec![3.0]]),
            bridge_ineffective_left_stations_downstream: Some(vec![vec![6.0]]),
            bridge_ineffective_left_elevations_downstream: Some(vec![vec![3.0]]),
            ..Default::default()
        });
        assert_eq!(result.wsel.len(), 2);
        assert!(result.wsel.iter().all(|w| w.is_finite() && *w > 0.0));
    }

    #[test]
    fn test_steady_densify_inherits_upstream_ineffective() {
        use crate::geometry::IneffectiveFlowAreas;

        let xs1000 = CrossSection {
            station: 1000.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![6.0, 1.0, 1.0, 6.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: Some(
                IneffectiveFlowAreas::from_block_pairs(&[], &[], &[8.0], &[3.0]).unwrap(),
            ),
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![5.0, 0.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        let base = SteadyInputs {
            cross_sections: vec![xs1000.clone(), xs0.clone()],
            flow_rate: 20.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(1.5),
            max_spacing: Some(100.0),
            ..Default::default()
        };

        let mut without = base.clone();
        without.densify_reach_modifier_policy = Some(0);
        let mut with_upstream = base;
        with_upstream.densify_reach_modifier_policy = Some(1);

        let wsel_without = solve_steady(&without).wsel[0];
        let wsel_with = solve_steady(&with_upstream).wsel[0];
        assert!(
            (wsel_with - wsel_without).abs() > 1e-4,
            "densify policy should change upstream WSEL ({wsel_with} vs {wsel_without})"
        );
    }

    #[test]
    fn test_steady_integrated_culvert() {
        // Concrete circular pipe: D = 5.0 ft, L = 100 ft, Q = 100 cfs, slope = 0.01
        // Channel reach with 3 sections at stations 200, 100, and 0 in US Customary.
        // Station 100 is just upstream of the culvert inlet (which sits between 100 and 0).
        let xs200 = CrossSection {
            station: 200.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![10.0 + 2.0, 2.0, 2.0, 10.0 + 2.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs100 = CrossSection {
            station: 100.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![10.0 + 1.0, 1.0, 1.0, 10.0 + 1.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        let inputs = SteadyInputs {
            cross_sections: vec![xs200, xs100, xs0],
            flow_rate: 100.0,
            num_slices: Some(50),
            coeff_contraction: None,
            coeff_expansion: None,
            regime: 0,                  // Subcritical
            downstream_wsel: Some(3.0), // TW = 3 ft above invert
            upstream_wsel: None,
            max_spacing: None,
            culvert_stations: Some(vec![50.0]), // culvert located between 0 and 100 (at station 50)
            culvert_shape_types: Some(vec![0]), // Circular
            culvert_spans: Some(vec![5.0]),
            culvert_rises: Some(vec![5.0]),
            culvert_roughness_ns: Some(vec![0.012]),
            culvert_lengths: Some(vec![100.0]),
            culvert_entrance_loss_coeffs: Some(vec![0.5]),
            culvert_exit_loss_coeffs: Some(vec![1.0]),
            ..Default::default()
        };

        let result = solve_steady(&inputs);

        // Verification of integrated culvert model
        // Downstream section station 0 (index 2) WSEL is tailwater: 3.0 ft.
        assert_eq!(result.wsel[2], 3.0);

        // Under HEC-RAS 7.0.2 steep-barrel C_OUTLET (z_up + yc + (1 + Ke) * hv(yc)), the energy
        // level at station 100 is ~1.0 + 4.595 = 5.595 ft, "outlet" (old HDS-5 Eq. 26: ~5.25 ft, "inlet").
        let hw_wsel = result.wsel[1];
        let energy = hw_wsel + result.velocity[1].powi(2) / 64.4;
        assert!((energy - 5.595).abs() < 0.05, "expected ~5.595 (HEC-RAS 7.0.2; old HDS-5 ~5.25), got {energy}");

        // Upstream section station 200 (index 0) WSEL is GVF solved starting from station 100's solved WSEL.
        assert!(result.wsel[0] > 2.0);

        let controls = result.culvert_control_types.expect("culvert_control_types");
        assert_eq!(controls.len(), 1);
        assert_eq!(controls[0], "outlet");

        let q_barrels = result.culvert_q_barrels.expect("culvert_q_barrels");
        assert!((q_barrels[0] - 100.0).abs() < 1e-6);
        let wsel_outlet = result.culvert_wsel_outlet.expect("culvert_wsel_outlet");
        assert!((wsel_outlet[0] - hw_wsel).abs() < 0.05);
        let wsel_inlet = result.culvert_wsel_inlet.expect("culvert_wsel_inlet");
        assert!(wsel_inlet[0] < hw_wsel);
        assert!(result.culvert_barrel_velocities.expect("vel")[0] > 0.0);
    }

    #[test]
    fn test_steep_culvert_headwater_is_above_the_upstream_bed() {
        let section = |station: f64, bed: f64| CrossSection {
            station,
            x: vec![0.0, 12.0, 22.0, 34.0],
            y: vec![bed + 6.0, bed, bed, bed + 6.0],
            n_stations: vec![0.0],
            n_values: vec![0.025],
            unit_system: UnitSystem::USCustomary,
            ..Default::default()
        };
        // The tailwater (about 13.6) is below the upstream bed (17.5).
        for (barrels, spans) in [(1, None), (3, None), (3, Some(vec![vec![8.0, 8.0, 5.0]]))] {
            let inputs = SteadyInputs {
                cross_sections: vec![section(400.0, 20.0), section(300.0, 17.5), section(200.0, 12.5), section(0.0, 10.0)],
                flow_rate: 35.0,
                regime: 0,
                downstream_wsel: Some(12.0),
                culvert_stations: Some(vec![250.0]),
                culvert_shape_types: Some(vec![1]),
                culvert_spans: Some(vec![8.0]),
                culvert_rises: Some(vec![6.0]),
                culvert_lengths: Some(vec![100.0]),
                culvert_barrels: Some(vec![barrels]),
                culvert_barrel_spans: spans,
                ..Default::default()
            };
            let result = solve_steady(&inputs);
            let critical = result.critical_wsel[1];
            assert!(result.wsel[1] >= critical - 1e-3 && result.wsel[1] < 19.5, "{barrels} barrels: {} (critical {critical})", result.wsel[1]);
        }
    }

    #[test]
    fn test_steady_culvert_on_cross_section_station_not_double_matched() {
        // Regression: culvert station exactly on a cross-section must match one interval only.
        let xs200 = CrossSection {
            station: 200.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![12.0, 2.0, 2.0, 12.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs100 = CrossSection {
            station: 100.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![11.0, 1.0, 1.0, 11.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        let mut on_xs = SteadyInputs {
            cross_sections: vec![xs200, xs100, xs0],
            flow_rate: 100.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(3.0),
            culvert_stations: Some(vec![100.0]),
            culvert_shape_types: Some(vec![0]),
            culvert_spans: Some(vec![5.0]),
            culvert_rises: Some(vec![5.0]),
            culvert_roughness_ns: Some(vec![0.012]),
            culvert_lengths: Some(vec![100.0]),
            culvert_entrance_loss_coeffs: Some(vec![0.5]),
            culvert_exit_loss_coeffs: Some(vec![1.0]),
            ..Default::default()
        };

        let on_xs_result = solve_steady(&on_xs);
        on_xs.culvert_stations = Some(vec![50.0]);
        let mid_reach_result = solve_steady(&on_xs);

        let hw_on_xs = on_xs_result.wsel[1];
        let hw_mid = mid_reach_result.wsel[1];
        assert!(
            hw_on_xs < 8.0,
            "on-XS culvert headwater should stay physical, got {}",
            hw_on_xs
        );
        assert!(
            (hw_on_xs - hw_mid).abs() < 0.5,
            "on-XS ({}) and mid-reach ({}) culvert headwater should agree within 0.5 ft",
            hw_on_xs,
            hw_mid
        );
    }

    fn culvert_tier1_channel() -> Vec<CrossSection> {
        vec![
            CrossSection {
                station: 200.0,
                x: vec![0.0, 0.0, 10.0, 10.0],
                y: vec![12.0, 2.0, 2.0, 12.0],
                n_stations: vec![0.0],
                n_values: vec![0.02],
                unit_system: UnitSystem::USCustomary,
                is_overbank: None,
                coeff_contraction: None,
                coeff_expansion: None,
                blocked_obstructions: None,
                ineffective_flow_areas: None,
                guide_banks: None,
            },
            CrossSection {
                station: 100.0,
                x: vec![0.0, 0.0, 10.0, 10.0],
                y: vec![11.0, 1.0, 1.0, 11.0],
                n_stations: vec![0.0],
                n_values: vec![0.02],
                unit_system: UnitSystem::USCustomary,
                is_overbank: None,
                coeff_contraction: None,
                coeff_expansion: None,
                blocked_obstructions: None,
                ineffective_flow_areas: None,
                guide_banks: None,
            },
            CrossSection {
                station: 0.0,
                x: vec![0.0, 0.0, 10.0, 10.0],
                y: vec![10.0, 0.0, 0.0, 10.0],
                n_stations: vec![0.0],
                n_values: vec![0.02],
                unit_system: UnitSystem::USCustomary,
                is_overbank: None,
                coeff_contraction: None,
                coeff_expansion: None,
                blocked_obstructions: None,
                ineffective_flow_areas: None,
                guide_banks: None,
            },
        ]
    }

    fn base_culvert_tier1_inputs(cross_sections: Vec<CrossSection>) -> SteadyInputs {
        SteadyInputs {
            cross_sections,
            flow_rate: 100.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(3.0),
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
        }
    }

    #[test]
    fn test_steady_culvert_tier1_integration() {
        let channel = culvert_tier1_channel();

        // Steep-barrel HEC-RAS 7.0.2 C_OUTLET at Q=100 cfs (~5.595 ft, "outlet"; old HDS-5 Eq. 26:
        // ~5.25 ft, "inlet"), plus explicit inlet control at Q=200 cfs.
        let base_result = solve_steady(&base_culvert_tier1_inputs(channel.clone()));
        let controls = base_result
            .culvert_control_types
            .as_ref()
            .expect("culvert_control_types");
        assert_eq!(controls.len(), 1);
        assert_eq!(controls[0], "outlet");
        let energy = base_result.wsel[1] + base_result.velocity[1].powi(2) / 64.4;
        assert!((energy - 5.595).abs() < 0.05);

        let mut high_q_inputs = base_culvert_tier1_inputs(channel.clone());
        high_q_inputs.flow_rate = 200.0;
        let inlet_result = solve_steady(&high_q_inputs);
        assert_eq!(
            inlet_result.culvert_control_types.as_ref().unwrap()[0],
            "inlet"
        );

        // Outlet control via high tailwater
        let mut outlet_inputs = base_culvert_tier1_inputs(channel.clone());
        outlet_inputs.downstream_wsel = Some(15.0);
        let outlet_result = solve_steady(&outlet_inputs);
        assert_eq!(
            outlet_result.culvert_control_types.as_ref().unwrap()[0],
            "outlet"
        );

        // Raised invert increases headwater vs bed-invert default
        let bed_result = solve_steady(&base_culvert_tier1_inputs(channel.clone()));
        let mut invert_inputs = base_culvert_tier1_inputs(channel.clone());
        invert_inputs.culvert_z_ups = Some(vec![12.0]);
        invert_inputs.culvert_z_downs = Some(vec![11.0]);
        let invert_result = solve_steady(&invert_inputs);
        assert!(invert_result.wsel[1] > bed_result.wsel[1]);

        // Roadway overtopping — align invert/tailwater with unit-test geometry (low outlet depth)
        let mut ot_inputs = base_culvert_tier1_inputs(channel);
        ot_inputs.flow_rate = 500.0;
        ot_inputs.downstream_wsel = Some(10.0);
        ot_inputs.culvert_z_ups = Some(vec![10.0]);
        ot_inputs.culvert_z_downs = Some(vec![9.0]);
        ot_inputs.culvert_crest_elevs = Some(vec![14.0]);
        ot_inputs.culvert_weir_lengths = Some(vec![20.0]);
        ot_inputs.culvert_weir_coeffs = Some(vec![2.6]);
        ot_inputs.culvert_barrels = Some(vec![2]);
        let ot_result = solve_steady(&ot_inputs);
        assert_eq!(
            ot_result.culvert_control_types.as_ref().unwrap()[0],
            "overtopping"
        );
        assert!(ot_result.wsel[1] > 14.0);
    }

    #[test]
    fn test_steady_culvert_geometry_and_blockage_integration() {
        let channel = culvert_tier1_channel();
        let base = base_culvert_tier1_inputs(channel.clone());
        let base_hw = solve_steady(&base).wsel[1];

        // Skew increases headwater in outlet-control tailwater regime
        let mut skew_inputs = base_culvert_tier1_inputs(channel.clone());
        skew_inputs.downstream_wsel = Some(15.0);
        skew_inputs.culvert_skew_angles = Some(vec![30.0]);
        let skew_hw = solve_steady(&skew_inputs).wsel[1];
        skew_inputs.culvert_skew_angles = Some(vec![0.0]);
        assert!((skew_hw - solve_steady(&skew_inputs).wsel[1]).abs() < 1e-6);

        // Blocked barrel count increases headwater
        let mut blocked_inputs = base_culvert_tier1_inputs(channel.clone());
        blocked_inputs.culvert_barrels = Some(vec![2]);
        blocked_inputs.culvert_active_barrels = Some(vec![2]);
        let two_barrel_hw = solve_steady(&blocked_inputs).wsel[1];
        blocked_inputs.culvert_active_barrels = Some(vec![1]);
        assert!(solve_steady(&blocked_inputs).wsel[1] > two_barrel_hw);

        // Per-barrel geometry (one large + one small barrel)
        let mut mixed_inputs = base_culvert_tier1_inputs(channel.clone());
        mixed_inputs.culvert_barrels = Some(vec![2]);
        mixed_inputs.culvert_active_barrels = Some(vec![2]);
        mixed_inputs.culvert_barrel_spans = Some(vec![vec![8.0, 4.0]]);
        mixed_inputs.culvert_barrel_rises = Some(vec![vec![8.0, 4.0]]);
        let mut equal_inputs = mixed_inputs.clone();
        equal_inputs.culvert_barrel_spans = None;
        equal_inputs.culvert_barrel_rises = None;
        equal_inputs.culvert_spans = Some(vec![4.0]);
        equal_inputs.culvert_rises = Some(vec![4.0]);
        assert!(solve_steady(&mixed_inputs).wsel[1] < solve_steady(&equal_inputs).wsel[1]);

        // Sediment blockage through steady path
        let mut sediment_inputs = base_culvert_tier1_inputs(channel);
        sediment_inputs.culvert_depth_blockeds = Some(vec![1.0]);
        assert!(solve_steady(&sediment_inputs).wsel[1] > base_hw);
    }

    #[test]
    fn test_steady_culvert_sensitivity() {
        let xs200 = CrossSection {
            station: 200.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![12.0, 2.0, 2.0, 12.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs100 = CrossSection {
            station: 100.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![11.0, 1.0, 1.0, 11.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        let mut inputs = SteadyInputs {
            cross_sections: vec![xs200, xs100, xs0],
            flow_rate: 100.0,
            num_slices: Some(50),
            coeff_contraction: None,
            coeff_expansion: None,
            regime: 0,
            downstream_wsel: Some(3.0),
            upstream_wsel: None,
            max_spacing: None,
            culvert_stations: Some(vec![50.0]),
            culvert_shape_types: Some(vec![1]), // Box
            culvert_spans: Some(vec![8.0]),
            culvert_rises: Some(vec![6.0]),
            culvert_roughness_ns: Some(vec![0.012]),
            culvert_lengths: Some(vec![100.0]),
            culvert_entrance_loss_coeffs: Some(vec![0.5]),
            culvert_exit_loss_coeffs: Some(vec![1.0]),
            ..Default::default()
        };

        let result_wide = solve_steady(&inputs);

        inputs.culvert_spans = Some(vec![0.1]);
        let result_narrow = solve_steady(&inputs);

        println!("Wide WSEL: {:?}", result_wide.wsel);
        println!("Narrow WSEL: {:?}", result_narrow.wsel);
        assert!(
            result_narrow.wsel[1] > result_wide.wsel[1],
            "Narrow culvert WSEL ({}) should be greater than wide culvert WSEL ({})",
            result_narrow.wsel[1],
            result_wide.wsel[1]
        );
    }

    #[test]
    fn test_steady_supercritical_culvert_routing() {
        let channel = culvert_tier1_channel();
        let mut inputs = base_culvert_tier1_inputs(channel);
        inputs.regime = 1;
        inputs.upstream_wsel = Some(8.0);
        inputs.downstream_wsel = None;
        inputs.downstream_bc_type = Some(1);
        let result = solve_steady(&inputs);
        assert!(result.wsel.iter().all(|w| w.is_finite()));
        assert!((result.wsel[2] - result.critical_wsel[2]).abs() > 0.01);
    }

    fn culvert_tier1_channel_metric() -> Vec<CrossSection> {
        vec![
            CrossSection {
                station: 60.0,
                x: vec![0.0, 0.0, 3.0, 3.0],
                y: vec![3.66, 0.61, 0.61, 3.66],
                n_stations: vec![0.0],
                n_values: vec![0.02],
                unit_system: UnitSystem::Metric,
                is_overbank: None,
                coeff_contraction: None,
                coeff_expansion: None,
                blocked_obstructions: None,
                ineffective_flow_areas: None,
                guide_banks: None,
            },
            CrossSection {
                station: 30.0,
                x: vec![0.0, 0.0, 3.0, 3.0],
                y: vec![3.35, 0.30, 0.30, 3.35],
                n_stations: vec![0.0],
                n_values: vec![0.02],
                unit_system: UnitSystem::Metric,
                is_overbank: None,
                coeff_contraction: None,
                coeff_expansion: None,
                blocked_obstructions: None,
                ineffective_flow_areas: None,
                guide_banks: None,
            },
            CrossSection {
                station: 0.0,
                x: vec![0.0, 0.0, 3.0, 3.0],
                y: vec![3.05, 0.0, 0.0, 3.05],
                n_stations: vec![0.0],
                n_values: vec![0.02],
                unit_system: UnitSystem::Metric,
                is_overbank: None,
                coeff_contraction: None,
                coeff_expansion: None,
                blocked_obstructions: None,
                ineffective_flow_areas: None,
                guide_banks: None,
            },
        ]
    }

    #[test]
    fn test_steady_supercritical_culvert_metric_and_mixed() {
        let channel = culvert_tier1_channel_metric();
        let metric = SteadyInputs {
            cross_sections: channel.clone(),
            flow_rate: 3.0,
            num_slices: Some(50),
            regime: 1,
            upstream_wsel: Some(2.5),
            downstream_wsel: None,
            downstream_bc_type: Some(1),
            culvert_stations: Some(vec![15.0]),
            culvert_shape_types: Some(vec![0]),
            culvert_spans: Some(vec![1.5]),
            culvert_rises: Some(vec![1.5]),
            culvert_roughness_ns: Some(vec![0.012]),
            culvert_lengths: Some(vec![30.0]),
            culvert_entrance_loss_coeffs: Some(vec![0.5]),
            culvert_exit_loss_coeffs: Some(vec![1.0]),
            culvert_inlet_types: Some(vec![1]),
            ..Default::default()
        };
        let metric_result = solve_steady(&metric);
        assert!(metric_result.wsel.iter().all(|w| w.is_finite()));
        assert!((metric_result.wsel[2] - metric_result.critical_wsel[2]).abs() > 0.01);

        let mut mixed = base_culvert_tier1_inputs(culvert_tier1_channel());
        mixed.regime = 2;
        mixed.upstream_wsel = Some(8.0);
        mixed.downstream_wsel = Some(3.0);
        let mixed_result = solve_steady(&mixed);
        assert!(mixed_result.wsel.iter().all(|w| w.is_finite()));
        assert!(mixed_result.wsel[1] > mixed.downstream_wsel.unwrap());
    }

    #[test]
    fn test_steady_supercritical_bridge_tailwater_coupling() {
        let channel = culvert_tier1_channel();
        let inputs = SteadyInputs {
            cross_sections: channel,
            flow_rate: 100.0,
            num_slices: Some(50),
            regime: 1,
            upstream_wsel: Some(8.0),
            downstream_bc_type: Some(1),
            bridge_stations: Some(vec![50.0]),
            bridge_low_chords: Some(vec![12.0]),
            bridge_high_chords: Some(vec![14.0]),
            bridge_pier_widths: Some(vec![0.0]),
            bridge_num_piers: Some(vec![0]),
            bridge_pier_shapes: Some(vec![0]),
            bridge_weir_coeffs: Some(vec![3.0]),
            bridge_orifice_coeffs: Some(vec![0.8]),
            ..Default::default()
        };
        let result = solve_steady(&inputs);
        assert!(result.wsel.iter().all(|w| w.is_finite()));
        // Supercritical sweep: downstream WSEL at the bridge interval should be below upstream headwater.
        assert!(
            result.wsel[2] < result.wsel[0],
            "bridge tailwater should be below upstream headwater, got {} vs {}",
            result.wsel[2],
            result.wsel[0]
        );
    }

    #[test]
    fn test_steady_integrated_bridge() {
        // Simple reach: stations 200, 100, 0
        // Rectangular channel: width = 10m
        // Bed elevations: 0.2m, 0.1m, 0.0m
        // Flow rate: 15.0 cms
        let xs200 = CrossSection {
            station: 200.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![10.0 + 0.2, 0.2, 0.2, 10.0 + 0.2],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs100 = CrossSection {
            station: 100.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![10.0 + 0.1, 0.1, 0.1, 10.0 + 0.1],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        let inputs = SteadyInputs {
            cross_sections: vec![xs200, xs100, xs0],
            flow_rate: 15.0,
            num_slices: Some(50),
            coeff_contraction: None,
            coeff_expansion: None,
            regime: 0,
            downstream_wsel: Some(3.0),
            upstream_wsel: None,
            max_spacing: None,
            bridge_stations: Some(vec![50.0]), // bridge at station 50 (between 0 and 100)
            bridge_low_chords: Some(vec![5.0]),
            bridge_high_chords: Some(vec![7.0]),
            bridge_pier_widths: Some(vec![0.5]),
            bridge_num_piers: Some(vec![2]),
            bridge_pier_shapes: Some(vec![0]),
            bridge_low_flow_methods: Some(vec![1]),
            bridge_weir_coeffs: Some(vec![1.44]),
            bridge_orifice_coeffs: Some(vec![0.5]),
            ..Default::default()
        };

        let result = solve_steady(&inputs);

        // Verification
        // WSEL at station 0 (index 2) should be 3.0 (downstream boundary)
        assert_eq!(result.wsel[2], 3.0);
        // WSEL at station 100 (index 1) — default four-section Yarnell Eq. 5-8 backwater (3.002240)
        assert!(
            (result.wsel[1] - 3.002240).abs() < 0.0005,
            "Bridge upstream WSEL should match HEC-RAS Yarnell Eq. 5-8, got {}",
            result.wsel[1]
        );
    }

    #[test]
    fn test_steady_negative_flow_bridge_subcritical() {
        let channel = |station: f64, bed: f64| CrossSection {
            station,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![bed + 10.0, bed, bed, bed + 10.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let forward = solve_steady(&SteadyInputs {
            cross_sections: vec![channel(200.0, 0.2), channel(100.0, 0.1), channel(0.0, 0.0)],
            flow_rate: 20.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(2.5),
            bridge_stations: Some(vec![50.0]),
            bridge_low_chords: Some(vec![5.0]),
            bridge_high_chords: Some(vec![7.0]),
            bridge_low_flow_methods: Some(vec![3]),
            ..Default::default()
        });
        let reverse = solve_steady(&SteadyInputs {
            cross_sections: vec![channel(200.0, 0.2), channel(100.0, 0.1), channel(0.0, 0.0)],
            flow_rate: -20.0,
            num_slices: Some(50),
            regime: 0,
            upstream_wsel: Some(2.5),
            bridge_stations: Some(vec![50.0]),
            bridge_low_chords: Some(vec![5.0]),
            bridge_high_chords: Some(vec![7.0]),
            bridge_low_flow_methods: Some(vec![3]),
            ..Default::default()
        });
        assert!(
            forward.wsel[0] > forward.wsel[2],
            "forward profile should back up upstream of downstream TW"
        );
        assert!(
            reverse.wsel[2] > reverse.wsel[0],
            "reverse profile should back up downstream of upstream TW"
        );
        assert!(
            (forward.wsel[0] - reverse.wsel[2]).abs() < 0.02,
            "symmetric |Q| should yield similar peak WSEL at opposing ends"
        );
    }

    #[test]
    fn test_steady_negative_flow_mixed_regime() {
        use crate::geometry::IneffectiveFlowAreas;

        let xs_ds = metric_rect_channel(0.0, 0.0);
        let mut xs_us = metric_rect_channel(100.0, 0.05);
        xs_us.ineffective_flow_areas =
            Some(IneffectiveFlowAreas::from_block_pairs(&[], &[], &[9.0], &[2.5]).unwrap());
        let forward = solve_steady(&SteadyInputs {
            cross_sections: vec![xs_us.clone(), xs_ds.clone()],
            flow_rate: 20.0,
            num_slices: Some(50),
            regime: 2,
            downstream_bc_type: Some(0),
            downstream_wsel: Some(1.6),
            ..Default::default()
        });
        let reverse = solve_steady(&SteadyInputs {
            cross_sections: vec![xs_us, xs_ds],
            flow_rate: -20.0,
            num_slices: Some(50),
            regime: 2,
            upstream_bc_type: Some(0),
            upstream_wsel: Some(1.6),
            ..Default::default()
        });
        assert_eq!(forward.wsel.len(), 2);
        assert_eq!(reverse.wsel.len(), 2);
        assert!(forward.wsel.iter().all(|w| w.is_finite() && *w > 0.0));
        assert!(reverse.wsel.iter().all(|w| w.is_finite() && *w > 0.0));
        assert!(
            (forward.wsel[0] - reverse.wsel[1]).abs() < 0.05,
            "mixed regime |Q|=20: reach-US WSEL should match reverse reach-DS, got {} vs {}",
            forward.wsel[0],
            reverse.wsel[1]
        );
    }

    #[test]
    fn test_steady_bridge_bu_bd_face_layout() {
        let channel = |station: f64, bed: f64| CrossSection {
            station,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![bed + 10.0, bed, bed, bed + 10.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let bu = CrossSection {
            station: 52.0,
            x: vec![0.0, 0.0, 5.0, 5.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let bd = CrossSection {
            station: 48.0,
            x: vec![0.0, 0.0, 5.0, 5.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let inputs = SteadyInputs {
            cross_sections: vec![channel(200.0, 0.2), channel(100.0, 0.1), channel(0.0, 0.0)],
            flow_rate: 15.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(3.0),
            bridge_stations: Some(vec![50.0]),
            bridge_low_chords: Some(vec![5.0]),
            bridge_high_chords: Some(vec![7.0]),
            bridge_pier_widths: Some(vec![0.5]),
            bridge_num_piers: Some(vec![2]),
            bridge_upstream_cross_sections: Some(vec![Some(bu)]),
            bridge_downstream_cross_sections: Some(vec![Some(bd)]),
            ..Default::default()
        };
        let result = solve_steady(&inputs);
        assert!(result.wsel.iter().all(|w| w.is_finite()));
        assert_eq!(result.wsel[2], 3.0);
        assert!(
            result.wsel[1] > 3.0,
            "narrow BU/BD opening should backwater above tailwater"
        );
    }

    #[test]
    fn test_steady_normal_depth_boundary() {
        let xs100 = CrossSection {
            station: 100.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![5.0, 0.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![5.0, 0.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        let inputs = SteadyInputs {
            cross_sections: vec![xs100, xs0],
            flow_rate: 15.0,
            num_slices: Some(50),
            regime: 0,                   // Subcritical
            downstream_bc_type: Some(2), // Normal Depth
            downstream_bc_slope: Some(0.001),
            ..Default::default()
        };

        let result = solve_steady(&inputs);
        // Verify downstream WSEL is normal depth elevation (y_min=0.0 + yn ~ 1.05m)
        let ds_wsel = result.wsel[1];
        assert!(
            ds_wsel > 0.9 && ds_wsel < 1.2,
            "Expected normal depth WSEL ~1.05m, got {}",
            ds_wsel
        );
    }

    #[test]
    fn test_steady_rating_curve_boundary() {
        let xs100 = CrossSection {
            station: 100.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![5.0, 0.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![5.0, 0.0, 0.0, 5.0],
            n_stations: vec![0.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        let inputs = SteadyInputs {
            cross_sections: vec![xs100, xs0],
            flow_rate: 15.0, // Should interpolate to 2.5
            num_slices: Some(50),
            regime: 0,
            downstream_bc_type: Some(3), // Rating Curve
            downstream_bc_rating_q: Some(vec![0.0, 10.0, 20.0]),
            downstream_bc_rating_wsel: Some(vec![1.0, 2.0, 3.0]),
            ..Default::default()
        };

        let result = solve_steady(&inputs);
        // Verify downstream WSEL is 2.5
        let ds_wsel = result.wsel[1];
        assert!(
            (ds_wsel - 2.5).abs() < 1e-5,
            "Expected 2.5, got {}",
            ds_wsel
        );
    }

    #[test]
    fn test_steady_reach_ineffective_raises_upstream_wsel() {
        use crate::geometry::IneffectiveFlowAreas;

        fn compound_channel(station: f64, z_bottom: f64) -> CrossSection {
            CrossSection {
                station,
                x: vec![0.0, 0.0, 10.0, 10.0, 30.0, 30.0, 40.0, 40.0],
                y: vec![
                    5.0 + z_bottom,
                    z_bottom,
                    z_bottom,
                    5.0 + z_bottom,
                    z_bottom,
                    5.0 + z_bottom,
                    z_bottom,
                    5.0 + z_bottom,
                ],
                n_stations: vec![0.0, 10.0],
                n_values: vec![0.03, 0.05],
                unit_system: UnitSystem::Metric,
                is_overbank: Some(vec![false, false, false, false, true, true, true, true]),
                blocked_obstructions: None,
                coeff_contraction: None,
                coeff_expansion: None,
                ineffective_flow_areas: None,
                guide_banks: None,
            }
        }

        let xs_ds = compound_channel(0.0, 0.0);
        let xs_us_open = compound_channel(100.0, 0.1);
        let mut xs_us_ineff = xs_us_open.clone();
        xs_us_ineff.ineffective_flow_areas =
            Some(IneffectiveFlowAreas::from_block_pairs(&[], &[], &[30.0], &[3.0]).unwrap());

        let common = |xs_us: CrossSection| SteadyInputs {
            cross_sections: vec![xs_us, xs_ds.clone()],
            flow_rate: 30.0,
            num_slices: Some(50),
            regime: 0,
            downstream_bc_type: Some(0),
            downstream_wsel: Some(2.0),
            ..Default::default()
        };

        let _open = solve_steady(&common(xs_us_open.clone()));
        let _ineffective = solve_steady(&common(xs_us_ineff.clone()));
        let table = xs_us_open.generate_lookup_table(50);
        let wsel = _open.wsel[0];
        let open_row = geometry_row_at_elevation(&table, Some(&xs_us_open), wsel, None, None);
        let ineff_row = geometry_row_at_elevation(&table, Some(&xs_us_ineff), wsel, None, None);
        assert!(
            ineff_row.active_area < open_row.active_area - 1.0,
            "right overbank ineffective should clip conveyance at upstream section"
        );
        assert!(
            ineff_row.conveyance < open_row.conveyance,
            "ineffective should reduce conveyance at fixed stage"
        );
        assert!(
            specific_force_at_elevation(&table, Some(&xs_us_ineff), wsel, 30.0, None, None)
                > specific_force_at_elevation(&table, Some(&xs_us_open), wsel, 30.0, None, None),
            "smaller active area should raise specific force at fixed Q and stage"
        );
        assert!(
            (_ineffective.wsel[1] - 2.0).abs() < 1e-4,
            "downstream BC should be preserved, got {}",
            _ineffective.wsel[1],
        );
    }

    fn metric_rect_channel(station: f64, z: f64) -> CrossSection {
        CrossSection {
            station,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![5.0 + z, z, z, 5.0 + z],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        }
    }

    #[test]
    fn solve_step_subcritical_plain_channel_finds_upstream_wsel() {
        let xs_ds = metric_rect_channel(0.0, 0.0);
        let xs_us = metric_rect_channel(100.0, 0.1);
        let table_ds = xs_ds.generate_lookup_table(50);
        let table_us = xs_us.generate_lookup_table(50);
        let q = 20.0;
        let z_us = 0.1;
        let yc = solve_critical_depth_table(&table_us, q);
        let y_ds = 2.0;
        let wsel = solve_step(
            &table_ds,
            Some(&xs_ds),
            None,
            y_ds,
            &table_us,
            Some(&xs_us),
            None,
            z_us,
            yc,
            q,
            100.0,
            0.1,
            0.3,
            true,
            false,
            false,
        )
        .expect("plain channel backwater");
        assert!(wsel > y_ds, "upstream WSEL should exceed downstream BC");
    }

    #[test]
    fn solve_step_subcritical_reach_ineffective_on_upstream_xs() {
        use crate::geometry::IneffectiveFlowAreas;

        let xs_ds = metric_rect_channel(0.0, 0.0);
        let mut xs_us = metric_rect_channel(100.0, 0.1);
        xs_us.ineffective_flow_areas =
            Some(IneffectiveFlowAreas::from_block_pairs(&[], &[], &[8.0], &[3.0]).unwrap());
        let table_ds = xs_ds.generate_lookup_table(50);
        let table_us = xs_us.generate_lookup_table(50);
        let q = 25.0;
        let z_us = 0.1;
        let yc = solve_critical_depth_table(&table_us, q);
        let wsel = solve_step(
            &table_ds,
            Some(&xs_ds),
            None,
            2.0,
            &table_us,
            Some(&xs_us),
            None,
            z_us,
            yc,
            q,
            100.0,
            0.1,
            0.3,
            true,
            false,
            false,
        )
        .expect("ineffective reach modifier path should converge");
        assert!(wsel > 1.5);
    }

    #[test]
    fn solve_step_subcritical_left_ineffective_uses_modifier_search() {
        use crate::geometry::IneffectiveFlowAreas;

        let xs_ds = metric_rect_channel(0.0, 0.0);
        let mut xs_us = metric_rect_channel(100.0, 0.0);
        xs_us.ineffective_flow_areas =
            Some(IneffectiveFlowAreas::from_block_pairs(&[10.0], &[3.0], &[], &[]).unwrap());
        let table_ds = xs_ds.generate_lookup_table(50);
        let table_us = xs_us.generate_lookup_table(50);
        let q = 30.0;
        let yc = solve_critical_depth_table(&table_us, q);
        let wsel = solve_step(
            &table_ds,
            Some(&xs_ds),
            None,
            2.0,
            &table_us,
            Some(&xs_us),
            None,
            0.0,
            yc,
            q,
            100.0,
            0.1,
            0.3,
            true,
            false,
            false,
        );
        assert!(
            wsel.is_some(),
            "left ineffective should not abort solve_step"
        );
    }

    #[test]
    fn solve_step_supercritical_downstream_step() {
        let xs_us = metric_rect_channel(200.0, 0.2);
        let xs_ds = metric_rect_channel(100.0, 0.1);
        let table_us = xs_us.generate_lookup_table(50);
        let table_ds = xs_ds.generate_lookup_table(50);
        let q = 30.0;
        let yc = solve_critical_depth_table(&table_ds, q);
        let y_us = 1.5;
        let wsel = solve_step(
            &table_us,
            Some(&xs_us),
            None,
            y_us,
            &table_ds,
            Some(&xs_ds),
            None,
            0.1,
            yc,
            q,
            100.0,
            0.1,
            0.3,
            false,
            false,
            false,
        )
        .expect("supercritical downstream step");
        assert!(wsel < y_us + 0.5);
    }

    #[test]
    fn solve_step_subcritical_high_flow_expands_upper_bound() {
        let xs_ds = metric_rect_channel(0.0, 0.0);
        let xs_us = metric_rect_channel(500.0, 0.4);
        let table_ds = xs_ds.generate_lookup_table(50);
        let table_us = xs_us.generate_lookup_table(50);
        let q = 80.0;
        let yc = solve_critical_depth_table(&table_us, q);
        let wsel = solve_step(
            &table_ds,
            Some(&xs_ds),
            None,
            1.2,
            &table_us,
            Some(&xs_us),
            None,
            0.4,
            yc,
            q,
            400.0,
            0.1,
            0.3,
            true,
            false,
            false,
        )
        .expect("high-flow backwater should bracket after bound expansion");
        assert!(wsel > 1.2);
    }

    #[test]
    fn solve_step_use_channel_with_ineffective_override() {
        use crate::geometry::IneffectiveFlowAreas;

        let mut xs_us = metric_rect_channel(100.0, 0.0);
        xs_us.is_overbank = Some(vec![false, false, false, false]);
        let ineffective = IneffectiveFlowAreas::from_block_pairs(&[5.0], &[3.0], &[], &[]).unwrap();
        let xs_ds = metric_rect_channel(0.0, 0.0);
        let table_ds = xs_ds.generate_lookup_table(50);
        let table_us = xs_us.generate_lookup_table(50);
        let q = 15.0;
        let yc = solve_critical_depth_table(&table_us, q);
        let wsel = solve_step(
            &table_ds,
            Some(&xs_ds),
            None,
            1.8,
            &table_us,
            Some(&xs_us),
            Some(&ineffective),
            0.0,
            yc,
            q,
            50.0,
            0.1,
            0.3,
            true,
            true,
            true,
        );
        assert!(wsel.is_some());
    }

    #[test]
    fn solve_steady_reach_blocked_obstruction_on_upstream() {
        use crate::geometry::BlockedObstruction;

        let xs_ds = metric_rect_channel(0.0, 0.0);
        let mut xs_us = metric_rect_channel(100.0, 0.1);
        xs_us.blocked_obstructions = Some(vec![BlockedObstruction {
            stations: vec![3.0, 7.0],
            elevations: vec![0.5, 0.5],
        }]);
        let result = solve_steady(&SteadyInputs {
            cross_sections: vec![xs_us, xs_ds],
            flow_rate: 15.0,
            num_slices: Some(50),
            regime: 0,
            downstream_bc_type: Some(0),
            downstream_wsel: Some(1.5),
            ..Default::default()
        });
        assert!(result.wsel[0] > result.wsel[1]);
        assert!(result.wsel[1] - 1.5 < 1e-4);
    }

    #[test]
    fn solve_steady_mixed_regime_with_reach_ineffective() {
        use crate::geometry::IneffectiveFlowAreas;

        let xs_ds = metric_rect_channel(0.0, 0.0);
        let mut xs_us = metric_rect_channel(100.0, 0.05);
        xs_us.ineffective_flow_areas =
            Some(IneffectiveFlowAreas::from_block_pairs(&[], &[], &[9.0], &[2.5]).unwrap());
        let result = solve_steady(&SteadyInputs {
            cross_sections: vec![xs_us, xs_ds],
            flow_rate: 20.0,
            num_slices: Some(50),
            regime: 2,
            downstream_bc_type: Some(0),
            downstream_wsel: Some(1.6),
            ..Default::default()
        });
        assert_eq!(result.wsel.len(), 2);
        assert!(result.wsel.iter().all(|w| w.is_finite() && *w > 0.0));
    }

    fn fully_ineffective_channel() -> IneffectiveFlowAreas {
        use crate::geometry::IneffectiveFlowAreas;
        IneffectiveFlowAreas::from_block_pairs(&[10.0], &[100.0], &[], &[]).unwrap()
    }

    #[test]
    fn solve_step_returns_none_when_downstream_has_no_active_area() {
        let mut xs_ds = metric_rect_channel(0.0, 0.0);
        xs_ds.ineffective_flow_areas = Some(fully_ineffective_channel());
        let xs_us = metric_rect_channel(100.0, 0.1);
        let table_ds = xs_ds.generate_lookup_table(50);
        let table_us = xs_us.generate_lookup_table(50);
        let yc = solve_critical_depth_table(&table_us, 10.0);
        assert!(solve_step(
            &table_ds,
            Some(&xs_ds),
            None,
            1.5,
            &table_us,
            Some(&xs_us),
            None,
            0.1,
            yc,
            10.0,
            100.0,
            0.1,
            0.3,
            true,
            false,
            false,
        )
        .is_none());
    }

    #[test]
    fn solve_step_subcritical_returns_none_when_upstream_never_conveys() {
        let mut xs_us = metric_rect_channel(100.0, 0.0);
        xs_us.ineffective_flow_areas = Some(fully_ineffective_channel());
        let xs_ds = metric_rect_channel(0.0, 0.0);
        let table_ds = xs_ds.generate_lookup_table(50);
        let table_us = xs_us.generate_lookup_table(50);
        let yc = solve_critical_depth_table(&table_us, 10.0);
        assert!(solve_step(
            &table_ds,
            Some(&xs_ds),
            None,
            2.0,
            &table_us,
            Some(&xs_us),
            None,
            0.0,
            yc,
            10.0,
            100.0,
            0.1,
            0.3,
            true,
            false,
            false,
        )
        .is_none());
    }

    #[test]
    fn solve_step_supercritical_returns_none_when_downstream_never_conveys() {
        let xs_us = metric_rect_channel(200.0, 0.2);
        let mut xs_ds = metric_rect_channel(100.0, 0.1);
        xs_ds.ineffective_flow_areas = Some(fully_ineffective_channel());
        let table_us = xs_us.generate_lookup_table(50);
        let table_ds = xs_ds.generate_lookup_table(50);
        let yc = solve_critical_depth_table(&table_ds, 10.0);
        assert!(solve_step(
            &table_us,
            Some(&xs_us),
            None,
            1.5,
            &table_ds,
            Some(&xs_ds),
            None,
            0.1,
            yc,
            10.0,
            100.0,
            0.1,
            0.3,
            false,
            false,
            false,
        )
        .is_none());
    }

    #[test]
    fn solve_step_left_ineffective_soft_fallback_near_downstream() {
        use crate::geometry::IneffectiveFlowAreas;

        let xs_ds = metric_rect_channel(0.0, 0.0);
        let mut xs_us = metric_rect_channel(100.0, 0.0);
        xs_us.ineffective_flow_areas =
            Some(IneffectiveFlowAreas::from_block_pairs(&[10.0], &[3.0], &[], &[]).unwrap());
        let table_ds = xs_ds.generate_lookup_table(50);
        let table_us = xs_us.generate_lookup_table(50);
        let q = 30.0;
        let yc = solve_critical_depth_table(&table_us, q);
        let wsel = solve_step(
            &table_ds,
            Some(&xs_ds),
            None,
            2.0,
            &table_us,
            Some(&xs_us),
            None,
            0.0,
            yc,
            q,
            100.0,
            0.1,
            0.3,
            true,
            false,
            false,
        )
        .expect("ineffective reach modifier search should return a stage");
        assert!(wsel.is_finite() && wsel > 0.0);
    }

    #[test]
    fn solve_step_bisection_skips_midpoints_with_zero_active_area() {
        use crate::geometry::IneffectiveFlowAreas;

        let xs_ds = metric_rect_channel(0.0, 0.0);
        let mut xs_us = metric_rect_channel(100.0, 0.0);
        xs_us.ineffective_flow_areas =
            Some(IneffectiveFlowAreas::from_block_pairs(&[10.0], &[2.2], &[], &[]).unwrap());
        let table_ds = xs_ds.generate_lookup_table(50);
        let table_us = xs_us.generate_lookup_table(50);
        let q = 18.0;
        let yc = solve_critical_depth_table(&table_us, q);
        let wsel = solve_step(
            &table_ds,
            Some(&xs_ds),
            None,
            2.0,
            &table_us,
            Some(&xs_us),
            None,
            0.0,
            yc,
            q,
            100.0,
            0.1,
            0.3,
            true,
            false,
            false,
        );
        assert!(wsel.is_some());
    }

    #[test]
    fn test_steady_bridge_opening_anchor_reach_station_mode() {
        let xs100 = metric_rect_channel(100.0, 0.1);
        let xs50 = metric_rect_channel(50.0, 0.05);
        let xs0 = metric_rect_channel(0.0, 0.0);
        let result = solve_steady(&SteadyInputs {
            cross_sections: vec![xs100, xs50, xs0],
            flow_rate: 15.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(1.5),
            bridge_stations: Some(vec![25.0]),
            bridge_low_chords: Some(vec![5.0]),
            bridge_high_chords: Some(vec![7.0]),
            bridge_weir_coeffs: Some(vec![1.44]),
            bridge_orifice_coeffs: Some(vec![0.5]),
            bridge_opening_anchor_modes: Some(vec![1]),
            bridge_opening_anchor_reach_stations: Some(vec![Some(50.0)]),
            ..Default::default()
        });
        assert_eq!(result.wsel.len(), 3);
        assert!(result.wsel[0] > result.wsel[2]);
    }

    #[test]
    fn solve_steady_mixed_regime_can_select_supercritical_profile() {
        let xs200 = metric_rect_channel(200.0, 0.4);
        let xs100 = metric_rect_channel(100.0, 0.2);
        let xs0 = metric_rect_channel(0.0, 0.0);
        let result = solve_steady(&SteadyInputs {
            cross_sections: vec![xs200, xs100, xs0],
            flow_rate: 45.0,
            num_slices: Some(50),
            regime: 2,
            downstream_bc_type: Some(0),
            downstream_wsel: Some(0.5),
            upstream_wsel: Some(4.0),
            ..Default::default()
        });
        assert_eq!(result.wsel.len(), 3);
        assert!(result.wsel[0] > result.wsel[2]);
    }

    #[test]
    fn solve_steady_mixed_regime_near_dry_downstream() {
        let xs200 = metric_rect_channel(200.0, 0.5);
        let xs100 = metric_rect_channel(100.0, 0.25);
        let xs0 = metric_rect_channel(0.0, 0.0);
        let result = solve_steady(&SteadyInputs {
            cross_sections: vec![xs200, xs100, xs0],
            flow_rate: 55.0,
            num_slices: Some(50),
            regime: 2,
            downstream_bc_type: Some(0),
            downstream_wsel: Some(0.05),
            upstream_wsel: Some(3.5),
            ..Default::default()
        });
        assert_eq!(result.wsel.len(), 3);
        assert!(result.wsel.iter().all(|w| w.is_finite()));
    }

    #[test]
    fn solve_step_subcritical_falls_back_to_critical_when_unbracketed() {
        let xs_ds = metric_rect_channel(0.0, 0.0);
        let xs_us = metric_rect_channel(50.0, 0.0);
        let table_ds = xs_ds.generate_lookup_table(50);
        let table_us = xs_us.generate_lookup_table(50);
        let q = 1e-4;
        let yc = solve_critical_depth_table(&table_us, q);
        let wsel = solve_step(
            &table_ds,
            Some(&xs_ds),
            None,
            0.5,
            &table_us,
            Some(&xs_us),
            None,
            0.0,
            yc,
            q,
            50.0,
            0.1,
            0.3,
            true,
            false,
            false,
        )
        .expect("low-flow plain reach should return a finite stage");
        assert!(wsel.is_finite() && wsel >= yc);
    }

    #[test]
    fn solve_step_target_residual_none_when_conveyance_vanishes() {
        let mut xs_ds = metric_rect_channel(0.0, 0.0);
        xs_ds.n_values = vec![1e14];
        let mut xs_us = metric_rect_channel(100.0, 0.0);
        xs_us.n_values = vec![1e14];
        let table_ds = xs_ds.generate_lookup_table(50);
        let table_us = xs_us.generate_lookup_table(50);
        let yc = solve_critical_depth_table(&table_us, 10.0);
        assert!(solve_step(
            &table_ds,
            Some(&xs_ds),
            None,
            2.0,
            &table_us,
            Some(&xs_us),
            None,
            0.0,
            yc,
            10.0,
            100.0,
            0.1,
            0.3,
            true,
            false,
            false,
        )
        .is_none());
    }

    #[test]
    fn solve_steady_froude_zero_when_downstream_conveyance_clipped() {
        let xs_us = metric_rect_channel(100.0, 0.1);
        let mut xs_ds = metric_rect_channel(0.0, 0.0);
        xs_ds.ineffective_flow_areas = Some(fully_ineffective_channel());
        let result = solve_steady(&SteadyInputs {
            cross_sections: vec![xs_us, xs_ds],
            flow_rate: 5.0,
            num_slices: Some(50),
            regime: 0,
            downstream_bc_type: Some(0),
            downstream_wsel: Some(1.5),
            ..Default::default()
        });
        assert_eq!(result.froude[1], 0.0);
        assert_eq!(result.velocity[1], 0.0);
    }

    #[test]
    fn test_validate_steady_inputs_guide_bank_warning() {
        use crate::geometry::{GuideBankPolyline, GuideBanks};
        let inputs = SteadyInputs {
            bridge_stations: Some(vec![50.0]),
            bridge_approach_guide_banks: Some(vec![Some(GuideBanks {
                left_polylines: vec![GuideBankPolyline {
                    stations: vec![0.0, 0.0],
                    elevations: vec![1.0, 2.0],
                }],
                ..Default::default()
            })]),
            ..Default::default()
        };
        let warnings = crate::solvers::validate_steady_inputs(&inputs).warnings;
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("approach"));
    }

    #[test]
    fn ec_loss_coefficient_prefers_section_value() {
        let mut xs_fast = metric_rect_channel(100.0, 0.0);
        xs_fast.x = vec![0.0, 0.0, 5.0, 5.0]; // narrow => higher velocity
        xs_fast.coeff_contraction = Some(0.5);
        xs_fast.coeff_expansion = Some(0.4);
        let xs_slow = metric_rect_channel(0.0, 0.0);

        let c_contract = crate::geometry::ec_loss_coefficient(true, Some(&xs_fast), 0.1, 0.3);
        assert!((c_contract - 0.5).abs() < 1e-12);

        let c_expand = crate::geometry::ec_loss_coefficient(false, Some(&xs_slow), 0.1, 0.3);
        assert!((c_expand - 0.3).abs() < 1e-12);
    }

    #[test]
    fn per_xs_ec_coefficients_raise_upstream_wsel_vs_reach_default() {
        let xs_ds = metric_rect_channel(0.0, 0.0);
        let mut xs_us_high = metric_rect_channel(100.0, 0.0);
        xs_us_high.x = vec![0.0, 0.0, 5.0, 5.0];
        xs_us_high.coeff_expansion = Some(0.5);

        let mut xs_us_low = xs_us_high.clone();
        xs_us_low.coeff_expansion = Some(0.1);

        let table_ds = xs_ds.generate_lookup_table(50);
        let table_us_high = xs_us_high.generate_lookup_table(50);
        let table_us_low = xs_us_low.generate_lookup_table(50);
        let q = 15.0;
        let y_ds = 2.0;
        let yc = solve_critical_depth_table(&table_us_high, q);
        let z_us = 0.0;
        let length = 100.0;
        let reach_default = 0.1;

        let wsel_high = solve_step(
            &table_ds,
            Some(&xs_ds),
            None,
            y_ds,
            &table_us_high,
            Some(&xs_us_high),
            None,
            z_us,
            yc,
            q,
            length,
            0.1,
            reach_default,
            true,
            false,
            false,
        )
        .expect("high per-XS expansion");
        let wsel_low = solve_step(
            &table_ds,
            Some(&xs_ds),
            None,
            y_ds,
            &table_us_low,
            Some(&xs_us_low),
            None,
            z_us,
            yc,
            q,
            length,
            0.1,
            reach_default,
            true,
            false,
            false,
        )
        .expect("low per-XS expansion");
        assert!(
            wsel_high > wsel_low,
            "flow expands from the narrow upstream section, so its higher expansion coefficient should increase upstream backwater: high={wsel_high}, low={wsel_low}"
        );
    }

    fn two_section_reach(upstream_width: f64, downstream_width: f64) -> SteadyInputs {
        let section = |station: f64, width: f64| {
            let mut xs = metric_rect_channel(station, 0.0);
            xs.x = vec![0.0, 0.0, width, width];
            xs
        };
        SteadyInputs {
            cross_sections: vec![section(50.0, upstream_width), section(0.0, downstream_width)],
            flow_rate: 40.0,
            downstream_wsel: Some(2.5),
            ..Default::default()
        }
    }

    #[test]
    fn loss_coefficients_follow_flow_direction() {
        let upstream_wsel = |us: f64, ds: f64, contraction: f64, expansion: f64| {
            let inputs = SteadyInputs {
                coeff_contraction: Some(contraction),
                coeff_expansion: Some(expansion),
                ..two_section_reach(us, ds)
            };
            solve_steady(&inputs).wsel[0]
        };
        // 30 m → 10 m: flow contracts, so only the contraction coefficient matters.
        let base = upstream_wsel(30.0, 10.0, 0.0, 0.0);
        assert!(upstream_wsel(30.0, 10.0, 0.5, 0.0) > base + 0.01);
        assert_eq!(upstream_wsel(30.0, 10.0, 0.0, 0.5), base);
        // 10 m → 30 m: flow expands.
        let base = upstream_wsel(10.0, 30.0, 0.0, 0.0);
        assert!(upstream_wsel(10.0, 30.0, 0.0, 0.5) > base + 0.01);
        assert_eq!(upstream_wsel(10.0, 30.0, 0.5, 0.0), base);
    }

    #[test]
    fn section_coefficients_apply_through_interpolated_nodes() {
        let solve = |per_section: bool, max_spacing: Option<f64>| {
            let mut inputs = SteadyInputs {
                coeff_contraction: Some(if per_section { 0.0 } else { 0.6 }),
                max_spacing,
                ..two_section_reach(30.0, 10.0)
            };
            if per_section {
                inputs.cross_sections[0].coeff_contraction = Some(0.6);
            }
            solve_steady(&inputs).wsel[0]
        };
        for spacing in [None, Some(10.0)] {
            assert!((solve(true, spacing) - solve(false, spacing)).abs() < 1e-9);
        }
    }

    #[test]
    fn friction_slope_methods_match_their_definitions() {
        // Equal discharge, K ratio 2:1 -> friction slopes s1 = 1 and s2 = 4 (s2 > s1).
        let slope = |code: u8, k1: f64, k2: f64, sub: bool| {
            FrictionSlopeMethod::from_option(Some(code))
                .slope(2.0, k1, 2.0, k2, sub)
                .unwrap()
        };
        assert!((slope(0, 2.0, 1.0, true) - 16.0 / 9.0).abs() < 1e-12);
        assert!((slope(1, 2.0, 1.0, true) - 2.5).abs() < 1e-12);
        assert!((slope(2, 2.0, 1.0, true) - 2.0).abs() < 1e-12);
        assert!((slope(3, 2.0, 1.0, true) - 1.6).abs() < 1e-12);
        // ProgramSelected (code 4): s2 > s1 -> AverageSlope (2.5) in both regimes;
        // s2 < s1 -> HarmonicMean (1.6) in subcritical, GeometricMean (2.0) in supercritical.
        assert!((slope(4, 2.0, 1.0, true) - 2.5).abs() < 1e-12);
        assert!((slope(4, 2.0, 1.0, false) - 2.5).abs() < 1e-12);
        assert!((slope(4, 1.0, 2.0, true) - 1.6).abs() < 1e-12);
        assert!((slope(4, 1.0, 2.0, false) - 2.0).abs() < 1e-12);
        assert_eq!(FrictionSlopeMethod::from_option(None), FrictionSlopeMethod::AverageConveyance);
    }

    /// 10 m channel with wide, shallow overbanks on both sides.
    fn compound_section(station: f64) -> CrossSection {
        CrossSection {
            x: vec![0.0, 0.0, 50.0, 50.0, 60.0, 60.0, 110.0, 110.0],
            y: vec![6.0, 2.0, 2.0, 0.0, 0.0, 2.0, 2.0, 6.0],
            n_stations: vec![0.0],
            n_values: vec![0.04],
            is_overbank: Some(vec![true, true, false, false, false, false, true, true]),
            ..metric_rect_channel(station, 0.0)
        }
    }

    #[test]
    fn overbank_lengths_weight_the_reach_by_discharge() {
        let solve = |left: Option<f64>, right: Option<f64>, spacing: Option<f64>| {
            let inputs = SteadyInputs {
                cross_sections: vec![compound_section(500.0), compound_section(0.0)],
                flow_rate: 150.0,
                downstream_wsel: Some(3.5),
                reach_lengths_left: left.map(|l| vec![l, 0.0]),
                reach_lengths_right: right.map(|l| vec![l, 0.0]),
                max_spacing: spacing,
                ..Default::default()
            };
            solve_steady(&inputs).wsel[0]
        };
        let base = solve(None, None, None);
        assert_eq!(solve(Some(500.0), Some(500.0), None), base);
        assert_eq!(solve(Some(0.0), Some(-1.0), None), base, "unset lengths use the channel");
        // Symmetric overbanks: shortening either side has the same effect.
        let left = solve(Some(250.0), None, None);
        assert!(left < base - 1e-3);
        assert!((solve(None, Some(250.0), None) - left).abs() < 1e-9);
        // Interpolated nodes inherit the ratio.
        assert!(solve(Some(250.0), None, Some(50.0)) < solve(None, None, Some(50.0)) - 1e-3);

        // Weighted length against a hand calculation at one depth.
        let row = compound_section(0.0).compute_properties_at_elevation(3.5);
        let overbank = (50.0 * 1.5) * (75.0_f64 / 51.5).powf(2.0 / 3.0) / 0.04;
        let wall_n_ratio = row.conveyance_left / overbank;
        assert!((wall_n_ratio - 1.0).abs() < 0.02, "left overbank conveyance {wall_n_ratio}");
        let reach = StepReach {
            length_channel: 500.0,
            length_left: 250.0,
            length_right: 500.0,
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::default(),
        };
        let expected = 500.0 - 250.0 * row.conveyance_left / row.conveyance;
        assert!((reach.weighted_length(150.0, &row, 150.0, &row) - expected).abs() < 1e-9);
    }

    #[test]
    fn critical_depth_minimizes_energy_on_compound_sections() {
        let table = compound_section(0.0).generate_lookup_table(200);
        let q = 120.0;
        let energy = |depth: f64| {
            let row = table.interpolate(depth);
            depth + row.alpha * (q / row.area).powi(2) / (2.0 * G_METRIC)
        };
        let critical = solve_critical_depth_table(&table, q);
        let lowest = (20..600)
            .map(|i| energy(i as f64 * 0.01))
            .fold(f64::INFINITY, f64::min);
        // HEC-RAS CRIT_PAR stops within 0.01 ft (0.003048 m) of minimum specific energy.
        assert!(
            (energy(critical) - lowest).abs() < 0.01 * FT_TO_M,
            "CRIT_PAR energy diff {} >= 0.01 ft",
            (energy(critical) - lowest).abs()
        );
        // GlobalMin (critical_depth_method = Some(1)) stays within the tight 1e-3 m bound.
        let critical_global = solve_critical_depth_with_options(
            None,
            &table,
            q,
            CriticalDepthMethod::from_option(Some(1)),
            false,
            None,
            HEC_STD_STEP_TOL,
            false,
        )
        .0;
        assert!(
            (energy(critical_global) - lowest).abs() < 1e-3,
            "GlobalMin energy diff {} >= 1e-3 m",
            (energy(critical_global) - lowest).abs()
        );
        let steady_global = solve_steady(&SteadyInputs {
            cross_sections: vec![compound_section(100.0), compound_section(0.0)],
            flow_rate: q,
            num_slices: Some(200),
            downstream_wsel: Some(4.0),
            critical_depth_method: Some(1),
            ..Default::default()
        });
        assert!(
            (energy(steady_global.critical_wsel[1]) - lowest).abs() < 1e-3,
            "SteadyInputs critical_depth_method=Some(1) energy diff {} >= 1e-3 m",
            (energy(steady_global.critical_wsel[1]) - lowest).abs()
        );
        // A simple rectangle keeps the closed-form answer.
        let rect = metric_rect_channel(0.0, 0.0);
        let width = rect.x[2] - rect.x[1];
        let expected = ((30.0 / width).powi(2) / G_METRIC).cbrt();
        let got = solve_critical_depth_table(&rect.generate_lookup_table(200), 30.0);
        assert!((got - expected).abs() < 2e-3, "{got} vs {expected}");
    }

    #[test]
    fn crit_par_matches_hecras_parabolic_and_supports_global_min_opt_in() {
        // Compound section with a wide flat overbank at y = 2.0 m and high roughness contrast:
        // wetting the overbank causes alpha to spike and creates two energy minima (inside the
        // main channel just below the shelf and on the overbank above it).
        let make_xs = |station: f64| CrossSection {
            station,
            x: vec![0.0, 0.0, 120.0, 120.0, 130.0, 130.0, 250.0, 250.0],
            y: vec![6.0, 2.0, 2.0, 0.0, 0.0, 2.0, 2.0, 6.0],
            n_stations: vec![0.0, 120.0, 130.0],
            n_values: vec![0.10, 0.035, 0.10],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![true, true, false, false, false, false, true, true]),
            ..Default::default()
        };
        let mut inputs = SteadyInputs {
            cross_sections: vec![make_xs(100.0), make_xs(0.0)],
            flow_rate: 80.0,
            downstream_wsel: Some(3.5),
            ..Default::default()
        };
        let par_default = solve_steady(&inputs);
        inputs.critical_depth_method = Some(0);
        let par_explicit = solve_steady(&inputs);
        inputs.critical_depth_method = Some(1);
        let global_min = solve_steady(&inputs);

        assert_eq!(par_default.critical_wsel, par_explicit.critical_wsel);
        // Parabolic search starts inside the main channel and converges on the first minimum near
        // the bank break (~2.0 m), whereas GlobalMin locates the deeper minimum above the shelf.
        assert!(par_default.critical_wsel[0].is_finite() && par_default.critical_wsel[0] > 0.5);
        assert!(global_min.critical_wsel[0].is_finite() && global_min.critical_wsel[0] > 0.5);
        assert!(
            global_min.critical_wsel[0] > par_default.critical_wsel[0] + 0.05,
            "expected global min ({}) above parabolic first minimum ({})",
            global_min.critical_wsel[0],
            par_default.critical_wsel[0]
        );
    }

    #[test]
    fn crit_par_falls_back_when_parabolic_search_fails_to_converge() {
        // Degenerate start_depth <= 0 immediately returns None.
        assert!(parabolic_critical_depth(|w| w + 1.0 / w, 0.0, 0.0, HEC_STD_STEP_TOL).is_none());
        // Non-finite energy immediately returns None.
        assert!(parabolic_critical_depth(|_| f64::INFINITY, 0.0, 4.5, HEC_STD_STEP_TOL).is_none());
        // Strictly decreasing linear energy (no minimum) exhausts MAX_NTRY and returns None.
        assert!(parabolic_critical_depth(|w| 1000.0 - w, 0.0, 4.5, HEC_STD_STEP_TOL).is_none());

        // End-to-end fallback: a blocked obstruction filling the channel up to the bank elevation
        // makes the initial CRIT_PAR trial dry (E = inf -> None), so solve_critical_depth_with_options
        // must automatically fall back to CRIT_SEC (matching Secant exactly, and matching GlobalMin
        // on this single-minimum section within f64 sqrt(eps) minimization precision).
        let mut blocked_xs = compound_section(0.0);
        blocked_xs.blocked_obstructions = Some(vec![crate::geometry::BlockedObstruction {
            stations: vec![50.0, 60.0],
            elevations: vec![2.0, 2.0],
        }]);
        let table = blocked_xs.generate_lookup_table(200);
        let fallback_yc = solve_critical_depth_with_options(
            Some(&blocked_xs),
            &table,
            120.0,
            CriticalDepthMethod::Parabolic,
            false,
            None,
            HEC_STD_STEP_TOL,
            true,
        )
        .0;
        let secant_yc = solve_critical_depth_with_options(
            Some(&blocked_xs),
            &table,
            120.0,
            CriticalDepthMethod::Secant,
            false,
            None,
            HEC_STD_STEP_TOL,
            true,
        )
        .0;
        let global_yc = solve_critical_depth_with_options(
            Some(&blocked_xs),
            &table,
            120.0,
            CriticalDepthMethod::GlobalMin,
            false,
            None,
            HEC_STD_STEP_TOL,
            false,
        )
        .0;
        assert!(
            fallback_yc > 2.0 && (fallback_yc - secant_yc).abs() < 1e-12,
            "fallback ({fallback_yc}) should match Secant ({secant_yc})"
        );
        assert!(
            (fallback_yc - global_yc).abs() < 1e-7,
            "fallback ({fallback_yc}) should agree with GlobalMin ({global_yc}) on single-minimum section"
        );
    }

    #[test]
    fn levee_excludes_area_behind_it_from_velocity() {
        let solve = |levee: Option<f64>| {
            let mut inputs = SteadyInputs {
                cross_sections: vec![compound_section(100.0), compound_section(0.0)],
                flow_rate: 100.0,
                downstream_wsel: Some(3.0),
                ..Default::default()
            };
            if let Some(crest) = levee {
                inputs.levee_left_stations = Some(vec![50.0; 2]);
                inputs.levee_left_elevations = Some(vec![crest; 2]);
            }
            solve_steady(&inputs)
        };
        let open = solve(None);
        let protected = solve(Some(5.0));
        let overtopped = solve(Some(2.5));
        // Downstream at WSEL 3: 130 m² in total, 50 m² of it behind the left levee.
        assert!((open.velocity[1] - 100.0 / 130.0).abs() < 1e-3);
        assert!((protected.velocity[1] - 100.0 / 80.0).abs() < 1e-3);
        assert!((overtopped.velocity[1] - open.velocity[1]).abs() < 1e-3);
    }

    #[test]
    fn section_dry_behind_its_levee_does_not_run_away() {
        // The levee is past the end of the middle section, so nothing conveys there.
        let mut inputs = SteadyInputs {
            cross_sections: vec![compound_section(300.0), compound_section(200.0), compound_section(100.0), compound_section(0.0)],
            flow_rate: 100.0,
            downstream_wsel: Some(3.0),
            ..Default::default()
        };
        inputs.levee_left_stations = Some(vec![0.0, 0.0, 1e4, 0.0]);
        inputs.levee_left_elevations = Some(vec![0.0, 0.0, 50.0, 0.0]);
        let result = solve_steady(&inputs);
        assert!(result.wsel.iter().all(|w| (0.0..20.0).contains(w)), "{:?}", result.wsel);
        assert!(!result.warnings.is_empty());
    }

    #[test]
    fn warnings_describe_assumed_water_levels() {
        let clean = solve_steady(&two_section_reach(30.0, 30.0));
        assert!(clean.warnings.is_empty(), "{:?}", clean.warnings);

        let mut low_tailwater = two_section_reach(30.0, 30.0);
        low_tailwater.downstream_wsel = Some(0.1);
        let warnings = solve_steady(&low_tailwater).warnings;
        assert!(warnings.iter().any(|w| w.contains("below critical depth")), "{warnings:?}");

        // A steep reach has no subcritical balance upstream.
        let mut steep = two_section_reach(30.0, 30.0);
        steep.cross_sections[0].y = vec![15.0, 10.0, 10.0, 15.0];
        steep.cross_sections.insert(0, metric_rect_channel(100.0, 20.0));
        let warnings = solve_steady(&steep).warnings;
        assert!(
            warnings.iter().any(|w| w.contains("defaulted to critical depth at station 100.00, 50.00")),
            "{warnings:?}"
        );

        let mut high = two_section_reach(30.0, 30.0);
        high.downstream_wsel = Some(9.0);
        let warnings = solve_steady(&high).warnings;
        assert!(warnings.iter().any(|w| w.contains("above the end")), "{warnings:?}");
    }

    #[test]
    fn test_compound_culverts() {
        // Set up 3 identical cross-sections spaced 100 ft apart.
        // Stationing: 200, 100, 0.
        // Bed is flat at 0.0 elevation.
        let xs200 = CrossSection {
            station: 200.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs100 = CrossSection {
            station: 100.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        let inputs = SteadyInputs {
            cross_sections: vec![xs200, xs100, xs0],
            flow_rate: 100.0,
            num_slices: Some(50),
            coeff_contraction: None,
            coeff_expansion: None,
            regime: 0,                  // Subcritical
            downstream_wsel: Some(3.0), // TW = 3.0 ft
            upstream_wsel: None,
            max_spacing: None,
            culvert_stations: Some(vec![50.0, 50.0]), // two culverts at the same station (50.0)
            culvert_shape_types: Some(vec![0, 1]),    // Circular, Box
            culvert_spans: Some(vec![6.0, 3.0]),
            culvert_rises: Some(vec![6.0, 3.0]),
            culvert_roughness_ns: Some(vec![0.013, 0.013]),
            culvert_lengths: Some(vec![100.0, 100.0]),
            culvert_entrance_loss_coeffs: Some(vec![0.5, 0.5]),
            culvert_exit_loss_coeffs: Some(vec![1.0, 1.0]),
            culvert_z_downs: Some(vec![0.0, 1.0]), // circular at bottom, box at 1.0 ft
            culvert_z_ups: Some(vec![0.0, 1.0]),
            ..Default::default()
        };

        let result = solve_steady(&inputs);

        // Verification of integrated compound culvert solver
        // Downstream section WSEL is tailwater: 3.0 ft.
        assert_eq!(result.wsel[2], 3.0);

        let q_barrels = result.culvert_q_barrels.expect("culvert_q_barrels");
        assert_eq!(q_barrels.len(), 2);

        // Total flow through all barrels should sum to 100 cfs
        let total_solved_q = q_barrels[0] + q_barrels[1];
        assert!(
            (total_solved_q - 100.0).abs() < 1e-2,
            "total flow was {}",
            total_solved_q
        );

        // Since the box culvert is placed higher (1.0 ft invert), it should carry less flow than the circular pipe which starts at 0.0.
        assert!(
            q_barrels[0] > q_barrels[1],
            "circular q ({}) should be greater than box q ({})",
            q_barrels[0],
            q_barrels[1]
        );
        assert!(q_barrels[1] > 0.0, "box culvert should carry some flow");

        // Solved upstream WSEL (result.wsel[1]) should be equal to the controlling HW calculations (to minor numeric tolerance).
        let wsel_inlets = result.culvert_wsel_inlet.expect("inlets");
        let wsel_outlets = result.culvert_wsel_outlet.expect("outlets");
        let hw0 = wsel_inlets[0].max(wsel_outlets[0]);
        let hw1 = wsel_inlets[1].max(wsel_outlets[1]);
        assert!(
            (hw0 - hw1).abs() < 0.05,
            "controlling HW WSEL mismatched: {} vs {}",
            hw0,
            hw1
        );
    }

    #[test]
    fn test_inline_weir_structure() {
        // Set up 3 identical cross-sections spaced 100 ft apart.
        // Stationing: 200, 100, 0.
        // Bed is flat at 0.0 elevation.
        let xs200 = CrossSection {
            station: 200.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs100 = CrossSection {
            station: 100.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        let inputs = SteadyInputs {
            cross_sections: vec![xs200, xs100, xs0],
            flow_rate: 50.0,
            num_slices: Some(50),
            coeff_contraction: None,
            coeff_expansion: None,
            regime: 0,                  // Subcritical
            downstream_wsel: Some(3.0), // TW = 3.0 ft (unsubmerged since crest is 4.0 ft)
            upstream_wsel: None,
            max_spacing: None,
            inline_structure_stations: Some(vec![50.0]),
            inline_structure_crest_elevs: Some(vec![4.0]),
            inline_structure_weir_lengths: Some(vec![10.0]),
            inline_structure_weir_coeffs: Some(vec![2.6]),
            inline_structure_lengths: Some(vec![10.0]),
            ..Default::default()
        };

        let result = solve_steady(&inputs);

        // Verification of integrated inline structure element
        // Downstream section WSEL is tailwater: 3.0 ft.
        assert_eq!(result.wsel[2], 3.0);

        let inlets = result.inline_structure_wsel_inlet.expect("inlets");
        let outlets = result.inline_structure_wsel_outlet.expect("outlets");
        let q_weirs = result.inline_structure_q_weirs.expect("q_weirs");

        assert_eq!(inlets.len(), 1);
        assert_eq!(outlets.len(), 1);
        assert_eq!(q_weirs.len(), 1);

        // Solved upstream WSEL should match analytical weir equation: H = (50 / (2.6 * 10))^(2/3) ~ 1.546 ft.
        // HW = 4.0 + 1.546 = 5.546 ft.
        let expected_hw = 5.546;
        assert!(
            (inlets[0] - expected_hw).abs() < 0.05,
            "expected ~{}, got {}",
            expected_hw,
            inlets[0]
        );
        assert!(
            (outlets[0] - 3.0).abs() < 0.05,
            "outlet WSEL should match TW"
        );
        assert_eq!(q_weirs[0], 50.0);
    }

    #[test]
    fn test_culvert_irregular_roadway() {
        let xs200 = CrossSection {
            station: 200.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![20.0, 0.0, 0.0, 20.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs100 = CrossSection {
            station: 100.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![20.0, 0.0, 0.0, 20.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![20.0, 0.0, 0.0, 20.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        // Case 1: Flat crest elevation at 8.0 ft
        let inputs_flat = SteadyInputs {
            cross_sections: vec![xs200.clone(), xs100.clone(), xs0.clone()],
            flow_rate: 150.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(5.0),
            culvert_stations: Some(vec![50.0]),
            culvert_shape_types: Some(vec![1]), // Box
            culvert_spans: Some(vec![2.0]),
            culvert_rises: Some(vec![2.0]),
            culvert_lengths: Some(vec![10.0]),
            culvert_crest_elevs: Some(vec![8.0]),
            culvert_weir_lengths: Some(vec![100.0]),
            culvert_weir_coeffs: Some(vec![2.6]),
            ..Default::default()
        };
        let res_flat = solve_steady(&inputs_flat);

        // Case 2: V-shaped profile with stations [0, 50, 100] and elevations [8, 6, 8]
        let inputs_profile = SteadyInputs {
            cross_sections: vec![xs200, xs100, xs0],
            flow_rate: 150.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(5.0),
            culvert_stations: Some(vec![50.0]),
            culvert_shape_types: Some(vec![1]),
            culvert_spans: Some(vec![2.0]),
            culvert_rises: Some(vec![2.0]),
            culvert_lengths: Some(vec![10.0]),
            culvert_crest_elevs: None, // Omit to rely entirely on profile
            culvert_roadway_stations: Some(vec![vec![0.0, 50.0, 100.0]]),
            culvert_roadway_elevations: Some(vec![vec![8.0, 6.0, 8.0]]),
            culvert_weir_coeffs: Some(vec![2.6]),
            ..Default::default()
        };
        let res_profile = solve_steady(&inputs_profile);

        // Under high flow (150 cfs), overtopping occurs.
        // The V-shaped profile starting at 6.0 ft provides a lower/larger discharge section,
        // so the solved headwater WSEL (at the upstream section, station 100 -> index 1)
        // must be lower than in the flat crest case (crest at 8.0 ft).
        assert!(res_profile.wsel[1] < res_flat.wsel[1]);
        assert!(res_profile.wsel[1] > 6.0); // should be above minimum overtopping crest
    }

    #[test]
    fn test_steady_culvert_chart_scale_selection() {
        let xs200 = CrossSection {
            station: 200.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![20.0, 0.0, 0.0, 20.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs100 = CrossSection {
            station: 100.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![20.0, 0.0, 0.0, 20.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![20.0, 0.0, 0.0, 20.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        // Solve with legacy inlet_type = 1 (circular concrete pipe, square edge)
        let inputs_legacy = SteadyInputs {
            cross_sections: vec![xs200.clone(), xs100.clone(), xs0.clone()],
            flow_rate: 80.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(3.0),
            culvert_stations: Some(vec![50.0]),
            culvert_shape_types: Some(vec![0]), // Circular
            culvert_spans: Some(vec![4.0]),
            culvert_rises: Some(vec![4.0]),
            culvert_lengths: Some(vec![100.0]),
            culvert_inlet_types: Some(vec![1]),
            ..Default::default()
        };
        let res_legacy = solve_steady(&inputs_legacy);

        // Solve with Chart 1 Scale 1 (circular concrete pipe, square edge)
        let inputs_direct = SteadyInputs {
            cross_sections: vec![xs200, xs100, xs0],
            flow_rate: 80.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(3.0),
            culvert_stations: Some(vec![50.0]),
            culvert_shape_types: Some(vec![0]), // Circular
            culvert_spans: Some(vec![4.0]),
            culvert_rises: Some(vec![4.0]),
            culvert_lengths: Some(vec![100.0]),
            culvert_inlet_types: Some(vec![0]), // Omit
            culvert_chart_numbers: Some(vec![1]),
            culvert_scale_numbers: Some(vec![1]),
            ..Default::default()
        };
        let res_direct = solve_steady(&inputs_direct);

        // Results should match exactly
        assert!((res_legacy.wsel[1] - res_direct.wsel[1]).abs() < 1e-3);
    }

    #[test]
    fn test_inline_weir_irregular_roadway() {
        let xs200 = CrossSection {
            station: 200.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![15.0, 0.0, 0.0, 15.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs100 = CrossSection {
            station: 100.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![15.0, 0.0, 0.0, 15.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![15.0, 0.0, 0.0, 15.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        // Flat crest elevation at 8.0 ft
        let inputs_flat = SteadyInputs {
            cross_sections: vec![xs200.clone(), xs100.clone(), xs0.clone()],
            flow_rate: 60.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(3.0),
            inline_structure_stations: Some(vec![50.0]),
            inline_structure_crest_elevs: Some(vec![8.0]),
            inline_structure_weir_lengths: Some(vec![10.0]),
            inline_structure_lengths: Some(vec![10.0]),
            ..Default::default()
        };
        let res_flat = solve_steady(&inputs_flat);

        // V-shaped profile with stations [0, 50, 100] and elevations [8, 5, 8]
        let inputs_profile = SteadyInputs {
            cross_sections: vec![xs200, xs100, xs0],
            flow_rate: 60.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(3.0),
            inline_structure_stations: Some(vec![50.0]),
            inline_structure_crest_elevs: None, // Rely entirely on profile
            inline_structure_roadway_stations: Some(vec![vec![0.0, 50.0, 100.0]]),
            inline_structure_roadway_elevations: Some(vec![vec![8.0, 5.0, 8.0]]),
            inline_structure_lengths: Some(vec![10.0]),
            ..Default::default()
        };
        let res_profile = solve_steady(&inputs_profile);

        // The irregular profile has lower crest sections than the flat crest at 8.0 ft.
        // Therefore, solved HW WSEL (upstream of inline structure, station 100 -> index 1)
        // should be lower than in the flat crest case.
        assert!(res_profile.wsel[1] < res_flat.wsel[1]);
        assert!(res_profile.wsel[1] > 5.0); // should be above minimum profile elevation
    }

    #[test]
    fn test_supercritical_compound_culverts_unit() {
        let xs200 = CrossSection {
            station: 200.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs100 = CrossSection {
            station: 100.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        let inputs = SteadyInputs {
            cross_sections: vec![xs200, xs100, xs0],
            flow_rate: 100.0,
            num_slices: Some(50),
            regime: 1, // Supercritical
            upstream_wsel: Some(5.0),
            culvert_stations: Some(vec![50.0, 50.0]),
            culvert_shape_types: Some(vec![0, 1]),
            culvert_spans: Some(vec![6.0, 3.0]),
            culvert_rises: Some(vec![6.0, 3.0]),
            culvert_roughness_ns: Some(vec![0.013, 0.013]),
            culvert_lengths: Some(vec![100.0, 100.0]),
            culvert_entrance_loss_coeffs: Some(vec![0.5, 0.5]),
            culvert_exit_loss_coeffs: Some(vec![1.0, 1.0]),
            culvert_z_downs: Some(vec![0.0, 1.0]),
            culvert_z_ups: Some(vec![0.0, 1.0]),
            ..Default::default()
        };

        let result = solve_steady(&inputs);
        assert!(result.wsel.iter().all(|&w| w > 0.0));
    }

    #[test]
    fn test_supercritical_inline_weir_unit() {
        let xs200 = CrossSection {
            station: 200.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs100 = CrossSection {
            station: 100.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![-50.0, -50.0, 50.0, 50.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![-50.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        // 1. Without profile
        let inputs = SteadyInputs {
            cross_sections: vec![xs200.clone(), xs100.clone(), xs0.clone()],
            flow_rate: 50.0,
            num_slices: Some(50),
            regime: 1, // Supercritical
            upstream_wsel: Some(5.0),
            inline_structure_stations: Some(vec![50.0]),
            inline_structure_crest_elevs: Some(vec![4.0]),
            inline_structure_weir_lengths: Some(vec![10.0]),
            inline_structure_weir_coeffs: Some(vec![2.6]),
            inline_structure_lengths: Some(vec![10.0]),
            ..Default::default()
        };
        let result = solve_steady(&inputs);
        assert!(result.wsel.iter().all(|&w| w > 0.0));

        // 2. With profile
        let inputs_profile = SteadyInputs {
            cross_sections: vec![xs200, xs100, xs0],
            flow_rate: 50.0,
            num_slices: Some(50),
            regime: 1, // Supercritical
            upstream_wsel: Some(5.0),
            inline_structure_stations: Some(vec![50.0]),
            inline_structure_roadway_stations: Some(vec![vec![0.0, 50.0, 100.0]]),
            inline_structure_roadway_elevations: Some(vec![vec![4.0, 3.0, 4.0]]),
            inline_structure_lengths: Some(vec![10.0]),
            ..Default::default()
        };
        let result_profile = solve_steady(&inputs_profile);
        assert!(result_profile.wsel.iter().all(|&w| w > 0.0));
    }

    #[test]
    fn test_steady_metric_inline_weir_unit() {
        let xs200 = CrossSection {
            station: 200.0,
            x: vec![-15.0, -15.0, 15.0, 15.0],
            y: vec![3.0, 0.0, 0.0, 3.0],
            n_stations: vec![-15.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs100 = CrossSection {
            station: 100.0,
            x: vec![-15.0, -15.0, 15.0, 15.0],
            y: vec![3.0, 0.0, 0.0, 3.0],
            n_stations: vec![-15.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![-15.0, -15.0, 15.0, 15.0],
            y: vec![3.0, 0.0, 0.0, 3.0],
            n_stations: vec![-15.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        // Subcritical with profile
        let inputs = SteadyInputs {
            cross_sections: vec![xs200, xs100, xs0],
            flow_rate: 1.5, // cms
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(0.9), // m
            inline_structure_stations: Some(vec![50.0]),
            inline_structure_roadway_stations: Some(vec![vec![0.0, 15.0, 30.0]]),
            inline_structure_roadway_elevations: Some(vec![vec![1.2, 0.9, 1.2]]),
            inline_structure_lengths: Some(vec![3.0]), // m
            ..Default::default()
        };
        let result = solve_steady(&inputs);
        assert!(result.wsel.iter().all(|&w| w > 0.0));
    }

    #[test]
    fn test_steady_metric_compound_culverts_unit() {
        let xs200 = CrossSection {
            station: 200.0,
            x: vec![-15.0, -15.0, 15.0, 15.0],
            y: vec![3.0, 0.0, 0.0, 3.0],
            n_stations: vec![-15.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs100 = CrossSection {
            station: 100.0,
            x: vec![-15.0, -15.0, 15.0, 15.0],
            y: vec![3.0, 0.0, 0.0, 3.0],
            n_stations: vec![-15.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![-15.0, -15.0, 15.0, 15.0],
            y: vec![3.0, 0.0, 0.0, 3.0],
            n_stations: vec![-15.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        let inputs = SteadyInputs {
            cross_sections: vec![xs200, xs100, xs0],
            flow_rate: 3.0, // cms
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(1.0), // m
            culvert_stations: Some(vec![50.0, 50.0]),
            culvert_shape_types: Some(vec![0, 1]),
            culvert_spans: Some(vec![1.8, 0.9]), // m
            culvert_rises: Some(vec![1.8, 0.9]), // m
            culvert_roughness_ns: Some(vec![0.013, 0.013]),
            culvert_lengths: Some(vec![30.0, 30.0]),
            culvert_entrance_loss_coeffs: Some(vec![0.5, 0.5]),
            culvert_exit_loss_coeffs: Some(vec![1.0, 1.0]),
            culvert_z_downs: Some(vec![0.0, 0.3]),
            culvert_z_ups: Some(vec![0.0, 0.3]),
            ..Default::default()
        };

        let result = solve_steady(&inputs);
        assert!(result.wsel.iter().all(|&w| w > 0.0));
    }

    #[test]
    fn test_steady_compound_culvert_flow_distribution() {
        let xs200 = CrossSection {
            station: 200.0,
            x: vec![-15.0, -15.0, 15.0, 15.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![-15.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs100 = CrossSection {
            station: 100.0,
            x: vec![-15.0, -15.0, 15.0, 15.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![-15.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs0 = CrossSection {
            station: 0.0,
            x: vec![-15.0, -15.0, 15.0, 15.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![-15.0],
            n_values: vec![0.02],
            unit_system: UnitSystem::USCustomary,
            is_overbank: None,
            coeff_contraction: None,
            coeff_expansion: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };

        // Flow rate = 300 cfs. Tailwater WSEL = 4.0.
        // Station 50.0 compound culvert with 2 groups: Group 1 (Circular) and Group 2 (Box)
        let inputs = SteadyInputs {
            cross_sections: vec![xs200, xs100, xs0],
            flow_rate: 300.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(4.0),
            culvert_stations: Some(vec![50.0, 50.0]),
            culvert_shape_types: Some(vec![0, 1]), // Circular and Box
            culvert_spans: Some(vec![6.0, 8.0]),
            culvert_rises: Some(vec![6.0, 4.0]),
            culvert_roughness_ns: Some(vec![0.013, 0.013]),
            culvert_lengths: Some(vec![50.0, 50.0]),
            culvert_entrance_loss_coeffs: Some(vec![0.5, 0.5]),
            culvert_exit_loss_coeffs: Some(vec![1.0, 1.0]),
            culvert_z_downs: Some(vec![0.0, 0.5]),
            culvert_z_ups: Some(vec![0.0, 0.5]),
            culvert_barrels: Some(vec![1, 1]),
            ..Default::default()
        };

        let result = solve_steady(&inputs);

        // Retrieve culvert results from steady results vectors
        let q_barrels = result.culvert_q_barrels.expect("barrel flows");
        let q_weirs = result.culvert_q_weirs.expect("weir flows");

        assert_eq!(q_barrels.len(), 2, "Expected 2 culvert results");

        // Assert positive flow through both groups (Circular and Box)
        assert!(
            q_barrels[0] > 0.0,
            "Circular group flow should be positive, got {}",
            q_barrels[0]
        );
        assert!(
            q_barrels[1] > 0.0,
            "Box group flow should be positive, got {}",
            q_barrels[1]
        );

        // Weir flow should be 0 because we didn't specify crest_elev / overtopping
        assert_eq!(q_weirs[0], 0.0);
        assert_eq!(q_weirs[1], 0.0);

        // Sum of barrel flows should equal the total flow rate (300 cfs)
        let total_flow_resolved = q_barrels[0] + q_barrels[1];
        assert!(
            (total_flow_resolved - 300.0).abs() < 1.0,
            "Total resolved flow {} should be close to 300 cfs",
            total_flow_resolved
        );
    }

    #[test]
    fn test_steady_project_11_at_197_cfs() {
        let json_str = r#"{
  "cross_sections": [
    {
      "station": 4640.711275566626,
      "x": [-50, 0, 12, 22, 34, 45],
      "y": [29, 26, 20, 20, 26, 28],
      "n_stations": [-50, 0, 12, 22, 34, 45],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "lat": 40.74843688259421,
      "lng": -111.85337541160386,
      "base_y": [29, 26, 20, 20, 26, 28],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "river_station": 1000,
      "ds_reach_lob": 2117.8696729550096,
      "ds_reach_channel": 2317.625579812039,
      "ds_reach_rob": 2377.6756885014592
    },
    {
      "station": 2111.795030581081,
      "x": [-100, 0, 12, 22, 34, 100],
      "y": [24, 20.9, 14.9, 14.9, 20.9, 24],
      "n_stations": [-100, 0, 12, 22, 34, 100],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "lat": 40.74843688259421,
      "lng": -111.85337541160386,
      "base_y": [24, 20.9, 14.9, 14.9, 20.9, 24],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "river_station": 450,
      "ds_reach_lob": 468.6797655425455,
      "ds_reach_channel": 460.2942531964445,
      "ds_reach_rob": 444.9466172949577
    },
    {
      "station": 1651.5007773846362,
      "x": [-100, 0, 12, 22, 34, 100],
      "y": [23, 19.6, 13.6, 13.6, 19.6, 23],
      "n_stations": [-100, 0, 12, 22, 34, 100],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "lat": 40.747310647782626,
      "lng": -111.85412623481159,
      "base_y": [23, 19.6, 13.6, 13.6, 19.6, 23],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "river_station": 350,
      "ds_reach_lob": 230.14777170848987,
      "ds_reach_channel": 230.14772073207251,
      "ds_reach_rob": 230.14762727103772
    },
    {
      "station": 1421.3530566525637,
      "x": [-100, 0, 12, 22, 34, 100],
      "y": [22, 18.6, 12.6, 12.6, 18.6, 22],
      "n_stations": [-100, 0, 12, 22, 34, 100],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "lat": 40.74674753037684,
      "lng": -111.85450164641544,
      "base_y": [22, 18.6, 12.6, 12.6, 18.6, 22],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "river_station": 300,
      "ds_reach_lob": 230.1481678018664,
      "ds_reach_channel": 230.14811682315806,
      "ds_reach_rob": 230.14802336293994
    },
    {
      "station": 1191.2049398294057,
      "x": [-100, 0, 12, 22, 34, 100],
      "y": [22, 18.5, 12.5, 12.5, 18.5, 22],
      "n_stations": [-100, 0, 12, 22, 34, 100],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "base_y": [22, 18.5, 12.5, 12.5, 18.5, 22],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "lat": 40.74618441297104,
      "lng": -111.85487705801931,
      "river_station": 250,
      "ds_reach_lob": 217.86967295500986,
      "ds_reach_channel": 224.87335208893262,
      "ds_reach_rob": 237.76756885014592
    },
    {
      "station": 966.331587740473,
      "x": [-100, 0, 12, 22, 34, 100],
      "y": [22, 18.5, 12.5, 12.5, 18.5, 22],
      "n_stations": [-100, 0, 12, 22, 34, 100],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "base_y": [22, 18.5, 12.5, 12.5, 18.5, 22],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "river_station": 200,
      "ds_reach_lob": 93.19915768199552,
      "ds_reach_channel": 96.63305810005232,
      "ds_reach_rob": 102.93003553449851
    },
    {
      "station": 869.6985296404207,
      "x": [-100, 0, 12, 22, 34, 100],
      "y": [22, 18.5, 12.5, 12.5, 18.5, 22],
      "n_stations": [-100, 0, 12, 22, 34, 100],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "base_y": [22, 18.5, 12.5, 12.5, 18.5, 22],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "river_station": 180,
      "ds_reach_lob": 144.949611581508,
      "ds_reach_channel": 144.94962909886823,
      "ds_reach_rob": 144.94966121267393
    },
    {
      "station": 724.7489005415524,
      "x": [-100, 0, 12, 22, 34, 100],
      "y": [22, 18.5, 12.5, 12.5, 18.5, 22],
      "n_stations": [-100, 0, 12, 22, 34, 100],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "base_y": [22, 18.5, 12.5, 12.5, 18.5, 22],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "river_station": 150,
      "ds_reach_lob": 241.58279783498213,
      "ds_reach_channel": 241.58282702459735,
      "ds_reach_rob": 241.58288053938736
    },
    {
      "station": 483.16607351695507,
      "x": [-100, 0, 12, 22, 34, 100],
      "y": [22, 18, 12, 12, 18, 22],
      "n_stations": [-100, 0, 12, 22, 34, 100],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "base_y": [22, 18, 12, 12, 18, 22],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "river_station": 100,
      "ds_reach_lob": 483.16601513602075,
      "ds_reach_channel": 483.16607351695507,
      "ds_reach_rob": 483.16618055140054
    },
    {
      "station": 0,
      "x": [-100, 0, 12, 22, 34, 100],
      "y": [18, 16, 10, 10, 16, 18],
      "n_stations": [-100, 0, 12, 22, 34, 100],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "base_y": [18, 16, 10, 10, 16, 18],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "lat": 40.743,
      "lng": -111.854,
      "river_station": 0
    }
  ],
  "flow_rate": 197.0,
  "num_slices": 100,
  "regime": 2,
  "downstream_wsel": 12,
  "coeff_contraction": 0.1,
  "coeff_expansion": 0.3,
  "max_spacing": 100,
  "downstream_bc_type": 2,
  "downstream_bc_slope": 0.002,
  "downstream_bc_rating_q": [],
  "downstream_bc_rating_wsel": [],
  "upstream_bc_type": 2,
  "upstream_bc_slope": 0.01,
  "upstream_bc_rating_q": [],
  "upstream_bc_rating_wsel": [],
  "upstream_wsel": 24,
  "culvert_stations": [
    2317.625579812039,
    1191.2049398294057
  ],
  "culvert_shape_types": [1, 1],
  "culvert_spans": [10, 8],
  "culvert_rises": [6, 6],
  "culvert_roughness_ns": [0.012, 0.012],
  "culvert_lengths": [
    411.66109846191694,
    455.02146891209077
  ],
  "culvert_entrance_loss_coeffs": [0.5, 0.5],
  "culvert_exit_loss_coeffs": [1, 1],
  "culvert_roughness_n_bottoms": [0.012, 0.012],
  "culvert_depth_bottom_ns": [0, 0],
  "culvert_depth_blockeds": [0, 0],
  "culvert_inlet_types": [0, 0],
  "culvert_chart_numbers": [0, 0],
  "culvert_scale_numbers": [0, 0],
  "culvert_barrels": [1, 1],
  "culvert_skew_angles": [59, 59],
  "culvert_active_barrels": [1, 1],
  "culvert_approach_reach_stations": [
    2523.456129042998,
    1421.3530566525637
  ],
  "culvert_departure_reach_stations": [
    2111.795030581081,
    966.331587740473
  ],
  "bridge_stations": [724.7489005415524],
  "bridge_low_chords": [18],
  "bridge_high_chords": [22],
  "bridge_pier_widths": [1.5],
  "bridge_num_piers": [3],
  "bridge_pier_shapes": [1],
  "bridge_weir_coeffs": [2.6],
  "bridge_orifice_coeffs": [0.5],
  "bridge_deck_stations": [[100, 134]],
  "bridge_deck_low_elevations": [[18, 18]],
  "bridge_deck_high_elevations": [[22, 22]]
}"#;
        let inputs: SteadyInputs = serde_json::from_str(json_str).unwrap();
        let result = solve_steady(&inputs);
        for (i, &w) in result.wsel.iter().enumerate() {
            let s = inputs.cross_sections[i].station;
            println!("  Index: {}, Station: {:.3} ft, WSEL: {:.3} ft", i, s, w);
        }
    }

    #[test]
    fn test_steady_project_11_panic() {
        let json_str = r#"{
  "cross_sections": [
    {
      "station": 4640.711275566626,
      "x": [-50, 0, 12, 22, 34, 45],
      "y": [29, 26, 20, 20, 26, 28],
      "n_stations": [-50, 0, 12, 22, 34, 45],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "base_y": [29, 26, 20, 20, 26, 28],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "lat": 40.755,
      "lng": -111.854,
      "river_station": 1000,
      "ds_reach_lob": 1187.123784108748,
      "ds_reach_channel": 1186.7301360847084,
      "ds_reach_rob": 1187.1234534731939
    },
    {
      "station": 3453.981139481917,
      "x": [-100, 0, 12, 18, 22, 34, 45],
      "y": [26, 23.5, 17.5, 17, 17.5, 23, 25],
      "n_stations": [-100, 0, 12, 18, 22, 34, 45],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "base_y": [26, 23.5, 17.5, 17, 17.5, 23, 25],
      "is_overbank": [true, false, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "lat": 40.751815587028965,
      "lng": -111.85487705801931,
      "river_station": 750,
      "ds_reach_lob": 676.8983775867509,
      "ds_reach_channel": 690.4348442045659,
      "ds_reach_rob": 703.9008576556015
    },
    {
      "station": 2763.546295277351,
      "x": [-50, 0, 12, 22, 34, 50],
      "y": [25, 21.7, 15.7, 15.7, 21.7, 23],
      "n_stations": [-50, 0, 12, 22, 34, 50],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "lat": 40.75012623481159,
      "lng": -111.85375082320772,
      "base_y": [25, 21.7, 15.7, 15.7, 21.7, 23],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "river_station": 600,
      "ds_reach_lob": 242.56894062816195,
      "ds_reach_channel": 240.0901662343531,
      "ds_reach_rob": 235.54598908140431
    },
    {
      "station": 2523.456129042998,
      "x": [-100, 0, 12, 22, 34, 100],
      "y": [25, 21.1, 15.1, 15.1, 21.1, 25],
      "n_stations": [-100, 0, 12, 22, 34, 100],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "lat": 40.749563297494774,
      "lng": -111.85330081200009,
      "base_y": [25, 21.1, 15.1, 15.1, 21.1, 25],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "river_station": 550,
      "ds_reach_lob": 414.09407503199776,
      "ds_reach_channel": 411.447417961388,
      "ds_reach_rob": 406.5999223898587
    },
    {
      "station": 2111.795030581081,
      "x": [-100, 0, 12, 22, 34, 100],
      "y": [24, 20.9, 14.9, 14.9, 20.9, 24],
      "n_stations": [-100, 0, 12, 22, 34, 100],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "lat": 40.74843688259421,
      "lng": -111.85337541160386,
      "base_y": [24, 20.9, 14.9, 14.9, 20.9, 24],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "river_station": 450,
      "ds_reach_lob": 468.6797655425455,
      "ds_reach_channel": 460.2942531964445,
      "ds_reach_rob": 444.9466172949577
    },
    {
      "station": 1651.5007773846362,
      "x": [-100, 0, 12, 22, 34, 100],
      "y": [23, 19.6, 13.6, 13.6, 19.6, 23],
      "n_stations": [-100, 0, 12, 22, 34, 100],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "lat": 40.747310647782626,
      "lng": -111.85412623481159,
      "base_y": [23, 19.6, 13.6, 13.6, 19.6, 23],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "river_station": 350,
      "ds_reach_lob": 230.14777170848987,
      "ds_reach_channel": 230.14772073207251,
      "ds_reach_rob": 230.14762727103772
    },
    {
      "station": 1421.3530566525637,
      "x": [-100, 0, 12, 22, 34, 100],
      "y": [22, 18.6, 12.6, 12.6, 18.6, 22],
      "n_stations": [-100, 0, 12, 22, 34, 100],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "lat": 40.74674753037684,
      "lng": -111.85450164641544,
      "base_y": [22, 18.6, 12.6, 12.6, 18.6, 22],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "river_station": 300,
      "ds_reach_lob": 230.1481678018664,
      "ds_reach_channel": 230.14811682315806,
      "ds_reach_rob": 230.14802336293994
    },
    {
      "station": 1191.2049398294057,
      "x": [-100, 0, 12, 22, 34, 100],
      "y": [22, 18.5, 12.5, 12.5, 18.5, 22],
      "n_stations": [-100, 0, 12, 22, 34, 100],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "base_y": [22, 18.5, 12.5, 12.5, 18.5, 22],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "lat": 40.74618441297104,
      "lng": -111.85487705801931,
      "river_station": 250,
      "ds_reach_lob": 217.86967295500986,
      "ds_reach_channel": 224.87335208893262,
      "ds_reach_rob": 237.76756885014592
    },
    {
      "station": 966.331587740473,
      "x": [-100, 0, 12, 22, 34, 100],
      "y": [22, 18.5, 12.5, 12.5, 18.5, 22],
      "n_stations": [-100, 0, 12, 22, 34, 100],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "base_y": [22, 18.5, 12.5, 12.5, 18.5, 22],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "river_station": 200,
      "ds_reach_lob": 93.19915768199552,
      "ds_reach_channel": 96.63305810005232,
      "ds_reach_rob": 102.93003553449851
    },
    {
      "station": 869.6985296404207,
      "x": [-100, 0, 12, 22, 34, 100],
      "y": [22, 18.5, 12.5, 12.5, 18.5, 22],
      "n_stations": [-100, 0, 12, 22, 34, 100],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "base_y": [22, 18.5, 12.5, 12.5, 18.5, 22],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "river_station": 180,
      "ds_reach_lob": 144.949611581508,
      "ds_reach_channel": 144.94962909886823,
      "ds_reach_rob": 144.94966121267393
    },
    {
      "station": 724.7489005415524,
      "x": [-100, 0, 12, 22, 34, 100],
      "y": [22, 18.5, 12.5, 12.5, 18.5, 22],
      "n_stations": [-100, 0, 12, 22, 34, 100],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "base_y": [22, 18.5, 12.5, 12.5, 18.5, 22],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "river_station": 150,
      "ds_reach_lob": 241.58279783498213,
      "ds_reach_channel": 241.58282702459735,
      "ds_reach_rob": 241.58288053938736
    },
    {
      "station": 483.16607351695507,
      "x": [-100, 0, 12, 22, 34, 100],
      "y": [22, 18, 12, 12, 18, 22],
      "n_stations": [-100, 0, 12, 22, 34, 100],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "base_y": [22, 18, 12, 12, 18, 22],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "river_station": 100,
      "ds_reach_lob": 483.16601513602075,
      "ds_reach_channel": 483.16607351695507,
      "ds_reach_rob": 483.16618055140054
    },
    {
      "station": 0,
      "x": [-100, 0, 12, 22, 34, 100],
      "y": [18, 16, 10, 10, 16, 18],
      "n_stations": [-100, 0, 12, 22, 34, 100],
      "n_values": [0.025, 0.025, 0.025, 0.025, 0.025, 0.025],
      "unit_system": "USCustomary",
      "base_y": [18, 16, 10, 10, 16, 18],
      "is_overbank": [true, false, false, false, false, true],
      "channel_n": 0.025,
      "left_overbank_n": 0.025,
      "right_overbank_n": 0.025,
      "overbank_n": 0.025,
      "lat": 40.743,
      "lng": -111.854,
      "river_station": 0
    }
  ],
  "flow_rate": 338.5,
  "num_slices": 100,
  "regime": 2,
  "downstream_wsel": 12,
  "coeff_contraction": 0.1,
  "coeff_expansion": 0.3,
  "max_spacing": 100,
  "downstream_bc_type": 2,
  "downstream_bc_slope": 0.002,
  "downstream_bc_rating_q": [],
  "downstream_bc_rating_wsel": [],
  "upstream_bc_type": 2,
  "upstream_bc_slope": 0.01,
  "upstream_bc_rating_q": [],
  "upstream_bc_rating_wsel": [],
  "upstream_wsel": 24,
  "culvert_stations": [
    2317.625579812039,
    1191.2049398294057
  ],
  "culvert_shape_types": [1, 1],
  "culvert_spans": [10, 8],
  "culvert_rises": [6, 6],
  "culvert_roughness_ns": [0.012, 0.012],
  "culvert_lengths": [
    411.66109846191694,
    455.02146891209077
  ],
  "culvert_entrance_loss_coeffs": [0.5, 0.5],
  "culvert_exit_loss_coeffs": [1, 1],
  "culvert_roughness_n_bottoms": [0.012, 0.012],
  "culvert_depth_bottom_ns": [0, 0],
  "culvert_depth_blockeds": [0, 0],
  "culvert_inlet_types": [0, 0],
  "culvert_chart_numbers": [0, 0],
  "culvert_scale_numbers": [0, 0],
  "culvert_barrels": [1, 1],
  "culvert_skew_angles": [59, 59],
  "culvert_active_barrels": [1, 1],
  "culvert_approach_reach_stations": [
    2523.456129042998,
    1421.3530566525637
  ],
  "culvert_departure_reach_stations": [
    2111.795030581081,
    966.331587740473
  ],
  "bridge_stations": [724.7489005415524],
  "bridge_low_chords": [18],
  "bridge_high_chords": [22],
  "bridge_pier_widths": [1.5],
  "bridge_num_piers": [3],
  "bridge_pier_shapes": [1],
  "bridge_weir_coeffs": [2.6],
  "bridge_orifice_coeffs": [0.5],
  "bridge_deck_stations": [[100, 134]],
  "bridge_deck_low_elevations": [[18, 18]],
  "bridge_deck_high_elevations": [[22, 22]]
}"#;
        let inputs: SteadyInputs = serde_json::from_str(json_str).unwrap();
        let _result = solve_steady(&inputs);
    }

    #[test]
    fn solve_step_table_jump_trap_uses_hecras_minimum_error_case2() {
        // Compound cross section with a wide flat right-overbank ridge at y = 3.0 m separating an
        // inner pocket from a deeper outer pocket. Crossing y = 3.0 m merges the two ROB subareas
        // and adds dry ridge wetted perimeter at zero depth, causing K to drop and hv (hence EG)
        // to jump upward so the energy residual jumps from negative to positive with no root.
        let make_xs = |station: f64| CrossSection {
            station,
            x: vec![0.0, 0.0, 10.0, 10.0, 14.0, 44.0, 44.0, 50.0, 50.0],
            y: vec![6.0, 0.0, 0.0, 1.5, 3.0, 3.0, 2.2, 2.2, 6.0],
            n_stations: vec![0.0, 10.0],
            n_values: vec![0.03, 0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![false, false, false, false, true, true, true, true, true]),
            coeff_contraction: Some(0.1),
            coeff_expansion: Some(0.3),
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs_ds = make_xs(0.0);
        let xs_us = make_xs(50.0);
        let table_ds = xs_ds.generate_lookup_table(100);
        let table_us = xs_us.generate_lookup_table(100);

        let q = 80.0;
        let reach = StepReach {
            length_channel: 50.0,
            length_left: 50.0,
            length_right: 50.0,
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
        };
        let yc2 = solve_critical_depth(&xs_us, &table_us, q);
        let (z_lo, z_hi) = table_us
            .jump_interval_at(3.0 + 0.5 * crate::geometry::processor::JUMP_WIDTH)
            .expect("flat ridge at y = 3.0 m must produce a table jump interval");

        // Evaluate the exact pre-jump and post-jump properties at y = 3.0 m to pick a downstream
        // stage y1 that places the energy balance cleanly inside the unsolvable jump gap.
        let r_lo_row = table_us.interpolate(z_lo);
        let r_hi_row = table_us.interpolate(z_hi);
        let hv = |row: &GeometryRow| row.alpha * q * q / (2.0 * G_METRIC * row.area * row.area);
        let eg_lo = z_lo + hv(&r_lo_row);
        let eg_hi = z_hi + hv(&r_hi_row);
        assert!(eg_hi - eg_lo > 0.02, "expected upward EG jump across ridge: {eg_lo} -> {eg_hi}");

        // Choose y1 so residual(z_lo) ≈ -0.02 m (within HEC_MAX_ERROR_TOL = 0.09144 m) and
        // residual(z_hi) > 0, with |residual(z_lo)| < |residual(z_hi)|.
        let target_eg_req = eg_lo + 0.35 * (eg_hi - eg_lo);
        let mut y1 = 2.5;
        for _ in 0..40 {
            let row1 = table_ds.interpolate(y1);
            let sf = reach
                .friction
                .slope(q, row1.conveyance, q, r_lo_row.conveyance, true)
                .unwrap();
            let hf = 50.0 * sf;
            let hv1 = hv(&row1);
            let ho = 0.1 * (hv(&r_lo_row) - hv1).abs();
            let eg_req = y1 + hv1 + hf + ho;
            y1 += 0.5 * (target_eg_req - eg_req);
        }

        let outcome = solve_step_varying_flow_outcome(
            &table_ds,
            Some(&xs_ds),
            None,
            y1,
            &table_us,
            Some(&xs_us),
            None,
            0.0,
            yc2,
            q,
            q,
            &reach,
            true,
            false,
            false,
        )
        .expect("Case 2 fallback must return a finite WSEL");

        assert_eq!(outcome.case, StandardStepCase::MinimumError);
        // Must NOT stay trapped on the blended ridge `[z_lo, z_hi]`: WS_computed = z_lo - r_lo > z_hi.
        assert!(
            outcome.wsel > z_hi + 0.005,
            "expected WS_computed above jump ramp ({z_hi}), got {}",
            outcome.wsel
        );
        assert!(outcome.wsel >= yc2);

        // Full steady run must emit the Case 2 minimum-error warning naming station 50.00.
        let result = solve_steady(&SteadyInputs {
            cross_sections: vec![xs_us, xs_ds],
            flow_rate: q,
            num_slices: Some(100),
            regime: 0,
            downstream_wsel: Some(y1),
            ..Default::default()
        });
        assert!(
            result.warnings.iter().any(|w| w.contains("minimum-error water surface") && w.contains("50.00")),
            "expected Case 2 warning naming station 50.00, got {:?}",
            result.warnings
        );
    }

    #[test]
    fn solve_step_unsolvable_jump_exceeding_max_error_tol_defaults_to_critical_case3() {
        // Deep compound section with a flat right-overbank ridge at y = 15.0 m separating two deep
        // ROB pockets. Crossing y = 15.0 m jumps EG upward by more than 2 * HEC_MAX_ERROR_TOL with
        // no balanced root on either side; at y1 = 16.6 m both sides of the jump exceed 0.3 ft
        // (0.09144 m) -> HEC-RAS Std Stp Case 3 defaults to critical depth and warns.
        let xs_ds = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 100.0, 100.0],
            y: vec![25.0, 0.0, 0.0, 25.0],
            n_stations: vec![0.0],
            n_values: vec![0.025],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            coeff_contraction: Some(0.1),
            coeff_expansion: Some(0.3),
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let xs_us = CrossSection {
            station: 1.0,
            x: vec![0.0, 0.0, 20.0, 20.0, 40.0, 40.0, 240.0, 240.0, 270.0, 270.0],
            y: vec![25.0, 0.0, 0.0, 1.0, 1.0, 15.0, 15.0, 3.0, 3.0, 25.0],
            n_stations: vec![0.0, 20.0],
            n_values: vec![0.020, 0.030],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![
                false, false, false, true, true, true, true, true, true, true,
            ]),
            coeff_contraction: Some(0.1),
            coeff_expansion: Some(0.3),
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let table_ds = xs_ds.generate_lookup_table(100);
        let table_us = xs_us.generate_lookup_table(100);

        let q = 6000.0;
        let y1 = 16.6;
        let reach = StepReach {
            length_channel: 1.0,
            length_left: 1.0,
            length_right: 1.0,
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
        };
        let yc2 = solve_critical_depth(&xs_us, &table_us, q);
        let outcome = solve_step_varying_flow_outcome(
            &table_ds,
            Some(&xs_ds),
            None,
            y1,
            &table_us,
            Some(&xs_us),
            None,
            0.0,
            yc2,
            q,
            q,
            &reach,
            true,
            false,
            false,
        )
        .expect("Case 3 fallback must return critical depth");

        assert_eq!(outcome.case, StandardStepCase::CriticalDepth);
        assert!((outcome.wsel - yc2).abs() < 1e-9);

        let result = solve_steady(&SteadyInputs {
            cross_sections: vec![xs_us, xs_ds],
            flow_rate: q,
            num_slices: Some(100),
            regime: 0,
            downstream_wsel: Some(y1),
            ..Default::default()
        });
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.contains("defaulted to critical depth at station 1.00")),
            "expected Case 3 critical-depth warning naming station 1.00, got {:?}",
            result.warnings
        );
    }

    #[test]
    fn solve_step_minimum_error_below_critical_defaults_to_critical_case3() {
        // Steep rectangular step where EG(yc) exceeds EG_ds + hf + ho by ~0.04 m (< HEC_MAX_ERROR_TOL):
        // the minimum-error trial is at y ≈ yc with WS_computed = y - r < yc (wrong side of critical),
        // so HEC-RAS Std Stp Case 3 must default to critical depth instead of returning below critical.
        let xs_ds = metric_rect_channel(0.0, 0.0);
        let xs_us = metric_rect_channel(10.0, 0.5);
        let table_ds = xs_ds.generate_lookup_table(100);
        let table_us = xs_us.generate_lookup_table(100);
        let q = 30.0;
        let yc2 = solve_critical_depth(&xs_us, &table_us, q);
        let ws_crit = 0.5 + yc2;
        let row_crit = table_us.interpolate(ws_crit);
        let eg_crit = ws_crit + row_crit.alpha * q * q / (2.0 * G_METRIC * row_crit.area * row_crit.area);

        // Pick downstream y1 so EG_ds + hf + ho is ~0.04 m below eg_crit (within 0.09144 m tolerance).
        let reach = StepReach {
            length_channel: 10.0,
            length_left: 10.0,
            length_right: 10.0,
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
        };
        let mut y1 = 1.8;
        for _ in 0..40 {
            let row1 = table_ds.interpolate(y1);
            let hv1 = row1.alpha * q * q / (2.0 * G_METRIC * row1.area * row1.area);
            let hv2 = row_crit.alpha * q * q / (2.0 * G_METRIC * row_crit.area * row_crit.area);
            let sf = reach
                .friction
                .slope(q, row1.conveyance, q, row_crit.conveyance, true)
                .unwrap();
            let eg_req = y1 + hv1 + 10.0 * sf + 0.3 * (hv2 - hv1).abs();
            y1 += 0.5 * ((eg_crit - 0.04) - eg_req);
        }

        let outcome = solve_step_varying_flow_outcome(
            &table_ds,
            Some(&xs_ds),
            None,
            y1,
            &table_us,
            Some(&xs_us),
            None,
            0.5,
            yc2,
            q,
            q,
            &reach,
            true,
            false,
            false,
        )
        .expect("steep subcritical step must default to critical depth");

        assert_eq!(outcome.case, StandardStepCase::CriticalDepth);
        assert!((outcome.wsel - ws_crit).abs() < 1e-9);
    }

    /// Build a rectangular channel cross section of width `width`, wall height `height`, Manning `n`,
    /// bed elevation `bed`, at reach `station`, in `unit_system`.
    fn rect_xs(
        station: f64,
        bed: f64,
        width: f64,
        height: f64,
        n: f64,
        unit_system: UnitSystem,
    ) -> CrossSection {
        CrossSection {
            station,
            x: vec![0.0, 0.0, width, width],
            y: vec![bed + height, bed, bed, bed + height],
            n_stations: vec![0.0],
            n_values: vec![n],
            unit_system,
            is_overbank: None,
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
            coeff_contraction: Some(0.0),
            coeff_expansion: Some(0.0),
        }
    }

    /// Belanger conjugate depth y2* for a rectangular channel with unit discharge q = Q / b.
    fn belanger_conjugate(y1: f64, q_unit: f64, g: f64) -> f64 {
        let fr1_sq = (q_unit * q_unit) / (g * y1.powi(3));
        0.5 * y1 * ((1.0 + 8.0 * fr1_sq).sqrt() - 1.0)
    }

    /// Steep-to-mild rectangular channel geometry: stations 500 -> 300 m at slope 0.025,
    /// then 300 -> 0 m at slope 0.0005, spacing 20 m (26 sections), b = 10 m, n = 0.015.
    fn steep_to_mild_rect_profile(unit_system: UnitSystem) -> (Vec<CrossSection>, Vec<f64>) {
        let scale = if unit_system == UnitSystem::USCustomary { 1.0 / FT_TO_M } else { 1.0 };
        let mut xss = Vec::new();
        let mut beds = Vec::new();
        for k in 0..=25 {
            let sta_m = 500.0 - 20.0 * k as f64;
            let bed_m = if sta_m >= 300.0 {
                0.0005 * 300.0 + 0.025 * (sta_m - 300.0)
            } else {
                0.0005 * sta_m
            };
            xss.push(rect_xs(
                sta_m * scale,
                bed_m * scale,
                10.0 * scale,
                8.0 * scale,
                0.015,
                unit_system,
            ));
            beds.push(bed_m * scale);
        }
        (xss, beds)
    }

    #[test]
    fn mixed_flow_steep_to_mild_jump_matches_conjugate_depth_metric_us_and_reversed() {
        // Metric steep-to-mild rectangular channel: Q = 50 m^3/s, b = 10 m, q = 5 m^2/s.
        // Critical depth yc = (q^2 / g)^(1/3) = (25 / 9.81)^(1/3) = 1.3659 m.
        let q_m = 50.0;
        let b_m = 10.0;
        let q_unit_m = q_m / b_m;
        let yc_m = (q_unit_m * q_unit_m / G_METRIC).cbrt();
        let (xss_m, beds_m) = steep_to_mild_rect_profile(UnitSystem::Metric);
        let n_sec = xss_m.len();
        let ds_depth_m = 2.05; // < conjugate depth (~2.44 m) at slope break, so jump forms on mild reach

        let base_metric = |regime: u8| SteadyInputs {
            cross_sections: xss_m.clone(),
            flow_rate: q_m,
            num_slices: Some(100),
            regime,
            downstream_bc_type: Some(0),
            downstream_wsel: Some(beds_m[n_sec - 1] + ds_depth_m),
            upstream_bc_type: Some(2),
            upstream_bc_slope: Some(0.025),
            std_step_tol: Some(1e-8),
            max_std_step_trials: Some(40),
            ..Default::default()
        };
        let sub_m = solve_steady(&base_metric(0));
        let sup_m = solve_steady(&base_metric(1));
        let mix_m = solve_steady(&base_metric(2));

        // Locate the first subcritical section (the hydraulic jump).
        let depths_m: Vec<f64> = mix_m.wsel.iter().zip(&beds_m).map(|(w, z)| w - z).collect();
        let jump_idx = depths_m
            .iter()
            .position(|&d| d > yc_m)
            .expect("hydraulic jump must occur on the mild reach");
        assert!(
            jump_idx > 10 && jump_idx < n_sec - 1,
            "jump should occur inside the mild reach (after slope break at idx 10), got idx {jump_idx}"
        );

        // Upstream of jump: supercritical, and Belanger conjugate depth exceeds the subcritical depth.
        for i in 0..jump_idx {
            assert!(
                depths_m[i] < yc_m,
                "section {i} upstream of jump should be supercritical: d={:.4}, yc={:.4}",
                depths_m[i],
                yc_m
            );
            assert!(
                (mix_m.wsel[i] - sup_m.wsel[i]).abs() < 1e-6,
                "section {i} upstream of jump should match supercritical profile"
            );
            let y2_conj = belanger_conjugate(depths_m[i], q_unit_m, G_METRIC);
            let y_sub = sub_m.wsel[i] - beds_m[i];
            if y_sub > yc_m + 1e-3 {
                assert!(
                    y2_conj > y_sub,
                    "section {i} before jump: conjugate {y2_conj:.4} must exceed subcritical {y_sub:.4}"
                );
            }
        }
        // At and downstream of jump: subcritical, and at the jump section the subcritical depth
        // is at least the Belanger conjugate of the arriving supercritical depth.
        let y1_at_jump = sup_m.wsel[jump_idx] - beds_m[jump_idx];
        let y2_conj_jump = belanger_conjugate(y1_at_jump, q_unit_m, G_METRIC);
        let y_sub_jump = mix_m.wsel[jump_idx] - beds_m[jump_idx];
        assert!(
            y_sub_jump >= y2_conj_jump - 1e-3,
            "at jump idx {jump_idx}: subcritical depth {y_sub_jump:.4} must be >= conjugate {y2_conj_jump:.4}"
        );
        for i in jump_idx..n_sec {
            assert!(
                depths_m[i] > yc_m,
                "section {i} downstream of jump should be subcritical: d={:.4}, yc={:.4}",
                depths_m[i],
                yc_m
            );
            assert!(
                (mix_m.wsel[i] - sub_m.wsel[i]).abs() < 1e-6,
                "section {i} downstream of jump should match subcritical profile"
            );
        }

        // Same channel in US Customary units: every section must match metric / FT_TO_M and jump at same index.
        let (xss_us, beds_us) = steep_to_mild_rect_profile(UnitSystem::USCustomary);
        let q_us = q_m / CFS_TO_CMS;
        let mix_us = solve_steady(&SteadyInputs {
            cross_sections: xss_us,
            flow_rate: q_us,
            num_slices: Some(100),
            regime: 2,
            downstream_bc_type: Some(0),
            downstream_wsel: Some(beds_us[n_sec - 1] + ds_depth_m / FT_TO_M),
            upstream_bc_type: Some(2),
            upstream_bc_slope: Some(0.025),
            std_step_tol: Some(1e-8 / FT_TO_M),
            max_std_step_trials: Some(40),
            ..Default::default()
        });
        let yc_us = yc_m / FT_TO_M;
        let jump_idx_us = mix_us
            .wsel
            .iter()
            .zip(&beds_us)
            .position(|(w, z)| w - z > yc_us)
            .expect("US jump");
        assert_eq!(jump_idx_us, jump_idx, "US and metric jump index must match");
        for i in 0..n_sec {
            let expected_ft = mix_m.wsel[i] / FT_TO_M;
            assert!(
                (mix_us.wsel[i] - expected_ft).abs() < 5e-3,
                "US vs metric mismatch at idx {i}: got {:.4} ft, expected {:.4} ft",
                mix_us.wsel[i],
                expected_ft
            );
        }

        // Same channel with reversed flow (Q = -50 m^3/s) on mirrored geometry: must mirror exactly.
        let mut xss_rev = Vec::with_capacity(n_sec);
        for k in 0..n_sec {
            let orig = n_sec - 1 - k;
            let sta_rev = 500.0 - xss_m[orig].station;
            xss_rev.push(rect_xs(sta_rev, beds_m[orig], b_m, 8.0, 0.015, UnitSystem::Metric));
        }
        // In reversed flow (Q < 0): flow enters at lowest station (downstream_bc) and leaves at
        // highest station (upstream_bc).
        let mix_rev = solve_steady(&SteadyInputs {
            cross_sections: xss_rev,
            flow_rate: -q_m,
            num_slices: Some(100),
            regime: 2,
            upstream_bc_type: Some(0),
            upstream_wsel: Some(beds_m[n_sec - 1] + ds_depth_m),
            downstream_bc_type: Some(2),
            downstream_bc_slope: Some(0.025),
            std_step_tol: Some(1e-8),
            max_std_step_trials: Some(40),
            ..Default::default()
        });
        for i in 0..n_sec {
            let mirrored = mix_rev.wsel[n_sec - 1 - i];
            assert!(
                (mirrored - mix_m.wsel[i]).abs() < 1e-4,
                "reversed flow must mirror forward at idx {i}: rev={mirrored:.5}, fwd={:.5}",
                mix_m.wsel[i]
            );
        }
    }

    #[test]
    fn mixed_flow_all_subcritical_equals_regime0_and_all_supercritical_equals_regime1() {
        // Compound channel with overbanks (beta > 1) so subdivided conveyance is exercised too.
        let compound_xs = |station: f64, bed: f64| CrossSection {
            station,
            x: vec![0.0, 0.0, 20.0, 20.0, 30.0, 30.0, 50.0, 50.0],
            y: vec![bed + 6.0, bed + 1.2, bed + 1.2, bed, bed, bed + 1.2, bed + 1.2, bed + 6.0],
            n_stations: vec![0.0, 20.0, 30.0],
            n_values: vec![0.08, 0.025, 0.08],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![true, true, true, false, false, true, true, true]),
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
            coeff_contraction: Some(0.1),
            coeff_expansion: Some(0.3),
        };

        // 1. Subcritical everywhere (mild slope S = 0.0005): regime 2 must equal regime 0 bit-for-bit.
        let mild_xss: Vec<CrossSection> =
            (0..=10).map(|k| compound_xs(500.0 - 50.0 * k as f64, 0.0005 * (500.0 - 50.0 * k as f64))).collect();
        let mild_inputs = |regime: u8| SteadyInputs {
            cross_sections: mild_xss.clone(),
            flow_rate: 40.0,
            num_slices: Some(100),
            regime,
            downstream_bc_type: Some(2),
            downstream_bc_slope: Some(0.0005),
            upstream_bc_type: Some(2),
            upstream_bc_slope: Some(0.0005),
            ..Default::default()
        };
        let sub_only = solve_steady(&mild_inputs(0));
        let mix_mild = solve_steady(&mild_inputs(2));
        assert_eq!(mix_mild.wsel, sub_only.wsel, "subcritical-everywhere mixed flow must equal regime 0");

        // 2. Supercritical everywhere (steep slope S = 0.03):
        // At default HEC-RAS tolerance (0.01 ft), mixed flow carries last_sub_sf from the
        // subcritical pass into the first supercritical Trial 0 (as in HEC-RAS ex_mix9/ex_chan2),
        // so both regimes agree within HEC_STD_STEP_TOL; with tight tolerance they agree to < 1e-7.
        let steep_xss: Vec<CrossSection> =
            (0..=10).map(|k| compound_xs(500.0 - 50.0 * k as f64, 0.03 * (500.0 - 50.0 * k as f64))).collect();
        let steep_inputs = |regime: u8, tight: bool| SteadyInputs {
            cross_sections: steep_xss.clone(),
            flow_rate: 40.0,
            num_slices: Some(100),
            regime,
            downstream_bc_type: Some(2),
            downstream_bc_slope: Some(0.03),
            upstream_bc_type: Some(2),
            upstream_bc_slope: Some(0.03),
            std_step_tol: tight.then_some(1e-8),
            max_std_step_trials: tight.then_some(40),
            ..Default::default()
        };
        let sup_default = solve_steady(&steep_inputs(1, false));
        let mix_default = solve_steady(&steep_inputs(2, false));
        for (i, (&a, &b)) in mix_default.wsel.iter().zip(&sup_default.wsel).enumerate() {
            assert!(
                (a - b).abs() <= HEC_STD_STEP_TOL,
                "default-tol steep sec {i}: mixed {a:.6} vs super {b:.6} exceeds HEC_STD_STEP_TOL"
            );
        }
        let sup_tight = solve_steady(&steep_inputs(1, true));
        let mix_tight = solve_steady(&steep_inputs(2, true));
        for (i, (&a, &b)) in mix_tight.wsel.iter().zip(&sup_tight.wsel).enumerate() {
            assert!(
                (a - b).abs() < 1e-7,
                "tight-tol steep sec {i}: mixed {a:.9} vs super {b:.9}"
            );
        }
    }

    #[test]
    fn specific_force_includes_hecras_beta_and_mix_next_restarts_after_jump() {
        // 1. Hand-worked beta and specific force on a symmetric compound channel:
        //    LOB [0, 20] bed = 1.0, n = 0.10; CH [20, 30] trapezoidal bottom [21, 29] bed = 0.0, n = 0.03;
        //    ROB [30, 50] bed = 1.0, n = 0.10. Banks at x = 20 and x = 30 are cleanly separated from
        //    the wetted sloped channel banks (which lie strictly inside (20, 30) with n = 0.03).
        //    At WSEL = 2.0 m:
        //      LOB/ROB: A = 20*1 = 20 m^2, P = 20 + 1 = 21 m (outer vertical wall), K = (1/0.10)*A*(A/P)^(2/3)
        //      CH:      A = 10*1 + 0.5*(10+8)*1 = 19 m^2, P = 8 + 2*sqrt(2), K = (1/0.03)*A*(A/P)^(2/3)
        let xs = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 20.0, 21.0, 29.0, 30.0, 50.0, 50.0],
            y: vec![5.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 5.0],
            n_stations: vec![0.0, 20.0, 30.0],
            n_values: vec![0.10, 0.03, 0.10],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![true, true, false, false, false, false, true, true]),
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
            coeff_contraction: None,
            coeff_expansion: None,
        };
        let table = xs.generate_lookup_table(100);
        let row = geometry_row_at_elevation(&table, Some(&xs), 2.0, None, None);
        let a_ob = 20.0_f64;
        let p_ob = 21.0_f64;
        let k_ob = (1.0 / 0.10) * a_ob * (a_ob / p_ob).powf(2.0 / 3.0);
        let a_ch = 19.0_f64;
        let p_ch = 8.0_f64 + 2.0 * 2.0_f64.sqrt();
        let k_ch = (1.0 / 0.03) * a_ch * (a_ch / p_ch).powf(2.0 / 3.0);
        let a_tot = a_ob + a_ch + a_ob;
        let k_tot = k_ob + k_ch + k_ob;
        let expected_beta = (a_tot / (k_tot * k_tot)) * (2.0 * k_ob * k_ob / a_ob + k_ch * k_ch / a_ch);
        assert!(
            expected_beta > 1.5,
            "compound section should have significant beta > 1.5, got {expected_beta}"
        );
        assert!(
            (row.beta - expected_beta).abs() < 1e-3,
            "GeometryRow.beta {:.4} should match hand formula {:.4}",
            row.beta,
            expected_beta
        );
        let q = 80.0_f64;
        // Hydrostatic moment int A(y) dy from 0 to 2:
        //   CH bottom trapezoid [0..1] below y=2: 8*(2*1 - 0.5) + 2*(1*1*(2 - 2/3))? Exact:
        //   on [20, 21]: depth rises linearly from 1 to 2 -> dx*(d1^2 + d1*d2 + d2^2)/6 = 1*(1+2+4)/6 = 7/6 (x2 sides = 7/3)
        //   on [21, 29]: depth = 2 -> 8 * 0.5 * 4 = 16
        //   on LOB+ROB: 2 * (20 * 0.5 * 1^2) = 20
        let expected_moment = 20.0 + 16.0 + 7.0 / 3.0;
        let expected_sf = expected_beta * q * q / (G_METRIC * a_tot) + expected_moment;
        let got_sf = specific_force_at_elevation(&table, Some(&xs), 2.0, q, None, None);
        assert!(
            (got_sf - expected_sf).abs() < 0.05,
            "specific force {:.4} should match hand formula with beta {:.4}",
            got_sf,
            expected_sf
        );

        // 2. Two steep chutes separated by a mild pool (steep -> mild -> steep -> mild) verifies MIX_NEXT
        //    restarts the second supercritical profile from critical depth after the first jump.
        let mut xss = Vec::new();
        let mut beds = Vec::new();
        // 0..=4: steep (S=0.03), 5..=14: mild (S=0.0005), 15..=20: steep (S=0.03), 21..=28: mild (S=0.0005)
        let slopes = |k: usize| -> f64 {
            if k < 4 || (14..20).contains(&k) { 0.03 } else { 0.0005 }
        };
        let n_pts = 29;
        let mut z = vec![0.0; n_pts];
        for k in (0..n_pts - 1).rev() {
            z[k] = z[k + 1] + 20.0 * slopes(k);
        }
        for k in 0..n_pts {
            let sta = 20.0 * (n_pts - 1 - k) as f64;
            xss.push(rect_xs(sta, z[k], 10.0, 8.0, 0.015, UnitSystem::Metric));
            beds.push(z[k]);
        }
        let q_chute = 50.0;
        let yc = (25.0 / G_METRIC).cbrt();
        let res = solve_steady(&SteadyInputs {
            cross_sections: xss,
            flow_rate: q_chute,
            num_slices: Some(100),
            regime: 2,
            downstream_bc_type: Some(0),
            downstream_wsel: Some(beds[n_pts - 1] + 2.3),
            upstream_bc_type: Some(2),
            upstream_bc_slope: Some(0.03),
            ..Default::default()
        });
        let d: Vec<f64> = res.wsel.iter().zip(&beds).map(|(w, b)| w - b).collect();
        // Chute 1 is supercritical, mild pool 1 jumps to subcritical, chute 2 restarts supercritical via MIX_NEXT,
        // and mild pool 2 jumps back to subcritical.
        assert!(d[3] < yc - 0.1, "chute 1 should be supercritical, d={:.3}", d[3]);
        assert!(d[12] > yc + 0.1, "mild pool 1 should be subcritical, d={:.3}", d[12]);
        assert!(d[18] < yc - 0.1, "chute 2 should restart supercritical via MIX_NEXT, d={:.3}", d[18]);
        assert!(d[n_pts - 1] > yc + 0.1, "mild pool 2 should jump back to subcritical, d={:.3}", d[n_pts - 1]);
    }

    #[test]
    fn mixed_flow_varying_discharge_and_densified_sections() {
        // 1. Varying flow along a steep-to-mild rectangular channel: Q increases from 40 to 55 m^3/s
        //    at idx 6 on the steep reach. Check interior jump on the mild reach and exact reversed mirror.
        let (xss, beds) = steep_to_mild_rect_profile(UnitSystem::Metric);
        let n_sec = xss.len();
        let flows: Vec<f64> = (0..n_sec).map(|k| if k < 6 { 40.0 } else { 55.0 }).collect();
        let ds_depth = 2.15;
        let fwd = solve_steady(&SteadyInputs {
            cross_sections: xss.clone(),
            flow_rate: flows[0],
            flow_rates: Some(flows.clone()),
            num_slices: Some(100),
            regime: 2,
            downstream_bc_type: Some(0),
            downstream_wsel: Some(beds[n_sec - 1] + ds_depth),
            upstream_bc_type: Some(2),
            upstream_bc_slope: Some(0.025),
            ..Default::default()
        });
        let yc_ds = ((55.0_f64 / 10.0).powi(2) / G_METRIC).cbrt();
        let jump_idx = fwd
            .wsel
            .iter()
            .zip(&beds)
            .enumerate()
            .position(|(i, (w, z))| i >= 10 && w - z > yc_ds)
            .expect("jump on mild reach with Q=55");
        assert!(jump_idx > 10 && jump_idx < n_sec - 1, "expected interior jump, got {jump_idx}");

        // Mirror geometry and negative flows; must mirror forward levels.
        let mut xss_rev = Vec::with_capacity(n_sec);
        let mut flows_rev = Vec::with_capacity(n_sec);
        for k in 0..n_sec {
            let orig = n_sec - 1 - k;
            xss_rev.push(rect_xs(500.0 - xss[orig].station, beds[orig], 10.0, 8.0, 0.015, UnitSystem::Metric));
            flows_rev.push(-flows[orig]);
        }
        let rev = solve_steady(&SteadyInputs {
            cross_sections: xss_rev,
            flow_rate: flows_rev[0],
            flow_rates: Some(flows_rev),
            num_slices: Some(100),
            regime: 2,
            upstream_bc_type: Some(0),
            upstream_wsel: Some(beds[n_sec - 1] + ds_depth),
            downstream_bc_type: Some(2),
            downstream_bc_slope: Some(0.025),
            ..Default::default()
        });
        for i in 0..n_sec {
            assert!(
                (rev.wsel[n_sec - 1 - i] - fwd.wsel[i]).abs() < 1e-3,
                "varying-Q reversed mirror mismatch at {i}: {:.4} vs {:.4}",
                rev.wsel[n_sec - 1 - i],
                fwd.wsel[i]
            );
        }

        // 2. Densified (interpolated) sections with max_spacing on a compound steep-to-mild reach
        //    (exercises interpolated GeometryRow.beta where densified_xs[i] is None; overbanks are
        //    wet across the jump so beta > 1). Must match an explicitly spaced 16-section reach.
        let compound = |sta: f64, bed: f64| CrossSection {
            station: sta,
            x: vec![0.0, 0.0, 15.0, 15.0, 25.0, 25.0, 40.0, 40.0],
            y: vec![bed + 6.0, bed + 1.4, bed + 1.4, bed, bed, bed + 1.4, bed + 1.4, bed + 6.0],
            n_stations: vec![0.0, 15.0, 25.0],
            n_values: vec![0.08, 0.015, 0.08],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![true, true, false, false, false, false, true, true]),
            blocked_obstructions: None,
            ineffective_flow_areas: None,
            guide_banks: None,
            coeff_contraction: Some(0.0),
            coeff_expansion: Some(0.0),
        };
        let coarse_xss = vec![
            compound(300.0, 6.08),
            compound(100.0, 0.08),
            compound(0.0, 0.0),
        ];
        let explicit_xss: Vec<CrossSection> = (0..=15)
            .map(|k| {
                let sta = 300.0 - 20.0 * k as f64;
                let bed = if sta >= 100.0 { 0.08 + 0.03 * (sta - 100.0) } else { 0.0008 * sta };
                compound(sta, bed)
            })
            .collect();
        // Tailwater 2.50 m exceeds the true n = 0.015 conjugate depth at station 100 so the
        // hydraulic jump lands on the mild reach with both overbanks wet (beta > 1).
        let densified = solve_steady(&SteadyInputs {
            cross_sections: coarse_xss,
            flow_rate: 60.0,
            num_slices: Some(100),
            regime: 2,
            max_spacing: Some(20.0),
            downstream_bc_type: Some(0),
            downstream_wsel: Some(2.50),
            upstream_bc_type: Some(2),
            upstream_bc_slope: Some(0.03),
            ..Default::default()
        });
        let explicit = solve_steady(&SteadyInputs {
            cross_sections: explicit_xss,
            flow_rate: 60.0,
            num_slices: Some(100),
            regime: 2,
            downstream_bc_type: Some(0),
            downstream_wsel: Some(2.50),
            upstream_bc_type: Some(2),
            upstream_bc_slope: Some(0.03),
            ..Default::default()
        });
        assert!(densified.wsel.iter().all(|w| w.is_finite()));
        assert!(densified.wsel[0] < densified.critical_wsel[0], "steep upstream end should be supercritical");
        assert!(densified.wsel[1] > densified.critical_wsel[1], "jump lands on subcritical mild reach");
        assert!(densified.wsel[2] > densified.critical_wsel[2], "mild downstream end should be subcritical");
        for (coarse_i, explicit_i) in [(0, 0), (1, 10), (2, 15)] {
            assert!(
                (densified.wsel[coarse_i] - explicit.wsel[explicit_i]).abs() < 1e-4,
                "densified section {coarse_i} ({:.5}) must match explicit reach ({:.5})",
                densified.wsel[coarse_i],
                explicit.wsel[explicit_i]
            );
        }
    }

    #[test]
    fn mixed_flow_structures_bridge_culvert_and_inline_weir() {
        // 1. Inline weir on a mild rectangular channel with low tailwater: subcritical pool upstream,
        //    supercritical jet immediately below the weir, hydraulic jump downstream.
        let n_sec = 10;
        let xss_weir: Vec<CrossSection> = (0..n_sec)
            .map(|k| {
                let sta = 200.0 - 20.0 * k as f64;
                rect_xs(sta, 0.0005 * sta, 10.0, 8.0, 0.015, UnitSystem::Metric)
            })
            .collect();
        let weir_low_tw = solve_steady(&SteadyInputs {
            cross_sections: xss_weir.clone(),
            flow_rate: 25.0,
            num_slices: Some(100),
            regime: 2,
            downstream_bc_type: Some(0),
            downstream_wsel: Some(1.3),
            inline_structure_stations: Some(vec![150.0]), // between idx 2 (160) and idx 3 (140)
            inline_structure_crest_elevs: Some(vec![2.6]),
            inline_structure_weir_lengths: Some(vec![10.0]),
            inline_structure_weir_coeffs: Some(vec![1.6]),
            ..Default::default()
        });
        assert!(
            weir_low_tw.wsel[2] > weir_low_tw.critical_wsel[2] + 1.0,
            "weir upstream pool must be deep subcritical"
        );
        assert!(
            weir_low_tw.wsel[3] < weir_low_tw.critical_wsel[3] - 0.1,
            "weir low tailwater must sweep out into supercritical jet at outlet: ws={:.3}, crit={:.3}",
            weir_low_tw.wsel[3],
            weir_low_tw.critical_wsel[3]
        );
        assert!(
            weir_low_tw.wsel[n_sec - 1] > weir_low_tw.critical_wsel[n_sec - 1],
            "downstream tailwater must jump back to subcritical"
        );
        assert!(
            (weir_low_tw.inline_structure_wsel_inlet.as_ref().unwrap()[0] - weir_low_tw.wsel[2]).abs() < 1e-3,
            "inline weir report must come from the chosen subcritical upstream profile"
        );

        // Drowned inline weir (high tailwater): regime 2 must equal regime 0 exactly.
        let weir_high = |regime: u8| SteadyInputs {
            cross_sections: xss_weir.clone(),
            flow_rate: 25.0,
            num_slices: Some(100),
            regime,
            downstream_bc_type: Some(0),
            downstream_wsel: Some(4.5),
            inline_structure_stations: Some(vec![150.0]),
            inline_structure_crest_elevs: Some(vec![2.6]),
            inline_structure_weir_lengths: Some(vec![10.0]),
            inline_structure_weir_coeffs: Some(vec![1.6]),
            ..Default::default()
        };
        assert_eq!(
            solve_steady(&weir_high(2)).wsel,
            solve_steady(&weir_high(0)).wsel,
            "drowned inline weir in mixed flow must match regime 0"
        );

        // 2. Culvert discharging onto a steep-to-mild channel: subcritical headwater pool,
        //    supercritical exit below culvert, hydraulic jump downstream.
        let xss_culv: Vec<CrossSection> = (0..n_sec)
            .map(|k| {
                let sta = 200.0 - 20.0 * k as f64;
                let bed = if sta >= 160.0 { 1.5 + 0.001 * (sta - 160.0) } else { 0.0005 * sta };
                rect_xs(sta, bed, 10.0, 8.0, 0.015, UnitSystem::Metric)
            })
            .collect();
        let culv_res = solve_steady(&SteadyInputs {
            cross_sections: xss_culv,
            flow_rate: 20.0,
            num_slices: Some(100),
            regime: 2,
            downstream_bc_type: Some(0),
            downstream_wsel: Some(1.3),
            culvert_stations: Some(vec![150.0]), // between idx 2 (160) and idx 3 (140)
            culvert_shape_types: Some(vec![1]),  // box
            culvert_spans: Some(vec![3.0]),
            culvert_rises: Some(vec![2.5]),
            culvert_lengths: Some(vec![18.0]),
            culvert_roughness_ns: Some(vec![0.013]),
            culvert_z_ups: Some(vec![1.5]),
            culvert_z_downs: Some(vec![0.07]),
            culvert_barrels: Some(vec![1]),
            ..Default::default()
        });
        assert!(culv_res.wsel[2] > culv_res.critical_wsel[2], "culvert inlet must be subcritical");
        assert!(
            culv_res.wsel[3] < culv_res.critical_wsel[3],
            "steep culvert must exit supercritically: ws={:.3}, crit={:.3}",
            culv_res.wsel[3],
            culv_res.critical_wsel[3]
        );
        assert!(
            culv_res.wsel[n_sec - 1] > culv_res.critical_wsel[n_sec - 1],
            "tailwater must jump back to subcritical"
        );
        assert!(
            !culv_res.culvert_control_types.as_ref().unwrap()[0].is_empty(),
            "culvert control type must be reported"
        );

        // 3. Four-section bridge on a steep channel (Class C supercritical through bridge):
        //    explicit profile record must report "low_c" from the supercritical bridge result.
        let xss_br: Vec<CrossSection> = (0..6)
            .map(|k| {
                let sta = 100.0 - 20.0 * k as f64;
                rect_xs(sta, 0.03 * sta, 10.0, 8.0, 0.015, UnitSystem::Metric)
            })
            .collect();
        let br_res = solve_steady(&SteadyInputs {
            cross_sections: xss_br,
            flow_rate: 45.0,
            num_slices: Some(100),
            regime: 2,
            downstream_bc_type: Some(2),
            downstream_bc_slope: Some(0.03),
            upstream_bc_type: Some(2),
            upstream_bc_slope: Some(0.03),
            bridge_stations: Some(vec![50.0]), // between idx 2 (60) and idx 3 (40)
            bridge_computation_methods: Some(vec![1]),
            bridge_low_flow_methods: Some(vec![3]),
            bridge_upstream_distances: Some(vec![5.0]),
            bridge_lengths: Some(vec![10.0]),
            bridge_deck_stations: Some(vec![vec![0.0, 10.0]]),
            bridge_deck_low_elevations: Some(vec![vec![6.0, 6.0]]),
            bridge_deck_high_elevations: Some(vec![vec![7.0, 7.0]]),
            bridge_deck_stations_downstream: Some(vec![vec![0.0, 10.0]]),
            bridge_deck_low_elevations_downstream: Some(vec![vec![6.0, 6.0]]),
            bridge_deck_high_elevations_downstream: Some(vec![vec![7.0, 7.0]]),
            ..Default::default()
        });
        assert!(br_res.wsel[2] < br_res.critical_wsel[2], "bridge approach must be supercritical");
        assert!(br_res.wsel[3] < br_res.critical_wsel[3], "bridge exit must be supercritical");
        assert_eq!(
            br_res.bridge_flow_types,
            Some(vec!["low_c".to_string()]),
            "supercritical flow through four-section bridge must report low_c"
        );
    }

    #[test]
    fn crit_par_carries_channel_depth_and_refines_peak_overshoot() {
        // 1. Carried channel depth: when an earlier probe strictly below the converged parabolic
        //    point already had strictly lower specific energy (simulating a step that jumped over
        //    an overbank peak at w = 2.0 m into a higher-energy pocket around w = 2.25 m),
        //    parabolic_critical_depth must refine back to the lower-energy minimum near 1.98 m.
        let energy_with_peak = |w: f64| -> f64 {
            if w < 2.0 {
                3.0 + 2.0 * (w - 1.98).powi(2)
            } else {
                3.15 + 2.0 * (w - 2.25).powi(2)
            }
        };
        let yc = parabolic_critical_depth(energy_with_peak, 0.0, 1.45, HEC_STD_STEP_TOL)
            .expect("parabolic_critical_depth must converge");
        assert!(
            yc < 2.0 && (yc - 1.98).abs() < 0.05,
            "expected lower-energy minimum near 1.98 m, got {yc}"
        );
        assert!(
            energy_with_peak(yc) < 3.05,
            "energy at returned critical depth ({}) must stay in the lower-energy basin",
            energy_with_peak(yc)
        );

        // 2. Carried channel critical depth from a section whose LOB sits below the channel bed:
        //    `next_carry` must be measured from channel bed (ch_min), not global z_min.
        let xs = CrossSection {
            station: 0.0,
            x: vec![0.0, 5.0, 10.0, 12.0, 18.0, 20.0, 25.0],
            y: vec![5.0, 0.5, 4.0, 1.0, 1.0, 4.0, 5.0],
            n_stations: vec![0.0, 10.0, 20.0],
            n_values: vec![0.10, 0.03, 0.10],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![true, true, false, false, false, false, true]),
            ..Default::default()
        };
        let table = xs.generate_lookup_table(100);
        let (yc_val, next_carry) = solve_critical_depth_with_options(
            Some(&xs),
            &table,
            20.0,
            CriticalDepthMethod::Parabolic,
            true,
            None,
            HEC_STD_STEP_TOL,
            true,
        );
        let ch_min = xs.channel_min_elevation().unwrap();
        let z_min = table.rows[0].elevation;
        assert!((ch_min - 1.0).abs() < 1e-9 && (z_min - 0.5).abs() < 1e-9);
        let carry = next_carry.expect("converged CRIT_PAR must return carried channel depth");
        let expected_carry = ((z_min + yc_val) - ch_min).max(0.0);
        assert!(
            (carry - expected_carry).abs() < 1e-9,
            "carry ({carry}) must equal yc relative to ch_min ({expected_carry})"
        );
    }

    #[test]
    fn supercritical_multi_root_selects_root_closest_to_trial0_projection() {
        // Two-section supercritical step where section 2 has an interior overbank peak at
        // y = 2.0 m separating a deep LOB sub-channel (y = 0.2 m) from a wide shallow shelf
        // (y = 1.95 m). Crossing y = 2.0 m merges the two pools, sharply dropping LOB hydraulic
        // radius and conveyance, which creates two genuinely balanced supercritical roots
        // straddling y = 2.0 m.
        let xs2 = CrossSection {
            station: 0.0,
            x: vec![0.0, 1.0, 12.0, 13.0, 14.0, 45.0, 46.0, 46.0, 56.0, 56.0],
            y: vec![12.0, 0.2, 0.2, 2.0, 1.95, 1.95, 6.0, 0.0, 0.0, 12.0],
            n_stations: vec![0.0, 46.0],
            n_values: vec![0.06, 0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![
                true, true, true, true, true, true, false, false, false, false,
            ]),
            ..Default::default()
        };
        let table2 = xs2.generate_lookup_table(100);
        let q = 300.0;
        let yc2 = solve_critical_depth(&xs2, &table2, q);
        let ws_crit2 = table2.rows[0].elevation + yc2;
        assert!(ws_crit2 > 2.2, "critical WSEL ({ws_crit2}) must sit above peak 2.0 m");

        let reach = StepReach {
            length_left: 30.0,
            length_channel: 30.0,
            length_right: 30.0,
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
        };
        let z_peak = 2.0;

        // Test HEC-RAS STD_REAL trial-sequence root selection on the same two-root downstream
        // section:
        // (a) narrow/fast upstream channel (d1 < 2.0 m) projects below z_peak -> converges to the
        //     lower root;
        // (b) wide/slower upstream channel projecting between z_peak and the upper root
        //     (err(d1) < 0, i.e. residual_at(y1, d1) > 0) stays above z_peak and converges to
        //     the upper root.
        for (width1, bed1, expect_below_peak) in [(30.0, 3.0, true), (55.0, 4.4, false)] {
            let xs1 = CrossSection {
                station: 30.0,
                x: vec![0.0, 0.0, width1, width1],
                y: vec![15.0, bed1, bed1, 15.0],
                n_stations: vec![0.0],
                n_values: vec![0.03],
                unit_system: UnitSystem::Metric,
                ..Default::default()
            };
            let table1 = xs1.generate_lookup_table(100);
            let residual_at = |y1_val: f64, y2_val: f64| -> f64 {
                let r1 = geometry_row_at_elevation(&table1, Some(&xs1), y1_val, None, None);
                let r2 = geometry_row_at_elevation(&table2, Some(&xs2), y2_val, None, None);
                let hv1 = r1.alpha * (q / r1.area).powi(2) / (2.0 * G_METRIC);
                let hv2 = r2.alpha * (q / r2.area).powi(2) / (2.0 * G_METRIC);
                let sf = reach
                    .friction
                    .slope(q, r1.conveyance, q, r2.conveyance, false)
                    .unwrap();
                let hf = reach.weighted_length(q, &r1, q, &r2) * sf;
                let c_ec = if hv2 > hv1 { reach.contraction } else { reach.expansion };
                let ho = c_ec * (hv2 - hv1).abs();
                (y2_val + hv2) - (y1_val + hv1 - hf - ho)
            };
            let mut y1_two_roots = None;
            for k in 0..800 {
                let cand = bed1 + 0.5 + k as f64 * 0.01;
                let r_lo = residual_at(cand, z_peak - crate::geometry::processor::JUMP_WIDTH);
                let r_hi = residual_at(cand, z_peak);
                let r_top = residual_at(cand, ws_crit2 - 1e-4);
                let d1 = cand - bed1;
                let proj_matches = if expect_below_peak {
                    d1 < z_peak - 0.05
                } else {
                    d1 > z_peak + 0.05 && d1 < ws_crit2 - 0.05 && residual_at(cand, d1) > 0.005
                };
                if r_lo < -0.005 && r_hi > 0.005 && r_top < -0.005 && proj_matches {
                    y1_two_roots = Some(cand);
                    break;
                }
            }
            let y1 = y1_two_roots.unwrap_or_else(|| {
                panic!("expected y1 with two supercritical roots for width1={width1}, bed1={bed1}")
            });
            let out = solve_step_varying_flow_outcome(
                &table1,
                Some(&xs1),
                None,
                y1,
                &table2,
                Some(&xs2),
                None,
                table2.rows[0].elevation,
                yc2,
                q,
                q,
                &reach,
                false,
                false,
                false,
            )
            .expect("supercritical step must return an outcome");
            assert_eq!(out.case, StandardStepCase::Balanced);
            assert!(
                residual_at(y1, out.wsel).abs() <= HEC_STD_STEP_TOL + 1e-6,
                "selected root {} must balance energy within HEC_STD_STEP_TOL (res={})",
                out.wsel,
                residual_at(y1, out.wsel)
            );
            assert_eq!(
                out.wsel < z_peak,
                expect_below_peak,
                "width1={width1} y1={y1} d1={:.3} vs z_peak={z_peak}, got out.wsel={:.4}",
                y1 - bed1,
                out.wsel
            );
        }
    }

    #[test]
    fn mixed_flow_supercritical_min_error_threshold_and_subcritical_min_error_validity() {
        // Verify HEC_SUPER_MIN_ERROR_TOL = 0.10 ft is strictly tighter than HEC_MAX_ERROR_TOL = 0.30 ft.
        assert!((HEC_SUPER_MIN_ERROR_TOL - 0.10 * FT_TO_M).abs() < 1e-12);
        assert!(HEC_SUPER_MIN_ERROR_TOL < HEC_MAX_ERROR_TOL);

        // Verify a mixed-flow reach where a subcritical interior section hits a peak-jump
        // MinimumError (ws_comp > ws_crit + 0.30 ft) keeps that subcritical level instead of
        // letting MIX_NEXT overwrite it with critical depth, while a peak-jump MinimumError with
        // ws_comp <= ws_crit + 0.30 ft defaults immediately to critical depth (even when the
        // downstream section was balanced).
        let xs_ds = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 20.0, 20.0],
            y: vec![12.0, 0.0, 0.0, 12.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            ..Default::default()
        };
        let xs_mid = CrossSection {
            station: 100.0,
            x: vec![0.0, 1.0, 12.0, 13.0, 14.0, 45.0, 46.0, 46.0, 56.0, 56.0],
            y: vec![12.0, 0.2, 0.2, 3.0, 2.95, 2.95, 6.0, 0.0, 0.0, 12.0],
            n_stations: vec![0.0, 46.0],
            n_values: vec![0.06, 0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![
                true, true, true, true, true, true, false, false, false, false,
            ]),
            ..Default::default()
        };
        let xs_us = CrossSection {
            station: 200.0,
            x: vec![0.0, 0.0, 20.0, 20.0],
            y: vec![12.0, 0.2, 0.2, 12.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            ..Default::default()
        };
        let table_ds = xs_ds.generate_lookup_table(100);
        let table_mid = xs_mid.generate_lookup_table(100);
        let q = 80.0;
        let yc_mid = solve_critical_depth(&xs_mid, &table_mid, q);
        let reach = StepReach {
            length_left: 100.0,
            length_channel: 100.0,
            length_right: 100.0,
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
        };
        // Find a balanced downstream WSEL that puts xs_mid right across the y = 3.0 m peak jump
        // so solve_step_varying_flow_outcome returns StandardStepCase::MinimumError (ws_comp > yc + 0.30 ft).
        let mut y_ds_minerr = None;
        for k in 0..400 {
            let cand = 1.5 + k as f64 * 0.005;
            if let Some(out) = solve_step_varying_flow_outcome(
                &table_ds,
                Some(&xs_ds),
                None,
                cand,
                &table_mid,
                Some(&xs_mid),
                None,
                0.0,
                yc_mid,
                q,
                q,
                &reach,
                true,
                false,
                false,
            ) {
                if out.case == StandardStepCase::MinimumError {
                    y_ds_minerr = Some((cand, out.wsel));
                    break;
                }
            }
        }
        let (y_ds, expected_mid) =
            y_ds_minerr.expect("expected a downstream stage hitting MinimumError at peak jump");
        assert!(
            expected_mid > yc_mid + HEC_MAX_ERROR_TOL,
            "accepted subcritical MinimumError ({expected_mid}) must exceed ws_crit + 0.30 ft ({})",
            yc_mid + HEC_MAX_ERROR_TOL
        );
        // With ws_crit raised so expected_mid - ws_crit <= 0.30 ft, the exact same peak-jump
        // step must default immediately to critical depth (matching HEC-RAS WSCHECK).
        let near_crit = expected_mid - 0.5 * HEC_MAX_ERROR_TOL;
        let out_near_crit = solve_step_varying_flow_outcome(
            &table_ds,
            Some(&xs_ds),
            None,
            y_ds,
            &table_mid,
            Some(&xs_mid),
            None,
            0.0,
            near_crit,
            q,
            q,
            &reach,
            true,
            false,
            false,
        )
        .expect("step must return an outcome");
        assert_eq!(out_near_crit.case, StandardStepCase::CriticalDepth);
        assert!((out_near_crit.wsel - near_crit).abs() < 1e-9);

        let res = solve_steady(&SteadyInputs {
            cross_sections: vec![xs_us, xs_mid, xs_ds],
            flow_rate: q,
            num_slices: Some(100),
            regime: 2,
            downstream_wsel: Some(y_ds),
            upstream_wsel: Some(4.5),
            ..Default::default()
        });
        assert!(
            (res.wsel[1] - expected_mid).abs() < 1e-3,
            "mixed flow must preserve subcritical MinimumError ({expected_mid}) when ws_comp > ws_crit + 0.30 ft, got {} (crit={})",
            res.wsel[1],
            res.critical_wsel[1]
        );
    }

    #[test]
    fn levee_smooth_critical_depth_ignores_overtopping_cliff_and_handles_overtopped_flow() {
        // Rectangular 10 m main channel (bed 0 m) beside a wide low floodplain (bed 0.5 m)
        // protected by a left levee at station 100 m, crest 4.0 m.
        // At Q = 190 m3/s: confined critical depth is (190^2 / (9.80665 * 10^2))^(1/3) = 3.326 m
        // < 4.0 m (E = 4.99 m), while right above the levee cliff at 4.01 m the wide floodplain
        // drops E to ~4.1 m. Smooth slice/secant critical depth must pick the confined minimum
        // ~3.326 m instead of the levee cliff.
        // At Q = 300 m3/s: confined critical depth would be 4.511 m > 4.0 m (no confined minimum),
        // so it must pick a level above 4.0 m.
        let xs = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 100.0, 100.0, 110.0, 110.0],
            y: vec![10.0, 0.5, 0.5, 0.0, 0.0, 10.0],
            n_stations: vec![0.0, 100.0],
            n_values: vec![0.04, 0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![true, true, true, false, false, false]),
            ..Default::default()
        };
        let table = xs.generate_lookup_table_with_levees(100, Some((100.0, Some(4.0))), None);

        let q_confined = 190.0;
        let expected_yc = (q_confined * q_confined / (G_METRIC * 100.0)).cbrt();
        let (yc_low, _) = solve_critical_depth_with_options(
            Some(&xs),
            &table,
            q_confined,
            CriticalDepthMethod::Parabolic,
            false,
            None,
            HEC_STD_STEP_TOL,
            true,
        );
        assert!(
            (yc_low - expected_yc).abs() < 0.02,
            "confined leveed flow must pick channel critical depth {expected_yc:.3} m, not levee cliff; got {yc_low:.3} m"
        );

        let (yc_high, _) = solve_critical_depth_with_options(
            Some(&xs),
            &table,
            300.0,
            CriticalDepthMethod::Parabolic,
            false,
            None,
            HEC_STD_STEP_TOL,
            true,
        );
        assert!(
            yc_high >= 4.0 && yc_high < 5.0,
            "overtopped leveed flow with no confined minimum must rise to/above 4.0 m; got {yc_high:.3} m"
        );
    }

    #[test]
    fn subcritical_unbracketed_strictly_positive_residual_defaults_to_critical() {
        // Steep drop from upstream bed 3.0 m to downstream bed 0.0 m over 50 m: at Q = 50 m3/s
        // with downstream critical depth, upstream minimum energy exceeds downstream energy
        // everywhere above critical depth (`r(y) > 0` for all y > ws_crit). The step must default
        // directly to CriticalDepth rather than reporting a MinimumError above a levee cliff.
        let xs_ds = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 10.0, 10.0],
            y: vec![10.0, 0.0, 0.0, 10.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            ..Default::default()
        };
        let xs_us = CrossSection {
            station: 50.0,
            x: vec![0.0, 0.0, 100.0, 100.0, 110.0, 110.0],
            y: vec![12.0, 3.5, 3.5, 3.0, 3.0, 12.0],
            n_stations: vec![0.0, 100.0],
            n_values: vec![0.04, 0.03],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![true, true, true, false, false, false]),
            ..Default::default()
        };
        let table_ds = xs_ds.generate_lookup_table(100);
        let table_us = xs_us.generate_lookup_table_with_levees(100, Some((100.0, Some(6.0))), None);
        let q = 50.0;
        let yc_ds = solve_critical_depth(&xs_ds, &table_ds, q);
        let (yc_us, _) = solve_critical_depth_with_options(
            Some(&xs_us),
            &table_us,
            q,
            CriticalDepthMethod::Parabolic,
            false,
            None,
            HEC_STD_STEP_TOL,
            true,
        );
        let reach = StepReach {
            length_left: 50.0,
            length_channel: 50.0,
            length_right: 50.0,
            contraction: 0.1,
            expansion: 0.3,
            friction: FrictionSlopeMethod::AverageConveyance,
        };
        let out = solve_step_varying_flow_outcome(
            &table_ds,
            Some(&xs_ds),
            None,
            yc_ds,
            &table_us,
            Some(&xs_us),
            None,
            3.0,
            yc_us,
            q,
            q,
            &reach,
            true,
            false,
            false,
        )
        .expect("step must return an outcome");
        assert_eq!(out.case, StandardStepCase::CriticalDepth);
        assert!((out.wsel - (3.0 + yc_us)).abs() < 1e-6);
    }

    #[test]
    fn four_section_bridge_emits_warnings_for_replaced_methods_and_inactive_inputs() {
        let make_xs = |station: f64, bed: f64| CrossSection {
            station,
            x: vec![0.0, 0.0, 20.0, 20.0],
            y: vec![bed + 10.0, bed, bed, bed + 10.0],
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::Metric,
            ..Default::default()
        };
        let base = |bed_slope: f64| SteadyInputs {
            cross_sections: vec![
                make_xs(100.0, 100.0 * bed_slope),
                make_xs(60.0, 60.0 * bed_slope),
                make_xs(40.0, 40.0 * bed_slope),
                make_xs(0.0, 0.0),
            ],
            flow_rate: 40.0,
            downstream_wsel: Some(3.0),
            upstream_wsel: None,
            bridge_stations: Some(vec![50.0]),
            bridge_computation_methods: Some(vec![1]),
            bridge_low_flow_methods: Some(vec![3]), // Energy
            bridge_high_flow_methods: Some(vec![0]),
            bridge_deck_stations: Some(vec![vec![0.0, 20.0]]),
            bridge_deck_low_elevations: Some(vec![vec![50.0 * bed_slope + 6.0, 50.0 * bed_slope + 6.0]]),
            bridge_deck_high_elevations: Some(vec![vec![50.0 * bed_slope + 8.0, 50.0 * bed_slope + 8.0]]),
            bridge_lengths: Some(vec![10.0]),
            bridge_upstream_distances: Some(vec![5.0]),
            ..Default::default()
        };

        // 1. Yarnell requested without piers -> replaced by energy with warning naming station 50.00.
        let mut inp_yarnell = base(0.0);
        inp_yarnell.bridge_low_flow_methods = Some(vec![1]);
        let r_y = solve_steady(&inp_yarnell);
        let w_y = &r_y.warnings;
        assert!(
            w_y.iter().any(|w| w.contains("50.00") && w.contains("Yarnell") && w.contains("energy")),
            "expected Yarnell replacement warning naming station 50.00, got {w_y:?}"
        );

        // 2. WSPRO requested in supercritical Class C -> replaced by energy with warning naming station.
        let mut inp_sup = base(0.05);
        inp_sup.regime = 1; // supercritical
        inp_sup.downstream_wsel = None;
        inp_sup.upstream_wsel = Some(5.0 + 0.6);
        inp_sup.bridge_low_flow_methods = Some(vec![4]);
        let r_s = solve_steady(&inp_sup);
        let w_s = &r_s.warnings;
        assert!(
            w_s.iter().any(|w| w.contains("50.00") && w.contains("WSPRO") && w.contains("energy")),
            "expected WSPRO supercritical replacement warning naming station 50.00, got {w_s:?}"
        );

        // 3. Auto (0) low-flow method and inactive four-section inputs (debris, ice, ogee,
        //    opening blockage) all emit plain warnings naming station 50.00; skew angle is active
        //    and raises upstream WSEL without emitting an inactive-input warning.
        let mut inp_inactive = base(0.0);
        inp_inactive.bridge_low_flow_methods = Some(vec![0]);
        inp_inactive.bridge_high_flow_methods = Some(vec![9]);
        inp_inactive.bridge_skew_angles = Some(vec![20.0]);
        inp_inactive.bridge_pier_debris_widths = Some(vec![vec![1.5]]);
        inp_inactive.bridge_ice_thicknesses = Some(vec![0.4]);
        inp_inactive.bridge_weir_shapes = Some(vec![1]);
        inp_inactive.bridge_opening_blockage_factors = Some(vec![0.8]);
        let r_i = solve_steady(&inp_inactive);
        let w_i = &r_i.warnings;
        for needle in ["auto", "high-flow", "debris", "ice", "ogee", "blockage"] {
            assert!(
                w_i.iter().any(|w| w.contains("50.00") && w.contains(needle)),
                "expected warning containing station 50.00 and '{needle}', got {w_i:?}"
            );
        }
        assert!(
            !w_i.iter().any(|w| w.contains("skew")),
            "skew is active in four-section bridges and should not emit an inactive warning: {w_i:?}"
        );
        let r_unskew = solve_steady(&base(0.0));
        let mut inp_skew = base(0.0);
        inp_skew.bridge_skew_angles = Some(vec![25.0]);
        let r_skew = solve_steady(&inp_skew);
        assert!(
            r_skew.wsel[0] > r_unskew.wsel[0] + 1e-4,
            "deck skew should constrict opening and raise headwater: unskew={:.4}, skew={:.4}",
            r_unskew.wsel[0],
            r_skew.wsel[0]
        );
    }

    #[test]
    fn smooth_minimum_energy_depth_slices_within_surveyed_section_above_levee() {
        // Cross section with a deep main channel [0..20] (bed 0 m) and a wide floodplain [20..220]
        // behind a levee at x = 20 m, z_levee = 3.0 m, surveyed top z_survey = 4.5 m (only 1.5 m
        // above the levee, while `table.above` extrapolates to ~18 m). At Q = 210 m^3/s, specific
        // energy above the levee has a local minimum just above the levee crest before rising and
        // dipping again; slicing within [z_levee, z_survey] must find the first (lower) critical
        // depth instead of stepping over it to a higher root.
        let xs = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 20.0, 20.0, 80.0, 80.0, 220.0, 220.0],
            y: vec![4.5, 0.0, 0.0, 3.0, 3.2, 3.9, 3.9, 4.5],
            n_stations: vec![0.0, 20.0],
            n_values: vec![0.035, 0.08],
            is_overbank: Some(vec![false, false, false, true, true, true, true, true]),
            unit_system: UnitSystem::Metric,
            ..Default::default()
        };
        let table = xs.generate_lookup_table_with_levees(100, None, Some((20.0, Some(3.0))));
        let q = 400.0;
        let yc = smooth_minimum_energy_depth(&table, Some(&xs), q, 0.01 * FT_TO_M, false)
            .expect("critical depth");
        // First minimum sits near ~3.86 m (below the 3.9 m second floodplain terrace, which creates
        // a second local minimum near ~4.31 m).
        assert!(
            yc > 3.70 && yc < 3.95,
            "expected first critical depth near 3.86 m below 3.9 m terrace, got {yc:.4} m"
        );
    }

    #[test]
    fn crit_sec_cliff_filter_matches_four_times_critical_tol() {
        // lad_A08_blocks_nonperm RS 400 (Q = 4500 cfs): two non-permanent ineffective blocks at
        // 108.20 ft and 110.20 ft create two cliff minima with dw = 0.000040 ft and 0.000770 ft.
        // HEC-RAS 7.0.2 CRIT_SEC filters cliffs with dw <= 4 * crit_tol:
        //   crit_tol = 0.00019 ft (4 * tol = 0.00076 ft): selects 110.200768 ft
        //   crit_tol = 0.00020 ft (4 * tol = 0.00080 ft): filters both, falls back to 108.200035 ft
        let z0 = 100.2_f64;
        let xs = CrossSection {
            station: 400.0,
            x: vec![0.0, 20.0, 120.0, 220.0, 230.0, 260.0, 270.0, 370.0, 470.0, 490.0],
            y: vec![
                z0 + 50.0,
                z0 + 7.5,
                z0 + 6.0,
                z0 + 5.0,
                z0,
                z0,
                z0 + 5.0,
                z0 + 6.0,
                z0 + 7.5,
                z0 + 50.0,
            ],
            n_stations: vec![0.0, 220.0, 270.0],
            n_values: vec![0.055, 0.030, 0.065],
            unit_system: UnitSystem::USCustomary,
            is_overbank: Some(vec![
                true, true, true, false, false, false, false, true, true, true,
            ]),
            ineffective_flow_areas: Some(IneffectiveFlowAreas {
                left_blocks: vec![
                    crate::geometry::IneffectiveBlock {
                        station: 150.0,
                        elevation: 110.2,
                        start: Some(0.0),
                        permanent: false,
                    },
                    crate::geometry::IneffectiveBlock {
                        station: 255.0,
                        elevation: 108.2,
                        start: Some(235.0),
                        permanent: false,
                    },
                ],
                right_blocks: vec![],
            }),
            ..Default::default()
        };
        let xs_m = xs.to_metric();
        let table = xs_m.generate_lookup_table(100);
        let q_m = 4500.0 * CFS_TO_CMS;

        let yc_tight = smooth_minimum_energy_depth(&table, Some(&xs_m), q_m, 0.00019 * FT_TO_M, false)
            .expect("critical depth at 0.00019 ft");
        let ws_tight_ft = (table.rows[0].elevation + yc_tight) / FT_TO_M;
        assert!(
            (ws_tight_ft - 110.200768).abs() < 1e-4,
            "expected 110.200768 ft at crit_tol=0.00019, got {ws_tight_ft:.6} ft"
        );

        let yc_filtered = smooth_minimum_energy_depth(&table, Some(&xs_m), q_m, 0.00020 * FT_TO_M, false)
            .expect("critical depth at 0.00020 ft");
        let ws_filtered_ft = (table.rows[0].elevation + yc_filtered) / FT_TO_M;
        assert!(
            (ws_filtered_ft - 108.200035).abs() < 1e-4,
            "expected 108.200035 ft at crit_tol=0.00020, got {ws_filtered_ft:.6} ft"
        );

        // At Q = 3200 cfs on the same section, a smooth local minimum sits at 108.05 ft
        // (0.15 ft below the 108.20 ft trigger); HEC-RAS CRIT_SEC finds 108.05 ft.
        let yc_3200 = smooth_minimum_energy_depth(
            &table,
            Some(&xs_m),
            3200.0 * CFS_TO_CMS,
            0.0001 * FT_TO_M,
            false,
        )
        .expect("critical depth at Q=3200 cfs");
        let ws_3200_ft = (table.rows[0].elevation + yc_3200) / FT_TO_M;
        assert!(
            (ws_3200_ft - 108.05).abs() < 0.01,
            "expected ~108.05 ft at Q=3200 cfs, got {ws_3200_ft:.6} ft"
        );
    }

    #[test]
    fn hecras_strwse_normal_depth_and_uniform_alpha_crit_par() {
        // High-end 4-point trapezoid (A00_trapezoid RS 0: b=20 ft, 2H:1V, depth=100 ft, n=0.035).
        // At Q = 50,000 cfs, S = 0.0020, HEC-RAS 7.0.2 STRWSE computes W_crit = 128.3881 ft and
        // normal depth W_n = 138.0889 ft (bisect to 50% K, then regula falsi to 0.1% K; exact
        // normal depth is 138.1045 ft, 0.0156 ft higher).
        let xs = CrossSection {
            station: 0.0,
            x: vec![0.0, 200.0, 220.0, 420.0],
            y: vec![200.0, 100.0, 100.0, 200.0],
            n_stations: vec![0.0, 200.0, 220.0],
            n_values: vec![0.035, 0.035, 0.035],
            unit_system: UnitSystem::USCustomary,
            is_overbank: Some(vec![false, false, false, false]),
            ..Default::default()
        };
        let xs_m = xs.to_metric();
        let table = xs_m.generate_lookup_table(100);
        let q_m = 50_000.0 * CFS_TO_CMS;
        let (yc_m, _) = solve_critical_depth_with_options(
            Some(&xs_m),
            &table,
            q_m,
            CriticalDepthMethod::Parabolic,
            true,
            None,
            0.0001 * FT_TO_M,
            true,
        );
        let wc_ft = (100.0 * FT_TO_M + yc_m) / FT_TO_M;
        assert!(
            (wc_ft - 128.3881).abs() < 0.003,
            "CRIT_PAR on uniform-alpha trapezoid got {wc_ft:.4} ft vs HEC-RAS 128.3881 ft"
        );
        let wn_m = solve_normal_depth(Some(&xs_m), &table, q_m, 0.0020, Some(100.0 * FT_TO_M + yc_m));
        let wn_ft = wn_m / FT_TO_M;
        assert!(
            (wn_ft - 138.0889).abs() < 0.001,
            "STRWSE normal depth got {wn_ft:.4} ft vs HEC-RAS 138.0889 ft"
        );
    }

    #[test]
    fn crit_par_uses_hecras_flow_based_bank_height_floor() {
        // Verify Q-based floor breakpoints (1k, 10k, 50k, 100k, 500k cfs).
        let floor_ft = |q_cfs: f64| crit_par_bank_floor_m(q_cfs * CFS_TO_CMS) / FT_TO_M;
        assert!((floor_ft(1_000.0) - 1.5).abs() < 1e-9);
        assert!((floor_ft(1_001.0) - 2.5).abs() < 1e-9);
        assert!((floor_ft(10_000.0) - 2.5).abs() < 1e-9);
        assert!((floor_ft(10_001.0) - 5.0).abs() < 1e-9);
        assert!((floor_ft(50_000.0) - 5.0).abs() < 1e-9);
        assert!((floor_ft(50_001.0) - 12.5).abs() < 1e-9);
        assert!((floor_ft(100_000.0) - 12.5).abs() < 1e-9);
        assert!((floor_ft(100_001.0) - 25.0).abs() < 1e-9);
        assert!((floor_ft(500_000.0) - 25.0).abs() < 1e-9);
        assert!((floor_ft(500_001.0) - 100.0).abs() < 1e-9);

        // lad_A05_drawdown_vary RS 400 (z0=100.2, lb=5.0, rb=4.5, lob_w=50, rob_w=90).
        // With bank_height = 4.5 ft and Q > 10,000 cfs, HEC-RAS CRIT_PAR uses the 5.0 ft floor
        // (start depth 0.9 * 5.0 = 4.50 ft instead of 0.9 * 4.5 = 4.05 ft), converging to
        // 114.072 ft at Q = 18,000 cfs and 115.965 ft at Q = 24,300 cfs.
        let xs = CrossSection {
            station: 400.0,
            x: vec![0.0, 20.0, 70.0, 77.5, 97.5, 104.25, 194.25, 214.25],
            y: vec![200.2, 106.7, 105.2, 100.2, 100.2, 104.7, 105.9, 200.2],
            n_stations: vec![0.0, 70.0, 104.25],
            n_values: vec![0.045, 0.030, 0.095],
            unit_system: UnitSystem::USCustomary,
            is_overbank: Some(vec![true, true, false, false, false, false, true, true]),
            ..Default::default()
        };
        let xs_m = xs.to_metric();
        let table = xs_m.generate_lookup_table(100);
        for (q_cfs, hecras_wc_ft) in [(18_000.0, 114.072), (24_300.0, 115.965)] {
            let (yc_m, _) = solve_critical_depth_with_options(
                Some(&xs_m),
                &table,
                q_cfs * CFS_TO_CMS,
                CriticalDepthMethod::Parabolic,
                false,
                Some(10.0 * FT_TO_M),
                0.0001 * FT_TO_M,
                true,
            );
            let wc_ft = (100.2 * FT_TO_M + yc_m) / FT_TO_M;
            assert!(
                (wc_ft - hecras_wc_ft).abs() < 0.002,
                "RS 400 Q={q_cfs} CRIT_PAR got {wc_ft:.4} ft vs HEC-RAS {hecras_wc_ft:.3} ft"
            );
        }
    }

    #[test]
    fn crit_sec_two_minima_margin_and_crit_par_hv_guard() {
        // Compound two-minima section (b=14, ss=0.5, hb=10, w_ob=500, rise=0.1, n_ch=0.022, n_ob=0.080).
        // Under HEC-RAS Secant Critical Depth (critical_depth_method = 2), Q=2640 (dE=0.996 ft < 1 ft)
        // retains the lower in-channel minimum (109.21 ft), while Q=2660 (dE=1.042 ft > 1 ft)
        // switches to the upper overbank minimum (111.22 ft).
        let xs = CrossSection {
            station: 0.0,
            x: vec![0.0, 20.0, 520.0, 525.0, 539.0, 544.0, 1044.0, 1064.0],
            y: vec![160.0, 110.1, 110.0, 100.0, 100.0, 110.0, 110.1, 160.0],
            n_stations: vec![0.0, 520.0, 544.0],
            n_values: vec![0.080, 0.022, 0.080],
            unit_system: UnitSystem::USCustomary,
            is_overbank: Some(vec![true, true, false, false, false, false, true, true]),
            ..Default::default()
        };
        let xs_m = xs.to_metric();
        let table = xs_m.generate_lookup_table(100);
        for (q_cfs, hecras_wc_ft) in [(2640.0, 109.2109), (2660.0, 111.2161)] {
            let (yc_m, _) = solve_critical_depth_with_options(
                Some(&xs_m),
                &table,
                q_cfs * CFS_TO_CMS,
                CriticalDepthMethod::from_option(Some(2)),
                true,
                None,
                0.0001 * FT_TO_M,
                true,
            );
            let wc_ft = 100.0 + yc_m / FT_TO_M;
            assert!(
                (wc_ft - hecras_wc_ft).abs() < 0.01,
                "CRIT_SEC Q={q_cfs} got {wc_ft:.4} ft vs HEC-RAS {hecras_wc_ft:.4} ft"
            );
        }

        // Rectangular channel CRIT_PAR velocity-head guard: at Q=20,000 cfs, b=21.8 ft has
        // HV=14.92 ft (< 15 ft) so CRIT_PAR converges, whereas b=20.0 ft has HV=15.72 ft (> 15 ft)
        // so CRIT_PAR returns None and falls back to exact critical depth (31.4411 ft).
        let rect_e = |b_ft: f64, q_cfs: f64| {
            let b_m = b_ft * FT_TO_M;
            let q_m = q_cfs * CFS_TO_CMS;
            move |w: f64| {
                if w <= 1e-9 {
                    f64::INFINITY
                } else {
                    let a = b_m * w;
                    w + (q_m / a).powi(2) / (2.0 * G_METRIC)
                }
            }
        };
        assert!(parabolic_critical_depth(rect_e(21.8, 20_000.0), 0.0, 16.0 * FT_TO_M, 0.0001 * FT_TO_M).is_some());
        assert!(parabolic_critical_depth(rect_e(20.0, 20_000.0), 0.0, 16.0 * FT_TO_M, 0.0001 * FT_TO_M).is_none());

        // Compound section with bank_height = 5.0 ft (0.2 * 5.0 = 1.0 ft <= 1.0 ft): HEC-RAS
        // seeds CRIT_PAR at the section midpoint 0.5 * (y_min + 0.01 + y_max) = 130.005 ft.
        let comp = CrossSection {
            station: 0.0,
            x: vec![0.0, 20.0, 160.0, 167.5, 187.5, 198.0, 378.0, 398.0],
            y: vec![160.0, 107.5, 105.0, 100.0, 100.0, 107.0, 110.0, 160.0],
            n_stations: vec![0.0, 160.0, 198.0],
            n_values: vec![0.060, 0.024, 0.050],
            unit_system: UnitSystem::USCustomary,
            is_overbank: Some(vec![true, true, false, false, false, false, true, true]),
            ..Default::default()
        };
        let comp_m = comp.to_metric();
        let comp_table = comp_m.generate_lookup_table(100);
        for (q_cfs, hecras_wc_ft) in [(100.0, 100.8974), (10_000.0, 111.3443), (25_000.0, 114.6404)] {
            let (yc_m, _) = solve_critical_depth_with_options(
                Some(&comp_m),
                &comp_table,
                q_cfs * CFS_TO_CMS,
                CriticalDepthMethod::Parabolic,
                true,
                None,
                0.0001 * FT_TO_M,
                true,
            );
            let wc_ft = 100.0 + yc_m / FT_TO_M;
            assert!(
                (wc_ft - hecras_wc_ft).abs() <= 0.006,
                "CRIT_PAR midpoint seed Q={q_cfs} got {wc_ft:.4} ft vs HEC-RAS {hecras_wc_ft:.4} ft"
            );
        }
    }

    #[test]
    fn review_fixes_normal_depth_convex_levee_crit_tol_and_crit_par_fallback() {
        // 1. Convex compound section (4 m x 10 m channel + 1000 m overbanks, S = 0.0002,
        //    Q = 20..26 m^3/s): solve_normal_depth must not stall in regula falsi or fall back
        //    to critical depth (~1.4 m); it must converge to exact normal depth (~7.8..9.8 m).
        let convex_xs = CrossSection {
            station: 0.0,
            x: vec![0.0, 0.0, 1000.0, 1000.0, 1004.0, 1004.0, 2004.0, 2004.0],
            y: vec![20.0, 10.0, 10.0, 0.0, 0.0, 10.0, 10.0, 20.0],
            n_stations: vec![0.0, 1000.0, 1004.0],
            n_values: vec![0.04, 0.03, 0.04],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![true, true, false, false, false, false, true, true]),
            ..Default::default()
        };
        let convex_tbl = convex_xs.generate_lookup_table(100);
        let slope = 0.0002_f64;
        for q in [20.0_f64, 23.0, 26.0] {
            let wc = solve_critical_depth(&convex_xs, &convex_tbl, q);
            let yn = solve_normal_depth(Some(&convex_xs), &convex_tbl, q, slope, Some(wc));
            let k_got = geometry_row_at_elevation(&convex_tbl, Some(&convex_xs), yn, None, None).conveyance;
            let k_target = q / slope.sqrt();
            assert!(
                yn > 7.0 && (k_got - k_target).abs() <= 0.001 * k_target,
                "convex normal depth Q={q}: got yn={yn:.4} m (wc={wc:.4} m), K={k_got:.1} vs target {k_target:.1}"
            );
        }

        // 2. Depressed behind-levee compound section (Q = 4000 cfs, levees 108.0/109.5 ft, low
        //    overbanks 103.0 ft, matching lad_A09_levees_low_ground RS 0): dry-overbank levee
        //    cliff minimum must stay consistent across critical_tol values (no arbitrary jump at
        //    0.003 ft).
        let lev_xs = CrossSection {
            station: 0.0,
            x: vec![0.0, 20.0, 120.0, 210.0, 220.0, 230.0, 260.0, 270.0, 280.0, 370.0, 470.0, 490.0],
            y: vec![150.0, 103.5, 103.0, 103.0, 105.0, 100.0, 100.0, 105.0, 103.0, 103.0, 103.5, 150.0],
            n_stations: vec![0.0, 220.0, 270.0],
            n_values: vec![0.055, 0.030, 0.065],
            unit_system: UnitSystem::USCustomary,
            is_overbank: Some(vec![true, true, true, true, false, false, false, false, true, true, true, true]),
            ..Default::default()
        };
        let lev_m = lev_xs.to_metric();
        let lev_tbl = lev_m.generate_lookup_table_with_levees(
            100,
            Some((220.0 * FT_TO_M, Some(108.0 * FT_TO_M))),
            Some((270.0 * FT_TO_M, Some(109.5 * FT_TO_M))),
        );
        let wc_0029 = 100.0
            + solve_critical_depth_with_options(
                Some(&lev_m),
                &lev_tbl,
                4000.0 * CFS_TO_CMS,
                CriticalDepthMethod::Parabolic,
                true,
                None,
                0.0029 * FT_TO_M,
                true,
            )
            .0
                / FT_TO_M;
        let wc_0031 = 100.0
            + solve_critical_depth_with_options(
                Some(&lev_m),
                &lev_tbl,
                4000.0 * CFS_TO_CMS,
                CriticalDepthMethod::Parabolic,
                true,
                None,
                0.0031 * FT_TO_M,
                true,
            )
            .0
                / FT_TO_M;
        assert!(
            (wc_0029 - wc_0031).abs() < 1e-4 && (wc_0029 - 108.0).abs() < 0.01,
            "leveed critical_wsel must stay consistent across critical_tol: 0.0029->{wc_0029:.5}, 0.0031->{wc_0031:.5}"
        );

        // 3. Compound section where CRIT_PAR returns None due to HV > 15 ft (b = 14 ft, hb = 45 ft,
        //    overbanks at 145 ft, Q = 15,500 cfs): Parabolic fallback must use CRIT_SEC (1.0 ft
        //    multi-minimum margin, matching method 2 at ~133.65 ft) instead of minimum_energy_depth
        //    (which jumps +14.58 ft to ~148.23 ft when dE < 1.0 ft).
        let deep_comp = CrossSection {
            station: 0.0,
            x: vec![0.0, 20.0, 520.0, 520.0, 534.0, 534.0, 1034.0, 1054.0],
            y: vec![200.0, 145.1, 145.0, 100.0, 100.0, 145.0, 145.1, 200.0],
            n_stations: vec![0.0, 520.0, 534.0],
            n_values: vec![0.080, 0.022, 0.080],
            unit_system: UnitSystem::USCustomary,
            is_overbank: Some(vec![true, true, false, false, false, false, true, true]),
            ..Default::default()
        };
        let deep_m = deep_comp.to_metric();
        let deep_tbl = deep_m.generate_lookup_table(100);
        let q_deep = 15_500.0 * CFS_TO_CMS;
        let wc_par = 100.0
            + solve_critical_depth_with_options(
                Some(&deep_m),
                &deep_tbl,
                q_deep,
                CriticalDepthMethod::Parabolic,
                true,
                None,
                0.0001 * FT_TO_M,
                true,
            )
            .0
                / FT_TO_M;
        let wc_sec = 100.0
            + solve_critical_depth_with_options(
                Some(&deep_m),
                &deep_tbl,
                q_deep,
                CriticalDepthMethod::Secant,
                true,
                None,
                0.0001 * FT_TO_M,
                true,
            )
            .0
                / FT_TO_M;
        assert!(
            (wc_par - wc_sec).abs() < 0.01 && wc_par < 140.0,
            "CRIT_PAR HV>15 fallback must match CRIT_SEC: par={wc_par:.4} ft vs sec={wc_sec:.4} ft"
        );
    }

    #[test]
    fn supercritical_step_uses_computed_downstream_section_ce_coefficients() {
        // Supercritical standard step solves the downstream section (xs2) from upstream (xs1),
        // so HEC-RAS reads C_c / C_e from the computed downstream section.
        // Note: HEC-RAS applies C_e when velocity head decreases downstream (decelerating flow,
        // e.g. narrowing supercritical chute 24 -> 14 ft) and C_c when velocity head increases
        // downstream (accelerating flow, e.g. widening steep chute 14 -> 24 ft).
        let make_xs = |sta: f64, z0: f64, bw: f64, cc: f64, ce: f64| {
            let ss = 1.5;
            let d = 25.0;
            let ws = ss * d;
            CrossSection {
                station: sta,
                x: vec![0.0, ws, ws + bw, 2.0 * ws + bw],
                y: vec![z0 + d, z0, z0, z0 + d],
                n_stations: vec![0.0],
                n_values: vec![0.015],
                unit_system: UnitSystem::USCustomary,
                coeff_contraction: Some(cc),
                coeff_expansion: Some(ce),
                ..Default::default()
            }
        };
        let solve = |bw_up: f64, bw_dn: f64, s0: f64, up_ce: (f64, f64), dn_ce: (f64, f64)| {
            solve_steady(&SteadyInputs {
                cross_sections: vec![
                    make_xs(100.0, 10.0 + 100.0 * s0, bw_up, up_ce.0, up_ce.1),
                    make_xs(0.0, 10.0, bw_dn, dn_ce.0, dn_ce.1),
                ],
                flow_rate: 3500.0,
                regime: 1,
                upstream_bc_type: Some(2),
                upstream_bc_slope: Some(s0),
                std_step_tol: Some(0.0001),
                critical_tol: Some(0.0001),
                ..Default::default()
            })
            .wsel[1]
        };

        // 1. Decelerating supercritical flow (24 -> 14 ft): hv_dn < hv_up, so downstream C_e applies.
        let ce_dn05_up03 = solve(24.0, 14.0, 0.02, (0.1, 0.3), (0.1, 0.5));
        let ce_dn05_up05 = solve(24.0, 14.0, 0.02, (0.1, 0.5), (0.1, 0.5));
        let ce_dn01_up05 = solve(24.0, 14.0, 0.02, (0.1, 0.5), (0.1, 0.1));
        assert!(
            (ce_dn05_up03 - ce_dn05_up05).abs() < 1e-9,
            "supercritical step must use downstream C_e=0.5 regardless of upstream C_e: {ce_dn05_up03:.6} vs {ce_dn05_up05:.6}"
        );
        assert!(
            ce_dn05_up03 > ce_dn01_up05 + 0.05,
            "larger downstream C_e=0.5 must raise decelerating supercritical WSEL vs C_e=0.1: {ce_dn05_up03:.4} vs {ce_dn01_up05:.4}"
        );

        // 2. Accelerating supercritical flow (14 -> 24 ft): hv_dn > hv_up, so downstream C_c applies.
        let cc_dn03_up01 = solve(14.0, 24.0, 0.03, (0.1, 0.3), (0.3, 0.3));
        let cc_dn03_up03 = solve(14.0, 24.0, 0.03, (0.3, 0.3), (0.3, 0.3));
        let cc_dn01_up03 = solve(14.0, 24.0, 0.03, (0.3, 0.3), (0.1, 0.3));
        assert!(
            (cc_dn03_up01 - cc_dn03_up03).abs() < 1e-9,
            "supercritical step must use downstream C_c=0.3 regardless of upstream C_c: {cc_dn03_up01:.6} vs {cc_dn03_up03:.6}"
        );
        assert!(
            cc_dn03_up01 > cc_dn01_up03 + 0.005,
            "larger downstream C_c=0.3 must raise accelerating supercritical WSEL vs C_c=0.1: {cc_dn03_up01:.4} vs {cc_dn01_up03:.4}"
        );
    }

    /// Audit M-3: Verify every boundary of the centralized HEC-RAS level-6 log-derived constants
    /// (`CRIT_PAR` bank-floor table at 999..1M cfs, `CRIT_PAR` 15 ft velocity-head rejection,
    /// `CRIT_SEC` 1.0 ft / 0.50 ft margins, and `WSCHECK` 0.30 ft / 0.10 ft bounds).
    #[test]
    fn audit_m3_log_derived_crit_par_and_wscheck_boundaries() {
        let floor_ft = |q_cfs: f64| crit_par_bank_floor_m(q_cfs * CFS_TO_CMS) / FT_TO_M;
        let expected_breaks: &[(f64, f64)] = &[
            (10.0, 1.5),
            (999.0, 1.5),
            (1_000.0, 1.5),
            (1_001.0, 2.5),
            (9_999.0, 2.5),
            (10_000.0, 2.5),
            (10_001.0, 5.0),
            (49_999.0, 5.0),
            (50_000.0, 5.0),
            (50_001.0, 12.5),
            (99_999.0, 12.5),
            (100_000.0, 12.5),
            (100_001.0, 25.0),
            (499_999.0, 25.0),
            (500_000.0, 25.0),
            (500_001.0, 100.0),
            (2_000_000.0, 100.0),
        ];
        for &(q_cfs, exp_ft) in expected_breaks {
            assert!(
                (floor_ft(q_cfs) - exp_ft).abs() < 1e-9,
                "M-3 Q={q_cfs} cfs floor: got {}, exp {exp_ft}",
                floor_ft(q_cfs)
            );
        }

        // CRIT_PAR 15.0 ft velocity-head guard: narrow rectangular channel where hv_c = yc / 2.
        // At yc = 29.8 ft (hv = 14.9 ft < 15.0 ft) parabolic_critical_depth accepts;
        // at yc = 30.2 ft (hv = 15.1 ft > 15.0 ft) parabolic_critical_depth returns None (falls back to CRIT_SEC).
        let rect_energy = |b_ft: f64, q_cfs: f64| {
            let b = b_ft * FT_TO_M;
            let q = q_cfs * CFS_TO_CMS;
            move |w: f64| {
                if w <= 1e-6 {
                    f64::INFINITY
                } else {
                    let v = q / (b * w);
                    w + v * v / (2.0 * G_METRIC)
                }
            }
        };
        let q_below = (29.8_f64.powi(3) * 32.174 * 100.0).sqrt(); // b = 10 ft -> yc = 29.8 ft, hv = 14.9 ft
        let q_above = (30.2_f64.powi(3) * 32.174 * 100.0).sqrt(); // b = 10 ft -> yc = 30.2 ft, hv = 15.1 ft
        assert!(
            parabolic_critical_depth(rect_energy(10.0, q_below), 0.0, 25.0 * FT_TO_M, 0.0001 * FT_TO_M).is_some(),
            "M-3 CRIT_PAR must accept hv = 14.9 ft <= 15.0 ft"
        );
        assert!(
            parabolic_critical_depth(rect_energy(10.0, q_above), 0.0, 25.0 * FT_TO_M, 0.0001 * FT_TO_M).is_none(),
            "M-3 CRIT_PAR must reject hv = 15.1 ft > 15.0 ft and fall back to CRIT_SEC"
        );

        // Centralized SI/US consistency checks.
        assert!((HEC_CRIT_PAR_MAX_HV_M / FT_TO_M - 15.0).abs() < 1e-12);
        assert!((HEC_CRIT_SEC_MULTI_MIN_MARGIN_M / FT_TO_M - 1.0).abs() < 1e-12);
        assert!((HEC_CRIT_SEC_LEVEE_CLIFF_BARRIER_M / FT_TO_M - 0.50).abs() < 1e-12);
        assert!((HEC_SECANT_DE_GUARD_M / FT_TO_M - 0.01).abs() < 1e-12);
        assert!((HEC_MAX_ERROR_TOL / FT_TO_M - 0.30).abs() < 1e-12);
        assert!((HEC_SUPER_MIN_ERROR_TOL / FT_TO_M - 0.10).abs() < 1e-12);
    }

    /// Audit M-4 verification: Run the full B06 stepped-piers geometry steady, once with
    /// `StructureMemory` and once without. Every section across all 6 flows (150..15000 cfs,
    /// spanning the stepped pier transitions at 14.5/15.0 ft and overbank ineffective triggers)
    /// must agree within `0.001 ft`, and cache sizes must stay bounded.
    #[test]
    fn audit_m4_b06_steady_with_and_without_memory_agree_and_cache_is_bounded() {
        let rms: [f64; 10] = [2600.0, 2200.0, 1800.0, 1600.0, 1520.0, 1270.0, 950.0, 630.0, 320.0, 0.0];
        let lens: [(f64, f64, f64); 10] = [
            (460.0, 400.0, 350.0),
            (450.0, 400.0, 340.0),
            (230.0, 200.0, 175.0),
            (80.0, 80.0, 80.0),
            (290.0, 250.0, 215.0),
            (370.0, 320.0, 280.0),
            (360.0, 320.0, 275.0),
            (350.0, 310.0, 270.0),
            (370.0, 320.0, 280.0),
            (0.0, 0.0, 0.0),
        ];
        let secs: Vec<CrossSection> = rms
            .iter()
            .enumerate()
            .map(|(k, &rm)| {
                let z0 = 10.0 + 0.0006 * rm;
                let ineff = if k == 3 || k == 4 {
                    Some(IneffectiveFlowAreas {
                        left_blocks: vec![
                            crate::geometry::IneffectiveBlock {
                                station: 100.0,
                                elevation: z0 + 30.0,
                                start: None,
                                permanent: false,
                            },
                            crate::geometry::IneffectiveBlock {
                                station: 334.0,
                                elevation: z0 + 30.0,
                                start: Some(234.0),
                                permanent: false,
                            },
                        ],
                        right_blocks: vec![],
                    })
                } else {
                    None
                };
                CrossSection {
                    station: rm,
                    x: vec![0.0, 10.0, 140.0, 148.0, 176.0, 184.0, 324.0, 334.0],
                    y: vec![z0 + 50.0, z0 + 7.5, z0 + 5.0, z0, z0, z0 + 5.0, z0 + 7.0, z0 + 50.0],
                    n_stations: vec![0.0, 140.0, 184.0],
                    n_values: vec![0.065, 0.032, 0.055],
                    unit_system: UnitSystem::USCustomary,
                    is_overbank: Some(vec![true, true, false, false, false, false, true, true]),
                    blocked_obstructions: None,
                    coeff_contraction: Some(if k == 3 || k == 4 { 0.3 } else { 0.1 }),
                    coeff_expansion: Some(if k == 3 || k == 4 { 0.5 } else { 0.3 }),
                    ineffective_flow_areas: ineff,
                    guide_banks: None,
                }
            })
            .collect();
        let make_inputs = |q: f64, mem: Option<std::sync::Arc<crate::solvers::memory::StructureMemory>>| {
            let z_br = 10.0 + 0.0006 * 1560.0;
            SteadyInputs {
                cross_sections: secs.clone(),
                flow_rate: q,
                downstream_bc_type: Some(2),
                downstream_bc_slope: Some(0.0006),
                reach_lengths_left: Some(lens.iter().map(|v| v.0).collect()),
                reach_lengths_right: Some(lens.iter().map(|v| v.2).collect()),
                bridge_stations: Some(vec![1560.0]),
                bridge_upstream_distances: Some(vec![20.0]),
                bridge_lengths: Some(vec![40.0]),
                bridge_deck_stations: Some(vec![vec![0.0, 100.0, 100.0, 234.0, 234.0, 334.0]]),
                bridge_deck_high_elevations: Some(vec![vec![z_br + 33.0; 6]]),
                bridge_deck_low_elevations: Some(vec![vec![0.0, 0.0, z_br + 30.0, z_br + 30.0, 0.0, 0.0]]),
                bridge_low_flow_methods: Some(vec![7]),
                bridge_high_flow_methods: Some(vec![1]),
                bridge_pier_drag_coeffs: Some(vec![2.0]),
                bridge_yarnell_coeffs: Some(vec![1.05]),
                bridge_pier_stations: Some(vec![vec![130.0, 162.0, 196.0]]),
                bridge_pier_stations_downstream: Some(vec![vec![130.0, 162.0, 196.0]]),
                bridge_pier_width_elevations: Some(vec![vec![
                    vec![10.0, 16.0, 16.5, 45.0],
                    vec![8.0, 14.5, 15.0, 45.0],
                    vec![10.0, 16.0, 16.5, 45.0],
                ]]),
                bridge_pier_width_values: Some(vec![vec![
                    vec![5.0, 5.0, 3.0, 3.0],
                    vec![6.0, 6.0, 4.0, 4.0],
                    vec![5.0, 5.0, 3.0, 3.0],
                ]]),
                std_step_tol: Some(0.0001),
                critical_tol: Some(0.0001),
                max_std_step_trials: Some(40),
                structure_memory: mem,
                ..Default::default()
            }
        };
        let shared_mem = std::sync::Arc::new(crate::solvers::memory::StructureMemory::default());
        for &q in &[150.0, 600.0, 1800.0, 4500.0, 9000.0, 15000.0] {
            let exact = solve_steady(&make_inputs(q, None));
            let cached = solve_steady(&make_inputs(q, Some(shared_mem.clone())));
            for (i, (&w_ex, &w_mem)) in exact.wsel.iter().zip(cached.wsel.iter()).enumerate() {
                let diff = (w_ex - w_mem).abs();
                assert!(
                    diff <= 0.001,
                    "M-4 B06 Q={q} sec {i}: exact={w_ex:.5}, memory={w_mem:.5} (diff {diff:.5} > 0.001 ft)"
                );
            }
        }
        // Also verify every individual low-flow method (Yarnell, Momentum, Energy, Highest) agrees
        // within 0.001 ft at Q=1800 (where critical depth sits near the stepped pier & bank break).
        for &m in &[1, 2, 3, 7] {
            let mut i_ex = make_inputs(1800.0, None);
            let mut i_cm = make_inputs(1800.0, Some(shared_mem.clone()));
            i_ex.bridge_low_flow_methods = Some(vec![m]);
            i_cm.bridge_low_flow_methods = Some(vec![m]);
            let r_ex = solve_steady(&i_ex);
            let r_cm = solve_steady(&i_cm);
            assert!(
                (r_ex.wsel[3] - r_cm.wsel[3]).abs() <= 0.001,
                "M-4 B06 Q=1800 method={m}: exact={:.5}, memory={:.5}",
                r_ex.wsel[3], r_cm.wsel[3]
            );
        }
        let (props_len, crit_len) = shared_mem.cache_sizes();
        assert!(props_len > 0 && props_len <= crate::solvers::memory::StructureMemory::MAX_PROPS_ENTRIES);
        assert!(crit_len <= crate::solvers::memory::StructureMemory::MAX_CRITICAL_ENTRIES);
    }

    /// Audit H-1: Standard bridges without `bridge_computation_methods` default to the four-section
    /// engine, while legacy workspace bridges specifying opening-only features (deck vents,
    /// embankment profiles, explicit cuts, or scalar abutment widths without elevation profiles)
    /// route to the opening method so geometry is never silently dropped.
    #[test]
    fn audit_h1_opening_only_features_route_without_dropping_geometry() {
        let mut standard = SteadyInputs::default();
        standard.bridge_stations = Some(vec![50.0]);
        standard.bridge_low_chords = Some(vec![5.0]);
        standard.bridge_high_chords = Some(vec![7.0]);
        assert!(bridge_uses_four_sections(&standard, 0));

        let mut with_scalar_abut = standard.clone();
        with_scalar_abut.bridge_abutment_left_widths = Some(vec![10.0]);
        assert!(!bridge_uses_four_sections(&with_scalar_abut, 0));

        // Sloping profile abutments ARE modeled by FourSectionBridge -> still defaults to four-section.
        let mut with_profile_abut = with_scalar_abut.clone();
        with_profile_abut.bridge_abutment_left_top_profile_stations = Some(vec![vec![0.0, 10.0]]);
        with_profile_abut.bridge_abutment_left_top_profile_elevations = Some(vec![vec![7.0, 2.0]]);
        assert!(bridge_uses_four_sections(&with_profile_abut, 0));

        // Explicit `Some(1)` overrides even when scalar abutment widths are present.
        let mut explicit_four = with_scalar_abut.clone();
        explicit_four.bridge_computation_methods = Some(vec![1]);
        assert!(bridge_uses_four_sections(&explicit_four, 0));

        let mut with_vents = standard.clone();
        with_vents.bridge_deck_vent_widths = Some(vec![vec![2.0]]);
        assert!(!bridge_uses_four_sections(&with_vents, 0));
    }

    /// Stage F03 (Wailupe Hind Drive .59*): in mixed flow, when a supercritical Class C bridge
    /// exits into a compound downstream bounding section whose subcritical pass defaulted to
    /// critical depth (`!sub_valid`), the section only adopts the supercritical bridge exit if its
    /// specific force exceeds the critical-depth specific force. When the compound floodplain at
    /// critical depth carries greater total force than the in-channel supercritical jet, HEC-RAS
    /// keeps the critical depth at the downstream bounding section and restarts supercritical flow
    /// from critical depth into the reach below.
    #[test]
    fn stage_f03_mixed_flow_bridge_exit_respects_compound_critical_force() {
        // Steep approach (slope 0.04) -> bridge -> steep downstream reach (slope 0.04).
        // Downstream bounding section (station 40) has a wide low floodplain bench just below
        // critical depth so critical depth's hydrostatic force exceeds the in-channel supercritical
        // bridge exit jet's specific force.
        let steep_rect = |station: f64, z: f64| CrossSection {
            station,
            x: vec![0.0, 0.0, 4.0, 4.0],
            y: vec![z + 6.0, z, z, z + 6.0],
            n_stations: vec![0.0],
            n_values: vec![0.025],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![false; 4]),
            blocked_obstructions: None,
            coeff_contraction: Some(0.1),
            coeff_expansion: Some(0.3),
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let wide_bench = |station: f64, z: f64| CrossSection {
            // 4 m main channel (bed z, n=0.025) + 200 m rough left floodplain bench at z + 0.60 m
            // (n=0.25) so critical depth stays above the bench and carries larger hydrostatic +
            // momentum specific force than the shallow in-channel supercritical bridge exit jet.
            station,
            x: vec![0.0, 0.0, 200.0, 200.0, 204.0, 204.0],
            y: vec![z + 6.0, z + 0.60, z + 0.60, z, z, z + 6.0],
            n_stations: vec![0.0, 200.0],
            n_values: vec![0.25, 0.025],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![true, true, false, false, false, false]),
            blocked_obstructions: None,
            coeff_contraction: Some(0.1),
            coeff_expansion: Some(0.3),
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let cross_sections = vec![
            steep_rect(100.0, 4.0),
            steep_rect(70.0, 2.8),
            steep_rect(55.0, 2.2), // upstream bounding section
            wide_bench(40.0, 1.6), // downstream bounding section (wide rough bench)
            steep_rect(10.0, 0.4),
            steep_rect(0.0, 0.0),
        ];
        let inputs = SteadyInputs {
            cross_sections,
            flow_rate: 15.0,
            regime: 2, // mixed flow
            upstream_bc_type: Some(1), // critical depth upstream
            downstream_bc_type: Some(1), // critical depth downstream
            bridge_stations: Some(vec![47.5]),
            bridge_low_chords: Some(vec![10.0]),
            bridge_high_chords: Some(vec![11.0]),
            bridge_lengths: Some(vec![8.0]),
            bridge_computation_methods: Some(vec![1]),
            ..Default::default()
        };

        let res = solve_steady(&inputs);
        let crit_ds = res.critical_wsel[3];
        let wsel_ds = res.wsel[3];
        assert!(
            res.wsel[2] < res.critical_wsel[2] - 0.05,
            "expected supercritical approach at idx 2: ws={:.3}, crit={:.3}",
            res.wsel[2],
            res.critical_wsel[2]
        );
        assert!(
            wsel_ds >= crit_ds - 1e-3,
            "expected downstream bounding section idx 3 to hold critical/subcritical force ({:.3} >= {:.3})",
            wsel_ds,
            crit_ds
        );
    }

    #[test]
    fn supercritical_4x_positive_divergence_escapes_stalled_phase1_steps() {
        // Steep trapezoidal reach where Trial 0 starts slightly above the physical supercritical
        // root (err > 0) and slow 0.7-damped Phase 1 steps (|de| < 0.01 ft) grow to >= 4x best_err.
        // Mirroring HEC-RAS WAILUPE RS 1.09* iter 8->9, the err > 0 4x divergence escape must fire
        // even when |de| < 0.01 ft, jumping to 70% of damped depth above bed and converging to
        // within 0.01 ft of the exact tight-tolerance supercritical root.
        let make_xs = |station: f64, z: f64| CrossSection {
            station,
            x: vec![0.0, 10.0, 20.0, 30.0],
            y: vec![z + 10.0, z, z, z + 10.0],
            n_stations: vec![0.0],
            n_values: vec![0.035],
            unit_system: UnitSystem::Metric,
            is_overbank: None,
            blocked_obstructions: None,
            coeff_contraction: Some(0.1),
            coeff_expansion: Some(0.3),
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let base = SteadyInputs {
            cross_sections: vec![make_xs(30.0, 1.08), make_xs(15.0, 0.54), make_xs(0.0, 0.0)],
            flow_rate: 120.0,
            regime: 1, // supercritical
            upstream_bc_type: Some(1), // critical depth upstream
            ..Default::default()
        };
        let default_res = solve_steady(&base);
        let tight_res = solve_steady(&SteadyInputs {
            std_step_tol: Some(0.0001 * FT_TO_M),
            ..base
        });
        for i in 1..3 {
            assert!(
                default_res.wsel[i] < default_res.critical_wsel[i],
                "idx {i} must remain supercritical ({:.4} < {:.4})",
                default_res.wsel[i],
                default_res.critical_wsel[i]
            );
            assert!(
                (default_res.wsel[i] - tight_res.wsel[i]).abs() <= 0.01 * FT_TO_M,
                "idx {i} default-tol supercritical step ({:.5} m) drifted from tight-tol root ({:.5} m)",
                default_res.wsel[i],
                tight_res.wsel[i]
            );
        }
    }

    #[test]
    fn subcritical_phase2_probe_escapes_flat_overbank_stall() {
        // Compound channel with a wide rough left overbank bench (n=0.12) above a smooth main
        // channel (n=0.035), where sudden overbank wetting produces a flat residual slope
        // (|de| < 0.01 ft through Phase 1) and Phase 2 (iter >= 10, unbracketed) adds
        // +/- 0.10 ft to both 0.7*err and secant steps (WAILUPE.LOG RS .595/.6*, .322857*, 0.09).
        let make_compound = |station: f64, z: f64| CrossSection {
            station,
            x: vec![0.0, 0.0, 120.0, 120.0, 132.0, 132.0],
            y: vec![z + 8.0, z + 2.4, z + 2.4, z, z, z + 8.0],
            n_stations: vec![0.0, 120.0],
            n_values: vec![0.12, 0.035],
            unit_system: UnitSystem::Metric,
            is_overbank: Some(vec![true, true, false, false, false, false]),
            blocked_obstructions: None,
            coeff_contraction: Some(0.1),
            coeff_expansion: Some(0.3),
            ineffective_flow_areas: None,
            guide_banks: None,
        };
        let base = SteadyInputs {
            cross_sections: vec![
                make_compound(30.0, 0.30),
                make_compound(15.0, 0.15),
                make_compound(0.0, 0.0),
            ],
            flow_rate: 95.0,
            regime: 0, // subcritical
            downstream_wsel: Some(2.65),
            ..Default::default()
        };
        let default_res = solve_steady(&base);
        let tight_res = solve_steady(&SteadyInputs {
            std_step_tol: Some(0.0001 * FT_TO_M),
            ..base
        });
        for i in 0..3 {
            assert!(
                default_res.wsel[i] > default_res.critical_wsel[i],
                "idx {i} must remain subcritical ({:.4} > {:.4})",
                default_res.wsel[i],
                default_res.critical_wsel[i]
            );
            assert!(
                (default_res.wsel[i] - tight_res.wsel[i]).abs() <= 0.01 * FT_TO_M,
                "idx {i} default-tol subcritical step ({:.5} m) drifted from tight-tol root ({:.5} m)",
                default_res.wsel[i],
                tight_res.wsel[i]
            );
        }
    }
}
