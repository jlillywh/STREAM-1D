//! Lateral weirs and gates on random rivers: the flow that leaves must agree with the levels that
//! the river has without it.

use stream1d::geometry::CrossSection;
use stream1d::solvers::gates::GateGroup;
use stream1d::solvers::lateral::LateralStructure;
use stream1d::solvers::{try_solve_steady, SteadyInputs, Tributary};
use stream1d::utils::UnitSystem;

struct Rng(u64);

impl Rng {
    fn range(&mut self, a: f64, b: f64) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        a + (b - a) * ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn with(mut inputs: SteadyInputs, change: impl FnOnce(&mut SteadyInputs)) -> SteadyInputs {
    change(&mut inputs);
    inputs
}

fn section(station: f64, bed: f64, width: f64, side: f64, height: f64) -> CrossSection {
    CrossSection {
        station,
        x: vec![0.0, side * height, side * height + width, 2.0 * side * height + width],
        y: vec![bed + height, bed, bed, bed + height],
        n_stations: vec![0.0],
        n_values: vec![0.03],
        unit_system: UnitSystem::USCustomary,
        ..Default::default()
    }
}

/// A river with a uniform bed slope and the depth it would have without losses.
fn river(r: &mut Rng) -> (SteadyInputs, f64, f64) {
    let (width, side) = (r.range(10.0, 200.0), r.range(0.0, 3.0));
    let slope = 10f64.powf(r.range(-4.0, -2.3));
    let depth = r.range(2.0, 12.0);
    let spacing = r.range(50.0, 600.0);
    let count = 3 + r.range(0.0, 9.0) as usize;
    let area = (width + side * depth) * depth;
    let perimeter = width + 2.0 * depth * (1.0 + side * side).sqrt();
    let q = 1.486 / 0.03 * area * (area / perimeter).powf(2.0 / 3.0) * slope.sqrt();
    let sections = (0..count)
        .rev()
        .map(|i| section(i as f64 * spacing, i as f64 * spacing * slope, width, side, 3.0 * depth))
        .collect();
    let inputs = with(SteadyInputs::default(), |i| {
        i.cross_sections = sections;
        i.flow_rate = q;
        i.downstream_wsel = Some(depth);
        i.num_slices = Some(100);
    });
    (inputs, depth, slope)
}

fn structure(r: &mut Rng, inputs: &SteadyInputs, depth: f64, slope: f64) -> LateralStructure {
    let top = inputs.cross_sections[0].station;
    let first = (r.range(0.0, inputs.cross_sections.len() as f64 - 1.001)) as usize;
    let from = inputs.cross_sections[first].station;
    let distance = r.range(0.0, 0.4) * (top / (inputs.cross_sections.len() - 1) as f64);
    let length = r.range(0.05, 1.0) * (from - distance);
    let crest = depth * r.range(0.4, 1.2);
    let at = |x: f64| crest + (from - distance - x) * slope;
    let origin = r.range(-100.0, 100.0);
    let gates = (0..r.range(0.0, 2.5) as usize)
        .map(|_| {
            let x = r.range(0.0, length);
            GateGroup {
                station: origin + x,
                gate_type: r.range(0.0, 2.99) as i32,
                width: r.range(2.0, 10.0),
                invert: at(x) - depth * r.range(0.1, 0.3),
                opening: depth * r.range(0.05, 0.4),
                count: r.range(0.0, 4.0) as i32,
                trunnion_height: depth,
                ..Default::default()
            }
        })
        .collect();
    let outside = r.range(0.0, 1.0);
    LateralStructure {
        upstream_station: from,
        distance,
        side: r.range(0.0, 2.99) as i32,
        weir_stations: vec![origin, origin + length],
        weir_elevations: vec![at(0.0), at(length)],
        weir_coeff: Some(r.range(0.5, 3.0)),
        weir_shape: r.range(0.0, 2.99) as i32,
        design_head: depth * 0.3,
        use_energy: r.range(0.0, 1.0) < 0.3,
        gates,
        tailwater: (outside < 0.4).then(|| at(length) + depth * r.range(-0.4, 0.3)),
    }
}

#[test]
fn random_rivers_balance() {
    let cases: u64 = std::env::var("LATERAL_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(300);
    let mut unsettled = Vec::new();
    let mut wrong = Vec::new();
    for seed in 0..cases {
        let mut r = Rng(seed);
        let (mut inputs, depth, slope) = river(&mut r);
        inputs.lateral_structures =
            Some((0..1 + r.range(0.0, 1.5) as usize).map(|_| structure(&mut r, &inputs, depth, slope)).collect());
        let result = match try_solve_steady(&inputs) {
            Ok(result) => result,
            Err(e) => panic!("seed {seed}: {e}"),
        };
        if result.warnings.iter().any(|w| w.contains("did not settle")) {
            unsettled.push(seed);
            continue;
        }
        if result.warnings.iter().any(|w| w.contains("more than the whole river")) {
            continue;
        }
        let out: f64 = result.lateral_structures.iter().flatten().map(|s| s.q_weir + s.q_gates).sum();
        let flows = result.section_flow_rates.clone().expect("flows");
        let left = *flows.last().expect("sections");
        if (left + out - inputs.flow_rate).abs() > 0.011 * inputs.flow_rate {
            wrong.push((seed, left, out, inputs.flow_rate));
        }
        // The same profile comes out when the remaining flow is given directly.
        let check = with(inputs.clone(), |i| (i.lateral_structures, i.flow_rates) = (None, Some(flows)));
        let again = try_solve_steady(&check).expect("solves");
        let off = again.wsel.iter().zip(&result.wsel).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        assert!(off < 1e-6, "seed {seed}: {off}");
    }
    println!("unsettled {unsettled:?}");
    assert!(wrong.is_empty(), "{wrong:?}");
    assert!(unsettled.len() as u64 <= cases / 100, "{unsettled:?}");
}

#[test]
fn flow_lost_in_a_tributary_is_missing_below_the_junction() {
    let mut r = Rng(5);
    let (main, depth, slope) = river(&mut r);
    let mut side = main.clone();
    side.lateral_structures = Some(vec![LateralStructure {
        upstream_station: side.cross_sections[0].station,
        weir_stations: vec![0.0, 20.0],
        weir_elevations: vec![side.cross_sections[0].station * slope + 0.5 * depth; 2],
        ..Default::default()
    }]);
    let at = main.cross_sections[main.cross_sections.len() - 2].station;
    let tributary = Tributary { reach: Box::new(side), junction_station: at, ..Default::default() };
    let both = with(main.clone(), |i| (i.tributaries, i.lateral_structures) = (Some(vec![tributary]), Some(Vec::new())));
    let result = try_solve_steady(&both).expect("solves");
    let lost = &result.tributaries.as_ref().expect("tributary")[0].lateral_structures.as_ref().expect("flow")[0];
    assert!(lost.q_weir > 0.0);
    let flow = *result.section_flow_rates.as_ref().expect("flows").last().expect("sections");
    let expected = 2.0 * main.flow_rate - lost.q_weir;
    assert!((flow - expected).abs() < 1e-3 * expected, "{flow} {expected}");
}

#[test]
fn unusable_lateral_structures_are_named() {
    let (main, depth, _) = river(&mut Rng(1));
    let sound = LateralStructure {
        upstream_station: main.cross_sections[0].station,
        weir_stations: vec![0.0, 10.0],
        weir_elevations: vec![depth; 2],
        ..Default::default()
    };
    let refused = |s: LateralStructure| {
        try_solve_steady(&with(main.clone(), |i| i.lateral_structures = Some(vec![s]))).err().unwrap_or_default()
    };
    assert_eq!(refused(sound.clone()), "");
    assert!(refused(LateralStructure { upstream_station: 1.5, ..sound.clone() }).contains("no cross section"));
    assert!(refused(LateralStructure { weir_stations: vec![0.0, 1e6], ..sound.clone() }).contains("only for"));
    assert!(refused(LateralStructure { weir_stations: vec![], weir_elevations: vec![], ..sound.clone() }).contains("crest"));
    assert!(refused(LateralStructure { weir_coeff: Some(-1.0), ..sound }).contains("coefficient"));
}

/// Fast, shallow flow: the energy level is well above the water, and so is the flow over the side.
#[test]
fn the_energy_level_can_drive_the_flow() {
    let river = with(SteadyInputs::default(), |i| {
        i.cross_sections = vec![section(100.0, 0.0, 50.0, 0.0, 20.0), section(0.0, 0.0, 50.0, 0.0, 20.0)];
        i.flow_rate = 3000.0;
        i.downstream_wsel = Some(6.0);
        i.lateral_flow_removed = Some(false);
    });
    let flow = |use_energy| {
        let weir = LateralStructure {
            upstream_station: 100.0,
            weir_stations: vec![0.0, 100.0],
            weir_elevations: vec![4.0; 2],
            use_energy,
            ..Default::default()
        };
        let result = try_solve_steady(&with(river.clone(), |i| i.lateral_structures = Some(vec![weir]))).expect("solves");
        let heads: Vec<f64> = result
            .wsel
            .iter()
            .zip(&result.velocity)
            .map(|(w, v)| w - 4.0 + if use_energy { v * v / (2.0 * 32.174) } else { 0.0 })
            .collect();
        let expected = 2.0 * 100.0 * (0.5 * (heads[0] + heads[1])).powf(1.5);
        let q = result.lateral_structures.expect("flow")[0].q_weir;
        assert!((q / expected - 1.0).abs() < 1e-2, "{q} {expected}");
        q
    };
    assert!(flow(true) > 1.5 * flow(false));
}
