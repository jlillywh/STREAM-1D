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
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[derive(serde::Deserialize)]
struct Profile {
    /// Inputs that differ from the reach's `payload`.
    inputs: serde_json::Map<String, serde_json::Value>,
    hecras_wsel: Vec<f64>,
    bridge_flow_types: Vec<String>,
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
            let (mean_limit, max_limit) = if i < 2 { (0.005, 0.01) } else { (0.03, 0.1) };
            assert!(mean <= mean_limit && max <= max_limit, "{name}: mean {mean:.3}, max {max:.3}");
            assert_eq!(result.bridge_flow_types, Some(profile.bridge_flow_types), "{name}");
        }
    }
}
