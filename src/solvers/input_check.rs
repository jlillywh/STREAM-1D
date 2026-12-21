//! Checks that steady inputs describe something that can be solved, with messages for the user.

use crate::solvers::gates::GateGroup;
use crate::geometry::CrossSection;
use crate::solvers::junction::has_tributary_junction;
use crate::solvers::steady::SteadyInputs;

/// Interpolated sections a reach may be split into.
const MAX_NODES: f64 = 100_000.0;
const MAX_SLICES: usize = 10_000;
const MAX_STD_STEP_TRIALS: usize = 500;
const MAX_COUNT: i32 = 1000;
/// Levels of tributaries that join tributaries.
const MAX_DEPTH: usize = 20;
const STATION_TOL: f64 = 1e-3;

/// Returns every problem that keeps the inputs from being solved, or `Ok`.
pub fn check_steady_inputs(inputs: &SteadyInputs) -> Result<(), Vec<String>> {
    check_reach(inputs, 0)
}

fn check_reach(inputs: &SteadyInputs, depth: usize) -> Result<(), Vec<String>> {
    let mut errors = Errors::default();
    if inputs.cross_sections.is_empty() {
        errors.add("No cross sections were given.".to_string());
    }
    errors.sections(&inputs.cross_sections, "Cross section");
    errors.flows(inputs);
    errors.options(inputs);
    errors.boundaries(inputs);
    errors.culverts(inputs);
    errors.weirs(inputs);
    errors.bridges(inputs);
    errors.junction(inputs);
    errors.tributaries(inputs, depth);
    errors.laterals(inputs);
    if errors.0.is_empty() { Ok(()) } else { Err(errors.0) }
}

/// Inputs that are solved, but not with everything the user gave.
pub(crate) fn unused_input_warnings(inputs: &SteadyInputs) -> Vec<String> {
    let mut warnings = Vec::new();
    let stations = || inputs.cross_sections.iter().map(|xs| xs.station);
    let (low, high) = (stations().fold(f64::INFINITY, f64::min), stations().fold(f64::NEG_INFINITY, f64::max));
    for (name, at) in [
        ("Culvert", &inputs.culvert_stations),
        ("Inline weir", &inputs.inline_structure_stations),
        ("Bridge", &inputs.bridge_stations),
    ] {
        for &s in at.iter().flatten().filter(|&&s| s < low || s > high) {
            warnings.push(format!(
                "{name} at station {s:.2} is not between two cross sections and was left out."
            ));
        }
    }
    let no_n: Vec<String> = inputs
        .cross_sections
        .iter()
        .filter(|xs| xs.n_stations.is_empty())
        .map(|xs| format!("{:.2}", xs.station))
        .collect();
    if !no_n.is_empty() {
        warnings.push(format!("No Manning's n was given at station {}; 0.035 was used.", no_n.join(", ")));
    }
    for (side, wrong, levees, elevations) in [
        ("left", "right", &inputs.levee_left_stations, &inputs.levee_left_elevations),
        ("right", "left", &inputs.levee_right_stations, &inputs.levee_right_elevations),
    ] {
        let given = |v: &Option<Vec<f64>>, i: usize| v.as_ref().and_then(|v| v.get(i)).copied().unwrap_or(0.0);
        let cut_off: Vec<String> = inputs
            .cross_sections
            .iter()
            .enumerate()
            .filter(|&(i, xs)| {
                let (levee, top) = (given(levees, i), given(elevations, i));
                // Both at zero means that there is no levee.
                let lowest = xs.x.iter().zip(&xs.y).min_by(|a, b| a.1.total_cmp(b.1));
                (levee != 0.0 || top != 0.0)
                    && lowest.is_some_and(|(&x, _)| if side == "left" { levee > x } else { levee < x })
            })
            .map(|(_, xs)| format!("{:.2}", xs.station))
            .collect();
        if !cut_off.is_empty() {
            warnings.push(format!(
                "The {side} levee is {wrong} of the channel at station {}, which keeps water out of the channel until it tops the levee.",
                cut_off.join(", ")
            ));
        }
    }
    let (kind, level) = if inputs.flow_rate < 0.0 {
        (inputs.upstream_bc_type, inputs.upstream_wsel)
    } else {
        (inputs.downstream_bc_type, inputs.downstream_wsel)
    };
    if inputs.regime != 1 && kind.unwrap_or(0) == 0 && level.is_none() {
        warnings.push("No starting water level was given; critical depth was used.".to_string());
    }
    warnings
}

#[derive(Default)]
struct Errors(Vec<String>);

impl Errors {
    fn add(&mut self, message: String) {
        self.0.push(message);
    }

    fn require(&mut self, ok: bool, message: impl FnOnce() -> String) -> bool {
        if !ok {
            self.0.push(message());
        }
        ok
    }

