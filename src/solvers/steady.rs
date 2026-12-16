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
    /// Bridge computation per bridge: 0 = single interval between the faces (default),
    /// 1 = HEC-RAS four-section method between the cross sections above and below the bridge.
    /// With 1, deck and pier stations are cross-section stations.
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
    /// WSPRO contracted-opening discharge coefficient C per bridge (typical 0.7–0.9).
    #[serde(default)]
    pub bridge_wspro_coeffs: Option<Vec<f64>>,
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
    /// Pier centerline stations across opening per bridge `[bridge][pier]` (deck station frame).
    #[serde(default)]
    pub bridge_pier_stations: Option<Vec<Vec<f64>>>,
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
    /// 1 = average friction slope, 2 = geometric mean, 3 = harmonic mean.
    #[serde(default)]
    pub friction_slope_method: Option<u8>,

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
    /// energy method, with friction, contraction and expansion losses across the junction.
    #[serde(default)]
    pub junction_method: Option<i32>,
    /// Distance from the tributary's last section to the junction section, for the energy method.
    /// The main-stem distance is the station difference.
    #[serde(default)]
    pub junction_tributary_length: Option<f64>,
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
}

impl GeometryTable {
    /// Calculates momentum force (Specific Force) M = Q^2 / (g * A) + A * y_bar
    pub fn calculate_specific_force(&self, elev: f64, q: f64) -> f64 {
        let row = self.interpolate(elev);
        if row.area < 1e-6 {
            return f64::INFINITY;
        }
        let area_moment = self.calculate_area_moment(elev);
        (q * q) / (G_METRIC * row.area) + area_moment
    }
}

