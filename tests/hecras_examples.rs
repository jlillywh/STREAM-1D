//! Steady HEC-RAS example projects compared with the published results.
//!
//! Benchmarks: `verification/fixtures/hecras_examples.json`

use stream1d::solvers::{solve_steady, SteadyInputs};

#[derive(serde::Deserialize)]
struct Case {
    name: String,
    payload: SteadyInputs,
    /// HEC-RAS water levels; `null` where the guide gives none.
    hecras_wsel: Vec<Option<f64>>,
    hecras_tributary_wsel: Option<Vec<Option<f64>>>,
    bridge_flow_type: Option<String>,
    /// Flow over the road above a culvert, in the units of the example.
    culvert_road_flow: Option<f64>,
    /// Flow through all gates of an inline structure.
    gate_flow: Option<f64>,
    /// Flow that leaves through a lateral structure.
    lateral_flow: Option<f64>,
    max_mean: f64,
    max_difference: f64,
}

#[derive(serde::Deserialize)]
struct Fixture {
    cases: Vec<Case>,
}

#[test]
fn hecras_example_projects() {
    let json = include_str!("../verification/fixtures/hecras_examples.json");
    let fixture: Fixture = serde_json::from_str(json).expect("fixture");
    let mut failures = Vec::new();
    for case in fixture.cases {
        let result = solve_steady(&case.payload);
        assert_eq!(result.wsel.len(), case.hecras_wsel.len(), "{}", case.name);
        let tributary = result.tributary_wsel.unwrap_or_default();
        let expected_tributary = case.hecras_tributary_wsel.unwrap_or_default();
        assert_eq!(tributary.len(), expected_tributary.len(), "{}", case.name);
        let differences: Vec<f64> = result
            .wsel
            .iter()
            .chain(&tributary)
            .zip(case.hecras_wsel.iter().chain(&expected_tributary))
            .filter_map(|(wsel, expected)| expected.map(|e| (wsel - e).abs()))
            .collect();
        let mean = differences.iter().sum::<f64>() / differences.len() as f64;
        let max = differences.iter().copied().fold(0.0, f64::max);
        println!("{}: mean {mean:.3}, max {max:.3} over {}", case.name, differences.len());
        if !(mean <= case.max_mean && max <= case.max_difference) {
            failures.push(format!("{}: mean {mean:.3}, max {max:.3}", case.name));
        }
        if let Some(expected) = case.bridge_flow_type {
            assert_eq!(result.bridge_flow_types, Some(vec![expected]), "{}", case.name);
        }
        if let Some(expected) = case.culvert_road_flow {
            let road = result.culvert_q_weirs.unwrap_or_default().iter().sum::<f64>();
            assert!((road - expected).abs() <= 1.5, "{}: {road} over the road, HEC-RAS {expected}", case.name);
        }
        if let Some(expected) = case.gate_flow {
            let gates = result.inline_structure_q_gates.unwrap_or_default().iter().sum::<f64>();
            assert!((gates / expected - 1.0).abs() <= 0.012, "{}: {gates} through the gates, HEC-RAS {expected}", case.name);
        }
        if let Some(expected) = case.lateral_flow {
            let out = result.lateral_structures.iter().flatten().map(|s| s.q_weir + s.q_gates).sum::<f64>();
            assert!((out - expected).abs() <= 0.002 * expected, "{}: {out} over the side, HEC-RAS {expected}", case.name);
            let left = result.section_flow_rates.as_ref().and_then(|q| q.last()).expect("flows");
            assert!((left + out - case.payload.flow_rate).abs() < 1e-3 * case.payload.flow_rate, "{}", case.name);
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[derive(serde::Deserialize)]
struct Profile {
    /// Inputs that differ from the reach's `payload`.
    inputs: serde_json::Map<String, serde_json::Value>,
    hecras_wsel: Vec<f64>,
    bridge_flow_types: Vec<String>,
    /// Flow over the lateral weirs, which HEC-RAS reports but leaves in the river.
    #[serde(default)]
    lateral_flows: Vec<f64>,
}

#[derive(serde::Deserialize)]
struct Reach {
    name: String,
    payload: serde_json::Map<String, serde_json::Value>,
    profiles: Vec<Profile>,
}

#[derive(serde::Deserialize)]
struct Project {
    reaches: Vec<Reach>,
}

/// 173 sections and 5 bridges with three flows. The third floods two of the roads.
#[test]
fn hecras_baxter_river() {
    let json = include_str!("../verification/fixtures/hecras_baxter.json");
    check_project(json, |profile| if profile < 2 { (0.003, 0.01) } else { (0.008, 0.03) });
}

/// 178 sections and 10 bridges, solved with the average friction slope. The piers of some bridges
/// taper or stand elsewhere at the downstream face, and one bridge has sloping abutments.
#[test]
fn hecras_bald_eagle_creek() {
    check_project(include_str!("../verification/fixtures/hecras_bald_eagle.json"), |_| (0.004, 0.03));
}

/// `limits` gives the largest mean and single difference (ft) for a profile.
fn check_project(json: &str, limits: impl Fn(usize) -> (f64, f64)) {
    let project: Project = serde_json::from_str(json).expect("fixture");
    for reach in project.reaches {
        for (i, profile) in reach.profiles.into_iter().enumerate() {
            let mut payload = reach.payload.clone();
            payload.extend(profile.inputs);
            let inputs: SteadyInputs = serde_json::from_value(payload.into()).expect("inputs");
            let result = solve_steady(&inputs);
            let name = format!("{}, profile {}", reach.name, i + 1);
            let differences: Vec<f64> =
                result.wsel.iter().zip(&profile.hecras_wsel).map(|(a, b)| (a - b).abs()).collect();
            assert_eq!(result.wsel.len(), profile.hecras_wsel.len(), "{name}");
            let mean = differences.iter().sum::<f64>() / differences.len() as f64;
            let max = differences.iter().copied().fold(0.0, f64::max);
            println!("{name}: mean {mean:.3}, max {max:.3}");
            let (mean_limit, max_limit) = limits(i);
            assert!(mean <= mean_limit && max <= max_limit, "{name}: mean {mean:.3}, max {max:.3}");
            assert_eq!(result.bridge_flow_types, Some(profile.bridge_flow_types), "{name}");
            let lateral: Vec<f64> = result.lateral_structures.iter().flatten().map(|s| s.q_weir).collect();
            assert_eq!(lateral.len(), profile.lateral_flows.len(), "{name}");
            for (q, expected) in lateral.iter().zip(&profile.lateral_flows) {
                // In the flood, levels that are 0.02 ft lower take 3 to 6% off 1 ft of head.
                assert!((q - expected).abs() <= 0.065 * expected.abs(), "{name}: {q} over a weir, HEC-RAS {expected}");
            }
        }
    }
}

#[derive(serde::Deserialize)]
struct BridgeLevels {
    inputs: SteadyInputs,
    flow_tailwater_headwater: Vec<[f64; 3]>,
}

/// An opening that is under water on both sides is in pressure flow, also when open flow would
/// need more energy, so more flow cannot lower the level.
#[test]
fn hecras_butte_creek_bridge() {
    let json = include_str!("../verification/fixtures/hecras_butte_creek_bridge.json");
    let bridge: BridgeLevels = serde_json::from_str(json).expect("fixture");
    let solve = |flow: f64, tailwater: f64| {
        let mut inputs = bridge.inputs.clone();
        inputs.flow_rate = flow;
        inputs.downstream_wsel = Some(tailwater);
        solve_steady(&inputs)
    };
    for &[flow, tailwater, headwater] in &bridge.flow_tailwater_headwater {
        let result = solve(flow, tailwater);
        assert_eq!(result.bridge_flow_types, Some(vec!["pressure".to_string()]));
        assert!((result.wsel[0] - headwater).abs() < 0.04, "{flow} cfs: {} ft, HEC-RAS {headwater}", result.wsel[0]);
    }
    let levels: Vec<f64> = (0..20).map(|i| solve(300.0 + 10.0 * i as f64, 80.5).wsel[0]).collect();
    assert!(levels.windows(2).all(|w| w[1] >= w[0]), "{levels:?}");
}

#[derive(serde::Deserialize)]
struct MomentumJunctionCase {
    name: String,
    flow_rate: f64,
    tributary_flow_rate: f64,
    junction_upper_length: f64,
    junction_tributary_length: f64,
    junction_main_angle: f64,
    junction_tributary_angle: f64,
    hecras_wsel: Vec<f64>,
    hecras_tributary_wsel: Vec<f64>,
}

#[derive(serde::Deserialize)]
struct MomentumJunctionFixture {
    n_upper_sections: usize,
    base_junction_upper_length: f64,
    base_payload: SteadyInputs,
    cases: Vec<MomentumJunctionCase>,
}

/// Example 10 (p02, momentum method with weight and friction) across 20 HEC-RAS 7.0.2 runs
/// spanning tributary angles 0 to 80 deg, 400 ft lengths, flows mostly from either branch, and two
/// runs (revQ, revQb) without a subcritical momentum balance, where HEC-RAS falls back to the energy method.
#[test]
fn hecras_junction_momentum_suite() {
    let json = include_str!("../verification/fixtures/hecras_junction_momentum.json");
    let fixture: MomentumJunctionFixture = serde_json::from_str(json).expect("fixture");
    let n_up = fixture.n_upper_sections;

    for case in &fixture.cases {
        let mut inputs = fixture.base_payload.clone();
        inputs.flow_rate = case.flow_rate;
        inputs.tributary_flow_rate = Some(case.tributary_flow_rate);
        inputs.junction_tributary_length = Some(case.junction_tributary_length);
        inputs.junction_main_angle = Some(case.junction_main_angle);
        inputs.junction_tributary_angle = Some(case.junction_tributary_angle);

        let shift = case.junction_upper_length - fixture.base_junction_upper_length;
        if shift.abs() > 1e-9 {
            for xs in &mut inputs.cross_sections[..n_up] {
                xs.station += shift;
            }
            if let Some(rl) = inputs.reach_lengths_left.as_mut() {
                rl[n_up - 1] = case.junction_upper_length;
            }
            if let Some(rr) = inputs.reach_lengths_right.as_mut() {
                rr[n_up - 1] = case.junction_upper_length;
            }
        }

        let result = solve_steady(&inputs);
        let trib = result.tributary_wsel.as_ref().expect("tributary_wsel");
        assert_eq!(result.wsel.len(), case.hecras_wsel.len(), "{}", case.name);
        assert_eq!(trib.len(), case.hecras_tributary_wsel.len(), "{}", case.name);

        let diffs: Vec<f64> = result
            .wsel
            .iter()
            .chain(trib.iter())
            .zip(case.hecras_wsel.iter().chain(case.hecras_tributary_wsel.iter()))
            .map(|(got, exp)| (got - exp).abs())
            .collect();
        let mean = diffs.iter().sum::<f64>() / diffs.len() as f64;
        let max = diffs.iter().copied().fold(0.0, f64::max);
        println!(
            "{:<6} mean {:.4} ft, max {:.4} ft (up mouth {:+.4}, trib mouth {:+.4})",
            case.name,
            mean,
            max,
            result.wsel[n_up - 1] - case.hecras_wsel[n_up - 1],
            trib[trib.len() - 1] - case.hecras_tributary_wsel[trib.len() - 1],
        );
        for (i, &d) in diffs.iter().enumerate() {
            assert!(d <= 0.03, "{} section {}: diff {:.4} ft exceeds 0.03 ft", case.name, i, d);
        }
    }
}

#[derive(serde::Deserialize)]
struct CriticalCreekMixedFixture {
    river_stations: Vec<String>,
    payload: SteadyInputs,
    hecras_wsel: Vec<f64>,
    hecras_critical_wsel: Vec<f64>,
}

/// Example 1 (Critical Creek, plan p02 Modified Geometry Conditions, 63 sections, Mixed Flow).
/// Multiple supercritical chutes, MIX_NEXT restarts from critical depth, hydraulic jumps selected
/// with momentum coefficient beta, and varying discharge (9000 -> 9500 cfs).
#[test]
fn hecras_critical_creek_mixed() {
    let json = include_str!("../verification/fixtures/hecras_critical_creek_mixed.json");
    let fixture: CriticalCreekMixedFixture = serde_json::from_str(json).expect("fixture");
    let result = solve_steady(&fixture.payload);
    assert_eq!(result.wsel.len(), fixture.hecras_wsel.len());
    assert_eq!(result.critical_wsel.len(), fixture.hecras_critical_wsel.len());

    let diffs: Vec<f64> = result
        .wsel
        .iter()
        .zip(&fixture.hecras_wsel)
        .map(|(got, exp)| (got - exp).abs())
        .collect();
    let mean = diffs.iter().sum::<f64>() / diffs.len() as f64;
    let max = diffs.iter().copied().fold(0.0, f64::max);
    println!("critical_creek_p02_mixed: mean {mean:.4} ft, max {max:.4} ft over {} sections", diffs.len());
    assert!(mean <= 0.02, "mean diff {mean:.4} ft exceeds 0.02 ft");
    assert!(max <= 0.15, "max diff {max:.4} ft exceeds 0.15 ft");

    // Every section except RS 7.8 and 7.6 (where HEC-RAS hits 20 secant trials on a subcritical
    // kink while bisection balances) must agree within 0.03 ft.
    for (i, (&d, rm)) in diffs.iter().zip(&fixture.river_stations).enumerate() {
        if rm != "7.8" && rm != "7.6" {
            assert!(
                d <= 0.03,
                "Critical Creek p02 RS {rm} (idx {i}): diff {d:.4} ft exceeds 0.03 ft"
            );
        }
    }
}