    fn sections(&mut self, sections: &[CrossSection], name: &str) {
        for xs in sections {
            if !self.require(xs.station.is_finite(), || format!("A {} has no valid river station.", name.to_lowercase())) {
                continue;
            }
            let at = format!("{name} at station {:.2}", xs.station);
            self.section(xs, &at);
        }
        if let Some(first) = sections.first() {
            self.require(sections.iter().all(|xs| xs.unit_system == first.unit_system), || {
                format!("{name}s use different unit systems; they must all use the same one.")
            });
        }
        let mut stations: Vec<f64> = sections.iter().map(|xs| xs.station).collect();
        stations.sort_by(f64::total_cmp);
        for w in stations.windows(2).filter(|w| w[1] - w[0] < STATION_TOL) {
            self.add(format!("Two {}s have the same station, {:.2}.", name.to_lowercase(), w[0]));
        }
    }

    fn section(&mut self, xs: &CrossSection, at: &str) {
        let (x, y) = (&xs.x, &xs.y);
        if !self.require(x.len() == y.len(), || {
            format!("{at} has {} horizontal positions but {} elevations.", x.len(), y.len())
        }) {
            return;
        }
        if !self.require(x.len() >= 2, || format!("{at} needs at least two ground points.")) {
            return;
        }
        if !self.require(x.iter().chain(y).all(|v| v.is_finite()), || {
            format!("{at} has a ground point that is not a number.")
        }) {
            return;
        }
        if let Some(i) = x.windows(2).position(|w| w[1] < w[0]) {
            self.add(format!(
                "{at}: ground points must run from left to right, but point {} ({:.2}) is left of point {} ({:.2}).",
                i + 2, x[i + 1], i + 1, x[i]
            ));
        }
        self.require(x[x.len() - 1] != x[0], || format!("{at} has no width."));
        if !xs.n_stations.is_empty() {
            self.require(xs.n_values.len() >= xs.n_stations.len(), || {
                format!(
                    "{at} has {} Manning's n positions but {} values.",
                    xs.n_stations.len(), xs.n_values.len()
                )
            });
            self.require(xs.n_stations.windows(2).all(|w| w[1] >= w[0]) && xs.n_stations[0].is_finite(), || {
                format!("{at}: Manning's n positions must run from left to right.")
            });
        }
        if let Some(n) = xs.n_values.iter().find(|n| !(n.is_finite() && **n > 0.0)) {
            self.add(format!("{at} has a Manning's n of {n}; it must be above zero."));
        }
        if let Some(flags) = &xs.is_overbank {
            self.require(flags.is_empty() || flags.len() == x.len(), || {
                format!("{at} has {} overbank marks for {} ground points.", flags.len(), x.len())
            });
        }
        for block in xs.blocked_obstructions.iter().flatten() {
            self.require(
                block.stations.len() == block.elevations.len()
                    && block.stations.iter().chain(&block.elevations).all(|v| v.is_finite()),
                || format!("{at} has an obstruction without an elevation at every position."),
            );
        }
        if let Some(areas) = &xs.ineffective_flow_areas {
            self.require(
                areas.left_blocks.iter().chain(&areas.right_blocks).all(|b| b.station.is_finite() && b.elevation.is_finite()),
                || format!("{at} has an ineffective area whose position or elevation is not a number."),
            );
        }
        for (name, c) in [("contraction", xs.coeff_contraction), ("expansion", xs.coeff_expansion)] {
            self.coefficient(c, &format!("{at}: the {name} coefficient"));
        }
    }

    fn coefficient(&mut self, value: Option<f64>, name: &str) {
        if let Some(v) = value.filter(|v| !(0.0..=10.0).contains(v)) {
            self.add(format!("{name} is {v}; it must be between 0 and 10."));
        }
    }

    fn flows(&mut self, inputs: &SteadyInputs) {
        let rates: Vec<f64> = std::iter::once(inputs.flow_rate)
            .chain(inputs.flow_rates.iter().flatten().copied())
            .collect();
        if !self.require(rates.iter().all(|q| q.abs() < 1e9), || {
            "A flow rate is not a number, or is far too large.".to_string()
        }) {
            return;
        }
        let used = || {
            (0..inputs.cross_sections.len())
                .map(|i| inputs.flow_rates.as_ref().and_then(|q| q.get(i)).copied().unwrap_or(inputs.flow_rate))
        };
        self.require(!(used().any(|q| q > 0.0) && used().any(|q| q < 0.0)), || {
            "Flow runs downstream at some sections and upstream at others.".to_string()
        });
    }