/// Depth of minimum specific energy `y + αQ²/(2gA²)`, or `None` when it is not inside the table.
///
/// Overbanks make α change with depth and can give several local minima; as in HEC-RAS the one
/// with the lowest energy is used.
fn minimum_energy_depth(table: &GeometryTable, q: f64) -> Option<f64> {
    let energy = |elev: f64| {
        let row = table.interpolate(elev);
        let area = flow_area_for_row(&row);
        if area < 1e-6 {
            return f64::INFINITY;
        }
        elev + row.alpha * (q / area).powi(2) / (2.0 * G_METRIC)
    };
    let rows = &table.rows;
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

/// `table` with the ineffective areas, obstructions and guide banks of `xs` applied to every row.
fn effective_table(table: &GeometryTable, xs: &CrossSection) -> GeometryTable {
    let row = |r: &GeometryRow| geometry_row_at_elevation(table, Some(xs), r.elevation, None, None);
    GeometryTable { rows: table.rows.iter().map(row).collect(), ..table.clone() }
}

/// Solves critical depth (yc) relative to bottom elevation for a cross section lookup table.
pub fn solve_critical_depth_table(table: &GeometryTable, q: f64) -> f64 {
    if table.rows.is_empty() {
        return 0.0;
    }
    // With α = 1 and no clipped area, minimum energy is the Froude condition solved below.
    if q.abs() > 1e-9
        && table
            .rows
            .iter()
            .any(|row| row.alpha > 1.0 + 1e-9 || row.active_area + 1e-6 < row.area)
    {
        if let Some(depth) = minimum_energy_depth(table, q) {
            return depth;
        }
    }
    let y_min = table.rows[0].elevation;
    let y_max = table.rows[table.rows.len() - 1].elevation;
    let survey_depth = (y_max - y_min).max(1.0);

    let mut low = 0.0;
    // Allow searching up to 3× the survey depth above the survey top so that
    // critical depth can be found even when Q exceeds the surveyed section limits.
    let mut high = (survey_depth * 4.0).max(10.0);
    let mut best_yc = 0.0;

    for _ in 0..60 {
        let mid = 0.5 * (low + high);
        let elev = y_min + mid;
        let row = table.interpolate(elev);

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
    best_yc
}

/// Solves critical depth (yc) relative to bottom elevation for a cross section.
pub fn solve_critical_depth(_xs: &CrossSection, table: &GeometryTable, q: f64) -> f64 {
    solve_critical_depth_table(table, q)
}

/// Solves normal depth (yn) for a given cross section lookup table using bisection search.
/// Returns absolute WSEL in metric.
pub fn solve_normal_depth_table(table: &GeometryTable, q: f64, slope: f64) -> f64 {
    if table.rows.is_empty() {
        return 0.0;
    }
    let slope_val = if slope <= 0.0 { 0.01 } else { slope };
    let target_k = q.abs() / slope_val.sqrt();

    let y_min = table.rows[0].elevation;
    let y_max = table.rows[table.rows.len() - 1].elevation;
    let survey_depth = (y_max - y_min).max(1.0);

    let mut low = y_min;
    // Allow the bisection to search above the top of the survey table.
    // Previously clamped to y_max, which caused a snap when Q required normal
    // depth above the surveyed section (the extrapolated conveyance now grows
    // correctly, so we need to search there too).
    let mut high = y_max + 3.0 * survey_depth;
    let mut best_y = y_min;

    for _ in 0..60 {
        let mid = 0.5 * (low + high);
        let row = table.interpolate(mid);
        if row.conveyance < target_k {
            low = mid;
        } else {
            high = mid;
        }
        best_y = mid;
    }
    best_y
}

/// Interpolates stage-discharge coordinates to find boundary WSEL at flow rate Q (in user units).
/// Returns WSEL in user units, or None if coordinates are empty/invalid.
pub fn interpolate_rating_curve(q: f64, rating_q: &[f64], rating_wsel: &[f64]) -> Option<f64> {
    if rating_q.is_empty() || rating_wsel.is_empty() {
        return None;
    }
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

/// Section next to a culvert, with `channel_area` set to the area that gives its velocity head as
/// `(Q / area)^2 / 2g`. A section with its own ineffective areas uses its active area and its
/// velocity distribution; any other section uses the channel alone.
fn culvert_face_row(table: &GeometryTable, xs: Option<&CrossSection>, elev: f64) -> GeometryRow {
    let areas = xs.and_then(|xs| xs.ineffective_flow_areas.as_ref());
    if !areas.is_some_and(|a| a.is_configured()) {
        return table.interpolate(elev);
    }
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
}

impl FrictionSlopeMethod {
    pub fn from_option(v: Option<u8>) -> Self {
        match v {
            Some(1) => Self::AverageSlope,
            Some(2) => Self::GeometricMean,
            Some(3) => Self::HarmonicMean,
            _ => Self::AverageConveyance,
        }
    }

    /// Representative friction slope, or `None` when there is no conveyance to average.
    fn slope(self, q1: f64, k1: f64, q2: f64, k2: f64) -> Option<f64> {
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
        Some(match self {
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
    let row1 = interpolate_step_row(table1, xs1, ineffective1, y1);
    let area1 = step_flow_area(&row1, use_channel1, ineffective1);
    if area1 < 1e-6 {
        return None;
    }
    let hv1 = row1.alpha * (q1 * q1) / (2.0 * G_METRIC * area1 * area1);
    let k1 = row1.conveyance;

    let target_residual = |y2: f64| -> Option<f64> {
        let row2 = interpolate_step_row(table2, xs2, ineffective2, y2);
        let area2 = step_flow_area(&row2, use_channel2, ineffective2);
        if area2 < 1e-6 {
            return None;
        }
        let hv2 = row2.alpha * (q2 * q2) / (2.0 * G_METRIC * area2 * area2);
        let k2 = row2.conveyance;

        let sf = reach.friction.slope(q1, k1, q2, k2)?;
        let hf = reach.weighted_length(q1, &row1, q2, &row2) * sf;

        let (hv_upstream, hv_downstream) = if is_subcritical { (hv2, hv1) } else { (hv1, hv2) };
        let c_ec = if hv_downstream > hv_upstream {
            reach.contraction
        } else {
            reach.expansion
        };
        let ho = c_ec * (hv2 - hv1).abs();

        if is_subcritical {
            // Upstream step: H2 = H1 + hf + ho
            Some(y2 + hv2 - (y1 + hv1 + hf + ho))
        } else {
            // Downstream step: H2 = H1 - hf - ho
            Some(y2 + hv2 - (y1 + hv1 - hf - ho))
        }
    };


    // Define search bounds based on flow regime to prevent conjugate depth crossing
    let upstream_has_reach_modifiers =
        xs2.is_some_and(|xs| section_needs_dynamic_geometry(xs, ineffective2));
    // Critical depth already allows for the section's own ineffective areas, but not for an
    // override, which can put it higher than `yc2`.
    let subcritical_floor = if ineffective2.is_some_and(|i| i.is_configured()) {
        y1.max(z2_min + 1e-5)
    } else {
        z2_min + yc2 + 1e-5
    };
    let (mut low, mut high) = if is_subcritical {
        let l = subcritical_floor;
        let h = y1.max(z2_min + yc2) + 20.0;
        (l, h)
    } else {
        let l = z2_min + 1e-5;
        let h = z2_min + yc2 - 1e-5;
        (l, h)
    };

    let mut res_low = loop {
        match target_residual(low) {
            Some(r) => break r,
            None if is_subcritical => {
                low += 0.05;
                if low >= high {
                    return None;
                }
            }
            None => return None,
        }
    };
    let mut res_high = loop {
        match target_residual(high) {
            Some(r) => break r,
            None if is_subcritical => {
                high -= 0.05;
                if high <= low {
                    return None;
                }
            }
            None => return None,
        }
    };

    if res_low * res_high > 0.0 {
        if is_subcritical {
            // Expand subcritical upper bound if needed
            for _ in 0..5 {
                high += 20.0;
                if let Some(r_high) = target_residual(high) {
                    res_high = r_high;
                    if res_low * res_high <= 0.0 {
                        break;
                    }
                }
            }
            // Ineffective / low-conveyance reaches: scan upward from known downstream stage
            if res_low * res_high > 0.0 {
                let mut scan_base = subcritical_floor;
                if let Some(mut r_base) = target_residual(scan_base) {
                    let mut scan_top = scan_base;
                    for _ in 0..160 {
                        scan_top += 0.1;
                        if let Some(r_top) = target_residual(scan_top) {
                            if r_base * r_top <= 0.0 {
                                low = scan_base;
                                high = scan_top;
                                res_low = r_base;
                                res_high = r_top;
                                break;
                            }
                            scan_base = scan_top;
                            r_base = r_top;
                        }
                    }
                }
            }
        }
        if res_low * res_high > 0.0 {
            if is_subcritical && upstream_has_reach_modifiers {
                let mut best_y = subcritical_floor;
                let mut best_abs = f64::INFINITY;
                let mut y_try = best_y;
                for _ in 0..250 {
                    if let Some(r) = target_residual(y_try) {
                        let abs_r = r.abs();
                        if abs_r < best_abs {
                            best_abs = abs_r;
                            best_y = y_try;
                        }
                        if abs_r < 1e-6 {
                            return Some(y_try);
                        }
                    }
                    y_try += 0.05;
                }
                if best_abs < 0.05 {
                    return Some(best_y);
                }
            }
            return Some(z2_min + yc2);
        }
    }

    let mut best_y = 0.5 * (low + high);
    for _ in 0..50 {
        let mid = 0.5 * (low + high);
        let res_mid = match target_residual(mid) {
            Some(r) => r,
            None => {
                high = mid;
                continue;
            }
        };

        if res_mid.abs() < 1e-8 {
            best_y = mid;
            break;
        }

        if is_subcritical {
            if res_mid < 0.0 {
                low = mid;
            } else {
                high = mid;
            }
        } else {
            if res_mid > 0.0 {
                low = mid;
            } else {
                high = mid;
            }
        }
        best_y = mid;
    }

    // Ineffective areas and levees switch on at one elevation, so the search can close in on the
    // jump there instead of a level that balances. Look for the balance above it, then below.
    let balanced = |y: f64| target_residual(y).is_some_and(|r| r.abs() < 1e-3);
    if is_subcritical && !balanced(best_y) {
        let floor = z2_min + yc2;
        let scan = |direction: f64, limit: f64| {
            let mut a = best_y + direction * 1e-4;
            let mut ra = target_residual(a)?;
            // At most 50 m: a runaway level would otherwise never reach the limit.
            for _ in 0..2500 {
                if direction * (limit - a) <= 0.0 {
                    break;
                }
                let b = a + direction * 0.02;
                let rb = target_residual(b)?;
                if ra * rb <= 0.0 {
                    let (mut lo, mut hi) = (a, b);
                    for _ in 0..40 {
                        let mid = 0.5 * (lo + hi);
                        if target_residual(mid)? * ra > 0.0 {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                    return Some(0.5 * (lo + hi)).filter(|&y| balanced(y));
                }
                (a, ra) = (b, rb);
            }
            None
        };
        if let Some(y) = scan(1.0, best_y + 5.0).or_else(|| scan(-1.0, floor)) {
            return Some(y);
        }
    }

    Some(best_y)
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

/// Whether bridge `b_idx` uses the HEC-RAS four-section method.
pub(crate) fn bridge_uses_four_sections(inputs: &SteadyInputs, b_idx: usize) -> bool {
    inputs.bridge_computation_methods.as_ref().and_then(|v| v.get(b_idx)) == Some(&1)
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
    let piers = pick(&inputs.bridge_pier_stations, b_idx)
        .unwrap_or_default()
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
        .collect();

    let abutments = [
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
    if reversed {
        std::mem::swap(&mut deck_up, &mut deck_down);
        lengths.reverse();
    }
    let shape = crate::solvers::bridge::PierShape::from_i32(
        pick(&inputs.bridge_pier_shapes, b_idx).unwrap_or(0),
    );
    let positive = |v: &Option<Vec<f64>>| pick(v, b_idx).filter(|&x| x > 0.0);
    let weir = positive(&inputs.bridge_weir_coeffs);
    FourSectionBridge {
        upstream,
        downstream,
        deck_up,
        deck_down,
        piers,
        abutments,
        lengths,
        contraction: reach.contraction,
        expansion: reach.expansion,
        low_flow: match pick(&inputs.bridge_low_flow_methods, b_idx).unwrap_or(0) {
            1 => LowFlowChoice::Yarnell,
            2 => LowFlowChoice::Momentum,
            5 => LowFlowChoice::Highest { momentum: true, yarnell: false },
            6 => LowFlowChoice::Highest { momentum: false, yarnell: true },
            7 => LowFlowChoice::Highest { momentum: true, yarnell: true },
            _ => LowFlowChoice::Energy,
        },
        high_flow_energy: pick(&inputs.bridge_high_flow_methods, b_idx) == Some(1),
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
        min_weir_elevation: positive(&inputs.bridge_min_weir_elevations).map(|z| z * scale),
        critical_levels: Default::default(),
    }
}

/// Runs the steady-state water surface profile solver.
pub fn solve_steady(inputs: &SteadyInputs) -> SteadyResult {
    let inputs = crate::solvers::bridge_roadway_compose::composed_steady_inputs(inputs);
    if crate::solvers::junction::has_tributary_junction(&inputs) {
        return crate::solvers::junction::solve_steady_junction(&inputs);
    }
    solve_steady_single_reach(&inputs)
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

    let num_slices = inputs.num_slices.unwrap_or(100);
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
    let tables: Vec<GeometryTable> = xs_with_indices.iter().map(|(orig_idx, xs)| {
        let left_sta = inputs.levee_left_stations.as_ref().and_then(|v| v.get(*orig_idx).copied()).filter(|&s| s > 0.0);
        let left_elev = inputs.levee_left_elevations.as_ref().and_then(|v| v.get(*orig_idx).copied()).filter(|&e| e > 0.0);
        let right_sta = inputs.levee_right_stations.as_ref().and_then(|v| v.get(*orig_idx).copied()).filter(|&s| s > 0.0);
        let right_elev = inputs.levee_right_elevations.as_ref().and_then(|v| v.get(*orig_idx).copied()).filter(|&e| e > 0.0);
        
        let left_levee = left_sta.map(|s| {
            let s_m = if raw_units == UnitSystem::USCustomary { s * FT_TO_M } else { s };
            let e_m = left_elev.map(|e| if raw_units == UnitSystem::USCustomary { e * FT_TO_M } else { e });
            (s_m, e_m)
        });
        let right_levee = right_sta.map(|s| {
            let s_m = if raw_units == UnitSystem::USCustomary { s * FT_TO_M } else { s };
            let e_m = right_elev.map(|e| if raw_units == UnitSystem::USCustomary { e * FT_TO_M } else { e });
            (s_m, e_m)
        });

        xs.generate_lookup_table_with_levees(num_slices, left_levee, right_levee)
    }).collect();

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
                if limit > 0.0 && dx > limit {
                    let num_spaces = (dx / limit).ceil() as usize;
                    let ds = dx / num_spaces as f64;
                    for k in 1..num_spaces {
                        let t = k as f64 / num_spaces as f64;
                        let s_interp = xs_list[i].station - k as f64 * ds;

                        let (t_interp, z_interp, xs_opt) = crate::geometry::densify_interior_node(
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
    crate::solvers::bridge_interior::refresh_original_to_densified(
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

    const STATION_TOL: f64 = 1e-4;
    let mut densified_q = Vec::with_capacity(densified_stations.len());
    for &s in &densified_stations {
        let mut q_val = q_sorted[0];
        for i in 0..m {
            if xs_list[i].station >= s - STATION_TOL {
                q_val = q_sorted[i];
            } else {
                break;
            }
        }
        densified_q.push(q_val);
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
    let mut unbalanced_nodes = std::collections::BTreeSet::new();

    // Calculate critical depths and elevations for the densified grid
    let ycs: Vec<f64> = densified_tables
        .iter()
        .enumerate()
        .map(|(idx, table)| {
            let q_local_mag = densified_q[idx].abs();
            let effective = densified_xs[idx]
                .as_ref()
                .filter(|xs| section_needs_dynamic_geometry(xs, None))
                .map(|xs| effective_table(table, xs));
            solve_critical_depth_table(effective.as_ref().unwrap_or(table), q_local_mag)
        })
        .collect();
    let critical_wsels: Vec<f64> = densified_z_mins
        .iter()
        .zip(&ycs)
        .map(|(&z, &yc)| z + yc)
        .collect();

    let regime = inputs.regime; // 0=Subcritical, 1=Supercritical, 2=Mixed
    let mut wsel_metric = vec![0.0; dm];

    // Boundary conditions in metric
    let ds_bc_type = inputs.downstream_bc_type.unwrap_or(0);
    let ds_wsel_metric = match ds_bc_type {
        1 => Some(critical_wsels[dm - 1]),
        2 => {
            let slope = inputs.downstream_bc_slope.unwrap_or(0.01);
            let q_local = densified_q[dm - 1];
            Some(solve_normal_depth_table(
                &densified_tables[dm - 1],
                q_local,
                slope,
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
            Some(solve_normal_depth_table(&densified_tables[0], q_local, slope))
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
    let mut culvert_control_types: Option<Vec<String>> =
        culvert_count.map(|n| vec![String::new(); n]);
    let mut culvert_wsel_inlet: Option<Vec<f64>> = culvert_count.map(|n| vec![0.0; n]);
    let mut culvert_wsel_outlet: Option<Vec<f64>> = culvert_count.map(|n| vec![0.0; n]);
    let mut culvert_q_barrels: Option<Vec<f64>> = culvert_count.map(|n| vec![0.0; n]);
    let mut culvert_q_weirs: Option<Vec<f64>> = culvert_count.map(|n| vec![0.0; n]);
    let mut culvert_barrel_depths: Option<Vec<f64>> = culvert_count.map(|n| vec![0.0; n]);
    let mut culvert_barrel_velocities: Option<Vec<f64>> = culvert_count.map(|n| vec![0.0; n]);
    let mut culvert_barrel_froude: Option<Vec<f64>> = culvert_count.map(|n| vec![0.0; n]);

    let inline_structure_count = inputs.inline_structure_stations.as_ref().map(|s| s.len());
    let mut inline_structure_wsel_inlet: Option<Vec<f64>> =
        inline_structure_count.map(|n| vec![0.0; n]);
    let mut inline_structure_wsel_outlet: Option<Vec<f64>> =
        inline_structure_count.map(|n| vec![0.0; n]);
    let mut inline_structure_q_weirs: Option<Vec<f64>> =
        inline_structure_count.map(|n| vec![0.0; n]);

    let mut sub_culvert_control_types = culvert_control_types.clone();
    let mut sub_culvert_wsel_inlet = culvert_wsel_inlet.clone();
    let mut sub_culvert_wsel_outlet = culvert_wsel_outlet.clone();
    let mut sub_culvert_q_barrels = culvert_q_barrels.clone();
    let mut sub_culvert_q_weirs = culvert_q_weirs.clone();
    let mut sub_culvert_barrel_depths = culvert_barrel_depths.clone();
    let mut sub_culvert_barrel_velocities = culvert_barrel_velocities.clone();
    let mut sub_culvert_barrel_froude = culvert_barrel_froude.clone();

    let mut sub_inline_structure_wsel_inlet = inline_structure_wsel_inlet.clone();
    let mut sub_inline_structure_wsel_outlet = inline_structure_wsel_outlet.clone();
    let mut sub_inline_structure_q_weirs = inline_structure_q_weirs.clone();

    let mut super_culvert_control_types = culvert_control_types.clone();
    let mut super_culvert_wsel_inlet = culvert_wsel_inlet.clone();
    let mut super_culvert_wsel_outlet = culvert_wsel_outlet.clone();
    let mut super_culvert_q_barrels = culvert_q_barrels.clone();
    let mut super_culvert_q_weirs = culvert_q_weirs.clone();
    let mut super_culvert_barrel_depths = culvert_barrel_depths.clone();
    let mut super_culvert_barrel_velocities = culvert_barrel_velocities.clone();
    let mut super_culvert_barrel_froude = culvert_barrel_froude.clone();

    let mut super_inline_structure_wsel_inlet = inline_structure_wsel_inlet.clone();
    let mut super_inline_structure_wsel_outlet = inline_structure_wsel_outlet.clone();
    let mut super_inline_structure_q_weirs = inline_structure_q_weirs.clone();

    let bridge_count = inputs.bridge_stations.as_ref().map_or(0, |s| s.len());
    let uses_four_sections = inputs
        .bridge_computation_methods
        .as_ref()
        .is_some_and(|v| v.iter().take(bridge_count).any(|&m| m == 1));
    let mut sub_bridge_results = vec![None; bridge_count];
    let mut super_bridge_results = vec![None; bridge_count];
    // Solves a four-section bridge across interval `i` from the level at its known end.
    let solve_four_sections = |i: usize, b_idx: usize, known: f64, known_is_downstream: bool| {
        use crate::solvers::bridge::four_section::ReachSection;
        let section = |k: usize| ReachSection {
            table: &densified_tables[k],
            xs: densified_xs[k].as_ref().unwrap_or(&xs_list[section_above(densified_stations[k])]),
        };
        let (up, down) = if flow_reverses { (i + 1, i) } else { (i, i + 1) };
        let bridge = four_section_bridge(
            inputs, b_idx, raw_units, section(up), section(down), &step_reach(i), flow_reverses,
        );
        let q = densified_q[up].abs();
        if known_is_downstream {
            bridge.solve_upstream(known, q)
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
    if let Some(ref _is_stations) = inputs.inline_structure_stations {
        for (&i, _) in inline_structure_at_interval.iter() {
            structure_adjacent_indices.insert(i);
            structure_adjacent_indices.insert(i + 1);
        }
    }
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
    if regime == 0 || regime == 2 {
        if !flow_reverses {
            sub_wsel[dm - 1] = ds_wsel_metric;
            if sub_wsel[dm - 1] < critical_wsels[dm - 1] {
                sub_wsel[dm - 1] = critical_wsels[dm - 1];
            }

            for i in (0..dm - 1).rev() {
                let q_local = densified_q[i];
                let q_local_user = if raw_units == UnitSystem::USCustomary { q_local / CFS_TO_CMS } else { q_local };
                let length = densified_stations[i] - densified_stations[i + 1];

                let bridge_idx = bridge_at_interval.get(&i).copied();

                let culvert_indices = culvert_at_interval.get(&i);

                if let Some(b_idx) = bridge_idx.filter(|&b| bridge_uses_four_sections(inputs, b)) {
                    let result = solve_four_sections(i, b_idx, sub_wsel[i + 1], true);
                    sub_wsel[i] = result.wsel;
                    sub_bridge_results[b_idx] = Some(result);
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
                } else if let Some(c_indices) = culvert_indices {
                    if c_indices.len() == 1 {
                        let c_idx = c_indices[0];
                        let shape_type = inputs
                            .culvert_shape_types
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0);
                        let span = inputs
                            .culvert_spans
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(4.0);
                        let rise = inputs
                            .culvert_rises
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(4.0);
                        let roughness_n = inputs
                            .culvert_roughness_ns
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0.013);
                        let culv_len = inputs
                            .culvert_lengths
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(100.0);
                        let entrance_loss_coeff = inputs
                            .culvert_entrance_loss_coeffs
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0.5);
                        let exit_loss_coeff = inputs
                            .culvert_exit_loss_coeffs
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(1.0);
                        let manning_n_bottom = inputs
                            .culvert_roughness_n_bottoms
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(roughness_n);
                        let depth_bottom_n = inputs
                            .culvert_depth_bottom_ns
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0.0);
                        let depth_blocked = inputs
                            .culvert_depth_blockeds
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0.0);
                        let inlet_type = inputs
                            .culvert_inlet_types
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0);
                        let crest_elev = inputs
                            .culvert_crest_elevs
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied();
                        let chart_number = inputs
                            .culvert_chart_numbers
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied();
                        let scale_number = inputs
                            .culvert_scale_numbers
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied();
                        let weir_coeff = inputs
                            .culvert_weir_coeffs
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0.0);
                        let weir_length = inputs
                            .culvert_weir_lengths
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0.0);
                        let num_barrels = inputs
                            .culvert_barrels
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(1)
                            .max(1);
                        let active_barrels = inputs
                            .culvert_active_barrels
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0);
                        let skew_deg = inputs
                            .culvert_skew_angles
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0.0);
                        let barrel_spans = inputs
                            .culvert_barrel_spans
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .cloned();
                        let barrel_rises = inputs
                            .culvert_barrel_rises
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .cloned();
                        let tapered_type = inputs.culvert_tapered_types.as_ref().and_then(|v| v.get(c_idx)).copied().unwrap_or(0);
                        let tapered_face_span = inputs.culvert_tapered_face_spans.as_ref().and_then(|v| v.get(c_idx)).copied();
                        let tapered_face_rise = inputs.culvert_tapered_face_rises.as_ref().and_then(|v| v.get(c_idx)).copied();
                        let tapered_fall = inputs.culvert_tapered_falls.as_ref().and_then(|v| v.get(c_idx)).copied().unwrap_or(0.0);
                        let tapered_crest_weir_length = inputs.culvert_tapered_crest_weir_lengths.as_ref().and_then(|v| v.get(c_idx)).copied();
                        let tapered_crest_weir_coeff = inputs.culvert_tapered_crest_weir_coeffs.as_ref().and_then(|v| v.get(c_idx)).copied();
                        let tapered_face_chart_number = inputs.culvert_tapered_face_chart_numbers.as_ref().and_then(|v| v.get(c_idx)).copied();
                        let tapered_face_scale_number = inputs.culvert_tapered_face_scale_numbers.as_ref().and_then(|v| v.get(c_idx)).copied();
                        let tapered_throat_chart_number = inputs.culvert_tapered_throat_chart_numbers.as_ref().and_then(|v| v.get(c_idx)).copied();
                        let tapered_throat_scale_number = inputs.culvert_tapered_throat_scale_numbers.as_ref().and_then(|v| v.get(c_idx)).copied();

                        let tw_wsel_user = if raw_units == UnitSystem::USCustomary {
                            sub_wsel[i + 1] / FT_TO_M
                        } else {
                            sub_wsel[i + 1]
                        };
                        let bed_z_down = if raw_units == UnitSystem::USCustomary {
                            densified_z_mins[i + 1] / FT_TO_M
                        } else {
                            densified_z_mins[i + 1]
                        };
                        let bed_z_up = if raw_units == UnitSystem::USCustomary {
                            densified_z_mins[i] / FT_TO_M
                        } else {
                            densified_z_mins[i]
                        };
                        let z_down_user = inputs
                            .culvert_z_downs
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(bed_z_down);
                        let z_up_user = inputs
                            .culvert_z_ups
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(bed_z_up);

                        // Compute downstream velocity for exit loss calculation (using channel_area for contracted flow)
                        let ds_row = culvert_face_row(&densified_tables[i + 1], densified_xs[i + 1].as_ref(), sub_wsel[i + 1]);
                        let ds_area_user = if raw_units == UnitSystem::USCustomary {
                            ds_row.channel_area / (FT_TO_M * FT_TO_M)
                        } else {
                            ds_row.channel_area
                        };
                        let ds_velocity_user = if ds_area_user > 1e-9 {
                            (q_local_user / ds_area_user).min(
                                if raw_units == UnitSystem::Metric {
                                    9.144
                                } else {
                                    30.0
                                },
                            )
                        } else {
                            0.0
                        };

                        // The water just upstream is not below critical depth. A steep culvert's tailwater can
                        // be lower than the upstream bed, where the velocity head has no meaning.
                        let lowest_up_user = if raw_units == UnitSystem::USCustomary {
                            critical_wsels[i] / FT_TO_M
                        } else {
                            critical_wsels[i]
                        };
                        let mut wsel_up_user = tw_wsel_user.max(lowest_up_user);
                        let mut culvert_result = crate::solvers::culvert::CulvertSolveResult {
                            wsel: tw_wsel_user,
                            control_type: String::new(),
                            wsel_inlet: 0.0,
                            wsel_outlet: 0.0,
                            q_barrel: 0.0,
                            q_weir: 0.0,
                            barrel_depth: 0.0,
                            barrel_velocity: 0.0,
                            barrel_froude: 0.0,
                        };
                        let table_up = &densified_tables[i];

                        for _ in 0..3 {
                            let wsel_up_metric = if raw_units == UnitSystem::USCustomary {
                                wsel_up_user * FT_TO_M
                            } else {
                                wsel_up_user
                            };
                            let us_row = culvert_face_row(table_up, densified_xs[i].as_ref(), wsel_up_metric);
                            let us_area_user = if raw_units == UnitSystem::USCustomary {
                                us_row.channel_area / (FT_TO_M * FT_TO_M)
                            } else {
                                us_row.channel_area
                            };
                            let us_velocity_user = if us_area_user > 1e-9 {
                                q_local_user / us_area_user
                            } else {
                                0.0
                            };

                            let custom_shape_tbl_y = inputs
                                .culvert_custom_shape_tbl_ys
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let custom_shape_tbl_area = inputs
                                .culvert_custom_shape_tbl_areas
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let custom_shape_tbl_perimeter = inputs
                                .culvert_custom_shape_tbl_perimeters
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let custom_shape_tbl_top_width = inputs
                                .culvert_custom_shape_tbl_top_widths
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let roadway_stations = inputs
                                .culvert_roadway_stations
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let roadway_elevations = inputs
                                .culvert_roadway_elevations
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            culvert_result = crate::solvers::culvert::solve_culvert(
                                &crate::solvers::culvert::CulvertSolveParams {
                                    q: q_local_user,
                                    shape_type,
                                    inlet_type,
                                    span,
                                    rise,
                                    roughness_n,
                                    length: culv_len,
                                    entrance_loss_coeff,
                                    exit_loss_coeff,
                                    z_down: z_down_user,
                                    z_up: z_up_user,
                                    tw_wsel: tw_wsel_user,
                                    units: raw_units,
                                    manning_n_bottom,
                                    depth_bottom_n,
                                    depth_blocked,
                                    ds_velocity: ds_velocity_user,
                                    us_velocity: us_velocity_user,
                                    crest_elev,
                                    weir_coeff,
                                    weir_length,
                                    num_barrels,
                                    active_barrels,
                                    skew_deg,
                                    barrel_spans: barrel_spans.clone(),
                                    barrel_rises: barrel_rises.clone(),
                                    custom_shape_tbl_y,
                                    custom_shape_tbl_area,
                                    custom_shape_tbl_perimeter,
                                    custom_shape_tbl_top_width,
                                    roadway_stations,
                                    roadway_elevations,
                                    chart_number,
                                    scale_number,
                                    tapered_type,
                                    tapered_face_span,
                                    tapered_face_rise,
                                    tapered_fall,
                                    tapered_crest_weir_length,
                                    tapered_crest_weir_coeff,
                                    tapered_face_chart_number,
                                    tapered_face_scale_number,
                                    tapered_throat_chart_number,
                                    tapered_throat_scale_number,
                                },
                            );
                            wsel_up_user = culvert_result.wsel.max(lowest_up_user);
                        }

                        if let Some(ref mut controls) = sub_culvert_control_types {
                            controls[c_idx] = culvert_result.control_type.clone();
                        }
                        if let Some(ref mut v) = sub_culvert_wsel_inlet {
                            v[c_idx] = culvert_result.wsel_inlet;
                        }
                        if let Some(ref mut v) = sub_culvert_wsel_outlet {
                            v[c_idx] = culvert_result.wsel_outlet;
                        }
                        if let Some(ref mut v) = sub_culvert_q_barrels {
                            v[c_idx] = culvert_result.q_barrel;
                        }
                        if let Some(ref mut v) = sub_culvert_q_weirs {
                            v[c_idx] = culvert_result.q_weir;
                        }
                        if let Some(ref mut v) = sub_culvert_barrel_depths {
                            v[c_idx] = culvert_result.barrel_depth;
                        }
                        if let Some(ref mut v) = sub_culvert_barrel_velocities {
                            v[c_idx] = culvert_result.barrel_velocity;
                        }
                        if let Some(ref mut v) = sub_culvert_barrel_froude {
                            v[c_idx] = culvert_result.barrel_froude;
                        }

                        sub_wsel[i] = if raw_units == UnitSystem::USCustomary {
                            wsel_up_user * FT_TO_M
                        } else {
                            wsel_up_user
                        };
                    } else {
                        let tw_wsel_user = if raw_units == UnitSystem::USCustomary {
                            sub_wsel[i + 1] / FT_TO_M
                        } else {
                            sub_wsel[i + 1]
                        };

                        let bed_z_down = if raw_units == UnitSystem::USCustomary {
                            densified_z_mins[i + 1] / FT_TO_M
                        } else {
                            densified_z_mins[i + 1]
                        };
                        let bed_z_up = if raw_units == UnitSystem::USCustomary {
                            densified_z_mins[i] / FT_TO_M
                        } else {
                            densified_z_mins[i]
                        };

                        let ds_row = culvert_face_row(&densified_tables[i + 1], densified_xs[i + 1].as_ref(), sub_wsel[i + 1]);
                        let ds_area_user = if raw_units == UnitSystem::USCustomary {
                            ds_row.channel_area / (FT_TO_M * FT_TO_M)
                        } else {
                            ds_row.channel_area
                        };
                        let ds_velocity_user = if ds_area_user > 1e-9 {
                            (q_local_user / ds_area_user).min(
                                if raw_units == UnitSystem::Metric {
                                    9.144
                                } else {
                                    30.0
                                },
                            )
                        } else {
                            0.0
                        };

                        let mut compound_params = Vec::new();
                        for &c_idx in c_indices {
                            let shape_type = inputs
                                .culvert_shape_types
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0);
                            let span = inputs
                                .culvert_spans
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(4.0);
                            let rise = inputs
                                .culvert_rises
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(4.0);
                            let roughness_n = inputs
                                .culvert_roughness_ns
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0.013);
                            let culv_len = inputs
                                .culvert_lengths
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(100.0);
                            let entrance_loss_coeff = inputs
                                .culvert_entrance_loss_coeffs
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0.5);
                            let exit_loss_coeff = inputs
                                .culvert_exit_loss_coeffs
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(1.0);
                            let manning_n_bottom = inputs
                                .culvert_roughness_n_bottoms
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(roughness_n);
                            let depth_bottom_n = inputs
                                .culvert_depth_bottom_ns
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0.0);
                            let depth_blocked = inputs
                                .culvert_depth_blockeds
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0.0);
                            let inlet_type = inputs
                                .culvert_inlet_types
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0);
                            let crest_elev = inputs
                                .culvert_crest_elevs
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied();
                            let chart_number = inputs
                                .culvert_chart_numbers
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied();
                            let scale_number = inputs
                                .culvert_scale_numbers
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied();
                            let weir_coeff = inputs
                                .culvert_weir_coeffs
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0.0);
                            let weir_length = inputs
                                .culvert_weir_lengths
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0.0);
                            let num_barrels = inputs
                                .culvert_barrels
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(1)
                                .max(1);
                            let active_barrels = inputs
                                .culvert_active_barrels
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0);
                            let skew_deg = inputs
                                .culvert_skew_angles
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0.0);
                            let barrel_spans = inputs
                                .culvert_barrel_spans
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let barrel_rises = inputs
                                .culvert_barrel_rises
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();

                            let z_down_user = inputs
                                .culvert_z_downs
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(bed_z_down);
                            let z_up_user = inputs
                                .culvert_z_ups
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(bed_z_up);

                            let custom_shape_tbl_y = inputs
                                .culvert_custom_shape_tbl_ys
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let custom_shape_tbl_area = inputs
                                .culvert_custom_shape_tbl_areas
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let custom_shape_tbl_perimeter = inputs
                                .culvert_custom_shape_tbl_perimeters
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let custom_shape_tbl_top_width = inputs
                                .culvert_custom_shape_tbl_top_widths
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let roadway_stations = inputs
                                .culvert_roadway_stations
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let roadway_elevations = inputs
                                .culvert_roadway_elevations
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();

                            let tapered_type = inputs.culvert_tapered_types.as_ref().and_then(|v| v.get(c_idx)).copied().unwrap_or(0);
                            let tapered_face_span = inputs.culvert_tapered_face_spans.as_ref().and_then(|v| v.get(c_idx)).copied();
                            let tapered_face_rise = inputs.culvert_tapered_face_rises.as_ref().and_then(|v| v.get(c_idx)).copied();
                            let tapered_fall = inputs.culvert_tapered_falls.as_ref().and_then(|v| v.get(c_idx)).copied().unwrap_or(0.0);
                            let tapered_crest_weir_length = inputs.culvert_tapered_crest_weir_lengths.as_ref().and_then(|v| v.get(c_idx)).copied();
                            let tapered_crest_weir_coeff = inputs.culvert_tapered_crest_weir_coeffs.as_ref().and_then(|v| v.get(c_idx)).copied();
                            let tapered_face_chart_number = inputs.culvert_tapered_face_chart_numbers.as_ref().and_then(|v| v.get(c_idx)).copied();
                            let tapered_face_scale_number = inputs.culvert_tapered_face_scale_numbers.as_ref().and_then(|v| v.get(c_idx)).copied();
                            let tapered_throat_chart_number = inputs.culvert_tapered_throat_chart_numbers.as_ref().and_then(|v| v.get(c_idx)).copied();
                            let tapered_throat_scale_number = inputs.culvert_tapered_throat_scale_numbers.as_ref().and_then(|v| v.get(c_idx)).copied();
                            let mut p = crate::solvers::culvert::CulvertSolveParams {
                                q: q_local_user,
                                shape_type,
                                inlet_type,
                                span,
                                rise,
                                roughness_n,
                                length: culv_len,
                                entrance_loss_coeff,
                                exit_loss_coeff,
                                z_down: z_down_user,
                                z_up: z_up_user,
                                tw_wsel: tw_wsel_user,
                                units: raw_units,
                                manning_n_bottom,
                                depth_bottom_n,
                                depth_blocked,
                                ds_velocity: ds_velocity_user,
                                us_velocity: 0.0,
                                crest_elev,
                                weir_coeff,
                                weir_length,
                                num_barrels,
                                active_barrels,
                                skew_deg,
                                barrel_spans,
                                barrel_rises,
                                custom_shape_tbl_y,
                                custom_shape_tbl_area,
                                custom_shape_tbl_perimeter,
                                custom_shape_tbl_top_width,
                                roadway_stations,
                                roadway_elevations,
                                chart_number,
                                scale_number,
                                tapered_type,
                                tapered_face_span,
                                tapered_face_rise,
                                tapered_fall,
                                tapered_crest_weir_length,
                                tapered_crest_weir_coeff,
                                tapered_face_chart_number,
                                tapered_face_scale_number,
                                tapered_throat_chart_number,
                                tapered_throat_scale_number,
                            };
                            crate::solvers::culvert::normalize_culvert_params(&mut p);
                            compound_params.push(p);
                        }

                        let table_up = &densified_tables[i];
                        // The water just upstream is not below critical depth. A steep culvert's tailwater can
                        // be lower than the upstream bed, where the velocity head has no meaning.
                        let lowest_up_user = if raw_units == UnitSystem::USCustomary {
                            critical_wsels[i] / FT_TO_M
                        } else {
                            critical_wsels[i]
                        };
                        let mut low = tw_wsel_user.max(lowest_up_user);
                        let mut high = tw_wsel_user
                            + if raw_units == UnitSystem::USCustomary {
                                200.0
                            } else {
                                60.0
                            };

                        for _ in 0..45 {
                            let mid = 0.5 * (low + high);
                            let wsel_up_metric = if raw_units == UnitSystem::USCustomary {
                                mid * FT_TO_M
                            } else {
                                mid
                            };
                            let us_row = culvert_face_row(table_up, densified_xs[i].as_ref(), wsel_up_metric);
                            let us_area_user = if raw_units == UnitSystem::USCustomary {
                                us_row.channel_area / (FT_TO_M * FT_TO_M)
                            } else {
                                us_row.channel_area
                            };
                            let us_velocity_user = if us_area_user > 1e-9 {
                                q_local_user / us_area_user
                            } else {
                                0.0
                            };

                            let mut sum_q = 0.0;
                            for p in &compound_params {
                                let mut p_temp = p.clone();
                                p_temp.us_velocity = us_velocity_user;
                                let q_barrel =
                                    crate::solvers::culvert::barrel_q_for_wsel(&p_temp, mid);
                                let q_weir = if let Some(crest_elev) = p_temp.crest_elev {
                                    let (crest_ft, cw_us, length_ft) = if p_temp.units
                                        == UnitSystem::Metric
                                    {
                                        (
                                            crest_elev / FT_TO_M,
                                            if p_temp.weir_coeff > 0.0 {
                                                p_temp.weir_coeff / CFS_TO_CMS * FT_TO_M.powf(2.5)
                                            } else {
                                                2.6
                                            },
                                            if p_temp.weir_length > 0.0 {
                                                p_temp.weir_length / FT_TO_M
                                            } else {
                                                crate::solvers::culvert::default_weir_length_user(
                                                    &p_temp,
                                                ) / FT_TO_M
                                            },
                                        )
                                    } else {
                                        (
                                            crest_elev,
                                            if p_temp.weir_coeff > 0.0 {
                                                p_temp.weir_coeff
                                            } else {
                                                2.6
                                            },
                                            if p_temp.weir_length > 0.0 {
                                                p_temp.weir_length
                                            } else {
                                                crate::solvers::culvert::default_weir_length_user(
                                                    &p_temp,
                                                )
                                            },
                                        )
                                    };
                                    let hw_ft = if p_temp.units == UnitSystem::Metric {
                                        mid / FT_TO_M
                                    } else {
                                        mid
                                    };
                                    let tw_ft = if p_temp.units == UnitSystem::Metric {
                                        p_temp.tw_wsel / FT_TO_M
                                    } else {
                                        p_temp.tw_wsel
                                    };
                                    let q_weir_cfs = crate::solvers::culvert::weir_flow_us(
                                        cw_us, length_ft, hw_ft, crest_ft, tw_ft,
                                    );
                                    if p_temp.units == UnitSystem::Metric {
                                        q_weir_cfs * CFS_TO_CMS
                                    } else {
                                        q_weir_cfs
                                    }
                                } else {
                                    0.0
                                };
                                sum_q += q_barrel + q_weir;
                            }

                            if sum_q < q_local_user {
                                low = mid;
                            } else {
                                high = mid;
                            }
                        }

                        let solved_hw = 0.5 * (low + high);
                        let wsel_up_metric = if raw_units == UnitSystem::USCustomary {
                            solved_hw * FT_TO_M
                        } else {
                            solved_hw
                        };
                        let us_row = culvert_face_row(table_up, densified_xs[i].as_ref(), wsel_up_metric);
                        let us_area_user = if raw_units == UnitSystem::USCustomary {
                            us_row.channel_area / (FT_TO_M * FT_TO_M)
                        } else {
                            us_row.channel_area
                        };
                        let us_velocity_user = if us_area_user > 1e-9 {
                            q_local_user / us_area_user
                        } else {
                            0.0
                        };

                        for (idx_in_indices, &c_idx) in c_indices.iter().enumerate() {
                            let p = &compound_params[idx_in_indices];
                            let mut p_temp = p.clone();
                            p_temp.us_velocity = us_velocity_user;
                            let q_barrel =
                                crate::solvers::culvert::barrel_q_for_wsel(&p_temp, solved_hw);
                            let q_weir = if let Some(crest_elev) = p_temp.crest_elev {
                                let (crest_ft, cw_us, length_ft) =
                                    if p_temp.units == UnitSystem::Metric {
                                        (
                                            crest_elev / FT_TO_M,
                                            if p_temp.weir_coeff > 0.0 {
                                                p_temp.weir_coeff / CFS_TO_CMS * FT_TO_M.powf(2.5)
                                            } else {
                                                2.6
                                            },
                                            if p_temp.weir_length > 0.0 {
                                                p_temp.weir_length / FT_TO_M
                                            } else {
                                                crate::solvers::culvert::default_weir_length_user(
                                                    &p_temp,
                                                ) / FT_TO_M
                                            },
                                        )
                                    } else {
                                        (
                                            crest_elev,
                                            if p_temp.weir_coeff > 0.0 {
                                                p_temp.weir_coeff
                                            } else {
                                                2.6
                                            },
                                            if p_temp.weir_length > 0.0 {
                                                p_temp.weir_length
                                            } else {
                                                crate::solvers::culvert::default_weir_length_user(
                                                    &p_temp,
                                                )
                                            },
                                        )
                                    };
                                let hw_ft = if p_temp.units == UnitSystem::Metric {
                                    solved_hw / FT_TO_M
                                } else {
                                    solved_hw
                                };
                                let tw_ft = if p_temp.units == UnitSystem::Metric {
                                    p_temp.tw_wsel / FT_TO_M
                                } else {
                                    p_temp.tw_wsel
                                };
                                let q_weir_cfs = crate::solvers::culvert::weir_flow_us(
                                    cw_us, length_ft, hw_ft, crest_ft, tw_ft,
                                );
                                if p_temp.units == UnitSystem::Metric {
                                    q_weir_cfs * CFS_TO_CMS
                                } else {
                                    q_weir_cfs
                                }
                            } else {
                                0.0
                            };
                            p_temp.q = (q_barrel + q_weir).max(1e-9);

                            let culvert_result = crate::solvers::culvert::solve_culvert(&p_temp);

                            if let Some(ref mut controls) = sub_culvert_control_types {
                                controls[c_idx] = culvert_result.control_type.clone();
                            }
                            if let Some(ref mut v) = sub_culvert_wsel_inlet {
                                v[c_idx] = culvert_result.wsel_inlet;
                            }
                            if let Some(ref mut v) = sub_culvert_wsel_outlet {
                                v[c_idx] = culvert_result.wsel_outlet;
                            }
                            if let Some(ref mut v) = sub_culvert_q_barrels {
                                v[c_idx] = culvert_result.q_barrel;
                            }
                            if let Some(ref mut v) = sub_culvert_q_weirs {
                                v[c_idx] = culvert_result.q_weir;
                            }
                            if let Some(ref mut v) = sub_culvert_barrel_depths {
                                v[c_idx] = culvert_result.barrel_depth;
                            }
                            if let Some(ref mut v) = sub_culvert_barrel_velocities {
                                v[c_idx] = culvert_result.barrel_velocity;
                            }
                            if let Some(ref mut v) = sub_culvert_barrel_froude {
                                v[c_idx] = culvert_result.barrel_froude;
                            }
                        }

                        sub_wsel[i] = if raw_units == UnitSystem::USCustomary {
                            solved_hw * FT_TO_M
                        } else {
                            solved_hw
                        };
                    }
                } else if let Some(&is_idx) = inline_structure_at_interval.get(&i) {
                    let crest_user = inputs
                        .inline_structure_crest_elevs
                        .as_ref()
                        .and_then(|v| v.get(is_idx))
                        .copied()
                        .unwrap_or(0.0);
                    let coeff_user = inputs
                        .inline_structure_weir_coeffs
                        .as_ref()
                        .and_then(|v| v.get(is_idx))
                        .copied()
                        .unwrap_or(if raw_units == UnitSystem::USCustomary {
                            2.6
                        } else {
                            1.44
                        });
                    let length_user = inputs
                        .inline_structure_weir_lengths
                        .as_ref()
                        .and_then(|v| v.get(is_idx))
                        .copied()
                        .unwrap_or(0.0);


                    let (mut crest_ft, cw_us, length_ft) = if raw_units == UnitSystem::Metric {
                        (
                            crest_user / FT_TO_M,
                            coeff_user / CFS_TO_CMS * FT_TO_M.powf(2.5),
                            length_user / FT_TO_M,
                        )
                    } else {
                        (crest_user, coeff_user, length_user)
                    };

                    let length_ft = if length_ft < 1e-9 { 10.0 } else { length_ft };

                    let roadway_stations_ft: Option<Vec<f64>> = inputs
                        .inline_structure_roadway_stations
                        .as_ref()
                        .and_then(|v| v.get(is_idx))
                        .map(|v| {
                            if raw_units == UnitSystem::Metric {
                                v.iter().map(|&x| x / FT_TO_M).collect()
                            } else {
                                v.clone()
                            }
                        });
                    let roadway_elevations_ft: Option<Vec<f64>> = inputs
                        .inline_structure_roadway_elevations
                        .as_ref()
                        .and_then(|v| v.get(is_idx))
                        .map(|v| {
                            if raw_units == UnitSystem::Metric {
                                v.iter().map(|&y| y / FT_TO_M).collect()
                            } else {
                                v.clone()
                            }
                        });

                    if let Some(ref elevs_ft) = roadway_elevations_ft {
                        if !elevs_ft.is_empty() {
                            crest_ft = elevs_ft.iter().copied().fold(f64::INFINITY, f64::min);
                        }
                    }

                    let q_target_cfs = if raw_units == UnitSystem::Metric {
                        q_local_user / CFS_TO_CMS
                    } else {
                        q_local_user
                    };

                    let tw_ft = sub_wsel[i + 1] / FT_TO_M;

                    let mut low = crest_ft.max(tw_ft);
                    let mut high = low + 200.0;
                    for _ in 0..45 {
                        let mid = 0.5 * (low + high);
                        let q_weir = if let (Some(ref sts), Some(ref els)) =
                            (&roadway_stations_ft, &roadway_elevations_ft)
                        {
                            crate::solvers::culvert::roadway_profile_weir_flow(
                                cw_us, mid, tw_ft, sts, els, 0.0,
                            )
                        } else {
                            crate::solvers::culvert::weir_flow_us(
                                cw_us, length_ft, mid, crest_ft, tw_ft,
                            )
                        };
                        if q_weir < q_target_cfs {
                            low = mid;
                        } else {
                            high = mid;
                        }
                    }
                    let solved_hw_ft = 0.5 * (low + high);
                    let solved_hw_user = if raw_units == UnitSystem::Metric {
                        solved_hw_ft * FT_TO_M
                    } else {
                        solved_hw_ft
                    };

                    if let Some(ref mut v) = sub_inline_structure_wsel_inlet {
                        v[is_idx] = solved_hw_user;
                    }
                    if let Some(ref mut v) = sub_inline_structure_wsel_outlet {
                        v[is_idx] = if raw_units == UnitSystem::Metric {
                            tw_ft * FT_TO_M
                        } else {
                            tw_ft
                        };
                    }
                    if let Some(ref mut v) = sub_inline_structure_q_weirs {
                        v[is_idx] = q_local_user;
                    }

                    sub_wsel[i] = if raw_units == UnitSystem::USCustomary {
                        solved_hw_user * FT_TO_M
                    } else {
                        solved_hw_user
                    };
                } else {
                    sub_wsel[i] = solve_step_varying_flow(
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
                    )
                    .unwrap_or_else(|| {
                        unbalanced_nodes.insert(i);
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
                        let ds_row = densified_tables[i + 1].interpolate(sub_wsel[i + 1]);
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
                        let us_row = densified_tables[i].interpolate(y_us_guess);
                        let us_area = us_row.area.max(1e-6);
                        let hv_us = (q_local.abs() * q_local.abs()) / (2.0 * G_METRIC * us_area * us_area);
                        let y_us = (egl_us - hv_us).max(densified_z_mins[i] + ycs[i]);

                        y_us
                    });
                }
            }
        }

        if flow_reverses {
            sub_wsel[0] = us_wsel_metric;
            if sub_wsel[0] < critical_wsels[0] {
                sub_wsel[0] = critical_wsels[0];
            }

            for i in 0..dm - 1 {
                let q_local = densified_q[i];
                let q_local_user = if raw_units == UnitSystem::USCustomary { q_local / CFS_TO_CMS } else { q_local };
                let length = densified_stations[i] - densified_stations[i + 1];
                let bridge_idx = bridge_at_interval.get(&i).copied();

                if let Some(b_idx) = bridge_idx.filter(|&b| bridge_uses_four_sections(inputs, b)) {
                    let result = solve_four_sections(i, b_idx, sub_wsel[i], true);
                    sub_wsel[i + 1] = result.wsel;
                    sub_bridge_results[b_idx] = Some(result);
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
                } else {
                    sub_wsel[i + 1] = solve_step_varying_flow(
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
                        &step_reach(i),
                        true,
                        structure_adjacent_indices.contains(&i),
                        structure_adjacent_indices.contains(&(i + 1)),
                    )
                    .unwrap_or_else(|| {
                        unbalanced_nodes.insert(i + 1);
                        critical_wsels[i + 1]
                    });
                }
            }
        }
    }

    // SWEEP 2: SUPERCRITICAL (Upstream to Downstream for Q>0; Downstream to Upstream for Q<0)
    let mut super_wsel = vec![0.0; dm];
    let sub_unbalanced_nodes = std::mem::take(&mut unbalanced_nodes);
    if regime == 1 || regime == 2 {
        if !flow_reverses {
            super_wsel[0] = us_wsel_metric;
            if super_wsel[0] > critical_wsels[0] {
                super_wsel[0] = critical_wsels[0];
            }

            for i in 0..dm - 1 {
                let q_local = densified_q[i];
                let q_local_user = if raw_units == UnitSystem::USCustomary { q_local / CFS_TO_CMS } else { q_local };
                let length = densified_stations[i] - densified_stations[i + 1];

                let bridge_idx = bridge_at_interval.get(&i).copied();

                let culvert_indices = culvert_at_interval.get(&i);

                if let Some(c_indices) = culvert_indices {
                    if c_indices.len() == 1 {
                        let c_idx = c_indices[0];
                        let shape_type = inputs
                            .culvert_shape_types
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0);
                        let span = inputs
                            .culvert_spans
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(4.0);
                        let rise = inputs
                            .culvert_rises
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(4.0);
                        let roughness_n = inputs
                            .culvert_roughness_ns
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0.013);
                        let culv_len = inputs
                            .culvert_lengths
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(100.0);
                        let entrance_loss_coeff = inputs
                            .culvert_entrance_loss_coeffs
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0.5);
                        let exit_loss_coeff = inputs
                            .culvert_exit_loss_coeffs
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(1.0);
                        let manning_n_bottom = inputs
                            .culvert_roughness_n_bottoms
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(roughness_n);
                        let depth_bottom_n = inputs
                            .culvert_depth_bottom_ns
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0.0);
                        let depth_blocked = inputs
                            .culvert_depth_blockeds
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0.0);
                        let inlet_type = inputs
                            .culvert_inlet_types
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0);
                        let crest_elev = inputs
                            .culvert_crest_elevs
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied();
                        let chart_number = inputs
                            .culvert_chart_numbers
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied();
                        let scale_number = inputs
                            .culvert_scale_numbers
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied();
                        let weir_coeff = inputs
                            .culvert_weir_coeffs
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0.0);
                        let weir_length = inputs
                            .culvert_weir_lengths
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0.0);
                        let num_barrels = inputs
                            .culvert_barrels
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(1)
                            .max(1);
                        let active_barrels = inputs
                            .culvert_active_barrels
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0);
                        let skew_deg = inputs
                            .culvert_skew_angles
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(0.0);
                        let barrel_spans = inputs
                            .culvert_barrel_spans
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .cloned();
                        let barrel_rises = inputs
                            .culvert_barrel_rises
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .cloned();

                        let tapered_type = inputs.culvert_tapered_types.as_ref().and_then(|v| v.get(c_idx)).copied().unwrap_or(0);
                        let tapered_face_span = inputs.culvert_tapered_face_spans.as_ref().and_then(|v| v.get(c_idx)).copied();
                        let tapered_face_rise = inputs.culvert_tapered_face_rises.as_ref().and_then(|v| v.get(c_idx)).copied();
                        let tapered_fall = inputs.culvert_tapered_falls.as_ref().and_then(|v| v.get(c_idx)).copied().unwrap_or(0.0);
                        let tapered_crest_weir_length = inputs.culvert_tapered_crest_weir_lengths.as_ref().and_then(|v| v.get(c_idx)).copied();
                        let tapered_crest_weir_coeff = inputs.culvert_tapered_crest_weir_coeffs.as_ref().and_then(|v| v.get(c_idx)).copied();
                        let tapered_face_chart_number = inputs.culvert_tapered_face_chart_numbers.as_ref().and_then(|v| v.get(c_idx)).copied();
                        let tapered_face_scale_number = inputs.culvert_tapered_face_scale_numbers.as_ref().and_then(|v| v.get(c_idx)).copied();
                        let tapered_throat_chart_number = inputs.culvert_tapered_throat_chart_numbers.as_ref().and_then(|v| v.get(c_idx)).copied();
                        let tapered_throat_scale_number = inputs.culvert_tapered_throat_scale_numbers.as_ref().and_then(|v| v.get(c_idx)).copied();

                        let hw_wsel_user = if raw_units == UnitSystem::USCustomary {
                            super_wsel[i] / FT_TO_M
                        } else {
                            super_wsel[i]
                        };
                        let bed_z_down = if raw_units == UnitSystem::USCustomary {
                            densified_z_mins[i + 1] / FT_TO_M
                        } else {
                            densified_z_mins[i + 1]
                        };
                        let bed_z_up = if raw_units == UnitSystem::USCustomary {
                            densified_z_mins[i] / FT_TO_M
                        } else {
                            densified_z_mins[i]
                        };
                        let z_down_user = inputs
                            .culvert_z_downs
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(bed_z_down);
                        let z_up_user = inputs
                            .culvert_z_ups
                            .as_ref()
                            .and_then(|v| v.get(c_idx))
                            .copied()
                            .unwrap_or(bed_z_up);

                        let table_up = &densified_tables[i];
                        let table_down = &densified_tables[i + 1];
                        let us_row = culvert_face_row(table_up, densified_xs[i].as_ref(), super_wsel[i]);
                        let us_area_user = if raw_units == UnitSystem::USCustomary {
                            us_row.channel_area / (FT_TO_M * FT_TO_M)
                        } else {
                            us_row.channel_area
                        };
                        let us_velocity_user = q_local_user / us_area_user.max(1e-9);
                        let mut tw_wsel_user = hw_wsel_user;
                        let mut final_result = None;
                        for _ in 0..3 {
                            let tw_metric = if raw_units == UnitSystem::USCustomary {
                                tw_wsel_user * FT_TO_M
                            } else {
                                tw_wsel_user
                            };
                            let ds_row = culvert_face_row(table_down, densified_xs[i + 1].as_ref(), tw_metric);
                            let ds_area_user = if raw_units == UnitSystem::USCustomary {
                                ds_row.channel_area / (FT_TO_M * FT_TO_M)
                            } else {
                                ds_row.channel_area
                            };
                            let ds_velocity_user = (q_local_user / ds_area_user.max(1e-9)).min(
                                if raw_units == UnitSystem::Metric {
                                    9.144
                                } else {
                                    30.0
                                },
                            );

                            let custom_shape_tbl_y = inputs
                                .culvert_custom_shape_tbl_ys
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let custom_shape_tbl_area = inputs
                                .culvert_custom_shape_tbl_areas
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let custom_shape_tbl_perimeter = inputs
                                .culvert_custom_shape_tbl_perimeters
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let custom_shape_tbl_top_width = inputs
                                .culvert_custom_shape_tbl_top_widths
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let roadway_stations = inputs
                                .culvert_roadway_stations
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let roadway_elevations = inputs
                                .culvert_roadway_elevations
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();

                            let culvert_params = crate::solvers::culvert::CulvertSolveParams {
                                q: q_local_user,
                                shape_type,
                                inlet_type,
                                span,
                                rise,
                                roughness_n,
                                length: culv_len,
                                entrance_loss_coeff,
                                exit_loss_coeff,
                                z_down: z_down_user,
                                z_up: z_up_user,
                                tw_wsel: tw_wsel_user,
                                units: raw_units,
                                manning_n_bottom,
                                depth_bottom_n,
                                depth_blocked,
                                ds_velocity: ds_velocity_user,
                                us_velocity: us_velocity_user,
                                crest_elev,
                                weir_coeff,
                                weir_length,
                                num_barrels,
                                active_barrels,
                                skew_deg,
                                barrel_spans: barrel_spans.clone(),
                                barrel_rises: barrel_rises.clone(),
                                custom_shape_tbl_y,
                                custom_shape_tbl_area,
                                custom_shape_tbl_perimeter,
                                custom_shape_tbl_top_width,
                                roadway_stations,
                                roadway_elevations,
                                chart_number,
                                scale_number,
                                tapered_type,
                                tapered_face_span,
                                tapered_face_rise,
                                tapered_fall,
                                tapered_crest_weir_length,
                                tapered_crest_weir_coeff,
                                tapered_face_chart_number,
                                tapered_face_scale_number,
                                tapered_throat_chart_number,
                                tapered_throat_scale_number,
                            };
                            let (tw_new, res) =
                                crate::solvers::culvert::solve_culvert_from_headwater(
                                    &culvert_params,
                                    hw_wsel_user,
                                );
                            tw_wsel_user = tw_new;
                            final_result = Some(res);
                        }

                        if let Some(culvert_result) = final_result {
                            if let Some(ref mut controls) = super_culvert_control_types {
                                controls[c_idx] = culvert_result.control_type.clone();
                            }
                            if let Some(ref mut v) = super_culvert_wsel_inlet {
                                v[c_idx] = culvert_result.wsel_inlet;
                            }
                            if let Some(ref mut v) = super_culvert_wsel_outlet {
                                v[c_idx] = culvert_result.wsel_outlet;
                            }
                            if let Some(ref mut v) = super_culvert_q_barrels {
                                v[c_idx] = culvert_result.q_barrel;
                            }
                            if let Some(ref mut v) = super_culvert_q_weirs {
                                v[c_idx] = culvert_result.q_weir;
                            }
                            if let Some(ref mut v) = super_culvert_barrel_depths {
                                v[c_idx] = culvert_result.barrel_depth;
                            }
                            if let Some(ref mut v) = super_culvert_barrel_velocities {
                                v[c_idx] = culvert_result.barrel_velocity;
                            }
                            if let Some(ref mut v) = super_culvert_barrel_froude {
                                v[c_idx] = culvert_result.barrel_froude;
                            }
                        }

                        super_wsel[i + 1] = if raw_units == UnitSystem::USCustomary {
                            tw_wsel_user * FT_TO_M
                        } else {
                            tw_wsel_user
                        };
                    } else {
                        let hw_wsel_user = if raw_units == UnitSystem::USCustomary {
                            super_wsel[i] / FT_TO_M
                        } else {
                            super_wsel[i]
                        };
                        let bed_z_down = if raw_units == UnitSystem::USCustomary {
                            densified_z_mins[i + 1] / FT_TO_M
                        } else {
                            densified_z_mins[i + 1]
                        };
                        let bed_z_up = if raw_units == UnitSystem::USCustomary {
                            densified_z_mins[i] / FT_TO_M
                        } else {
                            densified_z_mins[i]
                        };

                        let table_up = &densified_tables[i];
                        let table_down = &densified_tables[i + 1];
                        let us_row = culvert_face_row(table_up, densified_xs[i].as_ref(), super_wsel[i]);
                        let us_area_user = if raw_units == UnitSystem::USCustomary {
                            us_row.channel_area / (FT_TO_M * FT_TO_M)
                        } else {
                            us_row.channel_area
                        };
                        let us_velocity_user = q_local_user / us_area_user.max(1e-9);

                        let mut compound_params = Vec::new();
                        for &c_idx in c_indices {
                            let shape_type = inputs
                                .culvert_shape_types
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0);
                            let span = inputs
                                .culvert_spans
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(4.0);
                            let rise = inputs
                                .culvert_rises
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(4.0);
                            let roughness_n = inputs
                                .culvert_roughness_ns
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0.013);
                            let culv_len = inputs
                                .culvert_lengths
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(100.0);
                            let entrance_loss_coeff = inputs
                                .culvert_entrance_loss_coeffs
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0.5);
                            let exit_loss_coeff = inputs
                                .culvert_exit_loss_coeffs
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(1.0);
                            let manning_n_bottom = inputs
                                .culvert_roughness_n_bottoms
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(roughness_n);
                            let depth_bottom_n = inputs
                                .culvert_depth_bottom_ns
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0.0);
                            let depth_blocked = inputs
                                .culvert_depth_blockeds
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0.0);
                            let inlet_type = inputs
                                .culvert_inlet_types
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0);
                            let crest_elev = inputs
                                .culvert_crest_elevs
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied();
                            let chart_number = inputs
                                .culvert_chart_numbers
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied();
                            let scale_number = inputs
                                .culvert_scale_numbers
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied();
                            let weir_coeff = inputs
                                .culvert_weir_coeffs
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0.0);
                            let weir_length = inputs
                                .culvert_weir_lengths
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0.0);
                            let num_barrels = inputs
                                .culvert_barrels
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(1)
                                .max(1);
                            let active_barrels = inputs
                                .culvert_active_barrels
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0);
                            let skew_deg = inputs
                                .culvert_skew_angles
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(0.0);
                            let barrel_spans = inputs
                                .culvert_barrel_spans
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let barrel_rises = inputs
                                .culvert_barrel_rises
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();

                            let tapered_type = inputs.culvert_tapered_types.as_ref().and_then(|v| v.get(c_idx)).copied().unwrap_or(0);
                            let tapered_face_span = inputs.culvert_tapered_face_spans.as_ref().and_then(|v| v.get(c_idx)).copied();
                            let tapered_face_rise = inputs.culvert_tapered_face_rises.as_ref().and_then(|v| v.get(c_idx)).copied();
                            let tapered_fall = inputs.culvert_tapered_falls.as_ref().and_then(|v| v.get(c_idx)).copied().unwrap_or(0.0);
                            let tapered_crest_weir_length = inputs.culvert_tapered_crest_weir_lengths.as_ref().and_then(|v| v.get(c_idx)).copied();
                            let tapered_crest_weir_coeff = inputs.culvert_tapered_crest_weir_coeffs.as_ref().and_then(|v| v.get(c_idx)).copied();
                            let tapered_face_chart_number = inputs.culvert_tapered_face_chart_numbers.as_ref().and_then(|v| v.get(c_idx)).copied();
                            let tapered_face_scale_number = inputs.culvert_tapered_face_scale_numbers.as_ref().and_then(|v| v.get(c_idx)).copied();
                            let tapered_throat_chart_number = inputs.culvert_tapered_throat_chart_numbers.as_ref().and_then(|v| v.get(c_idx)).copied();
                            let tapered_throat_scale_number = inputs.culvert_tapered_throat_scale_numbers.as_ref().and_then(|v| v.get(c_idx)).copied();
                            let z_down_user = inputs
                                .culvert_z_downs
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(bed_z_down);
                            let z_up_user = inputs
                                .culvert_z_ups
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .copied()
                                .unwrap_or(bed_z_up);

                            let custom_shape_tbl_y = inputs
                                .culvert_custom_shape_tbl_ys
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let custom_shape_tbl_area = inputs
                                .culvert_custom_shape_tbl_areas
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let custom_shape_tbl_perimeter = inputs
                                .culvert_custom_shape_tbl_perimeters
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let custom_shape_tbl_top_width = inputs
                                .culvert_custom_shape_tbl_top_widths
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let roadway_stations = inputs
                                .culvert_roadway_stations
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();
                            let roadway_elevations = inputs
                                .culvert_roadway_elevations
                                .as_ref()
                                .and_then(|v| v.get(c_idx))
                                .cloned();

                            let mut p = crate::solvers::culvert::CulvertSolveParams {
                                q: q_local_user,
                                shape_type,
                                inlet_type,
                                span,
                                rise,
                                roughness_n,
                                length: culv_len,
                                entrance_loss_coeff,
                                exit_loss_coeff,
                                z_down: z_down_user,
                                z_up: z_up_user,
                                tw_wsel: 0.0,
                                units: raw_units,
                                manning_n_bottom,
                                depth_bottom_n,
                                depth_blocked,
                                ds_velocity: 0.0,
                                us_velocity: us_velocity_user,
                                crest_elev,
                                weir_coeff,
                                weir_length,
                                num_barrels,
                                active_barrels,
                                skew_deg,
                                barrel_spans,
                                barrel_rises,
                                custom_shape_tbl_y,
                                custom_shape_tbl_area,
                                custom_shape_tbl_perimeter,
                                custom_shape_tbl_top_width,
                                roadway_stations,
                                roadway_elevations,
                                chart_number,
                                scale_number,
                                tapered_type,
                                tapered_face_span,
                                tapered_face_rise,
                                tapered_fall,
                                tapered_crest_weir_length,
                                tapered_crest_weir_coeff,
                                tapered_face_chart_number,
                                tapered_face_scale_number,
                                tapered_throat_chart_number,
                                tapered_throat_scale_number,
                            };
                            crate::solvers::culvert::normalize_culvert_params(&mut p);
                            compound_params.push(p);
                        }

                        let mut low = bed_z_down;
                        let mut high = hw_wsel_user;
                        for _ in 0..45 {
                            let mid = 0.5 * (low + high);
                            let ds_metric = if raw_units == UnitSystem::USCustomary {
                                mid * FT_TO_M
                            } else {
                                mid
                            };
                            let ds_row = culvert_face_row(table_down, densified_xs[i + 1].as_ref(), ds_metric);
                            let ds_area = if raw_units == UnitSystem::USCustomary {
                                ds_row.channel_area / (FT_TO_M * FT_TO_M)
                            } else {
                                ds_row.channel_area
                            };
                            let ds_velocity_user = if ds_area > 1e-9 {
                                (q_local_user / ds_area).min(
                                    if raw_units == UnitSystem::Metric {
                                        9.144
                                    } else {
                                        30.0
                                    },
                                )
                            } else {
                                0.0
                            };

                            let mut sum_q = 0.0;
                            for p in &compound_params {
                                let mut p_temp = p.clone();
                                p_temp.tw_wsel = mid;
                                p_temp.ds_velocity = ds_velocity_user;
                                let q_barrel = crate::solvers::culvert::barrel_q_for_wsel(
                                    &p_temp,
                                    hw_wsel_user,
                                );
                                let q_weir = if let Some(crest_elev) = p_temp.crest_elev {
                                    let (crest_ft, cw_us, length_ft) = if p_temp.units
                                        == UnitSystem::Metric
                                    {
                                        (
                                            crest_elev / FT_TO_M,
                                            if p_temp.weir_coeff > 0.0 {
                                                p_temp.weir_coeff / CFS_TO_CMS * FT_TO_M.powf(2.5)
                                            } else {
                                                2.6
                                            },
                                            if p_temp.weir_length > 0.0 {
                                                p_temp.weir_length / FT_TO_M
                                            } else {
                                                crate::solvers::culvert::default_weir_length_user(
                                                    &p_temp,
                                                ) / FT_TO_M
                                            },
                                        )
                                    } else {
                                        (
                                            crest_elev,
                                            if p_temp.weir_coeff > 0.0 {
                                                p_temp.weir_coeff
                                            } else {
                                                2.6
                                            },
                                            if p_temp.weir_length > 0.0 {
                                                p_temp.weir_length
                                            } else {
                                                crate::solvers::culvert::default_weir_length_user(
                                                    &p_temp,
                                                )
                                            },
                                        )
                                    };
                                    let hw_ft = if p_temp.units == UnitSystem::Metric {
                                        hw_wsel_user / FT_TO_M
                                    } else {
                                        hw_wsel_user
                                    };
                                    let tw_ft = if p_temp.units == UnitSystem::Metric {
                                        mid / FT_TO_M
                                    } else {
                                        mid
                                    };
                                    let q_weir_cfs = crate::solvers::culvert::weir_flow_us(
                                        cw_us, length_ft, hw_ft, crest_ft, tw_ft,
                                    );
                                    if p_temp.units == UnitSystem::Metric {
                                        q_weir_cfs * CFS_TO_CMS
                                    } else {
                                        q_weir_cfs
                                    }
                                } else {
                                    0.0
                                };
                                sum_q += q_barrel + q_weir;
                            }

                            if sum_q > q_local_user {
                                low = mid;
                            } else {
                                high = mid;
                            }
                        }

                        let solved_tw = 0.5 * (low + high);
                        let ds_metric = if raw_units == UnitSystem::USCustomary {
                            solved_tw * FT_TO_M
                        } else {
                            solved_tw
                        };
                        let ds_row = culvert_face_row(table_down, densified_xs[i + 1].as_ref(), ds_metric);
                        let ds_area = if raw_units == UnitSystem::USCustomary {
                            ds_row.channel_area / (FT_TO_M * FT_TO_M)
                        } else {
                            ds_row.channel_area
                        };
                        let ds_velocity_user = if ds_area > 1e-9 {
                            (q_local_user / ds_area).min(if raw_units == UnitSystem::Metric {
                                9.144
                            } else {
                                30.0
                            })
                        } else {
                            0.0
                        };

                        for (idx_in_indices, &c_idx) in c_indices.iter().enumerate() {
                            let p = &compound_params[idx_in_indices];
                            let mut p_temp = p.clone();
                            p_temp.tw_wsel = solved_tw;
                            p_temp.ds_velocity = ds_velocity_user;
                            let q_barrel =
                                crate::solvers::culvert::barrel_q_for_wsel(&p_temp, hw_wsel_user);
                            let q_weir = if let Some(crest_elev) = p_temp.crest_elev {
                                let (crest_ft, cw_us, length_ft) =
                                    if p_temp.units == UnitSystem::Metric {
                                        (
                                            crest_elev / FT_TO_M,
                                            if p_temp.weir_coeff > 0.0 {
                                                p_temp.weir_coeff / CFS_TO_CMS * FT_TO_M.powf(2.5)
                                            } else {
                                                2.6
                                            },
                                            if p_temp.weir_length > 0.0 {
                                                p_temp.weir_length / FT_TO_M
                                            } else {
                                                crate::solvers::culvert::default_weir_length_user(
                                                    &p_temp,
                                                ) / FT_TO_M
                                            },
                                        )
                                    } else {
                                        (
                                            crest_elev,
                                            if p_temp.weir_coeff > 0.0 {
                                                p_temp.weir_coeff
                                            } else {
                                                2.6
                                            },
                                            if p_temp.weir_length > 0.0 {
                                                p_temp.weir_length
                                            } else {
                                                crate::solvers::culvert::default_weir_length_user(
                                                    &p_temp,
                                                )
                                            },
                                        )
                                    };
                                let hw_ft = if p_temp.units == UnitSystem::Metric {
                                    hw_wsel_user / FT_TO_M
                                } else {
                                    hw_wsel_user
                                };
                                let tw_ft = if p_temp.units == UnitSystem::Metric {
                                    solved_tw / FT_TO_M
                                } else {
                                    solved_tw
                                };
                                let q_weir_cfs = crate::solvers::culvert::weir_flow_us(
                                    cw_us, length_ft, hw_ft, crest_ft, tw_ft,
                                );
                                if p_temp.units == UnitSystem::Metric {
                                    q_weir_cfs * CFS_TO_CMS
                                } else {
                                    q_weir_cfs
                                }
                            } else {
                                0.0
                            };
                            p_temp.q = (q_barrel + q_weir).max(1e-9);

                            let culvert_result = crate::solvers::culvert::solve_culvert(&p_temp);

                            if let Some(ref mut controls) = super_culvert_control_types {
                                controls[c_idx] = culvert_result.control_type.clone();
                            }
                            if let Some(ref mut v) = super_culvert_wsel_inlet {
                                v[c_idx] = culvert_result.wsel_inlet;
                            }
                            if let Some(ref mut v) = super_culvert_wsel_outlet {
                                v[c_idx] = culvert_result.wsel_outlet;
                            }
                            if let Some(ref mut v) = super_culvert_q_barrels {
                                v[c_idx] = culvert_result.q_barrel;
                            }
                            if let Some(ref mut v) = super_culvert_q_weirs {
                                v[c_idx] = culvert_result.q_weir;
                            }
                            if let Some(ref mut v) = super_culvert_barrel_depths {
                                v[c_idx] = culvert_result.barrel_depth;
                            }
                            if let Some(ref mut v) = super_culvert_barrel_velocities {
                                v[c_idx] = culvert_result.barrel_velocity;
                            }
                            if let Some(ref mut v) = super_culvert_barrel_froude {
                                v[c_idx] = culvert_result.barrel_froude;
                            }
                        }

                        super_wsel[i + 1] = if raw_units == UnitSystem::USCustomary {
                            solved_tw * FT_TO_M
                        } else {
                            solved_tw
                        };
                    }
                } else if let Some(b_idx) = bridge_idx.filter(|&b| bridge_uses_four_sections(inputs, b)) {
                    // A hydraulic jump above the bridge leaves the higher, slower level at its face.
                    let force = |w: f64| {
                        specific_force_at_elevation(
                            &densified_tables[i], densified_xs[i].as_ref(), w, q_local.abs(), None, None,
                        )
                    };
                    let jumps = regime == 2 && force(sub_wsel[i]) >= force(super_wsel[i]);
                    let head = if jumps { sub_wsel[i] } else { super_wsel[i] };
                    let result = solve_four_sections(i, b_idx, head, false);
                    super_wsel[i + 1] = result.wsel;
                    super_bridge_results[b_idx] = Some(result);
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

                    let hw_wsel_user = if raw_units == UnitSystem::USCustomary {
                        super_wsel[i] / FT_TO_M
                    } else {
                        super_wsel[i]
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
                    let tw_wsel_user = crate::solvers::bridge::solve_bridge_tailwater(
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
                        hw_wsel_user,
                        raw_units,
                        &face_geo.table_up,
                        &face_geo.table_down,
                        &coupling,
                        length,
                        deck_ref,
                        Some(&face_geo.sections),
                    );

                    super_wsel[i + 1] = if raw_units == UnitSystem::USCustomary {
                        tw_wsel_user * FT_TO_M
                    } else {
                        tw_wsel_user
                    };
                } else if let Some(&is_idx) = inline_structure_at_interval.get(&i) {
                    let crest_user = inputs
                        .inline_structure_crest_elevs
                        .as_ref()
                        .and_then(|v| v.get(is_idx))
                        .copied()
                        .unwrap_or(0.0);
                    let coeff_user = inputs
                        .inline_structure_weir_coeffs
                        .as_ref()
                        .and_then(|v| v.get(is_idx))
                        .copied()
                        .unwrap_or(if raw_units == UnitSystem::USCustomary {
                            2.6
                        } else {
                            1.44
                        });
                    let length_user = inputs
                        .inline_structure_weir_lengths
                        .as_ref()
                        .and_then(|v| v.get(is_idx))
                        .copied()
                        .unwrap_or(0.0);

                    let hw_ft = super_wsel[i] / FT_TO_M;

                    let (mut crest_ft, cw_us, length_ft) = if raw_units == UnitSystem::Metric {
                        (
                            crest_user / FT_TO_M,
                            coeff_user / CFS_TO_CMS * FT_TO_M.powf(2.5),
                            length_user / FT_TO_M,
                        )
                    } else {
                        (crest_user, coeff_user, length_user)
                    };

                    let length_ft = if length_ft < 1e-9 { 10.0 } else { length_ft };

                    let roadway_stations_ft: Option<Vec<f64>> = inputs
                        .inline_structure_roadway_stations
                        .as_ref()
                        .and_then(|v| v.get(is_idx))
                        .map(|v| {
                            if raw_units == UnitSystem::Metric {
                                v.iter().map(|&x| x / FT_TO_M).collect()
                            } else {
                                v.clone()
                            }
                        });
                    let roadway_elevations_ft: Option<Vec<f64>> = inputs
                        .inline_structure_roadway_elevations
                        .as_ref()
                        .and_then(|v| v.get(is_idx))
                        .map(|v| {
                            if raw_units == UnitSystem::Metric {
                                v.iter().map(|&y| y / FT_TO_M).collect()
                            } else {
                                v.clone()
                            }
                        });

                    if let Some(ref elevs_ft) = roadway_elevations_ft {
                        if !elevs_ft.is_empty() {
                            crest_ft = elevs_ft.iter().copied().fold(f64::INFINITY, f64::min);
                        }
                    }

                    let q_target_cfs = if raw_units == UnitSystem::Metric {
                        q_local_user / CFS_TO_CMS
                    } else {
                        q_local_user
                    };

                    let bed_z_down = if raw_units == UnitSystem::USCustomary {
                        densified_z_mins[i + 1] / FT_TO_M
                    } else {
                        densified_z_mins[i + 1]
                    };
                    let bed_z_down_ft = if raw_units == UnitSystem::Metric {
                        bed_z_down / FT_TO_M
                    } else {
                        bed_z_down
                    };

                    let mut low = bed_z_down_ft;
                    let mut high = hw_ft;
                    for _ in 0..45 {
                        let mid = 0.5 * (low + high);
                        let q_weir = if let (Some(ref sts), Some(ref els)) =
                            (&roadway_stations_ft, &roadway_elevations_ft)
                        {
                            crate::solvers::culvert::roadway_profile_weir_flow(
                                cw_us, hw_ft, mid, sts, els, 0.0,
                            )
                        } else {
                            crate::solvers::culvert::weir_flow_us(
                                cw_us, length_ft, hw_ft, crest_ft, mid,
                            )
                        };
                        if q_weir > q_target_cfs {
                            low = mid;
                        } else {
                            high = mid;
                        }
                    }
                    let solved_tw_ft = 0.5 * (low + high);
                    let solved_tw_user = if raw_units == UnitSystem::Metric {
                        solved_tw_ft * FT_TO_M
                    } else {
                        solved_tw_ft
                    };

                    if let Some(ref mut v) = super_inline_structure_wsel_inlet {
                        v[is_idx] = if raw_units == UnitSystem::Metric {
                            hw_ft * FT_TO_M
                        } else {
                            hw_ft
                        };
                    }
                    if let Some(ref mut v) = super_inline_structure_wsel_outlet {
                        v[is_idx] = solved_tw_user;
                    }
                    if let Some(ref mut v) = super_inline_structure_q_weirs {
                        v[is_idx] = q_local_user;
                    }

                    super_wsel[i + 1] = if raw_units == UnitSystem::USCustomary {
                        solved_tw_user * FT_TO_M
                    } else {
                        solved_tw_user
                    };
                } else {
                    super_wsel[i + 1] = solve_step_varying_flow(
                        &densified_tables[i],
                        densified_xs[i].as_ref(),
                        structure_ineffective.get(&i),
                        super_wsel[i],
                        &densified_tables[i + 1],
                        densified_xs[i + 1].as_ref(),
                        structure_ineffective.get(&(i + 1)),
                        densified_z_mins[i + 1],
                        ycs[i + 1],
                        densified_q[i].abs(),
                        densified_q[i + 1].abs(),
                        &step_reach(i),
                        false,
                        structure_adjacent_indices.contains(&i),
                        structure_adjacent_indices.contains(&(i + 1)),
                    )
                    .unwrap_or_else(|| {
                        unbalanced_nodes.insert(i + 1);
                        critical_wsels[i + 1]
                    });
                }
            }
        }

        if flow_reverses {
            super_wsel[dm - 1] = ds_wsel_metric;
            if super_wsel[dm - 1] > critical_wsels[dm - 1] {
                super_wsel[dm - 1] = critical_wsels[dm - 1];
            }

            for i in (0..dm - 1).rev() {
                let q_local = densified_q[i];
                let q_local_user = if raw_units == UnitSystem::USCustomary { q_local / CFS_TO_CMS } else { q_local };
                let length = densified_stations[i] - densified_stations[i + 1];
                let bridge_idx = bridge_at_interval.get(&i).copied();

                if let Some(b_idx) = bridge_idx.filter(|&b| bridge_uses_four_sections(inputs, b)) {
                    let result = solve_four_sections(i, b_idx, super_wsel[i + 1], false);
                    super_wsel[i] = result.wsel;
                    super_bridge_results[b_idx] = Some(result);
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
                    let hw_wsel_user = if raw_units == UnitSystem::USCustomary {
                        super_wsel[i + 1] / FT_TO_M
                    } else {
                        super_wsel[i + 1]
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
                    let tw_wsel_user = crate::solvers::bridge::solve_bridge_tailwater(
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
                        hw_wsel_user,
                        raw_units,
                        &face_geo.table_up,
                        &face_geo.table_down,
                        &coupling,
                        length,
                        deck_ref,
                        Some(&face_geo.sections),
                    );
                    super_wsel[i] = if raw_units == UnitSystem::USCustomary {
                        tw_wsel_user * FT_TO_M
                    } else {
                        tw_wsel_user
                    };
                } else {
                    super_wsel[i] = solve_step_varying_flow(
                        &densified_tables[i + 1],
                        densified_xs[i + 1].as_ref(),
                        structure_ineffective.get(&(i + 1)),
                        super_wsel[i + 1],
                        &densified_tables[i],
                        densified_xs[i].as_ref(),
                        structure_ineffective.get(&i),
                        densified_z_mins[i],
                        ycs[i],
                        densified_q[i + 1].abs(),
                        densified_q[i].abs(),
                        &step_reach(i),
                        false,
                        structure_adjacent_indices.contains(&(i + 1)),
                        structure_adjacent_indices.contains(&i),
                    )
                    .unwrap_or_else(|| {
                        unbalanced_nodes.insert(i);
                        critical_wsels[i]
                    });
                }
            }
        }
    }

    // REGIME SELECTION / MIXED REGIME SOLVING
    if regime == 0 {
        wsel_metric = sub_wsel.clone();
    } else if regime == 1 {
        wsel_metric = super_wsel.clone();
    } else {
        // Mixed regime selection
        let mut super_failed = false;
        for i in 0..dm {
            let q_local_mag = densified_q[i].abs();
            let sub_m = specific_force_at_elevation(
                &densified_tables[i],
                densified_xs[i].as_ref(),
                sub_wsel[i],
                q_local_mag,
                structure_ineffective.get(&i),
                None,
            );
            let super_m = specific_force_at_elevation(
                &densified_tables[i],
                densified_xs[i].as_ref(),
                super_wsel[i],
                q_local_mag,
                structure_ineffective.get(&i),
                None,
            );

            let yc_i = (critical_wsels[i] - densified_z_mins[i]).max(0.0);
            let dry_threshold = 0.02_f64.min(0.1 * yc_i);

            let sub_depth = sub_wsel[i] - densified_z_mins[i];
            let super_depth = super_wsel[i] - densified_z_mins[i];

            if super_depth < dry_threshold {
                super_failed = true;
            }

            if super_failed && sub_depth >= dry_threshold {
                wsel_metric[i] = sub_wsel[i];
            } else if sub_depth < dry_threshold && super_depth >= dry_threshold {
                wsel_metric[i] = super_wsel[i];
            } else if sub_m >= super_m {
                wsel_metric[i] = sub_wsel[i];
            } else {
                wsel_metric[i] = super_wsel[i];
            }
        }
    }

    // Keep only the failed steps of the profile that was chosen at each section.
    let unbalanced_nodes: std::collections::BTreeSet<usize> = sub_unbalanced_nodes
        .into_iter()
        .filter(|&i| wsel_metric[i] == sub_wsel[i])
        .chain(unbalanced_nodes.into_iter().filter(|&i| wsel_metric[i] == super_wsel[i]))
        .collect();

    let bridge_results: Vec<Option<crate::solvers::bridge::four_section::FourSectionResult>> =
        (0..bridge_count)
            .map(|b_idx| {
                let i = bridge_face_intervals.get(b_idx).copied().flatten()?;
                let solved = if flow_reverses { i + 1 } else { i };
                let sub = regime == 0
                    || (regime == 2
                        && (wsel_metric[solved] - sub_wsel[solved]).abs()
                            <= (wsel_metric[solved] - super_wsel[solved]).abs());
                if sub { sub_bridge_results[b_idx] } else { super_bridge_results[b_idx] }
            })
            .collect();

    // Merge structure results from sub/super sweeps based on which profile was selected at their stationing intervals
    if let Some(ref c_stations) = inputs.culvert_stations {
        for c_idx in 0..c_stations.len() {
            let mut i = 0;
            for (&int_idx, c_indices) in &culvert_at_interval {
                if c_indices.contains(&c_idx) {
                    i = int_idx;
                    break;
                }
            }
            let use_subcritical = if regime == 0 {
                true
            } else if regime == 1 {
                false
            } else {
                (wsel_metric[i] - sub_wsel[i]).abs() < (wsel_metric[i] - super_wsel[i]).abs() + 1e-5
            };

            if use_subcritical {
                if let (Some(ref mut dest), Some(ref src)) =
                    (&mut culvert_control_types, &sub_culvert_control_types)
                {
                    dest[c_idx] = src[c_idx].clone();
                }
                if let (Some(ref mut dest), Some(ref src)) =
                    (&mut culvert_wsel_inlet, &sub_culvert_wsel_inlet)
                {
                    dest[c_idx] = src[c_idx];
                }
                if let (Some(ref mut dest), Some(ref src)) =
                    (&mut culvert_wsel_outlet, &sub_culvert_wsel_outlet)
                {
                    dest[c_idx] = src[c_idx];
                }
                if let (Some(ref mut dest), Some(ref src)) =
                    (&mut culvert_q_barrels, &sub_culvert_q_barrels)
                {
                    dest[c_idx] = src[c_idx];
                }
                if let (Some(ref mut dest), Some(ref src)) =
                    (&mut culvert_q_weirs, &sub_culvert_q_weirs)
                {
                    dest[c_idx] = src[c_idx];
                }
                if let (Some(ref mut dest), Some(ref src)) =
                    (&mut culvert_barrel_depths, &sub_culvert_barrel_depths)
                {
                    dest[c_idx] = src[c_idx];
                }
                if let (Some(ref mut dest), Some(ref src)) = (
                    &mut culvert_barrel_velocities,
                    &sub_culvert_barrel_velocities,
                ) {
                    dest[c_idx] = src[c_idx];
                }
                if let (Some(ref mut dest), Some(ref src)) =
                    (&mut culvert_barrel_froude, &sub_culvert_barrel_froude)
                {
                    dest[c_idx] = src[c_idx];
                }
            } else {
                if let (Some(ref mut dest), Some(ref src)) =
                    (&mut culvert_control_types, &super_culvert_control_types)
                {
                    dest[c_idx] = src[c_idx].clone();
                }
                if let (Some(ref mut dest), Some(ref src)) =
                    (&mut culvert_wsel_inlet, &super_culvert_wsel_inlet)
                {
                    dest[c_idx] = src[c_idx];
                }
                if let (Some(ref mut dest), Some(ref src)) =
                    (&mut culvert_wsel_outlet, &super_culvert_wsel_outlet)
                {
                    dest[c_idx] = src[c_idx];
                }
                if let (Some(ref mut dest), Some(ref src)) =
                    (&mut culvert_q_barrels, &super_culvert_q_barrels)
                {
                    dest[c_idx] = src[c_idx];
                }
                if let (Some(ref mut dest), Some(ref src)) =
                    (&mut culvert_q_weirs, &super_culvert_q_weirs)
                {
                    dest[c_idx] = src[c_idx];
                }
                if let (Some(ref mut dest), Some(ref src)) =
                    (&mut culvert_barrel_depths, &super_culvert_barrel_depths)
                {
                    dest[c_idx] = src[c_idx];
                }
                if let (Some(ref mut dest), Some(ref src)) = (
                    &mut culvert_barrel_velocities,
                    &super_culvert_barrel_velocities,
                ) {
                    dest[c_idx] = src[c_idx];
                }
                if let (Some(ref mut dest), Some(ref src)) =
                    (&mut culvert_barrel_froude, &super_culvert_barrel_froude)
                {
                    dest[c_idx] = src[c_idx];
                }
            }
        }
    }

    if let Some(ref is_stations) = inputs.inline_structure_stations {
        for is_idx in 0..is_stations.len() {
            let mut i = 0;
            for (&int_idx, &is_val) in &inline_structure_at_interval {
                if is_val == is_idx {
                    i = int_idx;
                    break;
                }
            }
            let use_subcritical = if regime == 0 {
                true
            } else if regime == 1 {
                false
            } else {
                (wsel_metric[i] - sub_wsel[i]).abs() < (wsel_metric[i] - super_wsel[i]).abs() + 1e-5
            };

            if use_subcritical {
                if let (Some(ref mut dest), Some(ref src)) = (
                    &mut inline_structure_wsel_inlet,
                    &sub_inline_structure_wsel_inlet,
                ) {
                    dest[is_idx] = src[is_idx];
                }
                if let (Some(ref mut dest), Some(ref src)) = (
                    &mut inline_structure_wsel_outlet,
                    &sub_inline_structure_wsel_outlet,
                ) {
                    dest[is_idx] = src[is_idx];
                }
                if let (Some(ref mut dest), Some(ref src)) =
                    (&mut inline_structure_q_weirs, &sub_inline_structure_q_weirs)
                {
                    dest[is_idx] = src[is_idx];
                }
            } else {
                if let (Some(ref mut dest), Some(ref src)) = (
                    &mut inline_structure_wsel_inlet,
                    &super_inline_structure_wsel_inlet,
                ) {
                    dest[is_idx] = src[is_idx];
                }
                if let (Some(ref mut dest), Some(ref src)) = (
                    &mut inline_structure_wsel_outlet,
                    &super_inline_structure_wsel_outlet,
                ) {
                    dest[is_idx] = src[is_idx];
                }
                if let (Some(ref mut dest), Some(ref src)) = (
                    &mut inline_structure_q_weirs,
                    &super_inline_structure_q_weirs,
                ) {
                    dest[is_idx] = src[is_idx];
                }
            }
        }
    }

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
        let yc_val = critical_wsels[sorted_idx];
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

    let warnings = profile_warnings(
        inputs,
        &xs_list,
        &original_to_densified,
        &wsel_metric,
        &critical_wsels,
        ds_wsel_metric,
        &unbalanced_nodes,
        flow_reverses,
    );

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
        culvert_control_types,
        culvert_wsel_inlet,
        culvert_wsel_outlet,
        culvert_q_barrels,
        culvert_q_weirs,
        culvert_barrel_depths,
        culvert_barrel_velocities,
        culvert_barrel_froude,
        inline_structure_wsel_inlet,
        inline_structure_wsel_outlet,
        inline_structure_q_weirs,
    }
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
    let at_critical =
        sections_where(&|_, d| d != last && d != 0 && (wsel[d] - critical[d]).abs() < 2e-5);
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
            Some(IneffectiveFlowAreas::from_block_pairs(&[], &[], &[9.0], &[2.5]).unwrap());
        let mut xs_ds = metric_rect_channel(0.0, 0.0);
        xs_ds.ineffective_flow_areas =
            Some(IneffectiveFlowAreas::from_block_pairs(&[], &[], &[2.0], &[2.5]).unwrap());
        let base = SteadyInputs {
            cross_sections: vec![xs_us, xs_ds],
            flow_rate: 20.0,
            num_slices: Some(50),
            regime: 0,
            downstream_wsel: Some(1.6),
            max_spacing: Some(50.0),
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

        // Culvert inlet control puts the energy level at station 100 at about 1.0 + 4.25 = 5.25 ft.
        let hw_wsel = result.wsel[1];
        let energy = hw_wsel + result.velocity[1].powi(2) / 64.4;
        assert!((energy - 5.25).abs() < 0.05, "expected ~5.25, got {energy}");

        // Upstream section station 200 (index 0) WSEL is GVF solved starting from station 100's solved WSEL.
        assert!(result.wsel[0] > 2.0);

        let controls = result.culvert_control_types.expect("culvert_control_types");
        assert_eq!(controls.len(), 1);
        assert_eq!(controls[0], "inlet");

        let q_barrels = result.culvert_q_barrels.expect("culvert_q_barrels");
        assert!((q_barrels[0] - 100.0).abs() < 1e-6);
        let wsel_inlet = result.culvert_wsel_inlet.expect("culvert_wsel_inlet");
        assert!((wsel_inlet[0] - hw_wsel).abs() < 0.05);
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

        // Inlet control + explicit inlet type + control reporting
        let inlet_result = solve_steady(&base_culvert_tier1_inputs(channel.clone()));
        let controls = inlet_result
            .culvert_control_types
            .as_ref()
            .expect("culvert_control_types");
        assert_eq!(controls.len(), 1);
        assert_eq!(controls[0], "inlet");
        let energy = inlet_result.wsel[1] + inlet_result.velocity[1].powi(2) / 64.4;
        assert!((energy - 5.25).abs() < 0.05);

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
            bridge_weir_coeffs: Some(vec![1.44]),
            bridge_orifice_coeffs: Some(vec![0.5]),
            ..Default::default()
        };

        let result = solve_steady(&inputs);

        // Verification
        // WSEL at station 0 (index 2) should be 3.0 (downstream boundary)
        assert_eq!(result.wsel[2], 3.0);
        // WSEL at station 100 (index 1) — bridge Yarnell low-flow backwater
        assert!(
            (result.wsel[1] - 3.00247).abs() < 0.001,
            "Bridge upstream WSEL should match HEC-RAS Yarnell, got {}",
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
        // Equal discharge, K ratio 2:1 → friction slopes 1 and 4.
        let slope = |code: u8| {
            FrictionSlopeMethod::from_option(Some(code))
                .slope(2.0, 2.0, 2.0, 1.0)
                .unwrap()
        };
        assert!((slope(0) - 16.0 / 9.0).abs() < 1e-12);
        assert!((slope(1) - 2.5).abs() < 1e-12);
        assert!((slope(2) - 2.0).abs() < 1e-12);
        assert!((slope(3) - 1.6).abs() < 1e-12);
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
        assert!((energy(critical) - lowest).abs() < 1e-3);
        // A simple rectangle keeps the closed-form answer.
        let rect = metric_rect_channel(0.0, 0.0);
        let width = rect.x[2] - rect.x[1];
        let expected = ((30.0 / width).powi(2) / G_METRIC).cbrt();
        let got = solve_critical_depth_table(&rect.generate_lookup_table(200), 30.0);
        assert!((got - expected).abs() < 2e-3, "{got} vs {expected}");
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
            warnings.iter().any(|w| w.contains("defaulted to critical depth at station 50.00")),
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
}
