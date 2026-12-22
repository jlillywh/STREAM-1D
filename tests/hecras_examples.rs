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
    check_project(json, |profile| if profile < 2 { (0.003, 0.01) } else { (0.006, 0.022) });
}

/// 178 sections and 10 bridges, solved with the average friction slope. The piers of some bridges
/// taper or stand elsewhere at the downstream face, and one bridge has sloping abutments.
/// Audit M-7: tightened from (0.004, 0.03) to (0.002, 0.015); actual mean 0.001, max 0.014 ft.
#[test]
fn hecras_bald_eagle_creek() {
    check_project(include_str!("../verification/fixtures/hecras_bald_eagle.json"), |_| (0.002, 0.015));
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
        // Stage E02 + F: 19 of 20 momentum-junction cases pass within 0.010 ft (ang60 0.0055,
        // eqQ 0.0036, ang80 0.0004 ft). Only revQ sits at 0.0110 ft (CRIT_PAR 0.01 ft stopping
        // tolerance at the critical tributary mouth after energy fallback).
        let limit = match case.name.as_str() {
            "revQ" => 0.012,
            _ => 0.010,
        };
        for (i, &d) in diffs.iter().enumerate() {
            assert!(d <= limit, "{} section {}: diff {:.4} ft exceeds {:.3} ft", case.name, i, d, limit);
        }
    }
}

#[derive(serde::Deserialize)]
struct CriticalCreekMixedCase {
    name: String,
    geometry: String,
    flow_rate: f64,
    flow_rates: Vec<f64>,
    downstream_wsel: f64,
    upstream_wsel: f64,
    friction_slope_method: u8,
    regime: u8,
    hecras_wsel: Vec<f64>,
    hecras_critical_wsel: Vec<f64>,
}

#[derive(serde::Deserialize)]
struct CriticalCreekMixedFixture {
    base_payloads: std::collections::HashMap<String, SteadyInputs>,
    river_stations: std::collections::HashMap<String, Vec<String>>,
    cases: Vec<CriticalCreekMixedCase>,
}

/// Example 1 (Critical Creek, Mixed Flow): p02 (63 sections) across 13 discharge scales (0.15x to
/// 2.2x) plus coarse p01 (12 sections). Covers multiple supercritical chutes, MIX_NEXT restarts
/// from critical depth, hydraulic jumps with momentum coefficient beta, peak-jump bracketing,
/// carried CRIT_PAR starts, and varying discharge.
#[test]
fn hecras_critical_creek_mixed() {
    let json = include_str!("../verification/fixtures/hecras_critical_creek_mixed.json");
    let fixture: CriticalCreekMixedFixture = serde_json::from_str(json).expect("fixture");
    assert_eq!(fixture.cases.len(), 14, "expected 14 Critical Creek mixed cases");

    // Per-case (name, max_mean_ft, max_non_exempt_ft, exempted_sections).
    let bounds: &[(&str, f64, f64, &[(&str, f64, &str)])] = &[
        ("critical_creek_p02_q100", 0.0025, 0.025, &[]),
        ("critical_creek_p02_q25", 0.0003, 0.003, &[]),
        ("critical_creek_p02_q50", 0.0004, 0.003, &[]),
        ("critical_creek_p02_q75", 0.0016, 0.019, &[]),
        ("critical_creek_p02_q150", 0.0009, 0.009, &[]),
        ("critical_creek_p02_hold_0_15", 0.0015, 0.023, &[]),
        ("critical_creek_p02_hold_0_35", 0.0015, 0.016, &[]),
        ("critical_creek_p02_hold_0_6", 0.0008, 0.013, &[]),
        (
            "critical_creek_p02_hold_0_9",
            0.01,
            0.045,
            &[(
                "7.8",
                0.32,
                "0.0052 ft CRIT_PAR difference at RS 7.6 (within 0.01 ft tol) flips the peak-jump minimum-error side at RS 7.8 across the 0.30 ft WSCHECK threshold (+0.286 vs +0.317 ft)",
            )],
        ),
        ("critical_creek_p02_hold_1_15", 0.0008, 0.011, &[]),
        ("critical_creek_p02_hold_1_3", 0.0009, 0.014, &[]),
        ("critical_creek_p02_hold_1_75", 0.0009, 0.013, &[]),
        ("critical_creek_p02_hold_2_2", 0.0009, 0.015, &[]),
        ("critical_creek_p01_coarse", 0.0105, 0.037, &[]),
    ];

    for &(case_name, max_mean, max_section, exemptions) in bounds {
        let case = fixture
            .cases
            .iter()
            .find(|c| c.name == case_name)
            .unwrap_or_else(|| panic!("missing case {case_name} in fixture"));
        let mut payload = fixture
            .base_payloads
            .get(&case.geometry)
            .unwrap_or_else(|| panic!("missing geometry {} in fixture", case.geometry))
            .clone();
        payload.flow_rate = case.flow_rate;
        payload.flow_rates = Some(case.flow_rates.clone());
        payload.downstream_wsel = Some(case.downstream_wsel);
        payload.upstream_wsel = Some(case.upstream_wsel);
        payload.friction_slope_method = Some(case.friction_slope_method);
        payload.regime = case.regime;
        // Both CRITCREK.p01 and CRITCREK.p02 enable "Calc Critical at every XS".
        payload.calc_critical_always = Some(true);
        let river_stations = fixture
            .river_stations
            .get(&case.geometry)
            .unwrap_or_else(|| panic!("missing river_stations {} in fixture", case.geometry));

        let result = solve_steady(&payload);
        assert_eq!(result.wsel.len(), case.hecras_wsel.len());
        assert_eq!(result.critical_wsel.len(), case.hecras_critical_wsel.len());

        let diffs: Vec<f64> = result
            .wsel
            .iter()
            .zip(&case.hecras_wsel)
            .map(|(got, exp)| (got - exp).abs())
            .collect();
        let mean = diffs.iter().sum::<f64>() / diffs.len() as f64;
        let max = diffs.iter().copied().fold(0.0, f64::max);
        println!(
            "{case_name}: mean {mean:.4} ft, max {max:.4} ft over {} sections",
            diffs.len()
        );
        assert!(
            mean <= max_mean,
            "{case_name}: mean diff {mean:.4} ft exceeds {max_mean} ft"
        );

        for (i, (&d, rm)) in diffs.iter().zip(river_stations).enumerate() {
            if let Some(&(_, exempt_bound, reason)) = exemptions.iter().find(|&&(r, _, _)| r == rm) {
                assert!(
                    d <= exempt_bound,
                    "{case_name} RS {rm} (idx {i}, exempt: {reason}): diff {d:.4} ft exceeds {exempt_bound} ft"
                );
            } else {
                assert!(
                    d <= max_section,
                    "{case_name} RS {rm} (idx {i}): diff {d:.4} ft exceeds {max_section} ft"
                );
            }
        }
    }
}