    fn options(&mut self, inputs: &SteadyInputs) {
        self.require(inputs.regime <= 2, || {
            format!("Flow regime {} is not known; use 0 (subcritical), 1 (supercritical) or 2 (mixed).", inputs.regime)
        });
        self.require(inputs.num_slices.unwrap_or(0) <= MAX_SLICES, || {
            format!("num_slices is above {MAX_SLICES}.")
        });
        self.require(inputs.max_std_step_trials.unwrap_or(0) <= MAX_STD_STEP_TRIALS, || {
            format!("max_std_step_trials is above {MAX_STD_STEP_TRIALS}.")
        });
        self.coefficient(inputs.coeff_contraction, "The contraction coefficient");
        self.coefficient(inputs.coeff_expansion, "The expansion coefficient");
        if let Some(spacing) = inputs.max_spacing {
            let stations = inputs.cross_sections.iter().map(|xs| xs.station);
            let length = stations.clone().fold(f64::NEG_INFINITY, f64::max) - stations.fold(f64::INFINITY, f64::min);
            self.require(spacing.is_finite(), || "The maximum spacing is not a number.".to_string());
            self.require(spacing <= 0.0 || !(length / spacing > MAX_NODES), || {
                format!("A maximum spacing of {spacing} is too small for a reach {length:.0} long.")
            });
        }
        for (name, values) in [
            ("left levee", [&inputs.levee_left_stations, &inputs.levee_left_elevations]),
            ("right levee", [&inputs.levee_right_stations, &inputs.levee_right_elevations]),
            ("overbank length", [&inputs.reach_lengths_left, &inputs.reach_lengths_right]),
        ] {
            self.require(values.iter().copied().flatten().flatten().all(|v| v.is_finite()), || {
                format!("A {name} is not a number.")
            });
        }
        self.require(
            [&inputs.reach_lengths_left, &inputs.reach_lengths_right].into_iter().flatten().flatten().all(|&l| !(l < 0.0)),
            || "An overbank length is below zero.".to_string(),
        );
    }

    fn boundaries(&mut self, inputs: &SteadyInputs) {
        for (name, kind, level, slope, q, w) in [
            (
                "downstream", inputs.downstream_bc_type, inputs.downstream_wsel, inputs.downstream_bc_slope,
                &inputs.downstream_bc_rating_q, &inputs.downstream_bc_rating_wsel,
            ),
            (
                "upstream", inputs.upstream_bc_type, inputs.upstream_wsel, inputs.upstream_bc_slope,
                &inputs.upstream_bc_rating_q, &inputs.upstream_bc_rating_wsel,
            ),
        ] {
            match kind.unwrap_or(0) {
                0 => {
                    self.require(level.unwrap_or(0.0).is_finite(), || format!("The {name} water level is not a number."));
                }
                1 => {}
                2 => {
                    let slope = slope.unwrap_or(0.01);
                    self.require(slope.is_finite() && slope > 0.0, || {
                        format!("The {name} slope for normal depth is {slope}; it must be above zero.")
                    });
                }
                3 => {
                    let (q, w) = (q.as_deref().unwrap_or(&[]), w.as_deref().unwrap_or(&[]));
                    self.require(
                        !q.is_empty() && q.len() == w.len() && q.iter().chain(w).all(|v| v.is_finite()),
                        || format!("The {name} rating curve needs a water level for every flow."),
                    );
                }
                other => self.add(format!("The {name} boundary type {other} is not known; use 0 to 3.")),
            }
        }
    }

    /// Every given value of `values` must pass `ok`.
    fn each(&mut self, name: &str, stations: &[f64], values: &Option<Vec<f64>>, what: &str, rule: Rule) {
        for (&s, &v) in stations.iter().zip(values.iter().flatten()) {
            let (ok, must) = match rule {
                Rule::Number => (true, "be a number"),
                Rule::AboveZero => (v > 0.0, "be above zero"),
                Rule::NotNegative => (v >= 0.0, "not be below zero"),
            };
            if !v.is_finite() || !ok {
                self.add(format!("{name} at station {s:.2}: {what} is {v}; it must {must}."));
            }
        }
    }

    fn count(&mut self, name: &str, stations: &[f64], values: &Option<Vec<i32>>, what: &str) {
        for (&s, &v) in stations.iter().zip(values.iter().flatten()) {
            self.require((0..=MAX_COUNT).contains(&v), || {
                format!("{name} at station {s:.2}: {v} {what}; the number must be between 0 and {MAX_COUNT}.")
            });
        }
    }

    fn profile(&mut self, name: &str, stations: &[f64], x: &Option<Vec<Vec<f64>>>, z: &Option<Vec<Vec<f64>>>, what: &str) {
        for (i, &s) in stations.iter().enumerate() {
            let at = |v: &Option<Vec<Vec<f64>>>| v.as_ref().and_then(|v| v.get(i)).cloned().unwrap_or_default();
            let (x, z) = (at(x), at(z));
            self.require(x.len() == z.len() && x.iter().chain(&z).all(|v| v.is_finite()), || {
                format!("{name} at station {s:.2}: the {what} needs an elevation at every position.")
            });
            self.require(x.windows(2).all(|w| w[1] >= w[0]), || {
                format!("{name} at station {s:.2}: the {what} must run from left to right.")
            });
        }
    }

    fn stations<'a>(&mut self, name: &str, stations: &'a Option<Vec<f64>>) -> &'a [f64] {
        let stations = stations.as_deref().unwrap_or(&[]);
        self.require(stations.iter().all(|s| s.is_finite()), || format!("A {name} has no valid station."));
        stations
    }

    fn culverts(&mut self, inputs: &SteadyInputs) {
        let at = self.stations("culvert", &inputs.culvert_stations);
        let name = "Culvert";
        for (i, &s) in at.iter().enumerate() {
            let shape = inputs.culvert_shape_types.as_ref().and_then(|v| v.get(i)).copied().unwrap_or(0);
            self.require((0..=7).contains(&shape), || format!("{name} at station {s:.2}: shape {shape} is not known."));
            if shape == 7 {
                let tables = [
                    &inputs.culvert_custom_shape_tbl_ys,
                    &inputs.culvert_custom_shape_tbl_areas,
                    &inputs.culvert_custom_shape_tbl_perimeters,
                    &inputs.culvert_custom_shape_tbl_top_widths,
                ]
                .map(|t| t.as_ref().and_then(|t| t.get(i)).cloned().unwrap_or_default());
                self.require(
                    tables[0].len() >= 2
                        && tables.iter().all(|t| t.len() == tables[0].len() && t.iter().all(|v| v.is_finite()))
                        && tables[0].windows(2).all(|w| w[1] > w[0]),
                    || format!("{name} at station {s:.2}: the custom shape needs depth, area, perimeter and width in every row, with rising depth."),
                );
            }
        }
        self.count(name, at, &inputs.culvert_barrels, "barrels");
        self.count(name, at, &inputs.culvert_active_barrels, "active barrels");
        for sizes in [&inputs.culvert_barrel_spans, &inputs.culvert_barrel_rises] {
            self.require(sizes.iter().flatten().flatten().all(|v| v.is_finite() && *v >= 0.0), || {
                "A culvert barrel size is below zero or not a number.".to_string()
            });
        }
        for (what, values, rule) in [
            ("the span", &inputs.culvert_spans, Rule::AboveZero),
            ("the rise", &inputs.culvert_rises, Rule::AboveZero),
            ("the length", &inputs.culvert_lengths, Rule::NotNegative),
            ("Manning's n", &inputs.culvert_roughness_ns, Rule::AboveZero),
            ("the bottom Manning's n", &inputs.culvert_roughness_n_bottoms, Rule::NotNegative),
            ("the entrance loss coefficient", &inputs.culvert_entrance_loss_coeffs, Rule::NotNegative),
            ("the exit loss coefficient", &inputs.culvert_exit_loss_coeffs, Rule::NotNegative),
            ("the blocked depth", &inputs.culvert_depth_blockeds, Rule::NotNegative),
            ("the depth of the bottom n", &inputs.culvert_depth_bottom_ns, Rule::NotNegative),
            ("the upstream invert", &inputs.culvert_z_ups, Rule::Number),
            ("the downstream invert", &inputs.culvert_z_downs, Rule::Number),
            ("the road elevation", &inputs.culvert_crest_elevs, Rule::Number),
            ("the road weir coefficient", &inputs.culvert_weir_coeffs, Rule::NotNegative),
            ("the road weir length", &inputs.culvert_weir_lengths, Rule::NotNegative),
            ("the skew angle", &inputs.culvert_skew_angles, Rule::Number),
        ] {
            self.each(name, at, values, what, rule);
        }
        self.profile(name, at, &inputs.culvert_roadway_stations, &inputs.culvert_roadway_elevations, "road profile");
    }

    fn weirs(&mut self, inputs: &SteadyInputs) {
        let at = self.stations("inline weir", &inputs.inline_structure_stations);
        for (what, values, rule) in [
            ("the crest elevation", &inputs.inline_structure_crest_elevs, Rule::Number),
            ("the weir coefficient", &inputs.inline_structure_weir_coeffs, Rule::AboveZero),
            ("the crest length", &inputs.inline_structure_weir_lengths, Rule::NotNegative),
            ("the length along the river", &inputs.inline_structure_lengths, Rule::NotNegative),
        ] {
            self.each("Inline weir", at, values, what, rule);
        }
        self.profile(
            "Inline weir", at, &inputs.inline_structure_roadway_stations, &inputs.inline_structure_roadway_elevations,
            "crest profile",
        );
        self.each("Inline weir", at, &inputs.inline_structure_design_heads, "the design head", Rule::NotNegative);
        for (i, s) in at.iter().enumerate() {
            let shape = inputs.inline_structure_weir_shapes.as_ref().and_then(|v| v.get(i)).copied().unwrap_or(0);
            self.require((0..=2).contains(&shape), || {
                format!("Inline weir at station {s:.2}: crest shape {shape} is not known; use 0 (broad), 1 (ogee) or 2 (sharp).")
            });
            let gates = inputs.inline_structure_gates.as_ref().and_then(|g| g.get(i)).map_or(&[][..], |g| &g[..]);
            for (k, g) in gates.iter().enumerate() {
                self.gates(g, &format!("Inline weir at station {s:.2}, gate group {}", k + 1));
            }
            let open = gates.iter().any(|g| g.count > 0 && (g.opening > 0.0 || g.gate_type == 2));
            let some = |v: &Option<Vec<f64>>| v.as_ref().and_then(|v| v.get(i)).is_some_and(|&v| v > 0.0);
            let crest = some(&inputs.inline_structure_weir_lengths)
                || inputs.inline_structure_roadway_stations.as_ref().and_then(|v| v.get(i)).is_some_and(|v| v.len() >= 2);
            self.require(gates.is_empty() || open || crest, || {
                format!("Inline weir at station {s:.2}: all gates are closed and there is no crest for the water to flow over.")
            });
        }
    }

    fn gates(&mut self, g: &GateGroup, name: &str) {
        self.require((0..=2).contains(&g.gate_type), || {
            format!("{name}: gate type {} is not known; use 0 (sluice), 1 (radial) or 2 (overflow).", g.gate_type)
        });
        self.require((0..=2).contains(&g.weir_shape), || {
            format!("{name}: sill shape {} is not known; use 0 (broad), 1 (ogee) or 2 (sharp).", g.weir_shape)
        });
        self.require((0..=MAX_COUNT).contains(&g.count), || {
            format!("{name}: the number of open gates must be 0 to {MAX_COUNT}, not {}.", g.count)
        });
        self.require(g.invert.is_finite(), || format!("{name}: the sill elevation is not a number."));
        for (what, value) in [
            ("the width", g.width),
            ("the discharge coefficient", g.discharge_coeff),
            ("the submerged coefficient", g.orifice_coeff),
            ("the weir coefficient", g.weir_coeff.unwrap_or(1.0)),
            ("the head exponent", g.head_exponent),
            ("the opening exponent", g.opening_exponent),
        ] {
            self.require(value.is_finite() && value > 0.0, || format!("{name}: {what} must be more than 0, not {value}."));
        }
        for (what, value) in [
            ("the opening", g.opening),
            ("the trunnion height", g.trunnion_height),
            ("the trunnion exponent", g.trunnion_exponent),
            ("the design head", g.design_head),
            ("the station", g.station.abs()),
        ] {
            self.require(value.is_finite() && value >= 0.0, || format!("{name}: {what} cannot be {value}."));
        }
    }

    fn bridges(&mut self, inputs: &SteadyInputs) {
        let at = self.stations("bridge", &inputs.bridge_stations);
        let name = "Bridge";
        for (what, values, rule) in [
            ("the low chord", &inputs.bridge_low_chords, Rule::Number),
            ("the high chord", &inputs.bridge_high_chords, Rule::Number),
            ("the pier width", &inputs.bridge_pier_widths, Rule::NotNegative),
            ("the length", &inputs.bridge_lengths, Rule::NotNegative),
            ("the weir coefficient", &inputs.bridge_weir_coeffs, Rule::NotNegative),
            ("the orifice coefficient", &inputs.bridge_orifice_coeffs, Rule::NotNegative),
            ("the skew angle", &inputs.bridge_skew_angles, Rule::Number),
        ] {
            self.each(name, at, values, what, rule);
        }
        self.count(name, at, &inputs.bridge_num_piers, "piers");
        for (i, &s) in at.iter().enumerate() {
            let value = |v: &Option<Vec<f64>>| v.as_ref().and_then(|v| v.get(i)).copied();
            let stations = || inputs.cross_sections.iter().map(|xs| xs.station);
            let reach = stations().fold(f64::NEG_INFINITY, f64::max) - stations().fold(f64::INFINITY, f64::min);
            if let Some(length) = value(&inputs.bridge_lengths) {
                self.require(!(length > reach), || {
                    format!("{name} at station {s:.2} is {length:.2} long, longer than the whole reach.")
                });
            }
            if let (Some(low), Some(high)) = (value(&inputs.bridge_low_chords), value(&inputs.bridge_high_chords)) {
                self.require(!(high < low), || {
                    format!("{name} at station {s:.2}: the top of the deck ({high:.2}) is below its underside ({low:.2}).")
                });
            }
        }
        for (x, z, what) in [
            (&inputs.bridge_deck_stations, &inputs.bridge_deck_low_elevations, "underside of the deck"),
            (&inputs.bridge_deck_stations, &inputs.bridge_deck_high_elevations, "top of the deck"),
            (&inputs.bridge_deck_stations_downstream, &inputs.bridge_deck_low_elevations_downstream, "underside of the downstream deck"),
            (&inputs.bridge_deck_stations_downstream, &inputs.bridge_deck_high_elevations_downstream, "top of the downstream deck"),
        ] {
            self.profile(name, at, x, z, what);
        }
        for sections in [
            &inputs.bridge_upstream_cross_sections, &inputs.bridge_downstream_cross_sections,
            &inputs.bridge_approach_cross_sections, &inputs.bridge_departure_cross_sections,
        ] {
            for xs in sections.iter().flatten().flatten() {
                self.section(xs, &format!("Bridge section at station {:.2}", xs.station));
            }
        }
        for xs in inputs.bridge_internal_cross_sections.iter().flatten().flatten() {
            self.section(xs, &format!("Bridge section at station {:.2}", xs.station));
        }
    }

    fn laterals(&mut self, inputs: &SteadyInputs) {
        let Some(structures) = inputs.lateral_structures.as_ref().filter(|s| !s.is_empty()) else { return };
        let down = |q: f64| q >= 0.0;
        self.require(down(inputs.flow_rate) && inputs.flow_rates.iter().flatten().all(|&q| down(q)), || {
            "Flow in a river with lateral structures must run downstream.".to_string()
        });
        self.require(inputs.cross_sections.len() >= 2, || "A lateral structure needs at least two cross sections.".to_string());
        for (i, s) in structures.iter().enumerate() {
            let name = format!("Lateral structure {}", i + 1);
            let numbers = [
                s.upstream_station, s.distance, s.design_head, s.weir_coeff.unwrap_or(1.0), s.tailwater.unwrap_or(0.0),
            ];
            let points = s.weir_stations.iter().chain(&s.weir_elevations);
            if !self.require(numbers.iter().chain(points).all(|v| v.is_finite()), || format!("{name} has a value that is not a number.")) {
                continue;
            }
            self.require(s.distance >= 0.0 && s.design_head >= 0.0 && s.weir_coeff.unwrap_or(1.0) > 0.0, || {
                format!("{name}: the distance and the design head cannot be below zero, and the weir coefficient must be above zero.")
            });
            self.require((0..=2).contains(&s.side), || {
                format!("{name}: side {} is not known; use 0 (left), 1 (channel) or 2 (right).", s.side)
            });
            self.require((0..=2).contains(&s.weir_shape), || {
                format!("{name}: crest shape {} is not known; use 0 (broad), 1 (ogee) or 2 (sharp).", s.weir_shape)
            });
            let (x, z) = (&s.weir_stations, &s.weir_elevations);
            let line = x.len() == z.len() && x.len() != 1 && x.windows(2).all(|w| w[1] >= w[0]);
            self.require(line && (x.len() >= 2 || !s.gates.is_empty()), || {
                format!("{name} needs a crest of two or more points from upstream to downstream, or gates.")
            });
            for (k, g) in s.gates.iter().enumerate() {
                self.gates(g, &format!("{name}, gate group {}", k + 1));
                let (first, last) = (x.first().copied().unwrap_or(0.0), x.last().copied().unwrap_or(f64::INFINITY));
                self.require(g.station >= first && g.station <= last, || {
                    format!("{name}, gate group {}: its station is not along the structure.", k + 1)
                });
            }
            let at = inputs.cross_sections.iter().position(|xs| (xs.station - s.upstream_station).abs() < 1e-4);
            let Some(at) = at else {
                self.add(format!("{name}: there is no cross section at station {:.2}.", s.upstream_station));
                continue;
            };
            let line = crate::solvers::lateral::distances(inputs, s.side);
            let start = line.iter().find(|(i, _)| *i == at).map_or(0.0, |l| l.1);
            let room = line.last().map_or(0.0, |l| l.1) - start;
            let needed = s.distance + s.length();
            self.require(needed <= room * 1.001 + 1e-6, || {
                format!("{name} ends {needed:.2} below station {:.2}, but the river has sections only for {room:.2}.", s.upstream_station)
            });
        }
    }

    fn tributaries(&mut self, inputs: &SteadyInputs, depth: usize) {
        let main = &inputs.cross_sections;
        for (i, t) in inputs.tributaries.iter().flatten().enumerate() {
            let name = format!("Tributary {}", i + 1);
            let at = t.junction_station;
            self.require(main.iter().any(|xs| (xs.station - at).abs() < 1e-4), || {
                format!("{name} joins at station {at:.2}, but there is no cross section there.")
            });
            self.require(main.iter().any(|xs| xs.station < at - 1e-4), || {
                format!("{name} needs at least one cross section of the river it joins below the junction.")
            });
            self.require((0..=2).contains(&t.junction_method), || {
                format!("{name}: junction method {} is not known; use 0 (level), 1 (energy) or 2 (momentum).", t.junction_method)
            });
            self.require(t.junction_length.is_finite() && t.junction_length >= 0.0, || {
                format!("{name}: the distance across the junction must be zero or more.")
            });
            self.require([t.angle, t.main_angle].iter().all(|a| a.abs() <= 90.0), || {
                format!("{name}: junction angles must be between 0 and 90 degrees.")
            });
            if let (Some(a), Some(b)) = (main.first(), t.reach.cross_sections.first()) {
                self.require(a.unit_system == b.unit_system, || {
                    format!("{name} and the river it joins use different unit systems.")
                });
            }
            let flows = |r: &SteadyInputs| r.flow_rate >= 0.0 && r.flow_rates.iter().flatten().all(|&q| q >= 0.0);
            self.require(flows(inputs) && flows(&t.reach), || {
                "Flows in a river with tributaries must run downstream.".to_string()
            });
            if depth >= MAX_DEPTH {
                self.add(format!("{name}: tributaries are nested more than {MAX_DEPTH} deep."));
            } else if let Err(errors) = check_reach(&t.reach, depth + 1) {
                errors.iter().for_each(|e| self.add(format!("{name}: {e}")));
            }
        }
    }

    fn junction(&mut self, inputs: &SteadyInputs) {
        let has_sections = inputs.tributary_cross_sections.as_ref().is_some_and(|xs| !xs.is_empty());
        if !has_tributary_junction(inputs) {
            self.require(!has_sections, || {
                "A tributary needs its own flow rate and the main-river station where it joins.".to_string()
            });
            return;
        }
        self.sections(inputs.tributary_cross_sections.as_deref().unwrap_or(&[]), "Tributary section");
        let (at, q) = (inputs.junction_main_station.unwrap_or(f64::NAN), inputs.tributary_flow_rate.unwrap_or(f64::NAN));
        self.require(q.is_finite() && q >= 0.0 && inputs.flow_rate >= 0.0, || {
            "Flows at a junction must run downstream.".to_string()
        });
        let main = &inputs.cross_sections;
        if self.require(main.iter().any(|xs| (xs.station - at).abs() < 1e-4), || {
            format!("The tributary joins at station {at:.2}, but the main river has no cross section there.")
        }) {
            self.require(main.iter().filter(|xs| xs.station < at - 1e-4).count() >= 1, || {
                "The main river needs at least one cross section below the junction.".to_string()
            });
        }
        if let (Some(a), Some(b)) = (main.first(), inputs.tributary_cross_sections.iter().flatten().next()) {
            self.require(a.unit_system == b.unit_system, || {
                "The tributary and the main river use different unit systems.".to_string()
            });
        }
        self.require(inputs.junction_tributary_length.unwrap_or(0.0).is_finite(), || {
            "The distance across the junction is not a number.".to_string()
        });
    }
}