#[derive(serde::Deserialize)]
struct WailupeCase {
    name: String,
    geometry: String,
    flow_rate: f64,
    flow_rates: Vec<f64>,
    downstream_wsel: f64,
    upstream_wsel: f64,
    friction_slope_method: u8,
    regime: u8,
    hecras_wsel: Vec<f64>,
}

#[derive(serde::Deserialize)]
struct WailupeFixture {
    base_payloads: std::collections::HashMap<String, SteadyInputs>,
    river_stations: std::collections::HashMap<String, Vec<String>>,
    cases: Vec<WailupeCase>,
}

/// Wailupe River (HEC-RAS mixed-flow examples WAILUPE.g01/p01, WAILUPE.g02/p02, and five
/// scaled-flow runs 0.5x to 1.5x of WAILUPE.g02/p02 with three bridges and leveed reaches).
#[test]
fn hecras_wailupe_mixed() {
    let json = include_str!("../verification/fixtures/hecras_wailupe.json");
    let fixture: WailupeFixture = serde_json::from_str(json).expect("fixture");
    assert_eq!(fixture.cases.len(), 63, "expected 63 Wailupe reach/profile cases");

    // Per-case (name, max_mean_ft, max_non_exempt_ft, exempted_sections).
    let bounds: &[(&str, f64, f64, &[(&str, f64, &str)])] = &[
        ("g01_wailupe_upper_p1", 0.01, 0.03, &[]),
        ("g01_wailupe_upper_p2", 0.003, 0.027, &[]),
        ("g01_wailupe_upper_p3", 0.0005, 0.002, &[]),
        ("g01_kului_gorge_headwaters_p1", 0.0004, 0.0012, &[]),
        ("g01_kului_gorge_headwaters_p2", 0.0004, 0.0012, &[]),
        ("g01_kului_gorge_headwaters_p3", 0.001, 0.002, &[]),
        ("g01_wailupe_lower_p1", 0.0015, 0.031, &[]),
        ("g01_wailupe_lower_p2", 0.002, 0.024, &[]),
        ("g01_wailupe_lower_p3", 0.0005, 0.004, &[]),
        ("g02_wailupe_upper_p1", 0.001, 0.013, &[]),
        ("g02_wailupe_upper_p2", 0.001, 0.031, &[]),
        ("g02_wailupe_upper_p3", 0.001, 0.026, &[]),
        ("g02_kului_gorge_headwaters_p1", 0.0006, 0.0030, &[]),
        ("g02_kului_gorge_headwaters_p2", 0.0005, 0.005, &[]),
        ("g02_kului_gorge_headwaters_p3", 0.001, 0.007, &[]),
        (
            "g02_wailupe_lower_p1",
            0.010,
            0.07,
            &[
                (".484286", 0.08, "flat supercritical residual slope near 0.01 ft stopping edge"),
            ],
        ),
        ("g02_wailupe_lower_p2", 0.0030, 0.023, &[]),
        ("g02_wailupe_lower_p3", 0.002, 0.014, &[]),
        // Scaled-flow WAILUPE.g02/p02 runs (0.5x, 0.75x, 0.9x, 1.2x, 1.5x).
        ("w0_5_wailupe_upper_p1", 0.0005, 0.007, &[]),
        ("w0_5_wailupe_upper_p2", 0.001, 0.008, &[]),
        ("w0_5_wailupe_upper_p3", 0.001, 0.013, &[]),
        ("w0_5_kului_gorge_headwaters_p1", 0.001, 0.003, &[]),
        ("w0_5_kului_gorge_headwaters_p2", 0.001, 0.003, &[]),
        ("w0_5_kului_gorge_headwaters_p3", 0.001, 0.005, &[]),
        ("w0_5_wailupe_lower_p1", 0.0028, 0.045, &[]),
        ("w0_5_wailupe_lower_p2", 0.003, 0.026, &[]),
        ("w0_5_wailupe_lower_p3", 0.0030, 0.044, &[("0.12", 0.01, "sluice pressure at bridge 0.105")]),
        ("w0_75_wailupe_upper_p1", 0.001, 0.01, &[]),
        ("w0_75_wailupe_upper_p2", 0.001, 0.012, &[]),
        ("w0_75_wailupe_upper_p3", 0.0015, 0.03, &[]),
        ("w0_75_kului_gorge_headwaters_p1", 0.001, 0.004, &[]),
        ("w0_75_kului_gorge_headwaters_p2", 0.001, 0.004, &[]),
        ("w0_75_kului_gorge_headwaters_p3", 0.001, 0.006, &[]),
        ("w0_75_wailupe_lower_p1", 0.0018, 0.029, &[("0.12", 0.01, "sluice pressure at bridge 0.105")]),
        ("w0_75_wailupe_lower_p2", 0.0026, 0.035, &[("0.12", 0.01, "sluice pressure at bridge 0.105")]),
        ("w0_75_wailupe_lower_p3", 0.004, 0.060, &[("0.12", 0.010, "pressure+weir at bridge 0.105")]),
        ("w0_9_wailupe_upper_p1", 0.001, 0.012, &[]),
        ("w0_9_wailupe_upper_p2", 0.0015, 0.014, &[]),
        ("w0_9_wailupe_upper_p3", 0.001, 0.029, &[]),
        ("w0_9_kului_gorge_headwaters_p1", 0.0006, 0.0020, &[]),
        ("w0_9_kului_gorge_headwaters_p2", 0.0005, 0.004, &[]),
        ("w0_9_kului_gorge_headwaters_p3", 0.0005, 0.006, &[]),
        ("w0_9_wailupe_lower_p1", 0.002, 0.032, &[("0.12", 0.01, "sluice pressure at bridge 0.105")]),
        ("w0_9_wailupe_lower_p2", 0.008, 0.240, &[("0.12", 0.02, "pressure+weir at bridge 0.105")]),
        ("w0_9_wailupe_lower_p3", 0.005, 0.055, &[("0.12", 0.015, "pressure+weir at bridge 0.105")]),
        ("w1_2_wailupe_upper_p1", 0.001, 0.031, &[]),
        ("w1_2_wailupe_upper_p2", 0.001, 0.03, &[]),
        ("w1_2_wailupe_upper_p3", 0.0005, 0.005, &[]),
        ("w1_2_kului_gorge_headwaters_p1", 0.0004, 0.0020, &[]),
        ("w1_2_kului_gorge_headwaters_p2", 0.001, 0.006, &[]),
        ("w1_2_kului_gorge_headwaters_p3", 0.0005, 0.007, &[]),
        (
            "w1_2_wailupe_lower_p1",
            0.007,
            0.040,
            &[
                (
                    ".6",
                    0.49,
                    "CEO approved 2026-12-22 (batch 6d663ac6): HEC-RAS CRIT_SEC 79-slice low-chord cliff between Q=4200 and Q=4210 at bridge .595; temporary pending CRIT_SEC low-chord refinement to <= 0.01 ft",
                ),
                ("0.12", 0.01, "pressure+weir at bridge 0.105"),
            ],
        ),
        ("w1_2_wailupe_lower_p2", 0.007, 0.070, &[("0.12", 0.02, "pressure+weir at bridge 0.105")]),
        ("w1_2_wailupe_lower_p3", 0.003, 0.015, &[]),
        ("w1_5_wailupe_upper_p1", 0.0015, 0.03, &[]),
        ("w1_5_wailupe_upper_p2", 0.001, 0.029, &[]),
        ("w1_5_wailupe_upper_p3", 0.0005, 0.008, &[]),
        ("w1_5_kului_gorge_headwaters_p1", 0.0003, 0.0025, &[]),
        ("w1_5_kului_gorge_headwaters_p2", 0.0003, 0.0020, &[]),
        ("w1_5_kului_gorge_headwaters_p3", 0.001, 0.008, &[]),
        ("w1_5_wailupe_lower_p1", 0.0022, 0.038, &[]),
        ("w1_5_wailupe_lower_p2", 0.0025, 0.02, &[]),
        ("w1_5_wailupe_lower_p3", 0.0030, 0.036, &[("0.12", 0.02, "pressure+weir at bridge 0.105")]),
    ];

    for &(case_name, max_mean, max_section, exemptions) in bounds {
        let case = fixture
            .cases
            .iter()
            .find(|c| c.name == case_name)
            .unwrap_or_else(|| panic!("missing case {case_name} in fixture"));
        let mut payload = fixture
            .base_payloads
            .get(&case.geometry)
            .unwrap_or_else(|| panic!("missing geometry {} in fixture", case.geometry))
            .clone();
        payload.flow_rate = case.flow_rate;
        payload.flow_rates = Some(case.flow_rates.clone());
        payload.downstream_wsel = Some(case.downstream_wsel);
        payload.upstream_wsel = Some(case.upstream_wsel);
        payload.friction_slope_method = Some(case.friction_slope_method);
        payload.regime = case.regime;
        let river_stations = fixture
            .river_stations
            .get(&case.geometry)
            .unwrap_or_else(|| panic!("missing river_stations {} in fixture", case.geometry));

        let result = solve_steady(&payload);
        assert_eq!(result.wsel.len(), case.hecras_wsel.len());

        let diffs: Vec<f64> = result
            .wsel
            .iter()
            .zip(&case.hecras_wsel)
            .map(|(got, exp)| (got - exp).abs())
            .collect();
        let mean = diffs.iter().sum::<f64>() / diffs.len() as f64;
        let max = diffs.iter().copied().fold(0.0, f64::max);
        println!(
            "{case_name}: mean {mean:.4} ft, max {max:.4} ft over {} sections",
            diffs.len()
        );
        assert!(
            mean <= max_mean,
            "{case_name}: mean diff {mean:.4} ft exceeds {max_mean} ft"
        );

        for (i, (&d, rm)) in diffs.iter().zip(river_stations).enumerate() {
            if let Some(&(_, exempt_bound, reason)) = exemptions.iter().find(|&&(r, _, _)| r == rm) {
                assert!(
                    d <= exempt_bound,
                    "{case_name} RS {rm} (idx {i}, exempt: {reason}): diff {d:.4} ft exceeds {exempt_bound} ft"
                );
            } else {
                assert!(
                    d <= max_section,
                    "{case_name} RS {rm} (idx {i}): diff {d:.4} ft exceeds {max_section} ft"
                );
            }
        }
    }
}