#[derive(Clone, Copy)]
enum Rule {
    Number,
    AboveZero,
    NotNegative,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solvers::{solve_steady, try_solve_steady};
    use crate::utils::UnitSystem;

    fn section(station: f64) -> CrossSection {
        CrossSection {
            station,
            x: vec![0.0, 10.0, 30.0, 40.0],
            y: vec![10.0, 0.0, 0.0, 10.0].iter().map(|y| y + 0.001 * station).collect(),
            n_stations: vec![0.0],
            n_values: vec![0.03],
            unit_system: UnitSystem::USCustomary,
            ..Default::default()
        }
    }

    fn reach() -> SteadyInputs {
        SteadyInputs {
            cross_sections: [900.0, 600.0, 300.0, 0.0].map(section).to_vec(),
            flow_rate: 300.0,
            downstream_wsel: Some(4.0),
            ..Default::default()
        }
    }

    /// The only message for the reach after `change`.
    fn refused(change: impl Fn(&mut SteadyInputs)) -> String {
        let mut inputs = reach();
        change(&mut inputs);
        let errors = check_steady_inputs(&inputs).expect_err("should be refused");
        assert_eq!(errors.len(), 1, "{errors:?}");
        errors[0].clone()
    }

    fn warned(change: impl Fn(&mut SteadyInputs)) -> Vec<String> {
        let mut inputs = reach();
        change(&mut inputs);
        try_solve_steady(&inputs).expect("should be solved").warnings
    }

    #[test]
    fn a_sound_reach_passes_without_messages() {
        assert_eq!(check_steady_inputs(&reach()), Ok(()));
        assert!(solve_steady(&reach()).warnings.is_empty());
    }

    #[test]
    fn unusable_inputs_are_named() {
        let cases: Vec<(String, &str)> = vec![
            (refused(|i| i.cross_sections.clear()), "No cross sections"),
            (refused(|i| i.cross_sections[1].x.reverse()), "from left to right"),
            (refused(|i| { i.cross_sections[1].x.pop(); }), "3 horizontal positions but 4 elevations"),
            (refused(|i| i.cross_sections[1].y[0] = f64::NAN), "not a number"),
            (refused(|i| i.cross_sections[1].n_values = vec![0.0]), "must be above zero"),
            (refused(|i| i.cross_sections[1].n_values.clear()), "1 Manning's n positions but 0 values"),
            (refused(|i| i.cross_sections[1].station = 900.0), "same station, 900.00"),
            (refused(|i| i.cross_sections[1].unit_system = UnitSystem::Metric), "different unit systems"),
            (refused(|i| i.flow_rate = f64::NAN), "flow rate"),
            (refused(|i| i.flow_rates = Some(vec![300.0, -300.0, 300.0, 300.0])), "downstream at some sections"),
            (refused(|i| i.regime = 7), "regime 7"),
            (refused(|i| i.max_spacing = Some(1e-6)), "too small"),
            (refused(|i| i.downstream_wsel = Some(f64::NAN)), "downstream water level"),
            (refused(|i| { i.downstream_bc_type = Some(2); i.downstream_bc_slope = Some(0.0) }), "above zero"),
            (refused(|i| i.downstream_bc_type = Some(3)), "rating curve"),
            (refused(|i| i.tributary_cross_sections = Some(vec![section(100.0)])), "tributary needs"),
            (
                refused(|i| {
                    i.tributary_cross_sections = Some(vec![section(100.0)]);
                    i.tributary_flow_rate = Some(10.0);
                    i.junction_main_station = Some(450.0);
                }),
                "no cross section there",
            ),
            (
                refused(|i| {
                    i.bridge_stations = Some(vec![450.0]);
                    i.bridge_low_chords = Some(vec![9.0]);
                    i.bridge_high_chords = Some(vec![7.0]);
                }),
                "below its underside",
            ),
            (
                refused(|i| {
                    i.culvert_stations = Some(vec![450.0]);
                    i.culvert_rises = Some(vec![-2.0]);
                }),
                "the rise is -2; it must be above zero",
            ),
        ];
        for (message, part) in cases {
            assert!(message.contains(part), "{message:?} lacks {part:?}");
        }
    }