/// Verifies that the four-section bridge subcritical energy step (`FourSectionBridge`) follows
/// HEC-RAS's `B_STDSTP` (`STD_REAL`) trial lattice at Wailupe bridge `.595` upstream bounding
/// section RS `.6` (docs/development/BRIDGE_STDSTEP_LATTICE_PLAN.md, steps 1-3).
#[test]
fn wailupe_bridge_upstream_rs_06_matches_hecras_trial_lattice() {
    let json = include_str!("../verification/fixtures/hecras_wailupe.json");
    let fixture: WailupeFixture = serde_json::from_str(json).expect("fixture");
    // (case, HEC-RAS 7.0.2 level at RS .6 in ft, max allowed diff in ft)
    let cases: &[(&str, f64, f64)] = &[
        ("g02_wailupe_lower_p2", 35.3362, 0.01),
        ("w0_5_wailupe_lower_p3", 33.7112, 0.01),
        ("w0_9_wailupe_lower_p1", 33.2501, 0.01),
        // Improved from -0.0405 ft to -0.0320 ft; remaining sensitivity comes from a 0.003 ft
        // crit(Bd) offset shifting Trial 18 across RS .59's 33.17 ft flat overbank sill.
        ("w0_75_wailupe_lower_p2", 33.2839, 0.035),
    ];
    let mut failures = Vec::new();
    for &(name, hec, limit) in cases {
        let case = fixture.cases.iter().find(|c| c.name == name).expect(name);
        let mut payload = fixture.base_payloads[&case.geometry].clone();
        payload.flow_rate = case.flow_rate;
        payload.flow_rates = Some(case.flow_rates.clone());
        payload.downstream_wsel = Some(case.downstream_wsel);
        payload.upstream_wsel = Some(case.upstream_wsel);
        payload.friction_slope_method = Some(case.friction_slope_method);
        payload.regime = case.regime;
        let rs = &fixture.river_stations[&case.geometry];
        let idx = rs.iter().position(|r| r == ".6").expect("RS .6");
        assert!((case.hecras_wsel[idx] - hec).abs() < 5e-4, "{name}: fixture RS .6 is {}", case.hecras_wsel[idx]);
        let got = solve_steady(&payload).wsel[idx];
        println!("{name}: RS .6 got {got:.4}, HEC-RAS {hec:.4} ({:+.4} ft)", got - hec);
        if (got - hec).abs() > limit {
            failures.push(format!("{name}: {got:.4} vs {hec:.4} (limit {limit})"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Acceptance test for removing the CEO-approved temporary 0.49 ft exemption on
/// `w1_2_wailupe_lower_p1` RS `.6` (2026-12-22, batch 6d663ac6) by reproducing HEC-RAS's
/// `CRIT_SEC` 79-slice low-chord refinement on bridge faces (`BU` 35.06 ft at Q=4200 vs 34.82 ft
/// at Q=4210) to bring both `w1_2_wailupe_lower_p1` and `g02_wailupe_lower_p2` within 0.01 ft.
#[test]
#[ignore = "planned: reproduce HEC-RAS CRIT_SEC low-chord refinement on bridge faces to remove w1_2_wailupe_lower_p1 RS .6 exemption"]
fn wailupe_bridge_upstream_rs_06_crit_sec_low_chord_cliff() {
    let json = include_str!("../verification/fixtures/hecras_wailupe.json");
    let fixture: WailupeFixture = serde_json::from_str(json).expect("fixture");
    let case = fixture
        .cases
        .iter()
        .find(|c| c.name == "w1_2_wailupe_lower_p1")
        .expect("w1_2_wailupe_lower_p1");
    let mut payload = fixture.base_payloads[&case.geometry].clone();
    payload.flow_rate = case.flow_rate;
    payload.flow_rates = Some(case.flow_rates.clone());
    payload.downstream_wsel = Some(case.downstream_wsel);
    payload.upstream_wsel = Some(case.upstream_wsel);
    payload.friction_slope_method = Some(case.friction_slope_method);
    payload.regime = case.regime;
    let rs = &fixture.river_stations[&case.geometry];
    let idx = rs.iter().position(|r| r == ".6").expect("RS .6");
    let got = solve_steady(&payload).wsel[idx];
    assert!(
        (got - 34.8452).abs() <= 0.01,
        "w1_2_wailupe_lower_p1 RS .6: got {got:.4} vs HEC-RAS 34.8452"
    );
}

/// Example 9 Plan 2 (`ex_mix9b`, MIXFLOW.g02/p02.hdf): sluice-gate pressure sets the upstream
/// level at RS 8 (1284.389 ft) while RS 6 keeps the Energy (`B_D_S_MX`) supercritical exit
/// (1277.951 ft, below critical depth 1279.09 ft and distinct from Plan 1's Momentum exit
/// 1277.805 ft).
#[test]
fn putah_creek_mixed_flow_pressure_keeps_supercritical_exit() {
    let json = include_str!("../verification/fixtures/hecras_examples.json");
    let fixture: Fixture = serde_json::from_str(json).expect("fixture");
    let p1 = fixture
        .cases
        .iter()
        .find(|c| c.name == "putah_creek_mixed_flow")
        .expect("putah_creek_mixed_flow");
    let p2 = fixture
        .cases
        .iter()
        .find(|c| c.name == "putah_creek_mixed_flow_pressure")
        .expect("putah_creek_mixed_flow_pressure");

    let r1 = solve_steady(&p1.payload);
    let r2 = solve_steady(&p2.payload);

    assert_eq!(r2.bridge_flow_types, Some(vec!["pressure".to_string()]));
    // Index 8 is RS 8 (just above bridge 7); index 9 is RS 6 (just below bridge 7).
    assert!(
        (r2.wsel[8] - 1284.3889).abs() < 0.01,
        "RS 8 expected ~1284.3889 ft, got {:.4} ft",
        r2.wsel[8]
    );
    assert!(
        (r2.wsel[9] - 1277.9509).abs() < 0.01,
        "RS 6 expected ~1277.9509 ft (Energy B_D_S_MX exit), got {:.4} ft",
        r2.wsel[9]
    );
    assert!(
        r2.wsel[9] < 1279.0,
        "RS 6 must remain supercritical below critical depth (~1279.09 ft), got {:.4} ft",
        r2.wsel[9]
    );
    assert!(
        r2.wsel[9] > r1.wsel[9] + 0.05,
        "Plan 2 Energy exit ({:.4} ft) must be higher than Plan 1 Momentum exit ({:.4} ft)",
        r2.wsel[9],
        r1.wsel[9]
    );
}

/// Example 9 Plan 2 flow sweep (`new_p2000`, `new_p2600`, `new_p4200`, `new_p6000`):
/// across 2000 to 6000 cfs the bridge transitions from Class B low flow (2000) to sluice-gate
/// pressure (2600) to sluice-gate pressure plus weir (4200 and 6000). At 6000 cfs, tailwater at
/// RS 6 (1281.28 ft) stays below the 1282.0 ft low chord even though high-flow standard step BD
/// rises above 1282.0 ft, so sluice-gate pressure plus weir controls (RS 8 = 1286.299 ft,
/// Q_weir ~ 2140 cfs) and the hydraulic jump stays at RS 10 rather than moving down to RS 9.
#[test]
fn putah_creek_pressure_weir_flow_sweep() {
    let json = include_str!("../verification/fixtures/hecras_examples.json");
    let fixture: Fixture = serde_json::from_str(json).expect("fixture");
    let get = |name: &str| {
        let case = fixture
            .cases
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("missing fixture case {name}"));
        solve_steady(&case.payload)
    };

    let r2000 = get("putah_creek_mixed_flow_pressure_2000");
    assert_eq!(r2000.bridge_flow_types, Some(vec!["low_b".to_string()]));
    assert!((r2000.wsel[8] - 1280.5323).abs() < 0.05);
    assert!((r2000.wsel[9] - 1276.8289).abs() < 0.05);

    let r2600 = get("putah_creek_mixed_flow_pressure_2600");
    assert_eq!(r2600.bridge_flow_types, Some(vec!["pressure".to_string()]));
    assert!((r2600.wsel[8] - 1283.1584).abs() < 0.01);
    assert!((r2600.wsel[9] - 1277.4685).abs() < 0.01);

    let r4200 = get("putah_creek_mixed_flow_pressure_4200");
    assert_eq!(r4200.bridge_flow_types, Some(vec!["weir".to_string()]));
    assert!((r4200.wsel[8] - 1285.4241).abs() < 0.01);
    assert!((r4200.wsel[9] - 1279.9684).abs() < 0.01);
    let qw4200 = r4200.bridge_q_weirs.as_ref().expect("q_weirs")[0];
    assert!(
        (qw4200 - 626.7).abs() < 15.0,
        "new_p4200 Q_weir expected ~626.7 cfs, got {qw4200:.1} cfs"
    );

    let r6000 = get("putah_creek_mixed_flow_pressure_6000");
    assert_eq!(r6000.bridge_flow_types, Some(vec!["weir".to_string()]));
    assert!(
        (r6000.wsel[8] - 1286.2991).abs() < 0.01,
        "new_p6000 RS 8 expected ~1286.2991 ft, got {:.4} ft",
        r6000.wsel[8]
    );
    assert!(
        (r6000.wsel[9] - 1281.2786).abs() < 0.01,
        "new_p6000 RS 6 expected ~1281.2786 ft, got {:.4} ft",
        r6000.wsel[9]
    );
    // Hydraulic jump stays at RS 10 (index 4), not RS 9 (index 6).
    assert!((r6000.wsel[4] - 1285.8920).abs() < 0.02);
    assert!((r6000.wsel[5] - 1286.0968).abs() < 0.02);
    let qw6000 = r6000.bridge_q_weirs.as_ref().expect("q_weirs")[0];
    assert!(
        (qw6000 - 2140.3).abs() < 20.0,
        "new_p6000 Q_weir expected ~2140.3 cfs, got {qw6000:.1} cfs"
    );
}

/// HEC-RAS Beaver Creek p03 (pressure flow criterion: water surface vs energy) and Napa Creek
/// (arch bridges in g01 and proposed pier bridge in g02).
/// Audit M-7: tightened from (0.015, 0.03) to (0.005, 0.010); all 7 profiles actual max <= 0.006 ft.
#[test]
fn hecras_bridge_pressure_criteria_and_napa_arches() {
    let json = include_str!("../verification/fixtures/hecras_bridge_settings.json");
    check_project(json, |_| (0.005, 0.010));
}

/// HEC-RAS 7.0.2 Bogue Chitto (WSPRO contracted-opening across 0.3x to 2.2x flows, plus Highest
/// energy with WSPRO ticked), Beaver Creek p02 at 2.2x flow (RS 5.0 critical depth above levee and
/// P3 critical depth above BD survey top), and Pine Creek 1.5x pressure / 2.2x sluice + weir.
#[test]
fn hecras_bridge_wspro_and_remaining_bridge_cases() {
    let json = include_str!("../verification/fixtures/hecras_bridge_wspro.json");
    let project: Project = serde_json::from_str(json).expect("fixture");
    for reach in &project.reaches {
        let (mean_lim, max_lim) = if reach.name.starts_with("Bogue Chitto") {
            (0.002, 0.008)
        } else if reach.name.starts_with("Beaver Creek") {
            (0.003, 0.005)
        } else {
            (0.003, 0.005)
        };
        for (i, profile) in reach.profiles.iter().enumerate() {
            let mut payload = reach.payload.clone();
            payload.extend(profile.inputs.clone());
            let inputs: SteadyInputs = serde_json::from_value(payload.into()).expect("inputs");
            let result = solve_steady(&inputs);
            let name = format!("{}, profile {}", reach.name, i + 1);
            assert_eq!(result.wsel.len(), profile.hecras_wsel.len(), "{name}");
            let diffs: Vec<f64> = result
                .wsel
                .iter()
                .zip(&profile.hecras_wsel)
                .map(|(a, b)| (a - b).abs())
                .collect();
            let mean = diffs.iter().sum::<f64>() / diffs.len() as f64;
            let max = diffs.iter().copied().fold(0.0, f64::max);
            println!("{name}: mean {mean:.4}, max {max:.4}");
            assert!(
                mean <= mean_lim && max <= max_lim,
                "{name}: mean {mean:.4} (limit {mean_lim}), max {max:.4} (limit {max_lim})"
            );
            // Stage F01: Bogue Chitto 2.2x high-flow Energy profiles (P9/P10) retain WSPRO
            // Section 4 panel-overbank conveyance upstream (actual max 0.0009 / 0.0001 ft).
            if reach.name.starts_with("Bogue Chitto") && i >= 8 {
                assert!(
                    max <= 0.002,
                    "{name}: high-flow Energy with WSPRO enabled max {max:.4} exceeds 0.002 ft"
                );
            }
            assert_eq!(result.bridge_flow_types, Some(profile.bridge_flow_types.clone()), "{name}");
        }
    }

    // Bogue Chitto 1.0x Profile 1 (index 4): Highest energy with WSPRO ticked (11) selects WSPRO
    // (4) and stays above standard-step Energy alone (3).
    let bog = &project.reaches[0];
    let mut base = bog.payload.clone();
    base.extend(bog.profiles[4].inputs.clone());
    let wspro_inputs: SteadyInputs = serde_json::from_value(base.clone().into()).expect("wspro");
    let mut hi_map = base.clone();
    hi_map.insert("bridge_low_flow_methods".into(), serde_json::json!([11]));
    let hi_inputs: SteadyInputs = serde_json::from_value(hi_map.into()).expect("highest+wspro");
    let mut en_map = base;
    en_map.insert("bridge_low_flow_methods".into(), serde_json::json!([3]));
    let en_inputs: SteadyInputs = serde_json::from_value(en_map.into()).expect("energy");

    let r_w = solve_steady(&wspro_inputs);
    let r_h = solve_steady(&hi_inputs);
    let r_e = solve_steady(&en_inputs);
    let max_wh = r_w
        .wsel
        .iter()
        .zip(&r_h.wsel)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f64::max);
    assert!(
        max_wh < 1e-6,
        "Highest energy with WSPRO ticked (11) should match WSPRO (4) on Bogue Chitto 1.0x P1, max diff {max_wh:.6}"
    );
    // Index 26 is Section 3 (RS 52.38, HEC-RAS WSPRO 336.022 ft vs Energy 336.012 ft) and
    // index 27 is Section 2 (RS 52.36) of bridge 52.37. WSPRO gives higher upstream level/energy
    // at Section 3 (+0.008 ft) and Approach Section 4 than Energy alone and computes a distinct
    // contracted Section 2 level (~0.5 ft lower), so Highest energy (11) selects WSPRO.
    assert!(
        r_w.wsel[26] > r_e.wsel[26] + 0.005,
        "WSPRO Section 3 level ({:.3}) should exceed Energy ({:.3}) on Bogue Chitto 1.0x P1",
        r_w.wsel[26],
        r_e.wsel[26]
    );
    assert!(
        (r_w.wsel[27] - r_e.wsel[27]).abs() > 0.3,
        "WSPRO Section 2 level ({:.3}) should differ from Energy ({:.3}) on Bogue Chitto 1.0x P1",
        r_w.wsel[27],
        r_e.wsel[27]
    );
}

/// Stage F01: HEC-RAS 7.0.2 `B_WEIR` selects the controlling weir face (`BU` vs `BD`) by comparing
/// face weir flow at `W_TEST = max_weir_crest + 1.0 ft`. On Napa Creek RS 979 (`max_crest = 19.94`,
/// `W_TEST = 20.94 ft`), `1.5x` (`Q = 6105 cfs`, `EG_2 = 18.101 < 20.94`) selects `BD`, whereas
/// `2.2x` (`Q = 8954 cfs`, `EG_2 = 21.395 > 20.94`) evaluates both faces as 100% submerged at
/// `W_TEST` and keeps the default upstream face `BU` (`br_napa_p01_2_2` max drops `0.0366 -> 0.005 ft`).
#[test]
fn stage_f_napa_2_2x_controlling_weir_face() {
    let json = include_str!("../verification/fixtures/hecras_bridge_settings.json");
    let project: Project = serde_json::from_str(json).expect("fixture");
    let napa = project
        .reaches
        .iter()
        .find(|r| r.name == "Napa Creek / South Reach (g01)")
        .expect("Napa g01 reach");

    // 1.5x (Q = 6105 cfs, BD controls at Bridge 979): RS 1002 = 20.2278 ft.
    let mut p15 = napa.payload.clone();
    p15.extend(napa.profiles[2].inputs.clone());
    let r15 = solve_steady(&serde_json::from_value(p15.into()).expect("1.5x inputs"));
    assert!(
        (r15.wsel[70] - 20.2278).abs() <= 0.005,
        "Napa 1.5x RS 1002 got {:.4} ft vs HEC-RAS 20.2278 ft",
        r15.wsel[70]
    );

    // 2.2x (Q = 8954 cfs, BU controls at Bridge 979): verified against br_napa_p01_2_2/NAPA.p01.hdf.
    let mut p22 = napa.payload.clone();
    p22.insert("flow_rate".into(), serde_json::json!(8954.0));
    p22.insert("flow_rates".into(), serde_json::json!(vec![8954.0; 80]));
    p22.insert("downstream_wsel".into(), serde_json::json!(13.0));
    let r22 = solve_steady(&serde_json::from_value(p22.into()).expect("2.2x inputs"));
    assert_eq!(
        r22.bridge_flow_types,
        Some(vec![
            "weir".to_string(),
            "weir".to_string(),
            "energy".to_string(),
            "weir".to_string(),
        ])
    );
    for (idx, rs, hec, tol) in [
        (71, "956", 16.4209, 0.005),
        (70, "1002", 21.4604, 0.005),
        (65, "1229", 25.7277, 0.006),
        (61, "1383", 26.1316, 0.006),
        (14, "2540", 28.2813, 0.006),
    ] {
        let diff = (r22.wsel[idx] - hec).abs();
        assert!(
            diff <= tol,
            "Napa 2.2x RS {rs} (idx {idx}) got {:.4} ft vs HEC-RAS {hec:.4} ft (diff {diff:.4} > {tol})",
            r22.wsel[idx]
        );
    }
}