    #[test]
    fn inputs_left_out_of_the_solution_are_reported() {
        let has = |warnings: Vec<String>, part: &str| {
            assert!(warnings.iter().any(|w| w.contains(part)), "{warnings:?} lacks {part:?}");
        };
        let weir = |i: &mut SteadyInputs, at: &[f64]| {
            i.inline_structure_stations = Some(at.to_vec());
            i.inline_structure_crest_elevs = Some(vec![3.0; at.len()]);
            i.inline_structure_weir_coeffs = Some(vec![3.0; at.len()]);
            i.inline_structure_weir_lengths = Some(vec![30.0; at.len()]);
        };
        has(warned(|i| weir(i, &[2000.0])), "station 2000.00 is not between");
        has(warned(|i| weir(i, &[500.0, 400.0])), "station 500.00 was left out: another one");
        has(
            warned(|i| {
                weir(i, &[450.0]);
                i.culvert_stations = Some(vec![450.0]);
            }),
            "Inline weir at station 450.00 was left out: the culvert",
        );
        has(
            warned(|i| {
                i.bridge_computation_methods = Some(vec![0]);
                i.bridge_stations = Some(vec![600.0]);
                i.bridge_low_chords = Some(vec![9.0]);
                i.bridge_high_chords = Some(vec![11.0]);
                i.bridge_lengths = Some(vec![50.0]);
            }),
            "cross section at station 600.00 is inside a structure",
        );
        has(
            warned(|i| {
                i.levee_left_stations = Some(vec![0.0, 25.0, 0.0, 0.0]);
                i.levee_left_elevations = Some(vec![0.0, 6.0, 0.0, 0.0]);
            }),
            "left levee is right of the channel at station 600.00,",
        );
        has(warned(|i| i.downstream_wsel = None), "No starting water level");
        has(warned(|i| i.cross_sections[0].n_stations.clear()), "No Manning's n was given at station 900.00");
        has(
            warned(|i| {
                weir(i, &[450.0]);
                i.regime = 1;
                i.upstream_wsel = Some(1.6);
            }),
            "supercritical-only run cannot show",
        );
    }
    /// Water that runs against the stations gives the mirror image of the same river.
    #[test]
    fn flows_and_rating_curves_work_against_the_stations() {
        let mut down = SteadyInputs { downstream_wsel: None, downstream_bc_type: Some(3), ..reach() };
        down.cross_sections.iter_mut().zip([1.5, 1.0, 0.5, 0.0]).for_each(|(xs, rise)| {
            xs.y = vec![10.0 + rise, rise, rise, 10.0 + rise];
        });
        down.flow_rates = Some(vec![300.0, 300.0, 500.0, 500.0]);
        down.flow_rate = 300.0;
        down.downstream_bc_rating_q = Some(vec![0.0, 1000.0]);
        down.downstream_bc_rating_wsel = Some(vec![2.0, 8.0]);

        let mut up = down.clone();
        up.cross_sections.iter_mut().for_each(|xs| xs.station = -xs.station);
        up.flow_rate = -300.0;
        up.flow_rates = Some(vec![-300.0, -300.0, -500.0, -500.0]);
        up.upstream_bc_type = up.downstream_bc_type.take();
        up.upstream_bc_rating_q = up.downstream_bc_rating_q.take();
        up.upstream_bc_rating_wsel = up.downstream_bc_rating_wsel.take();

        let (a, b) = (solve_steady(&down), solve_steady(&up));
        assert!((a.wsel[3] - 5.0).abs() < 1e-9, "{:?}", a.wsel);
        for (x, y) in a.wsel.iter().zip(&b.wsel) {
            assert!((x - y).abs() < 1e-6, "{:?} {:?}", a.wsel, b.wsel);
        }
    }

    #[test]
    fn rejects_excessive_max_std_step_trials() {
        let mut ok = reach();
        ok.max_std_step_trials = Some(MAX_STD_STEP_TRIALS);
        assert!(check_steady_inputs(&ok).is_ok());

        let mut bad = reach();
        bad.max_std_step_trials = Some(MAX_STD_STEP_TRIALS + 1);
        let errs = check_steady_inputs(&bad).unwrap_err();
        assert!(errs.iter().any(|e| e.contains("max_std_step_trials")), "{errs:?}");
    }
}
